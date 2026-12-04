"""A satellite pass never books more cpu than its lane has threads (w3 gatecpu, GH #1703).

A soul2me gate on build01 (12 vCPU) ran `unit` (8) + `unit-gate-1` + `unit-gate-9`
(1 each) + `lab` (4) + `lab-ops` (2) = 16 declared cpu at once: the executor
admitted up to 12 x `CPU_OVERBOOK` (1.5) = 18. The colony_loop watchdog of a lab
colony tripped (cpu_denied 226 of 505 ms, run-ca81f9c9817c; 9 hits since d58-2,
almost all on 12-vCPU lanes). A satellite's stations declare the threads they
run, so its pass is admitted at the lane's threads -- the one source the
admission already uses (`schedule.runner_capacity`: `threads=`, else the
fingerprint's vcpu): a station that no longer fits waits until a running one
ends, none is skipped, and one bigger than the lane still runs alone. The core
plan keeps its overbooking (its `CPU_LANE` stations book the lane's width).
"""
import unittest

from scripts.pipeline import executor, schedule
from scripts.tests import store_isolation
from scripts.tests import test_pipeline_executor as te
from scripts.tests import test_pipeline_schedule as ts

LANE_THREADS = 12
# The five stations of run-ca81f9c9817c at the trip, as the soul2me register declares them.
TRIP = {"unit": 8, "unit-gate-1": 1, "unit-gate-9": 1, "lab": 4, "lab-ops": 2}


def setUpModule():
    store_isolation.isolate()


def tearDownModule():
    store_isolation.restore()


def admitted_dispatch(case, repo):
    """The dispatch the admission hands a `repo` pass with the trip's stations on
    one 12-thread lane."""
    schedule.sync_runners(case.db, [ts.FakeLane("north", threads=LANE_THREADS, cores=6)],
                          states={"north": "idle"})
    plan = ts.make_plan(*[ts.station(n, cpu=c) for n, c in TRIP.items()])
    adm = schedule.admit(case.db, plan, repo=repo, mode="strand", strand="welle-x/s",
                         wave="welle-x", base=plan["base"], lane_pref=None, now=ts.T0,
                         wait=False)
    case.assertIsInstance(adm, schedule.Admission, adm)
    return adm.dispatch


class SatelliteAdmission(ts.ScheduleCase):
    def test_a_satellite_pass_is_admitted_at_the_lanes_threads(self):
        d = admitted_dispatch(self, "soul2me")
        self.assertEqual(LANE_THREADS, d["capacity"]["cpu"], "the lane's threads, the one source")
        run = executor._Run(d, None, None, None)
        self.assertEqual(float(LANE_THREADS), run.cap["cpu"],
                         "the executor admits %s cpu on a %d-thread lane"
                         % (run.cap["cpu"], LANE_THREADS))
        # d82 buchung (#1682): the cap is the booking for every plan; a satellite's
        # light stations never overbook it (review Nachzug I2: the cap alone no
        # longer carries the factor)
        self.assertEqual(1.0, run.overbook, "a satellite pass overbooks its lane")
        self.assertEqual(schedule.SATELLITE_OVERBOOK, run.overbook)

    def test_the_core_plan_keeps_its_overbooking(self):
        d = admitted_dispatch(self, "meclaw")
        run = executor._Run(d, None, None, None)
        # d82 buchung (#1682): the cap is the booking, the light stations overbook it
        # by the core plan's factor (a satellite's stays 1.0)
        self.assertEqual(float(LANE_THREADS), run.cap["cpu"])
        self.assertEqual(schedule.CPU_OVERBOOK, run.overbook)
        self.assertEqual(LANE_THREADS * schedule.CPU_OVERBOOK, run.cap["cpu"] * run.overbook)


class SatelliteRun(te.ExecutorCase):
    def overbook(self):
        case = ts.ScheduleCase("run")
        case.setUp()
        self.addCleanup(case.tearDown)
        self.addCleanup(case.doCleanups)
        return admitted_dispatch(case, "soul2me").get("+cpu_overbook")

    def test_the_trip_stations_never_book_more_than_the_lane(self):
        sts = [te.station(n, "sleep 0.4", needs={"cpu": c}, calib_s=0.4) for n, c in TRIP.items()]
        d = self.dispatch(sts, capacity={"cpu": LANE_THREADS, "colony": 0, "browser_chromium": 0,
                                         "browser_webkit": 0, "export": 0, "cargo": 0},
                          **{"+cpu_overbook": self.overbook()})
        rc, evs = self.run_exec(d)
        self.assertEqual(0, rc, self.err_text)
        used, peak = 0, 0
        for e in evs:
            name = e["data"].get("station")
            if e["event"] == "station_started":
                used += TRIP[name]
                peak = max(peak, used)
            elif e["event"] == "station_ended":
                used -= TRIP[name]
        self.assertLessEqual(peak, LANE_THREADS,
                             "%d declared cpu ran at once on %d threads" % (peak, LANE_THREADS))
        # none falls away, none is skipped: the one that did not fit waited and ran
        self.assertEqual({n: "GREEN" for n in TRIP},
                         {n: x["verdict"] for n, x in self.ended(evs).items()})

    def test_light_stations_never_book_more_than_the_lane(self):
        # d82 buchung (#1682): only a light station may start into an overbook -- a
        # satellite has none, so six light stations of 3 (18 > 12) never run at once
        light = {"light-%d" % i: 3 for i in range(6)}
        sts = [te.station(n, "sleep 0.4", needs={"cpu": c}, calib_s=0.4, light=True)
               for n, c in light.items()]
        d = self.dispatch(sts, capacity={"cpu": LANE_THREADS, "colony": 0, "browser_chromium": 0,
                                         "browser_webkit": 0, "export": 0, "cargo": 0},
                          **{"+cpu_overbook": self.overbook()})
        rc, evs = self.run_exec(d)
        self.assertEqual(0, rc, self.err_text)
        used, peak = 0, 0
        for e in evs:
            name = e["data"].get("station")
            if e["event"] == "station_started":
                used += light[name]
                peak = max(peak, used)
            elif e["event"] == "station_ended":
                used -= light[name]
        self.assertLessEqual(peak, LANE_THREADS,
                             "%d declared light cpu ran at once on %d threads" % (peak, LANE_THREADS))
        self.assertEqual({n: "GREEN" for n in light},
                         {n: x["verdict"] for n, x in self.ended(evs).items()})

    def test_a_station_bigger_than_the_lane_runs_alone(self):
        d = self.dispatch([], capacity={"cpu": LANE_THREADS, "colony": 0, "browser_chromium": 0,
                                        "browser_webkit": 0, "export": 0, "cargo": 0},
                          **{"+cpu_overbook": self.overbook()})
        run = executor._Run(d, None, None, None)
        wide = executor._needs({"needs": {"cpu": 16}})
        self.assertTrue(run._fits(wide), "on an empty lane it starts")
        run.used["cpu"] = 1.0
        self.assertFalse(run._fits(wide), "beside a running station it waits")


if __name__ == "__main__":
    unittest.main()
