"""A lab pass never runs beside a core gate on one lane (w3 labcpu, GH #1679).

soul2me's lab stations (CounselorEffectsLab, labconf's rows probe) went red
whenever a full core gate ran on the same lane at the same time: quiet they
were green (8/8, 35/35), under a CPU quota of 50 % green, at 20 % their
colonies missed the boot timeout. The admission counted colonies and the
stations' cpu sum, which both fit; the cargo pass's compiler and test threads
still took the lane. A pass that books lab slots (`lab_slots`, w3 slotclaim)
and a cargo pass (demand `cargo` >= 1) now exclude each other per lane: the
later one waits until the other closes. Passes without a lab and core gates
among themselves keep the rules they had.
"""
import os
import json
import tempfile
import unittest

from scripts.pipeline import register, schedule, store
from scripts.tests import store_isolation
from scripts.tests import test_pipeline_schedule as ts
from scripts.tests.test_pipeline_slotclaim import LAB, LAB_OPS


def setUpModule():
    store_isolation.isolate()


def tearDownModule():
    store_isolation.restore()


class LabCpu(ts.ScheduleCase):
    def setUp(self):
        super().setUp()
        self._repo = tempfile.TemporaryDirectory()
        self.addCleanup(self._repo.cleanup)
        os.makedirs(os.path.join(self._repo.name, "pipeline"))
        with open(os.path.join(self._repo.name, "pipeline", "stations.json"), "w") as fh:
            json.dump({"schema": "meclaw.pipeline.stations/1", "repo": "soul2me",
                       "colony_slots": 8, "stations": [LAB, LAB_OPS]}, fh)
        # one lane wide enough that both passes fit by cpu and colonies alone
        schedule.sync_runners(self.db, [ts.FakeLane("north", threads=24, cores=12)],
                              states={"north": "idle"})

    def lab_plan(self):
        return register.build_plan(self._repo.name, "strand", ts.BASE,
                                   files=["tests/lab_x/a.py", "tests/lab_ops/a.py"],
                                   python="python3", lane_cpu=24, lane_cores=12)

    def lab_admit(self, strand="welle-x/lab"):
        return schedule.admit(self.db, self.lab_plan(), repo="soul2me", mode="strand",
                              strand=strand, wave="welle-x", base=ts.BASE, lane_pref=None,
                              now=ts.T0, wait=False)

    def test_a_lab_pass_never_runs_beside_a_core_gate_on_one_lane(self):
        core = self.admit(ts.cargo_plan(), strand="welle-x/core")
        self.assertIsInstance(core, schedule.Admission, core)
        lab = self.lab_admit()
        # positive signal: the lab pass waits, named by the core gate it waits for
        self.assertIsInstance(lab, schedule.Queued, lab)
        self.assertIn("core gate", lab.reason)
        self.assertIn(core.run, lab.reason)
        self.assertFalse(lab.final, lab)          # an event (the close) resolves it
        # the core gate's close frees the lane: the lab pass is admitted then
        self.finish(core, {"precheck": "GREEN", "build": "GREEN", "tests": "GREEN",
                           "export-audit": "GREEN"})
        again = self.lab_admit()
        self.assertIsInstance(again, schedule.Admission, again)
        self.assertEqual("north", again.lane)

    def test_a_core_gate_waits_for_a_live_lab_pass(self):
        lab = self.lab_admit()
        self.assertIsInstance(lab, schedule.Admission, lab)
        core = self.admit(ts.cargo_plan(), strand="welle-x/core")
        self.assertIsInstance(core, schedule.Queued, core)
        self.assertIn("lab pass", core.reason)
        self.assertIn(lab.run, core.reason)
        self.finish(lab, {"lab": "GREEN", "lab-ops": "GREEN"})
        again = self.admit(ts.cargo_plan(), strand="welle-x/core")
        self.assertIsInstance(again, schedule.Admission, again)

    def test_an_orphaned_core_gate_frees_the_lab_pass(self):
        core = self.admit(ts.cargo_plan(), strand="welle-x/core")
        self.assertIsInstance(core, schedule.Admission, core)
        # a pass whose driver is gone past its deadline is no live run (`_orphaned`)
        late = schedule._epoch(json.loads(self.wp(core)["doc"])["deadline_at"]) + 24 * 3600
        lab = schedule.admit(self.db, self.lab_plan(), repo="soul2me", mode="strand",
                             strand="welle-x/lab", wave="welle-x", base=ts.BASE,
                             lane_pref=None, now=late, wait=False)
        self.assertIsInstance(lab, schedule.Admission, lab)

    def test_two_core_gates_still_share_a_lane_as_before(self):
        # a cargo pass and a light core pass share the lane; a second cargo pass
        # waits for the build tree, as it did -- never for a lab reason
        core = self.admit(ts.cargo_plan(), strand="welle-x/core")
        light = self.admit(ts.light_plan(), strand="welle-x/light")
        self.assertIsInstance(core, schedule.Admission, core)
        self.assertIsInstance(light, schedule.Admission, light)
        self.assertEqual(core.lane, light.lane)
        second = self.admit(ts.cargo_plan(), strand="welle-x/core2")
        self.assertIsInstance(second, schedule.Queued, second)
        self.assertNotIn("lab", second.reason)

    def test_a_pass_without_a_lab_beside_a_core_gate_is_unchanged(self):
        # a satellite pass that books no lab slots shares the lane as before
        core = self.admit(ts.cargo_plan(), strand="welle-x/core")
        plain = schedule.admit(self.db, ts.light_plan(), repo="soul2me", mode="strand",
                               strand="welle-x/plain", wave="welle-x", base=ts.BASE,
                               lane_pref=None, now=ts.T0, wait=False)
        self.assertIsInstance(core, schedule.Admission, core)
        self.assertIsInstance(plain, schedule.Admission, plain)

    # Review I1 (fix 1): a candidate build (`strand.sh candidate`) and the night's
    # coverage build hold only a lane lease, no workpackage; a lab pass is a guest
    # on a pool lane (`floor_only`) and passes leases by -- it was admitted beside
    # them. Their lease on the lane now counts as a cargo run for it.

    def arm_north(self):
        ts.TestLeaseKitFinds.arm(self, "north")
        schedule.sync_runners(self.db, [ts.FakeLane("north", threads=24, cores=12)],
                              states={"north": "idle"})

    def test_a_lab_pass_never_runs_beside_a_candidate_build(self):
        self.arm_north()
        key = schedule.candidate_key("welle-x", "c" * 12, 1)
        self.assertEqual(0, schedule.lease_take(self.db, key, lane="north", now=ts.T0,
                                                pid=os.getpid()).code)
        lab = self.lab_admit()
        # positive signal: the lab pass waits, named by the candidate lease it waits for
        self.assertIsInstance(lab, schedule.Queued, lab)
        self.assertIn("candidate build", lab.reason)
        self.assertIn(key, lab.reason)
        self.assertFalse(lab.final, lab)          # the release resolves it
        self.assertEqual(0, schedule.lease_release(self.db, key, now=ts.T0).code)
        again = self.lab_admit()
        self.assertIsInstance(again, schedule.Admission, again)
        self.assertEqual("north", again.lane)

    def test_a_lab_pass_never_runs_beside_the_night_coverage_build(self):
        at = schedule._iso(ts.T0)
        self.assertTrue(store.lease_take(self.db, "lane:north", "night/coverage",
                                         ttl_s=3600, at=at))
        lab = self.lab_admit()
        self.assertIsInstance(lab, schedule.Queued, lab)
        self.assertIn("coverage build", lab.reason)
        self.assertIn("night/coverage", lab.reason)
        self.assertFalse(lab.final, lab)
        self.assertTrue(store.lease_release(self.db, "lane:north", "night/coverage"))
        again = self.lab_admit()
        self.assertIsInstance(again, schedule.Admission, again)
        self.assertEqual("north", again.lane)

    def test_a_core_gate_waits_for_a_live_coverage_lease(self):
        # w3 covlane (#1696, OR-w3.covlane.1): was `..._beside_a_coverage_lease_is_unchanged`
        # -- no pass runs beside the night's coverage build now, a cargo pass neither
        self.assertTrue(store.lease_take(self.db, "lane:north", "night/coverage",
                                         ttl_s=3600, at=schedule._iso(ts.T0)))
        core = self.admit(ts.cargo_plan(), strand="welle-x/core")
        self.assertIsInstance(core, schedule.Queued, core)
        self.assertIn("coverage build night/coverage", core.reason)
        self.assertFalse(core.final, core)
        self.assertTrue(store.lease_release(self.db, "lane:north", "night/coverage"))
        again = self.admit(ts.cargo_plan(), strand="welle-x/core")
        self.assertIsInstance(again, schedule.Admission, again)


    # Review fix 1, I1a: in an armed pool `_save` dropped every `lane:` row that is
    # no pool holder -- the lab pass's own refused round deleted the coverage
    # lease, and its next round (<= 30 s) was admitted beside the build.

    def test_a_lab_pass_never_runs_beside_the_night_coverage_build_in_an_armed_pool(self):
        self.arm_north()
        self.assertTrue(store.lease_take(self.db, "lane:north", "night/coverage",
                                         ttl_s=3600, at=schedule._iso(ts.T0)))
        for _ in range(2):                        # the second round is the watchdog's
            lab = self.lab_admit()
            self.assertIsInstance(lab, schedule.Queued, lab)
            self.assertIn("coverage build night/coverage", lab.reason)
            self.assertFalse(lab.final, lab)
        self.assertTrue(store.lease_release(self.db, "lane:north", "night/coverage"))
        again = self.lab_admit()
        self.assertIsInstance(again, schedule.Admission, again)
        self.assertEqual("north", again.lane)

    # Review fix 1, I1b: a candidate build took the lane of a live lab pass (a
    # guest on the pool lane) -- `lease_take` looked at holders only.

    def test_a_candidate_build_waits_for_a_live_lab_pass(self):
        self.arm_north()
        lab = self.lab_admit()
        self.assertIsInstance(lab, schedule.Admission, lab)
        key = schedule.candidate_key("welle-x", "c" * 12, 1)
        refused = schedule.lease_take(self.db, key, lane="north", now=ts.T0, queue=False)
        self.assertEqual(3, refused.code)
        self.finish(lab, {"lab": "GREEN", "lab-ops": "GREEN"})
        # positive signal: after the lab close the candidate gets the lane
        got = schedule.lease_take(self.db, key, lane="north", now=ts.T0, queue=False)
        self.assertEqual(0, got.code)
        self.assertEqual("north", got.lane)

    def test_an_orphaned_lab_pass_frees_the_candidate_build(self):
        self.arm_north()
        lab = self.lab_admit()
        self.assertIsInstance(lab, schedule.Admission, lab)
        late = schedule._epoch(json.loads(self.wp(lab)["doc"])["deadline_at"]) + 24 * 3600
        key = schedule.candidate_key("welle-x", "c" * 12, 1)
        self.assertEqual(0, schedule.lease_take(self.db, key, lane="north", now=late,
                                                queue=False).code)


if __name__ == "__main__":
    unittest.main()
