"""The serial rest of integration and release, off the critical path (GH #1162).

The integration pass 7b1e0e5 (build01, 12 threads) took 2092 s: 1527 s of
`tests` and 565 s serial around it -- precheck 34 s before `build`, clippy
102 s after `tests` (its booking of the whole lane never fit beside them),
export-audit 88 s after every station. Release added the export tree's own
build (274.9 s) and the full audit (149.8 s) after the suite. These tests pin
the cure and that it stays fail-closed:

- clippy books four threads and starts as soon as `build` frees the target
  lock, beside `tests`; the overbooked cpu of the lane still caps every start;
- precheck runs beside `build`; a red precheck stops the build and every
  station that would judge over it, and the pass is RED as before;
- export-audit waits for the four stations whose receipt verdicts it reads,
  not for every station; the pass still sums every verdict;
- integration and release take the widest free lane (M0 minima are 24-thread
  values); none waits for a busy one unless `--host` names it (d82 vorrang);
- `--cache off` looks nothing up, records as always, says so in GATE-PLAN,
  GATE-LANE and the receipt, and a CACHED station in such a pass is a defect;
- the long tests of the suite start first (nextest `priority`);
- a test nextest retried to green lands in the flake register.
"""

import json
import os
import pathlib
import re
import sys
import tempfile
import threading
import tomllib
import unittest
from unittest import mock

REPO = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "scripts"))

import harness_fold  # noqa: E402
import slow_tests  # noqa: E402
from scripts.pipeline import events, flakes, gate, plan as pl, schedule, store  # noqa: E402
from scripts.pipeline import longfirst  # noqa: E402
from scripts.tests import kit_time, store_isolation  # noqa: E402
from scripts.tests.test_pipeline_cache import fixture_metadata, fixture_tree  # noqa: E402
from scripts.tests.test_pipeline_executor import ExecutorCase  # noqa: E402
from scripts.tests.test_pipeline_executor import station as ex_station  # noqa: E402
from scripts.tests.test_pipeline_flakes import AT, BIN, StoreCase  # noqa: E402
from scripts.tests import fake_ssh  # noqa: E402
from scripts.tests.test_pipeline_gate_cli import PASS_SSH_TEMPLATE, GateCase  # noqa: E402
from scripts.tests.test_pipeline_plan import resolver as plan_resolver  # noqa: E402
from scripts.tests.test_pipeline_schedule import FakeLane, ScheduleCase  # noqa: E402
from scripts.tests.test_pipeline_schedule import make_plan  # noqa: E402
from scripts.tests.test_pipeline_schedule import station as sched_station  # noqa: E402

WIDE, NARROW = 24, 12
# A diff over one crate and the docs: integration and release plan build,
# tests, clippy, the export stations and the four receipt stations.
IR_FILES = ["docs/guide.md", "crates/meclaw-core/src/lib.rs"]


def ir_plan(case, mode, files=IR_FILES):
    """`{name: station}` of a real plan over the fixture workspace."""
    root = fixture_tree(case)
    doc = pl.build_plan(root, mode, "HEAD", files=files, resolver=plan_resolver,
                        metadata=fixture_metadata(root))
    return {s["name"]: s for s in doc["stations"]}


def positions(evs):
    return {(e["event"], e["data"].get("station")): i for i, e in enumerate(evs)}


class IRExecutorCase(ExecutorCase):
    def run_within(self, d, timeout=kit_time.HANG):
        box = {}
        t = threading.Thread(target=lambda: box.update(res=self.run_exec(d)), daemon=True)
        t.start()
        t.join(timeout)
        self.assertFalse(t.is_alive(), "HANG: the run after %.0f s" % timeout)
        return box["res"]

    def lane_dispatch(self, stations, cpu=WIDE):
        return self.dispatch(stations, mode="integration",
                             capacity={"cpu": cpu, "colony": 8, "browser_chromium": 1,
                                       "browser_webkit": 1, "export": 1, "cargo": 1},
                             **{"+cpu_overbook": schedule.CPU_OVERBOOK})


class ClippyBesideTests(IRExecutorCase):
    def test_integration_clippy_starts_after_build_not_after_tests(self):
        # The plan: clippy has no edge on `tests` and books the side width.
        for mode in ("integration", "release"):
            rows = ir_plan(self, mode)
            self.assertNotIn("tests", rows["clippy"]["after"], mode)
            self.assertEqual(pl.resolve_cpu(rows["clippy"]["needs"]["cpu"], WIDE), 4, mode)
        # The run on the 24-thread lane: `tests` 24 + `browser:display` 4 fill
        # 28 of 36 (24 x 1.5); clippy at the plan's booking fits beside them.
        clippy_cpu = pl.resolve_cpu(pl.NEEDS["clippy"]["cpu"], WIDE)
        sts = [ex_station("build", "sleep 0.3", needs={"cpu": WIDE, "cargo": 1}),
               ex_station("tests", "sleep 2", after=["build"], needs={"cpu": WIDE}),
               dict(ex_station("browser:display", "sleep 2", after=["build"], needs={"cpu": 4}),
                    light=True),
               dict(ex_station("clippy", "sleep 0.3", needs={"cpu": clippy_cpu, "cargo": 1}),
                    light=True)]
        # d82 buchung (#1682): only stations declared light overbook the booking
        rc, evs = self.run_within(self.lane_dispatch(sts))
        self.assertEqual(0, rc, self.err_text)
        pos = positions(evs)
        self.assertLess(pos[("station_ended", "build")], pos[("station_started", "clippy")],
                        "one cargo station at a time: clippy after build")
        self.assertLess(pos[("station_started", "clippy")], pos[("station_ended", "tests")],
                        "clippy waited behind tests")

    def test_admission_stays_fail_closed_with_parallel_clippy(self):
        # In the run: the overbooked cpu caps every start, clippy beside tests or not.
        cap = WIDE * schedule.CPU_OVERBOOK
        needs = {"build": {"cpu": WIDE, "cargo": 1}, "tests": {"cpu": WIDE},
                 "browser:display": {"cpu": 4},
                 "clippy": {"cpu": pl.resolve_cpu(pl.NEEDS["clippy"]["cpu"], WIDE), "cargo": 1},
                 "unwrap-budget": {"cpu": 2, "cargo": 1},
                 "doctests": {"cpu": pl.resolve_cpu(pl.NEEDS["doctests"]["cpu"], WIDE), "cargo": 1}}
        after = {"tests": ["build"], "browser:display": ["build"]}
        sts = [ex_station(n, "sleep %s" % ("1.5" if n in ("tests", "browser:display") else "0.2"),
                          after=after.get(n, ()), needs=nd) for n, nd in needs.items()]
        # d82 buchung (#1682): only stations declared light overbook the booking
        sts = [dict(s, light=True) if s["name"] in ("browser:display", "clippy") else s for s in sts]
        rc, evs = self.run_within(self.lane_dispatch(sts))
        self.assertEqual(0, rc, self.err_text)
        used, peak, running = 0, 0, set()
        for e in evs:
            name = e["data"].get("station")
            if e["event"] == "station_started":
                running.add(name)
                used += needs[name]["cpu"]
                peak = max(peak, used)
            elif e["event"] == "station_ended" and name in running:
                running.discard(name)
                used -= needs[name]["cpu"]
        self.assertLessEqual(peak, cap, "the run booked more cpu than the lane overbooks")
        pos = positions(evs)
        self.assertLess(pos[("station_started", "clippy")], pos[("station_ended", "tests")],
                        "clippy waited behind tests")
        self.assertLess(pos[("station_ended", "tests")], pos[("station_started", "doctests")],
                        "doctests books the lane: never beside tests")
        # At the admission: the pass books the whole lane, a second cargo pass waits.
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        db = store.open(os.path.join(tmp.name, "pipeline.db"))
        self.addCleanup(db.close)
        schedule.sync_runners(db, [FakeLane("build04", threads=WIDE)], states={"build04": "idle"})
        plan = make_plan(sched_station("build", cpu=WIDE, cargo=1),
                         sched_station("tests", cpu=WIDE, after=["build"]),
                         sched_station("clippy", cpu=needs["clippy"]["cpu"], cargo=1))
        plan["mode"] = "integration"
        kw = dict(repo="meclaw", mode="integration", wave="welle-x", base=plan["base"],
                  lane_pref=None, now=1_800_000_000, wait=False)
        first = schedule.admit(db, plan, strand="welle-x/a", **kw)
        self.assertIsInstance(first, schedule.Admission)
        second = schedule.admit(db, plan, strand="welle-x/b", **kw)
        self.assertIsInstance(second, schedule.Queued)
        self.assertIn("one cargo run in the build path", second.reason)
        self.assertFalse(second.final, "a busy lane is an open cause")


class PrecheckBesideBuild(IRExecutorCase):
    def test_precheck_parallel_red_aborts_pass(self):
        rows = ir_plan(self, "integration")
        self.assertNotIn("precheck", rows["build"]["after"], "build starts beside precheck")
        for name in ("tests", "clippy", "doctests"):
            self.assertIn("precheck", rows[name]["after"], name)
        sts = [ex_station("precheck", "sleep 1; exit 1"),
               # A build the red precheck does not stop holds the run past
               # the hang marker: the stop is the event, not a duration.
               ex_station("build", "sleep 600", needs={"cpu": 8, "cargo": 1}),
               ex_station("tests", "true", after=["precheck", "build"], needs={"cpu": 8}),
               ex_station("export-tree-tests", "sleep 600", needs={"cpu": 4, "export": 1}),
               ex_station("docs-links", "true")]
        rc, evs = self.run_within(self.lane_dispatch(sts), timeout=kit_time.HANG)
        self.assertEqual(1, rc, self.err_text)
        ended = self.ended(evs)
        self.assertEqual("RED", ended["precheck"]["verdict"])
        for name in ("build", "export-tree-tests", "tests"):
            self.assertEqual(("SKIP", "precheck red"),
                             (ended[name]["verdict"], ended[name].get("reason")), name)
        self.assertEqual("GREEN", ended["docs-links"]["verdict"])
        pe = [e for e in evs if e["event"] == "pass_ended"][-1]["data"]
        self.assertEqual("RED", pe["verdict"])


class AuditOffTheCriticalPath(IRExecutorCase):
    def test_export_audit_off_critical_path_keeps_verdict(self):
        for mode in ("integration", "release"):
            rows = ir_plan(self, mode)
            audit = rows["export-audit"]
            reads = set(pl.AUDIT_READS) & set(rows)
            self.assertTrue(reads, mode)
            self.assertLessEqual(reads, set(audit["after"]), mode)
            for name in ("build", "tests", "clippy", "doctests"):
                self.assertNotIn(name, audit["after"], "%s: audit waits for %s" % (mode, name))
            self.assertEqual({"outcome": "any"}, audit["when"], mode)
        release = ir_plan(self, "release")
        for name in ("export-tree-tests", "export-audit"):
            self.assertEqual(0, release[name]["needs"]["cargo"], "own target: " + name)
        # RT1: the two work in separate directories (MECLAW_EXPORT_WORKDIR vs
        # MECLAW_EXPORT_CHECK_TARGET); with `export` capacity 1 both booking it
        # ran them one after the other
        self.assertEqual(1, release["export-tree-tests"]["needs"]["export"])
        self.assertEqual(0, release["export-audit"]["needs"]["export"])
        # The run: the audit ends before `tests`, `tests` goes red after it,
        # and the pass is RED all the same.
        sts = [ex_station("corpus", "true"),
               ex_station("tests", "sleep 1.5; exit 1", needs={"cpu": 8}),
               ex_station("export-audit", "true", after=["corpus"], when="any",
                          needs={"export": 1})]
        rc, evs = self.run_within(self.lane_dispatch(sts))
        self.assertEqual(1, rc, self.err_text)
        pos = positions(evs)
        self.assertLess(pos[("station_ended", "export-audit")], pos[("station_ended", "tests")])
        ended = self.ended(evs)
        self.assertEqual(("GREEN", "RED"),
                         (ended["export-audit"]["verdict"], ended["tests"]["verdict"]))
        pe = [e for e in evs if e["event"] == "pass_ended"][-1]["data"]
        self.assertEqual("RED", pe["verdict"])


class WidestLane(ScheduleCase):
    def wide_and_narrow(self):
        schedule.sync_runners(self.db, [FakeLane("build01", threads=NARROW),
                                        FakeLane("build04", threads=WIDE)],
                              states={"build01": "idle", "build04": "idle"})
        self.warm("build01")  # warm-first alone would take the narrow lane

    def cargo_plan(self, mode):
        plan = make_plan(sched_station("build", cpu=8, cargo=1, timeout=20),
                         sched_station("tests", cpu=8, after=["build"], timeout=30))
        plan["mode"] = mode
        return plan

    def test_integration_prefers_widest_lane(self):
        self.wide_and_narrow()
        for mode, strand in (("integration", "welle-x/i"), ("release", "welle-x/r")):
            adm = self.admit(self.cargo_plan(mode), mode=mode, strand=strand)
            self.assertIsInstance(adm, schedule.Admission, mode)
            self.assertEqual("build04", adm.lane, mode)
            self.finish(adm, {"build": "GREEN", "tests": "GREEN"})
        # d82 vorrang (#1681): warmth before narrowness -- build04's build path last
        # built this base, build01 only holds some warm target
        self.assertEqual("build04", self.admit(self.cargo_plan("strand")).lane,
                         "a strand returns to the lane that last built its base")
        self.assertEqual(WIDE, schedule.lane_vcpu(self.db, "build04"))
        self.assertEqual(0, schedule.lane_vcpu(self.db, "nowhere"))

    def test_an_unreachable_lane_is_not_the_widest(self):
        # GH #1162 hA-m-5: `_admit` and `_warm_first` skip an unreachable lane like a
        # drained one (D82 close #1712: `widest` is gone, its assertion with it).
        schedule.sync_runners(self.db, [FakeLane("build01", threads=NARROW),
                                        FakeLane("build04", threads=WIDE)],
                              states={"build01": "idle", "build04": "unreachable"})
        adm = self.admit(self.cargo_plan("release"), mode="release", strand="welle-x/r")
        self.assertIsInstance(adm, schedule.Admission, getattr(adm, "reason", adm))
        self.assertEqual("build01", adm.lane)

    def test_a_busy_fallback_names_the_unreachable_lane_not_a_narrower_one(self):
        # GH #1162 m-RC-1: with the 24-thread lane unreachable and the 12-thread one
        # busy, the wait message listed the unreachable lane as "not build04 --
        # --any-lane takes a narrower one": build04 is wider, and --any-lane does
        # not reach it. It is named for what it is; no narrower lane, no switch.
        schedule.sync_runners(self.db, [FakeLane("build01", threads=NARROW),
                                        FakeLane("build04", threads=WIDE)],
                              states={"build01": "idle", "build04": "unreachable"})
        busy = self.admit(self.cargo_plan("release"), mode="release", strand="welle-x/a")
        self.assertEqual("build01", busy.lane)
        waits = self.admit(self.cargo_plan("release"), mode="release", strand="welle-x/b")
        self.assertIsInstance(waits, schedule.Queued)
        self.assertFalse(waits.final, "a busy lane is an open cause: --wait-admission waits")
        self.assertIn("lane build04 is unreachable", waits.reason)
        self.assertIn("lane build01", waits.reason)
        self.assertNotIn("not build04", waits.reason)
        self.assertNotIn("--any-lane", waits.reason)

    def test_release_takes_the_next_free_lane_when_the_widest_is_busy(self):
        # d82 vorrang (#1681): no pass waits for a lane it does not name; the
        # widest free lane is first, a busy widest one is no cause to wait.
        self.wide_and_narrow()
        busy = self.admit(self.cargo_plan("release"), mode="release", strand="welle-x/a")
        self.assertEqual("build04", busy.lane)
        next_free = self.admit(self.cargo_plan("release"), mode="release", strand="welle-x/b")
        self.assertIsInstance(next_free, schedule.Admission, getattr(next_free, "reason", next_free))
        self.assertEqual("build01", next_free.lane)
        self.assertEqual([], next_free.notes, "a busy lane is no fallback: no NOTE")
        self.finish(next_free, {"build": "GREEN", "tests": "GREEN"})
        host = self.admit(self.cargo_plan("integration"), mode="integration",
                          strand="welle-x/c", lane_pref="build01")
        self.assertEqual("build01", host.lane, "--host names the lane")


class CacheOffLocal(GateCase):
    def test_cache_off_never_looks_up(self):
        self.python_plan()
        self.seed_metadata()
        no_lookup = mock.patch.object(gate.cache, "lookup",
                                      side_effect=AssertionError("cache=off looked up"))
        with no_lookup:
            rc, out, err = self.gate("strand", "--no-pre", "--reason", "test", "--cache", "off")
        self.assertEqual(rc, 0, out + err)
        self.assertEqual(self.verdicts(out), {"claims": "GREEN", "tree-rules": "GREEN"})
        self.assertRegex(out, r"(?m)^GATE-PLAN strand \S+ stations=2 cached=0 .* cache=off$")
        # Recorded under the keys a pass with the cache finds (the key never
        # sees the switch) ...
        rc, out, err = self.gate("strand", "--no-pre", "--reason", "test")
        self.assertEqual(rc, 0, out + err)
        self.assertEqual(self.verdicts(out), {"claims": "CACHED", "tree-rules": "CACHED"})
        self.assertNotIn("cache=off", out)
        # ... and the environment form runs everything again.
        with no_lookup, mock.patch.dict(os.environ, {gate.CACHE_ENV: "off"}):
            rc, out, err = self.gate("strand", "--no-pre", "--reason", "test")
        self.assertEqual(rc, 0, out + err)
        self.assertEqual(self.verdicts(out), {"claims": "GREEN", "tree-rules": "GREEN"})

    def test_cache_off_run_with_cached_station_is_defect(self):
        self.assertEqual(["a"], gate.cache_off_defects(
            {"stations": [{"name": "a", "verdict": "CACHED"}, {"name": "b", "verdict": "GREEN"}]}))
        self.assertEqual([], gate.cache_off_defects({}))
        self.python_plan()
        self.seed_metadata()
        rc, out, err = self.gate("strand", "--no-pre", "--reason", "test")
        self.assertEqual(rc, 0, out + err)
        real = gate._lookup

        def leaky(db, doc, repo, metadata, fp, lane_name, mode, use_cache, build):
            return real(db, doc, repo, metadata, fp, lane_name, mode, "on", build)  # ignores the switch

        with mock.patch.object(gate, "_lookup", side_effect=leaky):
            rc, out, err = self.gate("strand", "--no-pre", "--reason", "test", "--cache", "off")
        self.assertEqual(rc, 1, out + err)
        self.assertEqual(self.verdicts(out), {"claims": "CACHED", "tree-rules": "CACHED"})
        self.assertRegex(out, r"(?m)^GATE-SUMMARY strand \S+ \d+/\d+ \d+s RED$")
        self.assertIn("DEFECT", err)
        self.assertIn("claims tree-rules", err)


class CacheOffLane(GateCase):
    def setUp(self):
        super().setUp()
        fake_ssh.install(self.bin, PASS_SSH_TEMPLATE)
        self.lanes_file.write_text("lane-l  builder@lane-l.invalid  threads=4\n")
        os.environ["MECLAW_LANE_ROOT"] = str(self.lane_root)
        real = gate.lane.exec_stream

        def exec_stream(ln, dispatch, *a, **kw):
            dispatch = dict(dispatch, budget=dict(dispatch.get("budget") or {},
                                                  need_free_g=0, free_min_g=0, reserve_g=0))
            return real(ln, dispatch, *a, **kw)

        patcher = mock.patch.object(gate.lane, "exec_stream", side_effect=exec_stream)
        patcher.start()
        self.addCleanup(patcher.stop)
        self.lane_guard_without_disk()
        # the lane's register as `lanes fingerprint` writes it: every key tool with a
        # version (re-check tv-bn M7r A-M1: an empty register keys nothing)
        keyed = gate.keyed_fingerprint
        tools = {k: "fixture" for k in gate.cache.KEY_TOOLS}
        patcher = mock.patch.object(gate, "keyed_fingerprint",
                                    side_effect=lambda fp, env: dict(tools, **keyed(fp, env)))
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_the_lane_path_looks_up_only_with_the_cache(self):
        """A2 point 23 (L-h1-1): the lane path hands `--cache` to `_lookup` on its own
        line (`gate._run_lane`); without the switch there a `--cache off` pass on a
        lane serves every known key CACHED. The store answers every key as known."""
        self.kern_plan()
        self.seed_metadata()
        calls = []

        def every_key_known(db, keys, repo, mode, lane_name, now):
            calls.append(lane_name)
            return sorted(({"station": k[0], "part": k[1], "key": v["key"], "from_run": "r0"}
                           for k, v in keys.items()), key=lambda k: (k["station"], k["part"]))

        known = mock.patch.object(gate.cache, "lookup", side_effect=every_key_known)
        with known:
            rc, out, err = self.gate("strand", "--no-pre", "--reason", "test", "--host", "lane-l")
        self.assertEqual(rc, 0, out + err)
        self.assertEqual(["lane-l"], calls)
        self.assertEqual({"clippy": "CACHED", "claims": "CACHED"}, self.verdicts(out))
        self.assertRegex(out, r"(?m)^GATE-PLAN strand \S+ stations=2 cached=2 .*lane=lane-l")
        calls.clear()
        with known:
            rc, out, err = self.gate("strand", "--no-pre", "--reason", "test", "--host", "lane-l",
                                     "--cache", "off")
        self.assertEqual(rc, 0, out + err)
        self.assertEqual([], calls, "cache=off looked up on the lane path")
        self.assertEqual({"clippy": "GREEN", "claims": "GREEN"}, self.verdicts(out))
        self.assertRegex(out, r"(?m)^GATE-PLAN strand \S+ stations=2 cached=0 .*lane=lane-l .*cache=off$")

    def test_cache_off_marks_plan_and_receipt(self):
        self.kern_plan()
        archive = self.tmp / "archive"
        rc, out, err = self.gate("strand", "--no-pre", "--reason", "test", "--host", "lane-l",
                                 "--archive", str(archive), "--cache", "off")
        self.assertEqual(rc, 0, out + err)
        self.assertRegex(out, r"(?m)^GATE-PLAN strand \S+ .* lane=lane-l .* cache=off$")
        lane_line = r"GATE-LANE lane-l crit=\d+ lane_s=\d+ rounds=1 vcpu=4 cache=off"
        self.assertRegex(out, r"(?m)^%s$" % lane_line)
        self.assertRegex((archive / "latest" / "summary.txt").read_text(), lane_line)
        db = store.open()
        planned = [json.loads(r[0]) for r in db.execute(
            "SELECT data FROM journal WHERE event = 'pass_planned'")]
        self.assertEqual(["off"], [p.get("cache") for p in planned])
        rc, out, err = self.gate("strand", "--plan-only", "--cache", "off")
        self.assertEqual(rc, 0, out + err)
        self.assertRegex(out.splitlines()[-1], r"^GATE-PLAN strand .* cache=off$")
        rc, out, err = self.gate("strand", "--plan-only", "--cache", "bogus")
        self.assertEqual(rc, 2, out + err)
        self.assertIn("--cache takes on|off", err)


class FlakeIssuesReachTheDispatch(GateCase):
    """Re-check Post-xhigh-8 (recheck-tb-s10-b M1): the register's issues
    (`flakes.dispatch_issues`) ride in the dispatch's `flake_issues` on both
    paths, `gate._run_local` and `gate._run_lane` -- the executor names them on
    a FLAKY station. Dropping either line stayed green."""

    ISSUES = {"example-cells::wobbles": 1180}

    def capture(self, lane_budget=False):
        """The `flake_issues` of every dispatch handed to `lane.exec_stream`."""
        seen = []
        real = gate.lane.exec_stream

        def exec_stream(ln, dispatch, *a, **kw):
            seen.append(dispatch.get("flake_issues"))
            if lane_budget:
                dispatch = dict(dispatch, budget=dict(dispatch.get("budget") or {},
                                                      need_free_g=0, free_min_g=0, reserve_g=0))
            return real(ln, dispatch, *a, **kw)

        for patcher in (mock.patch.object(gate.lane, "exec_stream", side_effect=exec_stream),
                        mock.patch.object(gate.flakes, "dispatch_issues",
                                          side_effect=lambda db: dict(self.ISSUES))):
            patcher.start()
            self.addCleanup(patcher.stop)
        return seen

    def test_the_local_path_carries_the_register_issues(self):
        self.python_plan()
        seen = self.capture()
        rc, out, err = self.gate("strand", "--no-pre", "--reason", "test")
        self.assertEqual(rc, 0, out + err)
        self.assertEqual([self.ISSUES], seen)

    def test_the_lane_path_carries_the_register_issues(self):
        fake_ssh.install(self.bin, PASS_SSH_TEMPLATE)
        self.lanes_file.write_text("lane-l  builder@lane-l.invalid  threads=4\n")
        os.environ["MECLAW_LANE_ROOT"] = str(self.lane_root)
        self.kern_plan()
        self.lane_guard_without_disk()
        seen = self.capture(lane_budget=True)
        rc, out, err = self.gate("strand", "--no-pre", "--reason", "test", "--host", "lane-l")
        self.assertEqual(rc, 0, out + err)
        self.assertEqual([self.ISSUES], seen)


# --- long tests first (nextest `priority`) -------------------------------------------------

# The list is no longer the M0 junit of 08.10. (47 tests, 2009.2 s, pinned here by
# name until d82): `scripts/pipeline.py tests longfirst` writes it from the
# receipts of the last green runs between two markers of .config/nextest.toml
# (GH #1692; the generator's own pins: test_pipeline_longfirst.py). These tests
# hold the written block to its rules and to the tree.
PRIORITY_TERM = re.compile(r"^binary_id\(=([^)]+)\) & \(?(test\(=[^)]+\)(?: \+ test\(=[^)]+\))*)\)?$")


class Placement:
    """Where the harness table puts a test (`harness_fold.Crate.plan`, GH #1119):
    a kept stem stays `<crate>::<stem>` with its name, a folded one runs in
    `<crate>::<harness>` as `<stem>::<test>`; `source` reads it back."""

    def __init__(self):
        self.crates = {}
        for d in sorted((REPO / "crates").iterdir()):
            cargo = d / "Cargo.toml"
            if (d / "tests").is_dir() and cargo.is_file():
                m = re.search(r'(?m)^name\s*=\s*"([^"]+)"', cargo.read_text())
                self.crates[m.group(1) if m else d.name] = d.name
        self._plans = {}

    def crate(self, name):
        if name not in self._plans:
            c = harness_fold.Crate(str(REPO), self.crates[name])
            self._plans[name] = (c.plan(), c.files)
        return self._plans[name]

    def source(self, binary, test):
        """The source text a test of `binary` named `test` comes from, or None."""
        crate, harness = binary.split("::", 1)
        if crate not in self.crates:
            return None
        plan, files = self.crate(crate)
        stem = test.split("::", 1)[0] if "::" in test else harness
        where = (plan.get(stem) or (None,))[0]
        if where is None or where != ("keep" if stem == harness else harness):
            return None
        return files[stem][1]


def priority_overrides(config):
    return [ov for ov in config["profile"]["default"].get("overrides", []) if "priority" in ov]


def priority_of(config, profile, binary, test):
    """The `priority` nextest gives a test in `profile`: the first matching
    override that sets it -- the profile's own first, then `default`'s."""
    profiles = config.get("profile", {})
    chain = [profiles.get(profile, {})] + ([profiles["default"]] if profile != "default" else [])
    for prof in chain:
        for ov in prof.get("overrides", []):
            if "priority" in ov and slow_tests.compile_filter(ov["filter"])(binary, test):
                return ov["priority"]
    return 0


def group_in(config, profile, binary, test):
    """The ONE test group nextest puts a test into in `profile`: the first
    matching override that sets `test-group` -- the profile's own, then `default`'s."""
    profiles = config.get("profile", {})
    chain = [profiles.get(profile, {})] + ([profiles["default"]] if profile != "default" else [])
    for prof in chain:
        for ov in prof.get("overrides", []):
            if "test-group" in ov and slow_tests.compile_filter(ov["filter"])(binary, test):
                return ov["test-group"]
    return None



# Z-INT-W § 2 (GH #1164): `priority` alone let all 47 of M0 start together at
# the head of the station; on build01/12 the twelve slots held twelve of them,
# and each ran 1.5-2.3x slower (gh974 62 s -> 135 s). The group keeps them
# first but never more than four at once. nextest counts `threads-required`
# against the group's `max-threads`, so four tests of two slots need eight
# (d82 projection from the SLOW lines of the W3 runs: at two at a time the W3
# list would make a chain of 1094-1158 s beside a station wall of 836-1032 s on
# the 24-vCPU lane).
LONG_FIRST_AT_ONCE = 4
# Each long test takes two slots (GH #1164: gh906 over the mark at the station head).
LONG_FIRST_THREADS = 2
LONG_FILE = re.compile(r"^# (\S+): (\d+), longest ([0-9.]+) s$")


def long_block():
    """`[(longest secs, override)]` of the priority overrides between the markers,
    and the group override, read from the raw text (the comments carry the seconds)."""
    text = (REPO / ".config" / "nextest.toml").read_text()
    block = text[text.index(longfirst.BEGIN):text.index(longfirst.END)]
    longest = [float(m.group(3)) for m in map(LONG_FILE.match, block.splitlines()) if m]
    config = tomllib.loads(text)
    named = priority_overrides(config)
    # Every priority override is the block's, each under its seconds line.
    assert len(longest) == len(named), (len(longest), len(named))
    return list(zip(longest, named)), config


def tests_of(term_filter):
    """`[(binary, test)]` a filter of the form `binary_id(=B) & (test(=a) + ...)`
    (or several such terms joined by `+` on their own lines) names."""
    out = []
    for line in term_filter.strip().splitlines():
        line = line.strip()
        if line.startswith("+ "):
            line = line[2:]
        if line.startswith("(binary_id") and line.endswith(")"):
            line = line[1:-1]
        m = PRIORITY_TERM.match(line)
        assert m, "form `binary_id(=B) & (test(=N) + ...)`: " + line
        out += [(m.group(1), t) for t in re.findall(r"test\(=([^)]+)\)", m.group(2))]
    return out


def bank_walls():
    """The walls of the curator bank (`bank_walls!` in the test support)."""
    text = (REPO / "crates" / "meclaw-cells" / "tests" / "support" / "curator_bank.rs").read_text()
    m = re.search(r"macro_rules! bank_walls \{.*?\$\(\$pre\)\*;\s*\n\s*([a-z_][a-z_ ]*)\n", text,
                  re.DOTALL)
    return set(m.group(1).split()) if m else set()


def per_wall_names(text):
    """The test names the `per_wall!` calls of a source make: the walls named
    after `;`, or every wall of the bank for `per_wall!(judge)`."""
    names = set()
    for m in re.finditer(r"per_wall!\(\s*\w+\s*;([^)]*)\)", text):
        names |= set(m.group(1).split())
    if re.search(r"per_wall!\(\s*\w+\s*\)", text):
        names |= bank_walls()
    return names


class LongTestsFirst(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.files, cls.config = long_block()
        cls.place = Placement()

    def test_long_tests_get_priority_override(self):
        self.assertTrue(self.files, "the block names no long test")
        for profile in ("default", "ci"):
            for longest, ov in self.files:
                # The rule: the median seconds of the slowest test of its file, at most 100.
                want = min(100, round(longest))
                self.assertEqual(want, ov["priority"], ov["filter"])
                for binary, test in tests_of(ov["filter"]):
                    with self.subTest(profile=profile, test="%s %s" % (binary, test)):
                        self.assertEqual(want, priority_of(self.config, profile, binary, test))
        # The longest goes first.
        prios = [ov["priority"] for _, ov in self.files]
        self.assertEqual(sorted(prios, reverse=True), prios)
        # A short test of the same binary and file keeps the default.
        binary, test = tests_of(self.files[0][1]["filter"])[0]
        stem = test.split("::", 1)[0] if "::" in test else None
        short = "%s::nothing_else" % stem if stem else "nothing_else"
        self.assertEqual(0, priority_of(self.config, "default", binary, short))
        # Priority and nothing else: groups and leashes stay where they are.
        for ov in priority_overrides(self.config):
            self.assertEqual({"filter", "priority"}, set(ov), ov["filter"])

    def test_long_tests_share_one_narrow_group(self):
        self.assertEqual(LONG_FIRST_AT_ONCE * LONG_FIRST_THREADS,
                         self.config["test-groups"]["long-first"]["max-threads"])
        for profile in ("default", "ci"):
            for _, ov in self.files:
                for binary, test in tests_of(ov["filter"]):
                    with self.subTest(profile=profile, test="%s %s" % (binary, test)):
                        # long-first, unless a boot cap before it holds the test
                        # (first match wins, scripts/tests/test_nextest_groups.py).
                        self.assertIn(group_in(self.config, profile, binary, test),
                                      ("long-first", "colony-boot", "webkit"))
        # Only the long ones: a short test of the same binary and file runs free.
        self.assertIsNone(group_in(self.config, "default", "meclaw-cells::member_road",
                                   "gh974_a_person_round_leaves_no_dead_letter::nothing_else"))
        # The group sets two slots and nothing else: no leash, no retry, no priority of its own.
        groups = [ov for ov in self.config["profile"]["default"]["overrides"]
                  if ov.get("test-group") == "long-first"]
        self.assertEqual(1, len(groups))
        self.assertEqual({"filter", "test-group", "threads-required"}, set(groups[0]))
        self.assertEqual(LONG_FIRST_THREADS, groups[0]["threads-required"])
        # The group holds exactly the long tests no boot cap holds.
        prio_named = {t for _, ov in self.files for t in tests_of(ov["filter"])}
        grouped = set(tests_of(groups[0]["filter"]))
        self.assertTrue(grouped <= prio_named, grouped - prio_named)
        for binary, test in prio_named - grouped:
            self.assertIn(group_in(self.config, "default", binary, test), ("colony-boot", "webkit"))

    def test_priority_overrides_name_existing_tests(self):
        overrides = priority_overrides(self.config)
        self.assertTrue(overrides)
        for ov in overrides:
            for binary, test in tests_of(ov["filter"]):
                with self.subTest(binary=binary, test=test):
                    text = self.place.source(binary, test)
                    self.assertIsNotNone(text, "no source places %s in %s" % (test, binary))
                    name = test.rsplit("::", 1)[-1]
                    if re.search(r"\b%s\b" % re.escape(name), text):
                        continue
                    # A name a macro of the file makes (`per_wall!(...)` of the curator
                    # bank: one test per wall, named after the wall) stands in no line;
                    # it must be a wall that a `per_wall!` of this file makes.
                    self.assertIn(name, per_wall_names(text),
                                  "%s is neither in %s nor a wall of its per_wall!" % (name, binary))
        # The reader bites: the name before the fold is no name.
        self.assertIsNone(self.place.source("meclaw-cells::gh906_a_repo_round_trips_through_the_hive",
                                            "a_repo_round_trips_through_the_hive"))


# --- the flake register (Q15) ------------------------------------------------------------

JUNIT_RETRIED = """<?xml version="1.0" encoding="UTF-8"?>
<testsuites name="nextest-run" tests="2" failures="0" errors="0">
  <testsuite name="%(bin)s" tests="2" failures="0" errors="0" disabled="0">
    <testcase name="holds" classname="%(bin)s" time="0.1"/>
    <testcase name="wobbles" classname="%(bin)s" time="0.4">
      <flakyFailure type="test failure" message="first try">boom</flakyFailure>
    </testcase>
  </testsuite>
</testsuites>
"""


class FlakeRegister(StoreCase):
    def test_junit_flaky_lands_in_flake_register(self):
        junit = self.root / "junit.xml"
        junit.write_text(JUNIT_RETRIED % {"bin": BIN})
        run, other = "run-0000000000f1", "run-0000000000f2"
        self.pass_planned(run, AT)
        for body in flakes.junit_parts(str(junit)):
            events.emit(self.db, "test_result", "note", dict(body, run=run, station="tests"),
                        run=run, at=AT)
        elsewhere = "example-cells::another_binary"
        self.result_row(other, elsewhere, flaky=["wobbles_too"])
        self.assertIsNone(self.row(f"{BIN}::wobbles"))
        flakes.ingest_run(self.db, run, {}, at=AT)
        row = self.row(f"{BIN}::wobbles")
        self.assertIsNotNone(row, "a test nextest retried to green is missing from the register")
        self.assertEqual((1, 0, 1), (row["runs"], row["reds"], row["flaky"]))
        self.assertIsNone(self.row(f"{BIN}::holds"), "a green test is no flake")
        self.assertIsNone(self.row(f"{elsewhere}::wobbles_too"),
                          "another run's line waits for its own ingest")
        flakes.ingest_run(self.db, other, {}, at=AT)
        self.assertEqual(1, self.row(f"{elsewhere}::wobbles_too")["flaky"])


def setUpModule():
    store_isolation.isolate()


def tearDownModule():
    store_isolation.restore()


if __name__ == "__main__":
    unittest.main()
