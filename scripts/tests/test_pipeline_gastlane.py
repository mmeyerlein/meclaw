"""A guest pass never lands on a lane a foreign pool holder holds (w3 gastlane, GH #1697).

A floor plan (`floor_only`, e.g. the merge gate) runs as a guest on a pool lane:
no lease, no queue place (w1 fruehrot #1607). The admission's only fence for a
guest was `_fit`, and `_fit` sees workpackages only. A strand that holds a lane
and runs `strand.sh test` there creates no workpackage but holds the lane's
build path lock (`/srv/target/tree.lock`): the admission took the warm, held
lane for the merge gate, `lane.hold` refused with exit 5 and the merge read
"gate exit 5 without a summary (not judged)" while another lane was free
(covlane report, "Diagnose Merge-Gate exit 5"). A guest cargo pass now takes a
lane no foreign holder holds; with none free it waits (`Queued`, not final) and
a release admits it. The holder's own lane is unchanged.
"""
import unittest

from scripts.pipeline import schedule
from scripts.tests import store_isolation
from scripts.tests import test_pipeline_schedule as ts


def setUpModule():
    store_isolation.isolate()


def tearDownModule():
    store_isolation.restore()


class GastLane(ts.ScheduleCase):
    def arm(self, *names):
        ts.TestLeaseKitFinds.arm(self, *names)

    def hold(self, holder, lane):
        self.assertEqual(0, schedule.lease_take(self.db, holder, lane=lane, now=ts.T0).code)

    def floor(self, **kw):
        return self.admit(ts.TestFloorPlanNeedsNoLease.floor_plan(), queue=False, merge=True, **kw)

    def test_a_guest_pass_never_lands_on_a_lane_held_by_a_foreign_token(self):
        self.arm("north", "south")
        # north is warm (the admission tries it first) and held by a strand that
        # runs `strand.sh test` there: no workpackage, but the build path lock
        self.warm("north")
        self.hold("welle-g/schema", "north")
        adm = self.floor(strand="welle-g/merger")
        self.assertIsInstance(adm, schedule.Admission, adm)
        self.assertEqual("south", adm.lane)
        self.assertFalse(adm.lease_taken)

    def test_a_guest_pass_waits_when_every_lane_is_held(self):
        self.arm("north", "south")
        self.hold("welle-g/a", "north")
        self.hold("welle-g/b", "south")
        got = self.floor(strand="welle-g/merger")
        self.assertIsInstance(got, schedule.Queued, got)
        self.assertFalse(got.final, got)          # a release resolves it
        self.assertIn("welle-g/a", got.reason)
        self.assertEqual(0, schedule.lease_release(self.db, "welle-g/b", now=ts.T0).code)
        again = self.floor(strand="welle-g/merger")
        self.assertIsInstance(again, schedule.Admission, again)
        self.assertEqual("south", again.lane)
        self.assertFalse(again.lease_taken)

    def test_two_guests_never_share_a_busy_build_tree(self):
        # review m1: `_fit` keeps a second guest out of the build tree a first
        # guest's live run uses -- one cargo run in `tree/` at a time
        self.arm("north")
        first = self.floor(strand="welle-g/m1")
        self.assertIsInstance(first, schedule.Admission, first)
        self.assertEqual("north", first.lane)
        second = self.floor(strand="welle-g/m2")
        self.assertIsInstance(second, schedule.Queued, second)
        self.assertFalse(second.final, second)
        self.assertIn("tree is in use", second.reason)

    def test_an_idle_holder_goes_back_to_a_waiting_guest(self):
        # review m2: with every lane held, a holder idle past LEASE_IDLE_MIN goes
        # back and the guest takes its lane (no lease of its own)
        self.arm("north", "south")
        self.hold("welle-g/a", "north")
        self.hold("welle-g/b", "south")
        adm = self.floor(strand="welle-g/merger", minutes=schedule.LEASE_IDLE_MIN + 1)
        self.assertIsInstance(adm, schedule.Admission, adm)
        self.assertIn(adm.lane, ("north", "south"))
        self.assertFalse(adm.lease_taken)
        held = {h["lane"] for h in schedule._load(self.db)["holders"]}
        self.assertNotIn(adm.lane, held)

    def test_a_holder_with_a_live_process_in_its_lane_tree_keeps_it_from_a_guest(self):
        # review m2: a live process in the lane tree keeps the idle holder (fail-closed)
        self.arm("north", "south")
        self.hold("welle-g/a", "north")
        self.hold("welle-g/b", "south")
        schedule._lane_tree_probe = lambda ln: [4242]
        got = self.floor(strand="welle-g/merger", minutes=schedule.LEASE_IDLE_MIN + 1)
        self.assertIsInstance(got, schedule.Queued, got)
        self.assertFalse(got.final, got)
        held = {h["strand"]: h["lane"] for h in schedule._load(self.db)["holders"]}
        self.assertEqual({"welle-g/a": "north", "welle-g/b": "south"}, held)

    def test_a_guest_pass_never_takes_a_lane_offered_to_a_waiter(self):
        # review m4: the offer wins -- the waiter takes the lease next and runs
        # `strand.sh test` there, which would meet the guest's build path lock
        self.arm("north", "south")
        self.hold("welle-g/a", "north")
        self.hold("welle-g/b", "south")
        self.assertEqual(3, schedule.lease_take(self.db, "welle-g/w", now=ts.T0, queue=True).code)
        self.assertEqual(0, schedule.lease_release(self.db, "welle-g/b", now=ts.T0).code)
        got = self.floor(strand="welle-g/merger")
        self.assertIsInstance(got, schedule.Queued, got)
        self.assertFalse(got.final, got)
        self.assertIn("lane south is offered to welle-g/w", got.reason)
        self.assertEqual(0, schedule.lease_take(self.db, "welle-g/w", now=ts.T0).code)
        self.assertEqual(0, schedule.lease_release(self.db, "welle-g/w", now=ts.T0).code)
        again = self.floor(strand="welle-g/merger")
        self.assertIsInstance(again, schedule.Admission, again)
        self.assertEqual("south", again.lane)

    def test_a_strand_guest_pass_keeps_its_own_lane(self):
        self.arm("north", "south")
        self.hold("welle-g/own", "north")
        adm = self.floor(strand="welle-g/own")
        self.assertIsInstance(adm, schedule.Admission, adm)
        self.assertEqual("north", adm.lane)


if __name__ == "__main__":
    unittest.main()
