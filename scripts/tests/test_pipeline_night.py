"""Tests for `scripts/pipeline/night.py` -- the night report as a watchdog.

The timer is armed only by a `pass_ended` (never by any other event, never
for a store other than the default one) and kept while it is pending; a night
without runs since the last report writes nothing and journals nothing; red
runs are classified `defect|flake|hygiene|foreign` from journal data only; the
proposals are rule output (`retro.proposal_lines`), sorted and the same for
the same findings. No test ever reaches the real `systemctl`/`systemd-run`:
every call goes to an injected fake runner.
"""

import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import types
import unittest
from datetime import datetime, timezone
from unittest import mock
from scripts.tests import store_isolation

REPO = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO))

from scripts.pipeline import events, store  # noqa: E402

try:  # Part A builds retro.py in parallel; until it lands, a stand-in keeps the import alive.
    from scripts.pipeline import retro  # noqa: E402
    RETRO_REAL = True
except ImportError:  # pragma: no cover -- only while retro.py is missing
    RETRO_REAL = False
    import scripts.pipeline as _pkg
    retro = types.ModuleType("scripts.pipeline.retro")
    retro.RULES = ()
    retro.evaluate = lambda db, now=None: []
    retro.open_findings = lambda db: []
    retro.proposal_lines = lambda findings: []
    sys.modules["scripts.pipeline.retro"] = retro
    _pkg.retro = retro

from scripts.pipeline import night  # noqa: E402

# No push from this module may reach the metrics or Grafana target of the caller.
_ENV = mock.patch.dict(os.environ, {"MECLAW_PIPELINE_METRICS_URL": "", "MECLAW_GRAFANA_URL": "",
                                    "GRAFANA_ADMIN_PASS": "",
                                    "MECLAW_PIPELINE_NIGHT": "0",
                                    # d59-2 V6: the host file names the local lane; the
                                    # machine's own file never reaches a test
                                    "MECLAW_LANES_FILE": os.devnull})


# d82 vollauf (#1688): the report runs the night's full passes; the machine's own
# trees (core, soul2me, orga) never reach a test -- a test names its trees.
_NO_TREES = mock.patch.object(night, "full_repos", return_value=[])


def setUpModule():
    store_isolation.isolate()
    _ENV.start()
    _NO_TREES.start()


def tearDownModule():
    _NO_TREES.stop()
    _ENV.stop()
    store_isolation.restore()


DAY = "2026-10-07"
NOW = "2026-10-08T01:00:00Z"


class FakeRunner:
    """Records every argv; `systemctl is-active` answers `active` once `armed`."""

    def __init__(self, active=False):
        self.calls = []
        self.active = active

    def __call__(self, argv, **kwargs):
        self.calls.append(list(argv))
        if argv[:3] == ["systemctl", "--user", "is-active"]:
            out = "active\n" if self.active else "inactive\n"
            return subprocess.CompletedProcess(argv, 0 if self.active else 3, out, "")
        if argv and argv[0] == "systemd-run":
            self.active = True
        return subprocess.CompletedProcess(argv, 0, "", "")

    def named(self, head):
        return [c for c in self.calls if c and c[0] == head]


def _store(test):
    tmp = tempfile.TemporaryDirectory()
    test.addCleanup(tmp.cleanup)
    db = store.open(pathlib.Path(tmp.name) / "p.db")
    test.addCleanup(db.close)
    return db, pathlib.Path(tmp.name)


def _plan(db, run, at, mode="strand", repo="meclaw"):
    events.emit(db, "pass_planned", "status",
                {"run": run, "mode": mode, "repo": repo, "rev": "r", "base": "b",
                 "stations": [], "reason": {}, "cache_known": 0, "dirty": False},
                run=run, at=at)
    events.emit(db, "run_dispatched", "note",
                {"run": run, "runner": "lane-a", "tree": "t", "attempt": 1, "round": 1,
                 "deadline_at": None, "ws": None}, run=run, at=at)


def _run(db, run, at, verdict, stations, mode="strand", extra=()):
    """One whole run: plan, stations `(name, verdict, secs, exit, fields)`, extras, end."""
    _plan(db, run, at, mode)
    for name, sv, secs, code, fields in stations:
        data = {"run": run, "station": name, "verdict": sv, "secs": secs, "exit": code,
                "scope": "local"}
        data.update(fields)
        events.emit(db, "station_ended", "status", data, run=run, at=at)
    for event, kind, data in extra:
        events.emit(db, event, kind, dict(data, run=run), run=run, at=at)
    counts = {}
    for _, sv, *_ in stations:
        counts[sv.lower()] = counts.get(sv.lower(), 0) + 1
    events.emit(db, "pass_ended", "status",
                {"run": run, "verdict": verdict, "secs": 60, "lane_seconds": 120,
                 "critical_path_s": 50, "rounds": 1, "cache_hits": counts.get("cached", 0),
                 "stations": counts}, run=run, at=at)


def _finding(db, rule, subject, value, threshold, at="2026-10-07T11:00:00Z"):
    return events.emit(db, "process_finding", "finding",
                       {"rule": rule, "subject": subject, "value": value,
                        "threshold": threshold, "since": at}, at=at)


def _journal_count(db):
    return db.execute("SELECT count(*) FROM journal").fetchone()[0]


class TimerTest(unittest.TestCase):
    def test_night_timer_armed_only_after_pass_ended(self):
        db, _ = _store(self)
        fake = FakeRunner()
        with mock.patch.dict(os.environ, {"MECLAW_PIPELINE_NIGHT": "1"}), \
                mock.patch.object(night, "RUNNER", fake), \
                mock.patch.object(events, "HOOKS", [night.hook]):
            _plan(db, "run-a", "2026-10-07T12:00:00Z")
            events.emit(db, "station_ended", "status",
                        {"run": "run-a", "station": "fmt", "verdict": "GREEN", "secs": 1,
                         "exit": 0, "scope": "local"}, run="run-a", at="2026-10-07T12:00:00Z")
            self.assertEqual(fake.calls, [], "only pass_ended may touch the timer")
            events.emit(db, "pass_ended", "status",
                        {"run": "run-a", "verdict": "GREEN", "secs": 1, "lane_seconds": 1,
                         "critical_path_s": 1, "rounds": 1, "cache_hits": 0,
                         "stations": {"green": 1}}, run="run-a", at="2026-10-07T12:00:00Z")
            self.assertEqual(len(fake.named("systemd-run")), 1)
            argv = fake.named("systemd-run")[0]
            self.assertIn("--user", argv)
            self.assertEqual(argv[argv.index("--unit") + 1], "pipe-night")
            cal = [a for a in argv if a.startswith("--on-calendar=")]
            self.assertEqual(len(cal), 1)
            self.assertRegex(cal[0], r"^--on-calendar=\d{4}-\d\d-\d\d 02:00:00$")
            self.assertIn("--timer-property=RemainAfterElapse=no", argv)
            self.assertEqual(argv[-1], "night")
            self.assertFalse(any("cargo" in a for a in argv), "the timer never starts cargo")
            # A second run while the timer is pending keeps it (moves nothing).
            events.emit(db, "pass_ended", "status",
                        {"run": "run-b", "verdict": "RED", "secs": 1, "lane_seconds": 1,
                         "critical_path_s": 1, "rounds": 1, "cache_hits": 0,
                         "stations": {"red": 1}}, run="run-b", at="2026-10-07T13:00:00Z")
            self.assertEqual(len(fake.named("systemd-run")), 1)
            self.assertEqual(len(fake.named("systemctl")), 2)
            self.assertEqual(night.arm(db, runner=FakeRunner(active=True),
                                       store_path=night.home_store()), "kept")

    def test_night_never_arms_outside_the_default_store(self):
        db, tmp = _store(self)
        fake = FakeRunner()
        with mock.patch.dict(os.environ, {"MECLAW_PIPELINE_DB": str(tmp / "p.db")}):
            os.environ.pop("MECLAW_PIPELINE_NIGHT", None)
            self.assertEqual(night.arm(db, runner=fake), "skipped")
        with mock.patch.dict(os.environ, {"MECLAW_PIPELINE_NIGHT": "0"}):
            self.assertEqual(night.arm(db, runner=fake, store_path=night.home_store()),
                             "disabled")
        self.assertEqual(fake.calls, [])
        os.environ.pop("MECLAW_PIPELINE_NIGHT", None)
        self.assertEqual(night.arm(db, runner=fake, store_path=night.home_store()), "armed")
        argv = fake.named("systemd-run")[0]
        self.assertIn("--setenv=MECLAW_PIPELINE_DB=%s" % night.home_store(), argv)

    def test_night_next_0200_is_after_the_local_day_of_the_run(self):
        self.assertEqual(night.next_0200(datetime(2026, 10, 8, 23, 30)), "2026-10-09 02:00:00")
        self.assertEqual(night.next_0200(datetime(2026, 10, 9, 1, 0)), "2026-10-10 02:00:00")
        self.assertEqual(night.next_0200(datetime(2026, 12, 31, 12, 0)), "2027-01-01 02:00:00")

    def test_night_timer_script_prefers_the_main_tree(self):
        with tempfile.TemporaryDirectory() as tmp:
            main, wt = pathlib.Path(tmp, "main"), pathlib.Path(tmp, "wt")
            (main / ".git/worktrees/wt").mkdir(parents=True)
            (main / "scripts/pipeline").mkdir(parents=True)
            wt.mkdir()
            (wt / ".git").write_text("gitdir: %s\n" % (main / ".git/worktrees/wt"))
            self.assertEqual(night.timer_script(wt), wt / "scripts/pipeline.py")
            (main / "scripts/pipeline/night.py").write_text("")
            self.assertEqual(night.timer_script(wt), main / "scripts/pipeline.py")
            self.assertEqual(night.timer_script(main), main / "scripts/pipeline.py")


class ReportTest(unittest.TestCase):
    def setUp(self):
        if not RETRO_REAL:
            return
        for name, value in (("evaluate", lambda db, now=None: []),):
            patcher = mock.patch.object(night.retro, name, value)
            patcher.start()
            self.addCleanup(patcher.stop)

    def test_night_report_classifies_red_reasons(self):
        db, tmp = _store(self)
        at = DAY + "T12:00:00Z"
        _run(db, "run-green", at, "GREEN", [("fmt", "GREEN", 5, 0, {})])
        _run(db, "run-defect", at, "RED", [("tests", "RED", 30, 1, {})])
        _run(db, "run-isolated", at, "RED", [("tests", "RED", 30, 1, {})], extra=[
            ("flake_isolated", "finding",
             {"station": "tests", "test": "a::b", "count": 3, "green": 2, "verdict": "FLAKY"})])
        db.execute("INSERT INTO flakes (test, station, repo, runs, reds, flaky)"
                   " VALUES ('c::d', 'tests', 'meclaw', 10, 1, 1)")
        _run(db, "run-known-flake", at, "RED",
             [("tests", "RED", 30, 1, {"failed_names": ["c::d"]})])
        _run(db, "run-watchdog", at, "ABORTED", [("tests", "ABORTED", 30, 137,
                                                   {"reason": "aborted_disk"})], extra=[
            ("watchdog_fired", "finding", {"runner": "lane-a", "kind": "disk", "value": 3,
                                           "threshold": 20, "action": "aborted"})])
        _run(db, "run-ssh", at, "RED", [("clippy", "RED", 2, 255, {})])
        _plan(db, "run-lost", DAY + "T10:00:00Z")  # planned, never ended: a lost run

        classes = night.classify(db, ["run-defect", "run-isolated", "run-known-flake",
                                      "run-watchdog", "run-ssh"])
        self.assertEqual(classes, {"run-defect": "defect", "run-isolated": "flake",
                                   "run-known-flake": "flake", "run-watchdog": "hygiene",
                                   "run-ssh": "foreign"})
        self.assertEqual([c for c, *_ in night.RED_REASONS],
                         ["hygiene", "foreign", "flake", "defect"])

        before = _journal_count(db)
        path = night.report(db, now=NOW, out_root=tmp / "nacht", runner=FakeRunner(), date=DAY)
        self.assertEqual(path, tmp / "nacht" / (DAY + ".md"))
        text = path.read_text()
        lines = text.splitlines()
        self.assertLessEqual(len(lines), 60)
        self.assertTrue(text.isascii(), "the report is English/ASCII")
        row = [ln for ln in lines if ln.startswith("| " + DAY)]
        self.assertEqual(len(row), 1, text)
        cells = [c.strip() for c in row[0].strip("|").split("|")]
        # date | runs | green | red | lane min | defect | flake | hygiene | foreign | lost
        self.assertEqual(cells, [DAY, "6", "1", "5", "12.0", "1", "2", "1", "2", "1"])
        rows = db.execute("SELECT seq, data FROM journal WHERE event='night_report'").fetchall()
        self.assertEqual(len(rows), 1)
        self.assertIn('"runs": 6', rows[0][1])
        self.assertGreater(_journal_count(db), before)

    # Re-check tb-s3-store2 m-n2: a pass the store lost a record of ended
    # ABORTED (`store_record_lost`); the night report read its stream's GREEN.
    def test_night_report_counts_a_store_lost_pass_red_and_foreign(self):
        db, tmp = _store(self)
        at = DAY + "T12:00:00Z"
        _run(db, "run-green", at, "GREEN", [("fmt", "GREEN", 5, 0, {})])
        _run(db, "run-store-lost", at, "GREEN", [("fmt", "GREEN", 5, 0, {})])
        events.emit(db, "process_finding", "finding",
                    {"rule": events.STORE_LOST_RULE, "subject": "run-store-lost", "value": 1,
                     "threshold": 0, "since": at, "records": ["close"]},
                    run="run-store-lost", at=at)
        self.assertEqual(night.classify(db, ["run-store-lost"]), {"run-store-lost": "foreign"})
        path = night.report(db, now=NOW, out_root=tmp / "nacht", runner=FakeRunner(), date=DAY)
        row = [ln for ln in path.read_text().splitlines() if ln.startswith("| " + DAY)]
        cells = [c.strip() for c in row[0].strip("|").split("|")]
        # date | runs | green | red | lane min | defect | flake | hygiene | foreign | lost
        self.assertEqual(cells, [DAY, "2", "1", "1", "4.0", "0", "0", "0", "1", "0"])

    # Re-check tb-s3-store2 m-3, the night side: `classify` matched raw
    # `failed_names` against register keys, so a nextest flake (`d` against
    # `c::d`) never counted and a legacy scenario line (`case:L1` beside its
    # station) missed its station key. One rule with Q15 (`retro._flake_keys`),
    # and only a row the register counts as flaky (`flaky > 0`): rows exist for
    # every test ever red, so a known defect must stay a defect.
    def test_night_classify_matches_failed_tests_by_the_register_key(self):
        db, _ = _store(self)
        at = DAY + "T12:00:00Z"
        for test, station, reds, flaky in (
                ("c::d", "tests", 1, 1),
                ("scripts.tests.test_x.T.test_y", "python", 1, 1),
                ("scenarios:memory:case:L1", "scenarios:memory", 0, 1),
                ("c::e", "tests", 3, 0)):
            db.execute("INSERT INTO flakes (test, station, repo, runs, reds, flaky)"
                       " VALUES (?, ?, 'meclaw', 10, ?, ?)", (test, station, reds, flaky))

        def red(run, station, part, names):
            _run(db, run, at, "RED", [(station, "RED", 30, 1, {})], extra=[
                ("test_result", "note", {"station": station, "part": part, "verdict": "RED",
                                         "secs": 1.0, "failed_names": names})])

        red("run-nextest-flake", "tests", "c", ["d"])
        red("run-unittest-flake", "python", "scripts.tests.test_x",
            ["scripts.tests.test_x.T.test_y"])
        red("run-scenario-flake", "scenarios:memory", "scenarios:memory:case:L1",
            ["scenarios:memory:case:L1"])
        red("run-legacy-scenario-flake", "scenarios:memory", "case:L1", ["case:L1"])
        red("run-other-suite-L1", "scenarios:builder", "scenarios:builder:case:L1",
            ["scenarios:builder:case:L1"])
        red("run-known-defect", "tests", "c", ["e"])
        red("run-mixed", "tests", "c", ["d", "e"])
        self.assertEqual(night.classify(db, [
            "run-nextest-flake", "run-unittest-flake", "run-scenario-flake",
            "run-legacy-scenario-flake", "run-other-suite-L1", "run-known-defect",
            "run-mixed"]), {
            "run-nextest-flake": "flake", "run-unittest-flake": "flake",
            "run-scenario-flake": "flake", "run-legacy-scenario-flake": "flake",
            "run-other-suite-L1": "defect", "run-known-defect": "defect",
            "run-mixed": "defect"})

    def test_night_report_none_without_runs_since_last_report(self):
        db, tmp = _store(self)
        out = tmp / "nacht"
        before = _journal_count(db)
        self.assertIsNone(night.report(db, now=NOW, out_root=out, runner=FakeRunner(), date=DAY))
        self.assertEqual(_journal_count(db), before)
        self.assertFalse(out.exists())
        _run(db, "run-1", DAY + "T12:00:00Z", "GREEN", [("fmt", "GREEN", 5, 0, {})])
        self.assertIsNotNone(night.report(db, now=NOW, out_root=out, runner=FakeRunner(),
                                          date=DAY))
        before = _journal_count(db)
        self.assertIsNone(night.report(db, now="2026-10-09T01:00:00Z", out_root=out,
                                       runner=FakeRunner(), date="2026-10-08"))
        self.assertIsNone(night.report(db, now=NOW, out_root=out, runner=FakeRunner(), date=DAY))
        self.assertEqual(_journal_count(db), before)
        self.assertEqual(sorted(p.name for p in out.iterdir()), [DAY + ".md"])

    def test_night_coverage_skipped_without_lane_never_powers_one(self):
        db, tmp = _store(self)
        _run(db, "run-1", DAY + "T12:00:00Z", "GREEN", [("fmt", "GREEN", 5, 0, {})])
        events.emit(db, "merge_done", "status", {"merge": "m-1", "strand": "s", "base": "b"},
                    at=DAY + "T12:30:00Z")
        fake = FakeRunner()
        with mock.patch.object(night, "coverage_cli", lambda: None):
            night.report(db, now=NOW, out_root=tmp / "nacht", runner=fake, date=DAY)
        # OR-W1-P-22: no lane is one line, no finding
        rows = [r[0] for r in db.execute(
            "SELECT data FROM journal WHERE event='process_finding'")]
        self.assertEqual(rows, [])
        self.assertIn("coverage: skipped, W6 coverage.py missing",
                      (tmp / "nacht" / (DAY + ".md")).read_text())
        self.assertFalse(any("coverage" in a for c in fake.calls for a in c))
        self.assertEqual(db.execute("SELECT count(*) FROM journal WHERE"
                                    " event='lane_power_requested'").fetchone()[0], 0)
        # With W6 present and a lane on, the night starts W6's CLI -- never cargo itself.
        db.execute("INSERT INTO runners (name, state) VALUES ('lane-a', 'on')")
        _run(db, "run-2", "2026-10-08T12:00:00Z", "GREEN", [("fmt", "GREEN", 5, 0, {})])
        fake = FakeRunner()
        with mock.patch.object(night, "coverage_cli", lambda: REPO / "scripts/pipeline.py"):
            night.report(db, now="2026-10-09T01:00:00Z", out_root=tmp / "nacht", runner=fake,
                         date="2026-10-08")
        cov = [c for c in fake.calls if "coverage" in c]
        self.assertEqual(len(cov), 1)
        # The subprocess inherits the night's store, never the default one (review W11 M3),
        # and names the lane that is on (review Z-I gap I2: without it the build always
        # ended in exit 3).
        self.assertEqual(cov[0][-8:], ["coverage", "build", "--lane", "lane-a",
                                       "--rev", "master", "--db", str(night.db_path(db))])
        self.assertFalse(any("cargo" in a for c in fake.calls for a in c))
        text = (tmp / "nacht" / "2026-10-08.md").read_text()
        self.assertIn("built on lane lane-a", text)
        self.assertNotIn("build started", text)

    def test_night_carries_the_map_before_it_books_a_lane(self):
        """GH #1461: a due map whose diff selects no test is carried, no lane
        run; a diff that selects tests still builds on the lane."""
        from scripts.pipeline import coverage
        db, tmp = _store(self)
        db.execute("INSERT INTO runners (name, state) VALUES ('lane-a', 'on')")
        _run(db, "run-1", DAY + "T12:00:00Z", "GREEN", [("fmt", "GREEN", 5, 0, {})])
        events.emit(db, "merge_done", "status", {"merge": "m-1", "strand": "s", "base": "b"},
                    at=DAY + "T12:30:00Z")
        line = "carried from aaaaaaaaa to bbbbbbbbb without a run (3 files, no test selected)"
        asked = []

        def carried(repo, **kw):
            asked.append((repo, kw.get("branch"), kw.get("db") is db))
            return {"rev": "b"}, line
        fake = FakeRunner()
        with mock.patch.object(night, "coverage_cli", lambda: REPO / "scripts/pipeline.py"), \
                mock.patch.object(coverage, "carry", carried):
            path = night.report(db, now=NOW, out_root=tmp / "nacht", runner=fake, date=DAY)
        self.assertEqual(asked, [(str(night.REPO), "master", True)])
        self.assertFalse([c for c in fake.calls if "coverage" in c])
        self.assertIn(line, path.read_text())
        # not carriable: the lane build runs as before, and the report says why
        db, tmp = _store(self)
        db.execute("INSERT INTO runners (name, state) VALUES ('lane-a', 'on')")
        _run(db, "run-1", DAY + "T12:00:00Z", "GREEN", [("fmt", "GREEN", 5, 0, {})])
        events.emit(db, "merge_done", "status", {"merge": "m-1", "strand": "s", "base": "b"},
                    at=DAY + "T12:30:00Z")
        fake = FakeRunner()
        with mock.patch.object(night, "coverage_cli", lambda: REPO / "scripts/pipeline.py"), \
                mock.patch.object(coverage, "carry",
                                  lambda repo, **kw: (None, "the diff selects tests: all()")):
            path = night.report(db, now=NOW, out_root=tmp / "nacht", runner=fake, date=DAY)
        self.assertEqual(len([c for c in fake.calls if "coverage" in c]), 1)
        text = path.read_text()
        self.assertIn("built on lane lane-a", text)
        self.assertIn("not carried: the diff selects tests: all()", text)

    def test_a_broken_carry_is_a_reason_never_a_stop(self):
        """GH #1461 review M7: an exception in the carry falls back to the lane
        build, named in the report line."""
        from scripts.pipeline import coverage
        db, _tmp = _store(self)

        def broken(repo, **kw):
            raise RuntimeError("resolver exploded")
        with mock.patch.object(coverage, "carry", broken):
            line, why = night.carry_coverage(db)
        self.assertIsNone(line)
        self.assertEqual(why, "carry failed: resolver exploded")

    def test_night_coverage_reports_the_build_exit_truthfully(self):
        """Review Z-I gap I2: the night never reports a build it did not get."""
        for rc, err, want in ((3, "coverage: lane lane-a is not up -- skipped\n",
                               "skipped on lane lane-a (exit 3): coverage: lane lane-a is not up"),
                              (2, "coverage: broken map\n",
                               "failed on lane lane-a (exit 2): coverage: broken map")):
            db, tmp = _store(self)
            db.execute("INSERT INTO runners (name, state) VALUES ('lane-a', 'on')")
            # the owner's machine sorts first but is never the build lane
            db.execute("INSERT INTO runners (name, state, transport) VALUES ('a-local', 'idle', 'local')")
            _run(db, "run-1", DAY + "T12:00:00Z", "GREEN", [("fmt", "GREEN", 5, 0, {})])
            events.emit(db, "merge_done", "status", {"merge": "m-1", "strand": "s", "base": "b"},
                        at=DAY + "T12:30:00Z")

            def fake(argv, rc=rc, err=err, **kw):
                return subprocess.CompletedProcess(argv, rc, "", err)
            with mock.patch.object(night, "coverage_cli", lambda: REPO / "scripts/pipeline.py"):
                path = night.report(db, now=NOW, out_root=tmp / "nacht", runner=fake, date=DAY)
            text = path.read_text()
            self.assertIn(want, text)
            self.assertNotIn("build started", text)

    def test_night_coverage_red_is_finding(self):
        """welle-tb S1 C-Beleg: a RED coverage build (red tests) is a finding, never swallowed."""
        from scripts.pipeline import coverage
        err = ("coverage: map abc1234 is RED: 1 red tests: meclaw-cells gh2::broken"
               " -- impact keeps rdeps\n")
        for build_writes in (False, True):
            db, tmp = _store(self)
            db.execute("INSERT INTO runners (name, state) VALUES ('lane-a', 'on')")
            _run(db, "run-1", DAY + "T12:00:00Z", "GREEN", [("fmt", "GREEN", 5, 0, {})])
            events.emit(db, "merge_done", "status", {"merge": "m-1", "strand": "s", "base": "b"},
                        at=DAY + "T12:30:00Z")

            def fake(argv, db=db, build_writes=build_writes, **kw):
                if build_writes:  # the build journals its own finding into the night's store
                    events.emit(db, "process_finding", "finding",
                                {"rule": "coverage_red", "subject": "abc1234", "value": 1,
                                 "threshold": 0, "since": NOW,
                                 "tests": ["meclaw-cells gh2::broken"]})
                return subprocess.CompletedProcess(argv, coverage.RED_EXIT, "", err)
            with mock.patch.object(night, "coverage_cli", lambda: REPO / "scripts/pipeline.py"):
                path = night.report(db, now=NOW, out_root=tmp / "nacht", runner=fake, date=DAY)
            text = path.read_text()
            self.assertIn("RED on lane lane-a (exit %d)" % coverage.RED_EXIT, text)
            self.assertIn("meclaw-cells gh2::broken", text)
            self.assertNotIn("built on lane", text)
            reds = [f for f in retro.open_findings(db) if f.get("rule") == "coverage_red"]
            self.assertEqual(len(reds), 1, (build_writes, reds))  # one finding, never two
            self.assertIn("coverage_red", text)

    def test_night_coverage_red_older_finding_does_not_hide_this_one(self):
        """re-check H2 m3: an older open coverage_red (another rev) never stands
        in for the RED of this night's build."""
        from scripts.pipeline import coverage
        err = "coverage: map abc1234 is RED: 1 red tests: meclaw-cells gh2::broken\n"
        db, tmp = _store(self)
        db.execute("INSERT INTO runners (name, state) VALUES ('lane-a', 'on')")
        _run(db, "run-1", DAY + "T12:00:00Z", "GREEN", [("fmt", "GREEN", 5, 0, {})])
        events.emit(db, "merge_done", "status", {"merge": "m-1", "strand": "s", "base": "b"},
                    at=DAY + "T12:30:00Z")
        events.emit(db, "process_finding", "finding",
                    {"rule": "coverage_red", "subject": "old0000", "value": 1, "threshold": 0,
                     "since": "2026-10-01T00:00:00Z", "tests": ["x old::red"]})

        def fake(argv, **kw):
            return subprocess.CompletedProcess(argv, coverage.RED_EXIT, "", err)
        with mock.patch.object(night, "coverage_cli", lambda: REPO / "scripts/pipeline.py"):
            night.report(db, now=NOW, out_root=tmp / "nacht", runner=fake, date=DAY)
        rows = [json.loads(r[0]) for r in db.execute(
            "SELECT data FROM journal WHERE event='process_finding'")]
        reds = [r for r in rows if r.get("rule") == "coverage_red"]
        self.assertEqual(2, len(reds), reds)
        self.assertEqual("coverage", reds[-1]["subject"])

    def test_night_coverage_names_the_measured_browser_locks(self):
        """welle-tb S1b point 4: the report says how many browser locks the built map
        measured and why the others are not -- an unmeasured lock is no red."""
        import json
        from scripts.pipeline import browser_cover, coverage
        import gate_plan
        lock = sorted(gate_plan.BROWSER_LOCKS)[0]
        field = {l: {"binary": browser_cover.binary_of(l), "measured": l != lock, "tests": 2}
                 for l in gate_plan.BROWSER_LOCKS}
        field[lock]["why"] = "SKIP webkit is not installed"
        built = json.dumps({"rev": "r1", "runner": "lane-a", "secs": 1.0, "tests": 3,
                            "files": 0, "edges": 0, "granularity": "binary"})
        for rc in (0, coverage.RED_EXIT):
            db, tmp = _store(self)
            maps = tmp / "maps"
            maps.mkdir()
            (maps / "coverage-r1.json").write_text(json.dumps(
                {"rev": "r1", "parts": [], browser_cover.FIELD: field}))
            db.execute("INSERT INTO runners (name, state) VALUES ('lane-a', 'on')")
            _run(db, "run-1", DAY + "T12:00:00Z", "GREEN", [("fmt", "GREEN", 5, 0, {})])
            events.emit(db, "merge_done", "status", {"merge": "m-1", "strand": "s", "base": "b"},
                        at=DAY + "T12:30:00Z")

            def fake(argv, rc=rc, **kw):
                return subprocess.CompletedProcess(argv, rc, "coverage: x\n" + built + "\n",
                                                   "coverage: done\n")
            with mock.patch.object(night, "coverage_cli", lambda: REPO / "scripts/pipeline.py"), \
                    mock.patch.dict(os.environ, {"MECLAW_PIPELINE_COVERAGE_DIR": str(maps)}):
                path = night.report(db, now=NOW, out_root=tmp / "nacht", runner=fake, date=DAY)
            text = path.read_text()
            self.assertIn("browser locks measured 7/8 -- not measured: %s (SKIP webkit is not"
                          " installed)" % lock.rsplit("/", 1)[1].removesuffix(".rs"), text)

    def test_night_report_dir_from_the_newest_workpackage_wave(self):
        db, tmp = _store(self)
        self.assertEqual(night.report_dir(db, repo=tmp), tmp / "nacht")
        store.item_create(db, "workpackage", "a", doc={"wave": "welle-x-2026-10-01"},
                          at="2026-10-07T10:00:00Z")
        store.item_create(db, "workpackage", "b", doc={"wave": "welle-y-2026-10-02"},
                          at="2026-10-07T11:00:00Z")
        # GH #1372: a wave directory that does not exist is never made.
        self.assertEqual(night.report_dir(db, repo=tmp), tmp / "nacht")
        (tmp / "plans" / "welle-y-2026-10-02").mkdir(parents=True)
        self.assertEqual(night.report_dir(db, repo=tmp),
                         tmp / "plans" / "welle-y-2026-10-02" / "nacht")
        store.item_create(db, "workpackage", "c", doc={"wave": "../evil"},
                          at="2026-10-07T12:00:00Z")
        self.assertEqual(night.report_dir(db, repo=tmp), tmp / "nacht")

    def test_night_report_dir_finds_the_dated_wave_of_a_short_key(self):
        """GH #1372: the store keys the wave `alpha-2`, the plan is
        `plans/alpha-2-<date>`; the report goes there and never makes an
        undated `plans/alpha-2/` (the strand kit takes that one first, GH #1294)."""
        db, tmp = _store(self)
        store.item_create(db, "workpackage", "a", doc={"wave": "alpha-2"},
                          at="2026-10-30T10:00:00Z")
        self.assertEqual(night.report_dir(db, repo=tmp), tmp / "nacht")
        (tmp / "plans" / "alpha-2-2026-10-29").mkdir(parents=True)
        (tmp / "plans" / "alpha-20-2026-11-30").mkdir()
        self.assertEqual(night.report_dir(db, repo=tmp),
                         tmp / "plans" / "alpha-2-2026-10-29" / "nacht")
        self.assertFalse((tmp / "plans" / "alpha-2").exists())
        # Two dated directories of the same short key: no guess.
        (tmp / "plans" / "alpha-2-2026-11-02").mkdir()
        self.assertEqual(night.report_dir(db, repo=tmp), tmp / "nacht")

    def test_night_annotation_skipped_without_environment(self):
        self.assertEqual(night.annotate("2026-10-07", "x", 3, 1), "skipped")


class NightLocalBuildTest(unittest.TestCase):
    """d59-2 V6 (#1487): with no build lane on, the night builds the due map on
    the local lane of the host file, `--rev master`; a build lane that is on
    goes first, and one the store calls on but that is not up falls back to the
    local lane in the same night. No test ever starts a build: the runner is fake."""

    LOCAL = "mm-local"

    def _night(self, results, lane_on=False, local=True, maps=None):
        """The report text and the coverage argvs; `results` maps a lane to `(rc, stdout, stderr)`."""
        from scripts.pipeline import coverage
        db, tmp = _store(self)
        hosts = tmp / "lanes"
        hosts.write_text(("%s local class=egon\n" % self.LOCAL if local else "")
                         + "lane-a lane-a.example class=build\n")
        if lane_on:
            db.execute("INSERT INTO runners (name, state) VALUES ('lane-a', 'on')")
        db.execute("INSERT INTO runners (name, state, transport, class)"
                   " VALUES (?, 'idle', 'local', 'egon')", (self.LOCAL,))
        _run(db, "run-1", DAY + "T12:00:00Z", "GREEN", [("fmt", "GREEN", 5, 0, {})])
        events.emit(db, "merge_done", "status", {"merge": "m-1", "strand": "s", "base": "b"},
                    at=DAY + "T12:30:00Z")
        calls = []

        def fake(argv, **kw):
            if "coverage" in argv:
                calls.append(list(argv))
                lane = argv[argv.index("--lane") + 1]
                rc, out, err = results.get(lane, (0, "", ""))
                return subprocess.CompletedProcess(argv, rc, out, err)
            return subprocess.CompletedProcess(argv, 0, "", "")
        env = {"MECLAW_LANES_FILE": str(hosts)}
        if maps:
            env["MECLAW_PIPELINE_COVERAGE_DIR"] = str(maps)
        with mock.patch.object(night, "coverage_cli", lambda: REPO / "scripts/pipeline.py"), \
                mock.patch.object(coverage, "carry",
                                  lambda repo, **kw: (None, "the diff selects tests: all()")), \
                mock.patch.dict(os.environ, env):
            path = night.report(db, now=NOW, out_root=tmp / "nacht", runner=fake, date=DAY)
        findings = [json.loads(r[0]).get("rule") for r in db.execute(
            "SELECT data FROM journal WHERE event='process_finding'")]
        return path.read_text(), calls, findings

    @staticmethod
    def _lanes(calls):
        return [c[c.index("--lane") + 1] for c in calls]

    def test_night_builds_locally_when_no_build_lane_is_on(self):
        text, calls, findings = self._night({})
        self.assertEqual(self._lanes(calls), [self.LOCAL])
        self.assertIn("built on lane %s (local" % self.LOCAL, text)
        self.assertNotIn("coverage_skipped_no_lane", findings)

    def test_night_prefers_a_build_lane_that_is_on(self):
        text, calls, _findings = self._night({}, lane_on=True)
        self.assertEqual(self._lanes(calls), ["lane-a"])
        self.assertIn("built on lane lane-a", text)
        self.assertNotIn(self.LOCAL, text)

    def test_night_passes_master_as_the_rev_of_the_build(self):
        for lane_on in (True, False):
            _text, calls, _findings = self._night({}, lane_on=lane_on)
            self.assertEqual(1, len(calls))
            argv = calls[0]
            at = argv.index("--rev")
            self.assertEqual(argv[at + 1], "master")
            self.assertEqual(argv[argv.index("build") + 1:argv.index("build") + 5],
                             ["--lane", "lane-a" if lane_on else self.LOCAL, "--rev", "master"])

    def test_night_without_any_lane_says_so_and_journals_nothing(self):
        text, calls, findings = self._night({}, local=False)
        self.assertEqual(calls, [])
        # d59-2 fix round (review M2): the line names the build lane and the local one;
        # OR-W1-P-22: no finding
        self.assertIn("skipped, no free lane (no build lane free and no local lane in the"
                      " host file)", text)
        self.assertEqual(findings, [])
        text, calls, findings = self._night({}, local=True)
        self.assertEqual(self._lanes(calls), [self.LOCAL])
        self.assertNotIn("coverage_skipped_no_lane", findings)

    def test_night_falls_back_to_the_local_lane_when_the_build_lane_is_not_up(self):
        not_up = (3, "", "coverage: lane lane-a is not up -- skipped\n")
        text, calls, _findings = self._night({"lane-a": not_up}, lane_on=True)
        self.assertEqual(self._lanes(calls), ["lane-a", self.LOCAL])
        line = [ln for ln in text.splitlines() if "lane-a is not up" in ln][0]
        self.assertIn("skipped on lane lane-a (exit 3)", line)   # both places in one line
        self.assertIn("built on lane %s (local" % self.LOCAL, line)
        # without a local lane the night says what the lane said, as before
        text, calls, _findings = self._night({"lane-a": not_up}, lane_on=True, local=False)
        self.assertEqual(self._lanes(calls), ["lane-a"])
        self.assertIn("skipped on lane lane-a (exit 3)", text)

    def test_night_reports_a_busy_cargo_lock_as_skipped(self):
        busy = (3, "", "coverage: lock-wait 3600s\ncoverage: lock busy after 3600s\n")
        text, calls, findings = self._night({self.LOCAL: busy})
        self.assertEqual(self._lanes(calls), [self.LOCAL])
        self.assertIn("skipped, cargo lock busy on lane %s (local, exit 3): "
                      "coverage: lock busy after 3600s" % self.LOCAL, text)
        self.assertNotIn("built on lane", text)
        self.assertNotIn("coverage_skipped_no_lane", findings)   # a lane was there

    def test_night_report_names_place_and_minutes_of_a_local_build(self):
        db_tmp = tempfile.TemporaryDirectory()
        self.addCleanup(db_tmp.cleanup)
        maps = pathlib.Path(db_tmp.name)
        cov = {"rev": "r1", "runner": self.LOCAL, "secs": 2461.0, "parts": [],
               "host": {"threads": 4, "lock_wait_s": 312}}
        (maps / "coverage-r1.json").write_text(json.dumps(cov))
        built = json.dumps({"rev": "r1", "runner": self.LOCAL, "secs": 2461.0, "tests": 3,
                            "files": 0, "edges": 0, "granularity": "binary"})
        text, _calls, _findings = self._night({self.LOCAL: (0, built + "\n", "")}, maps=maps)
        self.assertIn("built on lane %s (local, 41 min, lock-wait 5 min)" % self.LOCAL, text)


def _meta(*test_names):
    targets = [{"kind": ["lib"], "name": "alpha"}] + [{"kind": ["test"], "name": n}
                                                      for n in test_names]
    return {"workspace_members": ["alpha 0.1.0"],
            "packages": [{"id": "alpha 0.1.0", "name": "alpha", "targets": targets}]}


class CoverageBinariesTest(unittest.TestCase):
    """Review Z-I1 (coordinator): the night rebuilds the coverage map when the
    harness or binary list changed -- it can never go stale in silence again."""

    MAP = {"rev": "r", "parts": [{"binary": "alpha", "module": None, "files": {}},
                                 {"binary": "alpha::a1", "module": None, "files": {}}]}

    def test_same_binaries_are_no_change(self):
        self.assertEqual((False, [], []), night.binaries_changed(self.MAP, _meta("a1")))

    def test_a_folded_harness_is_a_change(self):
        self.assertEqual((True, ["alpha::a1"], ["alpha::misc"]),
                         night.binaries_changed(self.MAP, _meta("misc")))

    def test_a_binary_without_runnable_tests_is_no_changed_binary_list(self):
        # d59-2 V8 (#1487): a `*_measure` binary has ignored tests only, stands in no
        # map and made the night due every night (Dossier 59 section 7a)
        cov = dict(self.MAP, binaries_without_tests=["alpha::m1"])
        self.assertEqual((False, [], []), night.binaries_changed(cov, _meta("a1", "m1")))
        # a map without the field behaves as before
        self.assertEqual((True, [], ["alpha::m1"]),
                         night.binaries_changed(self.MAP, _meta("a1", "m1")))

    def test_a_new_harness_beside_the_binaries_without_tests_is_still_new(self):
        # d59-2 fix round (review M4): only the listed binaries leave `new`
        cov = dict(self.MAP, binaries_without_tests=["alpha::m1"])
        self.assertEqual((True, [], ["alpha::misc"]),
                         night.binaries_changed(cov, _meta("a1", "m1", "misc")))

    def test_without_map_or_metadata_nothing_is_claimed(self):
        self.assertEqual((False, [], []), night.binaries_changed(None, _meta("a1")))
        self.assertEqual((False, [], []), night.binaries_changed(self.MAP, None))

class GreenTipNotDueTest(unittest.TestCase):
    """GH #1554: the night builds no map for a master tip that already has a
    GREEN map -- not even when a `merge_done` is newer than the newest
    `coverage_built` (the merge that made the tip, mapped by a wave close or a
    carry). It rebuilt such a tip under load, the rerun came out red and
    `wave close` refused on a commit whose map had been GREEN an hour before."""

    TIP = "f00d" * 10

    def setUp(self):
        from scripts.pipeline import coverage
        self.coverage = coverage
        self.db, tmp = _store(self)
        self.maps = tmp / "maps"
        self.maps.mkdir()
        self.tmp = tmp
        env = mock.patch.dict(os.environ, {"MECLAW_PIPELINE_COVERAGE_DIR": str(self.maps)})
        env.start()
        self.addCleanup(env.stop)
        # master of the tree, as the build's own resolver reads it
        rev = mock.patch.object(coverage, "resolve_rev",
                                lambda name, repo=None: self.TIP if name == "master" else None)
        rev.start()
        self.addCleanup(rev.stop)
        events.emit(self.db, "coverage_built", "status",
                    {"rev": "a" * 40, "runner": "lane-a", "secs": 1.0, "tests": 1, "files": 1,
                     "edges": 1, "granularity": "binary"}, at=DAY + "T10:00:00Z")
        events.emit(self.db, "merge_done", "status", {"merge": "m-1", "strand": "s", "base": "b"},
                    at=DAY + "T12:30:00Z")
        self.calls = []

    def runner(self, argv, **kw):
        self.calls.append(list(argv))
        # OR-W1-P-22: a Rust path moved since the last GREEN map, so only the tip decides
        out = "crates/alpha/src/a.rs\n" if argv[:1] == ["git"] and "diff" in argv else ""
        return subprocess.CompletedProcess(argv, 0, out, "")

    def tip_map(self, **fields):
        cov = self.coverage.coverage_map(self.TIP, "lane-a", [
            {"binary": "alpha", "module": None, "files": {"a.rs": 1}}], 1.0, 1,
            built_at=DAY + "T11:00:00Z", expected_ids=["alpha"], **fields)
        self.coverage.map_path(self.TIP, self.maps).write_text(json.dumps(cov), encoding="utf-8")
        return cov

    def test_a_green_map_on_the_tip_is_not_due_despite_a_newer_merge(self):
        self.assertEqual("GREEN", self.coverage.verdict_of(self.tip_map()))
        due, why = night.coverage_due(self.db, self.runner)
        self.assertFalse(due)
        self.assertEqual("master has a GREEN map", why)

    def test_a_red_map_on_the_tip_stays_due(self):
        self.tip_map(run_ok=False, nextest_exit=100, red_tests=["alpha t::broken"])
        self.assertTrue(night.coverage_due(self.db, self.runner)[0])

    def test_no_map_on_the_tip_stays_due(self):
        self.assertTrue(night.coverage_due(self.db, self.runner)[0])

    def test_the_report_starts_no_build_for_a_green_tip(self):
        self.tip_map()
        _run(self.db, "run-1", DAY + "T12:00:00Z", "GREEN", [("fmt", "GREEN", 5, 0, {})])
        self.db.execute("INSERT INTO runners (name, state) VALUES ('lane-a', 'on')")
        with mock.patch.object(night, "coverage_cli", lambda: REPO / "scripts/pipeline.py"):
            path = night.report(self.db, now=NOW, out_root=self.tmp / "nacht",
                                runner=self.runner, date=DAY)
        self.assertIn("coverage: not due", path.read_text())
        self.assertEqual([], [c for c in self.calls if "coverage" in c and "build" in c])



class CoverageOnDemandTest(unittest.TestCase):
    """OR-W1-P-22 (R-W1-5): the night builds a map only when a Rust path moved on
    master since the last GREEN map; it builds on a free lane (the build takes it
    by lease) and, with none free, says so in one line -- no finding."""

    GREEN = "a" * 40

    def setUp(self):
        self.db, self.tmp = _store(self)
        events.emit(self.db, "coverage_built", "status",
                    {"rev": self.GREEN, "runner": "lane-a", "secs": 1.0, "tests": 1, "files": 1,
                     "edges": 1, "granularity": "binary"}, at=DAY + "T10:00:00Z")
        _run(self.db, "run-1", DAY + "T12:00:00Z", "GREEN", [("fmt", "GREEN", 5, 0, {})])
        self.calls = []
        self.diff = ""

    def runner(self, argv, **kw):
        self.calls.append(list(argv))
        if argv[:1] == ["git"] and "diff" in argv:
            return subprocess.CompletedProcess(argv, 0, self.diff, "")
        return subprocess.CompletedProcess(argv, 0, "", "")

    def report(self):
        from scripts.pipeline import coverage
        with mock.patch.object(night, "coverage_cli", lambda: REPO / "scripts/pipeline.py"), \
                mock.patch.object(night, "green_on_master", lambda: False), \
                mock.patch.object(coverage, "carry",
                                  lambda repo, **kw: (None, "the diff selects tests: all()")):
            path = night.report(self.db, now=NOW, out_root=self.tmp / "nacht",
                                runner=self.runner, date=DAY)
        return path.read_text()

    def builds(self):
        return [c[c.index("--lane") + 1] for c in self.calls if "coverage" in c and "build" in c]

    def findings(self):
        return [json.loads(r[0]).get("rule") for r in self.db.execute(
            "SELECT data FROM journal WHERE event='process_finding'")]

    def lane_on(self, name="lane-a"):
        self.db.execute("INSERT INTO runners (name, state) VALUES (?, 'on')", (name,))

    def test_no_rust_diff_since_the_green_map_builds_nothing(self):
        self.diff = "docs/development-rules.md\nscripts/pipeline/night.py\nplans/x.md\n"
        self.lane_on()
        self.assertFalse(night.coverage_due(self.db, self.runner)[0])
        text = self.report()
        self.assertEqual([], self.builds())
        self.assertIn("coverage: not due (no Rust path moved since GREEN map aaaaaaaaa)", text)
        diffs = [c for c in self.calls if c[:1] == ["git"] and "diff" in c]
        self.assertTrue(diffs and self.GREEN in diffs[0] and "master" in diffs[0], self.calls)

    def test_a_rust_diff_and_a_free_lane_build_there(self):
        for path in ("crates/meclaw-core/src/lib.rs", "Cargo.lock", "crates/x/Cargo.toml"):
            with self.subTest(path=path):
                self.calls.clear()
                self.diff = "docs/a.md\n%s\n" % path
                self.assertTrue(night.coverage_due(self.db, self.runner)[0])
        self.calls.clear()
        self.lane_on()
        text = self.report()
        self.assertEqual(["lane-a"], self.builds())
        self.assertIn("built on lane lane-a", text)

    def test_no_free_lane_is_one_line_and_no_finding(self):
        self.diff = "crates/meclaw-core/src/lib.rs\n"
        self.lane_on()
        self.assertTrue(store.lease_take(self.db, "lane:lane-a", "w1/other", ttl_s=86400))
        text = self.report()
        self.assertEqual([], self.builds())
        lines = [ln for ln in text.splitlines() if "coverage: skipped" in ln]
        self.assertEqual(1, len(lines), text)
        self.assertIn("no free lane", lines[0])
        self.assertNotIn("coverage_skipped_no_lane", self.findings())

    def test_the_retired_coverage_findings_are_resolved(self):
        self.diff = "docs/a.md\n"
        for rule in ("coverage_stale", "coverage_skipped_no_lane"):
            _finding(self.db, rule, "coverage", 8, 7)
        self.report()
        self.assertEqual([], [f for f in retro.open_findings(self.db)
                              if f.get("rule") in ("coverage_stale", "coverage_skipped_no_lane")])


class ProposalTest(unittest.TestCase):
    def _build(self, order):
        db, tmp = _store(self)
        _run(db, "run-1", DAY + "T12:00:00Z", "GREEN", [("fmt", "GREEN", 5, 0, {})])
        findings = [("station_drift", "tests", 1.4, 1.2), ("flake_rate_high", "a::b", 0.09, 0.05),
                    ("cache_quota_low", "integration", 0.3, 0.5)]
        for i in order:
            _finding(db, *findings[i])
        path = night.report(db, now=NOW, out_root=tmp / "nacht", runner=FakeRunner(), date=DAY)
        lines = path.read_text().splitlines()
        return db, [ln for ln in lines if ln.startswith("- proposal: ")]

    def test_night_proposals_are_deterministic(self):
        self.assertTrue(RETRO_REAL, "retro.py (part A) is missing; this test needs the real "
                                    "retro.proposal_lines")
        db_a, a = self._build([0, 1, 2])
        db_b, b = self._build([2, 0, 1])
        self.assertEqual(a, b)
        self.assertGreaterEqual(len(a), 3)
        self.assertEqual(a, sorted(a))
        expected = ["- " + ln for ln in retro.proposal_lines(retro.open_findings(db_a))]
        self.assertEqual(a, expected)
        for ln in a:
            self.assertRegex(ln, r"^- proposal: [a-z_]+ -> .+ \(.+\)$")



class NightLaneIsFreeTest(unittest.TestCase):
    """d54s lanekit (Nr. 59): the night's coverage build never goes to a lane
    a lease or a live run holds (21.11.: build01 beside a soul2me gate, 181 red)."""

    def test_lane_name_skips_a_leased_lane_and_one_with_a_live_run(self):
        db, _tmp = _store(self)
        for name in ("lane-a", "lane-b", "lane-c"):
            db.execute("INSERT INTO runners (name, state) VALUES (?, 'on')", (name,))
        store.lease_take(db, "lane:lane-a", "welle-x/s", ttl_s=3600, at="2026-10-08T00:30:00Z")
        db.execute("INSERT INTO items (id, key, type, state, doc) VALUES ('wp-1', 'wp-1', "
                   "'workpackage', 'active', ?)",
                   (json.dumps({"run": "run-1", "lane": "lane-b",
                                "deadline_at": "2026-10-08T03:00:00Z"}),))
        self.assertEqual("lane-c", night.lane_name(db, now=NOW))
        db.execute("UPDATE runners SET state = 'off' WHERE name = 'lane-c'")
        self.assertIsNone(night.lane_name(db, now=NOW))
        # an expired lease frees its lane
        self.assertEqual("lane-a", night.lane_name(db, now="2026-10-08T02:00:00Z"))


class _GitRunner(FakeRunner):
    """Answers `git rev-parse` per tree from `tips` {path: (branch, sha, head)};
    every other argv (a gate, a build) is recorded and ends with `rc`."""

    def __init__(self, tips, rc=0):
        super().__init__()
        self.tips, self.rc = tips, rc

    def __call__(self, argv, **kwargs):
        self.calls.append(list(argv))
        if argv[:2] == ["git", "-C"] and "rev-parse" in argv:
            branch, sha, head = self.tips.get(argv[2], (None, None, None))
            if argv[-1] == "HEAD":
                return subprocess.CompletedProcess(argv, 0 if head else 128, (head or "") + "\n", "")
            ok = branch and argv[-1] == "refs/heads/%s" % branch
            return subprocess.CompletedProcess(argv, 0 if ok else 1, (sha + "\n") if ok else "", "")
        return subprocess.CompletedProcess(argv, self.rc, "", "")

    def gates(self):
        return [c for c in self.calls if "gate" in c]


def _full_run(db, run, repo, rev, verdict="GREEN", cache="off", full=True, at="2026-10-07T10:00:00Z",
              mode="integration"):
    data = {"run": run, "mode": mode, "repo": repo, "rev": rev, "base": "b",
            "stations": [], "reason": {}, "cache_known": 0, "dirty": False}
    if cache:
        data["cache"] = cache
    if full:
        data["full_pass"] = {"why": "--full", "since": None, "run": None}
    events.emit(db, "pass_planned", "status", data, run=run, at=at)
    events.emit(db, "pass_ended", "status",
                {"run": run, "verdict": verdict, "secs": 60, "lane_seconds": 120,
                 "critical_path_s": 50, "rounds": 1, "cache_hits": 0, "stations": {}},
                run=run, at=at)


def _arm_pool(test, db, lanes):
    from scripts.pipeline import schedule
    hosts = pathlib.Path(tempfile.mkdtemp())
    test.addCleanup(__import__("shutil").rmtree, hosts, True)
    path = hosts / "lanes"
    path.write_text("".join("%s ssh %s.invalid\n" % (n, n) for n in lanes.split(",")))
    test.assertEqual(0, schedule.lease_init(db, lanes=lanes, lanes_file=str(path)).code)
    for name in lanes.split(","):
        db.execute("INSERT OR REPLACE INTO runners (name, state) VALUES (?, 'on')", (name,))
    return schedule


REPOS3 = (("meclaw", "/t/core"), ("soul2me", "/t/soul2me"), ("orga", "/t/orga"))
TIPS3 = {"/t/core": ("master", "c1", "c1"), "/t/soul2me": ("main", "s2", "s2"),
         "/t/orga": ("master", "o1", "o1")}


class NightFullPassTest(unittest.TestCase):
    """d82 vollauf (#1688): once a night, per repo whose master or main moved
    since its last GREEN full pass, one pass without cache, selection or equality
    rule -- the plan is pinned, never the hour."""

    def test_a_full_strand_gate_is_no_full_pass(self):
        # D82 close (#1712, vorlauf Teil 2 M2): `strand.sh gate --full` (strand
        # mode, cache off) on the tip read as the night's full pass, and the
        # night skipped a suite the run never ran; release and integration count
        db, _tmp = _store(self)
        _full_run(db, "run-c", "meclaw", "c1", mode="strand")
        plans, _ = night.plan_full_passes(db, _GitRunner(TIPS3), repos=REPOS3)
        self.assertIn("meclaw", [p["repo"] for p in plans])
        _full_run(db, "run-r", "meclaw", "c1", mode="release")
        plans, _ = night.plan_full_passes(db, _GitRunner(TIPS3), repos=REPOS3)
        self.assertNotIn("meclaw", [p["repo"] for p in plans])

    def test_the_pool_and_the_lane_lease_of_the_coverage_build_differ(self):
        # D82 close (#1712, vorlauf Teil 2 M5 tried and kept): the pool's
        # reconcile keeps every live row of `schedule.COVERAGE_HOLDER`; under
        # one name the released pool lease held the lane until its TTL
        from scripts.pipeline import coverage, schedule
        self.assertEqual(schedule.COVERAGE_HOLDER,
                         coverage._lease_holder(types.SimpleNamespace(strand="coverage")))
        self.assertNotEqual(schedule.COVERAGE_HOLDER, night.COVERAGE_HOLDER)

    def test_a_refused_pool_lease_names_its_last_line(self):
        # D82 close (#1712, vorlauf Teil 2 M4): the line said "['...']"
        from scripts.pipeline import schedule
        db, _tmp = _store(self)
        _arm_pool(self, db, "lane-p")
        res = types.SimpleNamespace(code=3, lane=None, err="first\nlast words", out="")
        with mock.patch.object(schedule, "lease_take", return_value=res):
            lane, why = night.pool_lane(db, night.COVERAGE_HOLDER)
        self.assertEqual((None, "no pool lane by lease (exit 3): last words"), (lane, why))

    def test_the_night_runs_one_full_pass_per_moved_repo(self):
        db, _tmp = _store(self)
        _full_run(db, "run-c", "meclaw", "c1")                 # core: GREEN full pass on its tip
        _full_run(db, "run-s", "soul2me", "s1")                # soul2me moved since s1
        _full_run(db, "run-s2", "soul2me", "s2", verdict="RED")  # a red one on the tip counts not
        _full_run(db, "run-o", "orga", "o1", cache=None)       # with the cache: no full pass
        plans, lines = night.plan_full_passes(db, _GitRunner(TIPS3), repos=REPOS3)
        self.assertEqual(["soul2me", "orga"], [p["repo"] for p in plans])
        self.assertEqual({"soul2me": "s2", "orga": "o1"}, {p["repo"]: p["rev"] for p in plans})
        self.assertEqual("main", plans[0]["branch"])
        self.assertTrue(any("meclaw" in ln and "c1" in ln and "not moved" in ln for ln in lines),
                        lines)
        # a tree not checked out on its tip is never planned from (the gate plans the tree)
        tips = dict(TIPS3, **{"/t/orga": ("master", "o2", "o-old")})
        plans, lines = night.plan_full_passes(db, _GitRunner(tips), repos=REPOS3)
        self.assertEqual(["soul2me"], [p["repo"] for p in plans])
        self.assertTrue(any("orga" in ln and "not on" in ln for ln in lines), lines)

    def test_the_full_pass_takes_nothing_from_the_cache(self):
        db, _tmp = _store(self)
        plans, _lines = night.plan_full_passes(db, _GitRunner(TIPS3), repos=REPOS3)
        self.assertEqual(3, len(plans))
        for p in plans:
            argv = p["argv"]
            self.assertIn("gate", argv)
            sat = p["repo"] != "meclaw"
            # the full suite / every lab directory; the core plans the release
            # gate's stations (d82 L4, `test_the_night_full_pass_runs_the_release_stations`)
            self.assertEqual("integration" if sat else "release", argv[argv.index("gate") + 1])
            self.assertIn("--full", argv)               # no narrowing, no equality rule
            self.assertEqual("off", argv[argv.index("--cache") + 1])
            self.assertEqual(p["path"], argv[argv.index("--repo") + 1])
            self.assertEqual("off", p["env"]["MECLAW_GATE_CACHE"])
            # the satellites' switch (d82 satkit #1695): no selection, no store
            self.assertEqual("1" if sat else None, p["env"].get("MECLAW_SATELLITE_FULL"))

    def test_the_night_full_pass_runs_the_release_stations(self):
        # d82 L4 (delta-w3 § 5): the core's night pass plans the release gate's
        # station set, export tree included, so no station runs for the first
        # time in a cut. It is a pass, never a release: no release.py, no tag,
        # no push, its holder no release class (`schedule._release_class`).
        from scripts.pipeline import plan as plan_mod, schedule
        db, _tmp = _store(self)
        plans, _lines = night.plan_full_passes(db, _GitRunner(TIPS3), repos=REPOS3)
        core = next(p for p in plans if p["repo"] == "meclaw")
        argv = core["argv"]
        mode = argv[argv.index("gate") + 1]
        self.assertEqual("release", mode)
        self.assertIn("--full", argv)
        self.assertFalse(any("release.py" in str(a) for a in argv), argv)
        self.assertFalse(any(w in argv for w in ("--tag", "--push", "--now")), argv)
        # D82 close (#1712, delta 01c860b70d): the mode the gate asks with
        self.assertFalse(schedule._release_class(core["holder"], "", mode=night.NIGHT_CORE_MODE))
        gp = plan_mod._gp()
        names = {s.name for s in gp.plan(["README.md"], mode, repo=str(REPO))}
        names_i = {s.name for s in gp.plan(["README.md"], "integration", repo=str(REPO))}
        release_only = {"export-tree-tests", "crate-isolation", "deny-advisories"}
        self.assertTrue(release_only <= names, sorted(names))
        self.assertFalse(release_only & names_i, sorted(names_i))
        # the satellites keep their integration with the full switch
        for p in plans:
            if p["repo"] != "meclaw":
                self.assertEqual("integration", p["argv"][p["argv"].index("gate") + 1])

    def test_the_night_run_takes_only_pool_lanes(self):
        db, _tmp = _store(self)
        schedule = _arm_pool(self, db, "lane-p")
        # lane-x is on and free, but not in the armed pool (OR-W3-46: build03)
        db.execute("INSERT INTO runners (name, state) VALUES ('lane-x', 'on')")
        self.assertEqual("lane-p", night.lane_name(db))
        held = []

        class Holding(_GitRunner):
            def __call__(self, argv, **kwargs):
                if "gate" in argv:   # what the pool says while the night's gate runs
                    held.extend((h["strand"], h.get("lane"))
                                for h in schedule._load(db)["holders"])
                return super().__call__(argv, **kwargs)

        runner = Holding({"/t/core": ("master", "c1", "c1")})
        # the lane tree is empty after the pass: the release's probe says so
        with mock.patch.object(schedule, "_lane_tree_procs", return_value=[]):
            lines = night.run_full_passes(db, runner, repos=REPOS3[:1])
        gates = runner.gates()
        self.assertEqual(1, len(gates), lines)
        self.assertEqual("lane-p", gates[0][gates[0].index("--host") + 1])
        # by lease from the pool, in the program class, given back after the pass
        holder = night.NIGHT_WAVE + "/vollauf-meclaw"
        self.assertEqual([(holder, "lane-p")], held)
        self.assertFalse(schedule._release_class(holder))
        self.assertEqual([], schedule._load(db)["holders"], lines)
        # while a wave holds the one pool lane, lane-x stays out for the map too
        self.assertEqual(0, schedule.lease_take(db, "w3/s", tree="").code)
        self.assertIsNone(night.lane_name(db))

    def test_the_night_run_yields_to_a_wave(self):
        db, _tmp = _store(self)
        schedule = _arm_pool(self, db, "lane-p,lane-q")
        self.assertEqual(0, schedule.lease_take(db, "w3/s", tree="").code)  # lane-p
        self.assertEqual(0, schedule.lease_take(db, "w3/t", tree="").code)  # lane-q
        self.assertEqual(3, schedule.lease_take(db, "w3/u", tree="").code)  # waits
        self.assertEqual(0, schedule.lease_release(db, "w3/t", force=True).code)
        # lane-q is free again, but a wave's strand waits for it
        runner = _GitRunner({"/t/core": ("master", "c1", "c1")})
        lines = night.run_full_passes(db, runner, repos=REPOS3[:1])
        self.assertEqual([], runner.gates(), lines)
        self.assertTrue(any("yields" in ln for ln in lines), lines)
        self.assertIsNone(night.lane_name(db))
        # a live run of a wave on a pool lane: the night yields as well
        db2, _tmp2 = _store(self)
        _arm_pool(self, db2, "lane-p,lane-q")
        db2.execute("INSERT INTO items (id, key, type, state, doc) VALUES ('wp-1', 'w3/s', "
                    "'workpackage', 'active', ?)",
                    (json.dumps({"run": "run-1", "lane": "lane-p",
                                 "deadline_at": "2099-10-08T03:00:00Z"}),))
        runner = _GitRunner({"/t/core": ("master", "c1", "c1")})
        lines = night.run_full_passes(db2, runner, repos=REPOS3[:1])
        self.assertEqual([], runner.gates(), lines)
        self.assertIsNone(night.lane_name(db2))

    def test_a_red_full_pass_marks_the_wave(self):
        from scripts.pipeline import full_pass
        db, _tmp = _store(self)
        _live(self, ("d82-2026-10-07", "Running since 2026-10-07"))
        _workpackage(db, "d82", "2026-10-07T09:00:00Z")
        _workpackage(db, night.NIGHT_WAVE, "2026-10-07T10:00:00Z")  # the night's own pass
        core = {"/t/core": ("master", "c1", "c1")}
        lines = night.run_full_passes(db, _GitRunner(core, rc=1), repos=REPOS3[:1])
        self.assertTrue(any("RED" in ln and "d82" in ln for ln in lines), lines)
        mark = full_pass.pending(db, "d82", "any-strand")      # binds every strand ...
        self.assertIsNotNone(mark, lines)
        self.assertEqual(full_pass.INTEGRATION, mark["scope"])   # ... cleared by a full suite
        self.assertIsNone(full_pass.pending(db, night.NIGHT_WAVE))
        # a GREEN full pass clears the night's mark -- a new row, never a DELETE
        n = db.execute("SELECT COUNT(*) FROM journal").fetchone()[0]
        lines = night.run_full_passes(db, _GitRunner(core, rc=0), repos=REPOS3[:1])
        self.assertIsNone(full_pass.pending(db, "d82"), lines)
        self.assertLess(n, db.execute("SELECT COUNT(*) FROM journal").fetchone()[0])
        # a mark the wave set itself stands: only the wave's own full pass clears it
        full_pass.mark(db, "d82", "FLAKY tests", "run-w", full_pass.INTEGRATION)
        night.run_full_passes(db, _GitRunner(core, rc=1), repos=REPOS3[:1])
        night.run_full_passes(db, _GitRunner(core, rc=0), repos=REPOS3[:1])
        self.assertIsNotNone(full_pass.pending(db, "d82"))

    def test_a_red_full_pass_marks_every_open_wave(self):
        # OR-d82.rahmen.3 (review A-2 I3): two waves run side by side -- the red
        # night marks both, whatever the newest workpackage is; a built wave
        # gets no mark, and the GREEN night clears both marks again.
        from scripts.pipeline import full_pass
        db, _tmp = _store(self)
        _live(self, ("wa-2026-01-01", "Running since 2026-01-02"),
              ("wb-2026-01-01", "Running since 2026-01-01"),
              ("wc-2026-01-01", "Built 2026-01-01"))
        _workpackage(db, "wc", "2026-10-07T09:00:00Z")
        _workpackage(db, "no/wave", "2026-10-07T10:00:00Z")   # newest: no wave name
        core = {"/t/core": ("master", "c1", "c1")}
        lines = night.run_full_passes(db, _GitRunner(core, rc=1), repos=REPOS3[:1])
        self.assertIsNotNone(full_pass.pending(db, "wa", "s"), lines)
        self.assertIsNotNone(full_pass.pending(db, "wb", "s"), lines)
        self.assertIsNone(full_pass.pending(db, "wc", "s"), lines)
        self.assertTrue(any("wa, wb" in ln for ln in lines), lines)
        lines = night.run_full_passes(db, _GitRunner(core, rc=0), repos=REPOS3[:1])
        self.assertIsNone(full_pass.pending(db, "wa", "s"), lines)
        self.assertIsNone(full_pass.pending(db, "wb", "s"), lines)

    def test_a_pool_lane_that_is_not_up_builds_no_map_elsewhere(self):
        # review A-2 I1: the map holds a pool lease; when `coverage build` on that
        # lane ends in exit 3 (a wave run started there, not up, leased), the night
        # builds no map -- never on the local lane outside the pool.
        db, _tmp = _store(self)
        schedule = _arm_pool(self, db, "lane-p")
        calls = []

        def fake(argv, **kw):
            calls.append(list(argv))
            return subprocess.CompletedProcess(argv, 3, "", "coverage: lane lane-p runs w3/s -- skipped\n")
        with mock.patch.object(night, "local_lane", return_value="lane-local"), \
                mock.patch.object(schedule, "_lane_tree_procs", return_value=[]):
            line = night.build_on_a_lane(db, "/x/pipeline.py", fake)
        self.assertEqual(["lane-p"], [c[c.index("--lane") + 1] for c in calls], line)
        self.assertIn("skipped on lane lane-p (exit 3)", line)
        self.assertIn("no map tonight", line)
        self.assertNotIn("lane-local", line)

    def test_the_full_pass_has_a_deadline_and_names_its_run(self):
        # D82 close (#1712, vorlauf Teil 2 M3): no outer deadline, and the wave
        # mark carried run=None (capture_output swallowed the run id)
        db, _tmp = _store(self)
        seen = {}

        class Gate(_GitRunner):
            def __call__(self, argv, **kwargs):
                if "gate" in argv:
                    seen["timeout"] = kwargs.get("timeout")
                    _full_run(db, "run-night", "meclaw", "c1", verdict="RED", mode="release")
                return super().__call__(argv, **kwargs)
        with mock.patch.object(night, "mark_wave", return_value="") as mark:
            lines = night.run_full_passes(db, Gate({"/t/core": ("master", "c1", "c1")}, rc=1),
                                          repos=REPOS3[:1])
        self.assertGreater(seen["timeout"], night.FULL_LEASE_MIN * 60)
        self.assertEqual("run-night", mark.call_args.kwargs.get("run"), mark.call_args)
        self.assertTrue(any("run-night" in ln for ln in lines), lines)

        class Hangs(_GitRunner):
            def __call__(self, argv, **kwargs):
                if "gate" in argv:
                    raise subprocess.TimeoutExpired(argv, kwargs.get("timeout"))
                return super().__call__(argv, **kwargs)
        lines = night.run_full_passes(db, Hangs({"/t/core": ("master", "c1", "c1")}),
                                      repos=REPOS3[:1])
        self.assertTrue(any("timed out" in ln for ln in lines), lines)

    def test_the_full_pass_deadline_stops_the_gate_with_sigterm(self):
        # D82 close review (Minor): `subprocess.run(timeout=)` killed the driver
        # with SIGKILL -- its SIGTERM way (#1710: stop the scope, free the lease)
        # never ran and the pass on the lane went on. The deadline is a SIGTERM
        # (coreutils `timeout`, KILL after a grace), exit 124 reads timed out.
        db, _tmp = _store(self)
        seen = {}

        class Gate(_GitRunner):
            def __call__(self, argv, **kwargs):
                if "gate" in argv:
                    seen["argv"] = list(argv)
                    seen["timeout"] = kwargs.get("timeout")
                    return subprocess.CompletedProcess(argv, 124, "", "")
                return super().__call__(argv, **kwargs)
        with mock.patch.object(night, "mark_wave", return_value=""):
            lines = night.run_full_passes(db, Gate({"/t/core": ("master", "c1", "c1")}),
                                          repos=REPOS3[:1])
        argv = seen["argv"]
        self.assertEqual(["timeout", "--signal=TERM"], argv[:2], argv)
        self.assertIn("--kill-after=%d" % night.FULL_PASS_GRACE_S, argv)
        self.assertIn(str(night.FULL_PASS_TIMEOUT_S), argv)
        self.assertGreater(seen["timeout"], night.FULL_PASS_TIMEOUT_S + night.FULL_PASS_GRACE_S)
        self.assertTrue(any("timed out" in ln for ln in lines), lines)

    def test_the_night_report_stands_before_the_full_passes(self):
        # D82 close (#1712, vorlauf Teil 2 M3): the report was written hours
        # later, after every full pass -- a dead unit left none
        db, tmp = _store(self)
        _run(db, "run-1", "2026-10-07T10:00:00Z", "GREEN", [])
        out = tmp / "nacht"
        before = []

        class Gate(_GitRunner):
            def __call__(self, argv, **kwargs):
                if "gate" in argv:
                    before.append(sorted(p.name for p in out.glob("*.md")))
                return super().__call__(argv, **kwargs)
        with mock.patch.object(night, "coverage_due", return_value=(False, "fresh")):
            path = night.report(db, now=NOW, out_root=out, runner=Gate(
                {"/t/core": ("master", "c1", "c1")}, rc=1), date=DAY, repos=REPOS3[:1])
        self.assertEqual([[path.name]], before)
        self.assertRegex(path.read_text(), r"(?m)^full pass meclaw c1 \(master\): RED")

    def test_the_night_report_runs_the_full_passes_and_the_map_takes_its_lease(self):
        db, tmp = _store(self)
        _run(db, "run-1", "2026-10-07T10:00:00Z", "GREEN", [])
        schedule = _arm_pool(self, db, "lane-p")
        held = []

        class Holding(_GitRunner):
            def __call__(self, argv, **kwargs):
                if "gate" in argv or "coverage" in argv:
                    held.append(("gate" if "gate" in argv else "coverage",
                                 [(h["strand"], h.get("lane"))
                                  for h in schedule._load(db)["holders"]]))
                return super().__call__(argv, **kwargs)

        runner = Holding({"/t/core": ("master", "c1", "c1")}, rc=1)
        with mock.patch.object(schedule, "_lane_tree_procs", return_value=[]), \
                mock.patch.object(night, "coverage_due", return_value=(True, "due")), \
                mock.patch.object(night, "carry_coverage", return_value=(None, "no carry")), \
                mock.patch.object(night, "coverage_cli", return_value="/x/pipeline.py"), \
                mock.patch.object(night, "local_lane", return_value=None):
            path = night.report(db, now=NOW, out_root=tmp / "nacht", runner=runner, date=DAY,
                                repos=REPOS3[:1])
        # the map holds its own pool lease while it builds, the full pass its own after it
        self.assertEqual([("coverage", [(night.COVERAGE_HOLDER, "lane-p")]),
                          ("gate", [(night.NIGHT_WAVE + "/vollauf-meclaw", "lane-p")])], held)
        self.assertEqual([], schedule._load(db)["holders"])
        text = path.read_text()
        self.assertRegex(text, r"(?m)^full pass meclaw c1 \(master\): RED on lane lane-p")
        # while a wave holds the pool lane, neither the map nor the full pass runs --
        # not even on the local lane
        db, tmp = _store(self)
        _run(db, "run-1", "2026-10-07T10:00:00Z", "GREEN", [])
        schedule = _arm_pool(self, db, "lane-p")
        self.assertEqual(0, schedule.lease_take(db, "w3/s", tree="").code)
        runner = _GitRunner({"/t/core": ("master", "c1", "c1")})
        with mock.patch.object(night, "coverage_due", return_value=(True, "due")), \
                mock.patch.object(night, "carry_coverage", return_value=(None, "no carry")), \
                mock.patch.object(night, "coverage_cli", return_value="/x/pipeline.py"), \
                mock.patch.object(night, "local_lane", return_value="lane-local"):
            path = night.report(db, now=NOW, out_root=tmp / "nacht2", runner=runner, date=DAY,
                                repos=REPOS3[:1])
        self.assertEqual([], [c for c in runner.calls if "coverage" in c or "gate" in c])
        text = path.read_text()
        self.assertRegex(text, r"(?m)^coverage: skipped, no free pool lane")
        self.assertRegex(text, r"(?m)^full pass meclaw c1: skipped, no free pool lane")


def _live(test, *rows):
    """A plans/README.md with section Live naming `rows` ((dir, state)) for the
    night to read its open waves from (`night.LIVE_README`)."""
    tmp = tempfile.TemporaryDirectory()
    test.addCleanup(tmp.cleanup)
    path = pathlib.Path(tmp.name) / "README.md"
    path.write_text("# Plans\n\n## Live\n\n| Path | What it is |\n|---|---|\n"
                    + "".join("| `%s/` | **%s:** a wave |\n" % r for r in rows)
                    + "\n## Archive\n")
    patcher = mock.patch.object(night, "LIVE_README", path)
    patcher.start()
    test.addCleanup(patcher.stop)
    return path


def _workpackage(db, wave, at):
    store.item_create(db, "workpackage", "pass", at=at,
                      doc={"repo": "meclaw", "mode": "strand", "strand": "s", "wave": wave})


if __name__ == "__main__":
    unittest.main()
