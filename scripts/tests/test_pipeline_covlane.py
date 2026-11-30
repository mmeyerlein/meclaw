"""A pool lane under a live coverage lease takes no other strand (w3 covlane, GH #1696).

The night's coverage build holds its lane by a lease of its own
(`coverage._take_lane`, `lane:<lane>` held by `night/coverage`) and "never
beside a live pass". In an armed lane pool a foreign strand still got that lane:
`token take` looked at the pool's holders only, so `_lanes_left` called the lane
free, the grant wrote the strand's lease over the coverage row and its gate ran
beside the build (review probe of w3 labcpu: "other strand take code 0"). A lane
with a live coverage lease is now left out for every other strand and pass: they
take another lane or wait. The lease's end -- its release or its TTL -- frees the
lane; the coverage build itself still takes only a free lane.
"""
import unittest

from scripts.pipeline import schedule, store
from scripts.tests import store_isolation
from scripts.tests import test_pipeline_schedule as ts


def setUpModule():
    store_isolation.isolate()


def tearDownModule():
    store_isolation.restore()


COVERAGE = "night/coverage"


class CovLane(ts.ScheduleCase):
    def arm(self, *names):
        ts.TestLeaseKitFinds.arm(self, *names)

    def cover(self, lane, ttl_s=3600, at=ts.T0):
        self.assertTrue(store.lease_take(self.db, "lane:%s" % lane, COVERAGE, ttl_s=ttl_s,
                                         at=schedule._iso(at)))

    def holder_of(self, lane):
        return (store.lease_who(self.db, "lane:%s" % lane) or {}).get("holder")

    def test_a_strand_never_takes_a_lane_under_a_live_coverage_lease(self):
        self.arm("north", "south")
        self.cover("north")
        # positive: the first strand gets the other lane, never the covered one
        first = schedule.lease_take(self.db, "welle-y/first", now=ts.T0)
        self.assertEqual(0, first.code)
        self.assertEqual("south", first.lane)
        # the covered lane by name is refused, the coverage row stays
        named = schedule.lease_take(self.db, "welle-y/named", lane="north", now=ts.T0,
                                    queue=False)
        self.assertEqual(3, named.code)
        # no lane left: the next strand queues, and so does a cargo pass
        second = schedule.lease_take(self.db, "welle-y/second", now=ts.T0)
        self.assertEqual(3, second.code)
        gate = self.admit(ts.cargo_plan(), strand="welle-y/gate")
        self.assertIsInstance(gate, schedule.Queued, gate)
        self.assertFalse(gate.final, gate)        # the lease's end resolves it
        self.assertEqual(COVERAGE, self.holder_of("north"))
        # the lease's end admits the waiting strand on the lane
        self.assertTrue(store.lease_release(self.db, "lane:north", COVERAGE))
        again = schedule.lease_take(self.db, "welle-y/second", now=ts.T0)
        self.assertEqual(0, again.code)
        self.assertEqual("north", again.lane)
        self.assertEqual("welle-y/second", self.holder_of("north"))

    def test_a_pass_never_runs_on_a_lane_under_a_live_coverage_lease(self):
        self.arm("north")
        self.cover("north")
        gate = self.admit(ts.cargo_plan(), strand="welle-y/gate")
        self.assertIsInstance(gate, schedule.Queued, gate)
        self.assertIn("coverage build night/coverage", gate.reason)
        self.assertFalse(gate.final, gate)
        self.assertEqual(COVERAGE, self.holder_of("north"))
        self.assertTrue(store.lease_release(self.db, "lane:north", COVERAGE))
        again = self.admit(ts.cargo_plan(), strand="welle-y/gate")
        self.assertIsInstance(again, schedule.Admission, again)
        self.assertEqual("north", again.lane)

    def test_an_expired_coverage_lease_frees_the_lane(self):
        self.arm("north")
        self.cover("north", ttl_s=3600)
        # inside the TTL the lane is the build's
        self.assertEqual(3, schedule.lease_take(self.db, "welle-y/a", now=ts.T0 + 3599,
                                                queue=False).code)
        # past it (a killed build never released) the lane is free again
        got = schedule.lease_take(self.db, "welle-y/a", now=ts.T0 + 3600)
        self.assertEqual(0, got.code)
        self.assertEqual("north", got.lane)
        self.assertEqual("welle-y/a", self.holder_of("north"))

    def test_an_idle_holder_goes_back_when_the_other_lane_is_covered(self):
        # covlane review I1: the idle reclaim (`_prune` -> `_stale` -> `_blocked`)
        # read the pool before `covered` was set, called the covered lane free
        # and left a waiter beside an idle lane until the build ended (probe
        # probe_idle.py: "B code 3" twice while A sat idle on south).
        self.arm("north", "south")
        self.cover("north", ttl_s=7200)
        idle = schedule.lease_take(self.db, "welle-y/idle", lane="south", now=ts.T0)
        self.assertEqual(0, idle.code)
        late = ts.T0 + (schedule.LEASE_IDLE_MIN + 1) * 60
        got = schedule.lease_take(self.db, "welle-y/waiter", now=late)
        self.assertEqual(0, got.code, got)
        self.assertEqual("south", got.lane)
        self.assertEqual("welle-y/waiter", self.holder_of("south"))
        self.assertEqual(COVERAGE, self.holder_of("north"))

    def test_who_sees_the_covered_lane_and_the_idle_holder_beside_it(self):
        # covlane review m3: `token who` loaded the pool without `covered` --
        # the idle holder beside a covered lane showed no STALE and the coverage
        # lane was named nowhere (probe probe_who.py), a third view of one lane.
        self.arm("north", "south")
        self.cover("north", ttl_s=7200)
        self.assertEqual(0, schedule.lease_take(self.db, "welle-y/idle", lane="south",
                                                now=ts.T0).code)
        self.assertEqual(3, schedule.lease_take(self.db, "welle-y/waiter", now=ts.T0 + 60).code)
        out = schedule.lease_who(self.db, now=ts.T0 + (schedule.LEASE_IDLE_MIN + 2) * 60).out
        line = [ln for ln in out.splitlines() if ln.startswith("  welle-y/idle")]
        self.assertEqual(1, len(line), out)
        self.assertIn("STALE: idle", line[0])
        self.assertIn("with a waiter for it (welle-y/waiter)", line[0])
        self.assertIn("coverage: lane north held by %s" % COVERAGE, out)


if __name__ == "__main__":
    unittest.main()
