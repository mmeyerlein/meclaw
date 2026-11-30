"""Lab slots of a satellite pass are its own on a lane (w3 slotclaim, GH #1677).

A satellite register hands its lab stations fixed slots of its pool at plan time
(`register._slot_take`: soul2me's lab-ops always 4,5 of eight). The admission
counted only the colonies, so two passes of one satellite on one lane both ran
on slots 4,5 and the second found "slot 4 is locked" (twice on build04,
2026-11-26). The plan now names the pool it draws from (`lab_slots`), the
workpackage keeps it, and `_fit` lets no second pass of the same repository
onto a lane where a live run holds one of those slots: the second waits.
"""
import json
import os
import tempfile
import unittest

from scripts.pipeline import register, schedule
from scripts.tests import store_isolation
from scripts.tests import test_pipeline_schedule as ts

LAB_OPS = {"name": "lab-ops", "scope": "tests/lab_ops/", "stage": ["strand", "integration", "release"],
           "cargo": 0, "inputs": ["tests/lab_ops/**"], "after": [], "timeout_min": 60,
           "cmds": [{"argv": ["env", "SOUL2ME_LAB_SLOTS={slots}", "{python}", "-c", "pass",
                              "--slots", "{slots}"], "cwd": "."}],
           "needs": {"cpu": 2, "colony": 2},
           "parallel": {"by": "dir", "workers": 1, "slot_env": "SOUL2ME_LAB_SLOT"}}
LAB = dict(LAB_OPS, name="lab", inputs=["tests/lab_x/**"], needs={"cpu": 4, "colony": 4},
           parallel={"by": "dir", "workers": 4, "slot_env": "SOUL2ME_LAB_SLOT"})


def setUpModule():
    store_isolation.isolate()


def tearDownModule():
    store_isolation.restore()


class SlotClaim(ts.ScheduleCase):
    def setUp(self):
        super().setUp()
        self._repo = tempfile.TemporaryDirectory()
        self.addCleanup(self._repo.cleanup)
        os.makedirs(os.path.join(self._repo.name, "pipeline"))
        with open(os.path.join(self._repo.name, "pipeline", "stations.json"), "w") as fh:
            json.dump({"schema": "meclaw.pipeline.stations/1", "repo": "soul2me",
                       "colony_slots": 8, "stations": [LAB, LAB_OPS]}, fh)
        # one lane, twelve colonies: two lab-ops passes (2 each) fit by colonies alone
        schedule.sync_runners(self.db, [ts.FakeLane("north", threads=24, cores=12)],
                              states={"north": "idle"})

    def plan(self, files=("tests/lab_x/a.py", "tests/lab_ops/a.py")):
        return register.build_plan(self._repo.name, "strand", ts.BASE, files=list(files),
                                   python="python3", lane_cpu=24, lane_cores=12)

    def sat_admit(self, plan, strand):
        return schedule.admit(self.db, plan, repo="soul2me", mode="strand", strand=strand,
                              wave="welle-x", base=plan["base"], lane_pref=None, now=ts.T0,
                              wait=False)

    def lab_ops_slots(self, plan):
        argv = [s for s in plan["stations"] if s["name"] == "lab-ops"][0]["cmds"][0]["argv"]
        return argv[argv.index("--slots") + 1]

    def test_two_runs_on_one_lane_never_share_a_lab_slot(self):
        first_plan, second_plan = self.plan(), self.plan()
        self.assertEqual("4,5", self.lab_ops_slots(first_plan))   # the fixed slots of the find
        first = self.sat_admit(first_plan, "welle-x/a")
        self.assertIsInstance(first, schedule.Admission, first)
        second = self.sat_admit(second_plan, "welle-x/b")
        # positive signal: the second pass waits, named by the slots and the run that holds them
        self.assertIsInstance(second, schedule.Queued, second)
        self.assertIn("lab slots", second.reason)
        self.assertIn(first.run, second.reason)
        live = schedule._live_runs(self.db, schedule._now(ts.T0))
        self.assertEqual([first.run], [r["run"] for r in live])
        # the first run's close frees its slots: the second is admitted then
        self.finish(first, {"lab": "GREEN", "lab-ops": "GREEN"})
        again = self.sat_admit(second_plan, "welle-x/b")
        self.assertIsInstance(again, schedule.Admission, again)
        self.assertEqual("north", again.lane)

    def test_a_single_run_keeps_its_lab_slots(self):
        plan = self.plan()
        self.assertEqual([str(i) for i in range(8)], plan["lab_slots"])
        adm = self.sat_admit(plan, "welle-x/a")
        self.assertIsInstance(adm, schedule.Admission, adm)
        self.assertEqual(plan["lab_slots"], json.loads(self.wp(adm)["doc"])["lab_slots"])
        sent = {s["name"]: s for s in adm.dispatch["stations"]}
        self.assertEqual("4,5", self.lab_ops_slots({"stations": [sent["lab-ops"]]}))

    def test_a_pass_of_another_repository_is_no_claim(self):
        # orga's slots are orga's ports: a soul2me pass does not wait for them
        first = self.sat_admit(self.plan(), "welle-x/a")
        self.assertIsInstance(first, schedule.Admission, first)
        other = schedule.admit(self.db, self.plan(), repo="orga", mode="strand",
                               strand="welle-x/c", wave="welle-x", base=ts.BASE,
                               lane_pref=None, now=ts.T0, wait=False)
        self.assertIsInstance(other, schedule.Admission, other)


if __name__ == "__main__":
    unittest.main()
