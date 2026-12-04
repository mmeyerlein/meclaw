"""Tests of the unit runner (`scripts/pipeline/unit_runner.py`, W10, GH #1124).

Every case writes a small tree of `unittest` files into a temporary
directory and runs the runner as a subprocess -- the way a satellite station
calls it (`{python} {pipeline}/unit_runner.py --root {root} ...`).
"""

import datetime
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

from scripts.tests import kit_time, store_isolation

SCRIPTS = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(SCRIPTS))

from pipeline import events  # noqa: E402
from pipeline import store  # noqa: E402
from pipeline import unit_runner  # noqa: E402
from pipeline import register  # noqa: E402

RUNNER = str(SCRIPTS / "pipeline" / "unit_runner.py")
REPLAY = SCRIPTS / "tests" / "fixtures" / "pipeline" / "unit_select_replay.json"
REGISTER_PY = SCRIPTS / "pipeline" / "register.py"


# gate-selftest loads every module into one process: no fixture event of this
# module may reach the metrics target of the caller's environment.
_METRICS_URL = mock.patch.dict(os.environ, {"MECLAW_PIPELINE_METRICS_URL": ""})


def setUpModule():  # noqa: N802 -- unittest's name
    store_isolation.isolate()
    _METRICS_URL.start()


def tearDownModule():  # noqa: N802 -- unittest's name
    _METRICS_URL.stop()
    store_isolation.restore()

CASE = '''import os, time, unittest


class T(unittest.TestCase):
{body}
'''


def write(root, rel, text):
    path = os.path.join(root, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(text)


def case(root, rel, *methods):
    body = "".join("    def test_%d(self):\n        %s\n" % (i, m) for i, m in enumerate(methods))
    write(root, rel, CASE.format(body=body))


class Runner(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = self._tmp.name

    def tearDown(self):
        self._tmp.cleanup()

    def run_runner(self, *args, env=None, timeout=4 * kit_time.HANG):
        full = dict(os.environ)
        full.update(env or {})
        try:
            return subprocess.run([sys.executable, RUNNER, "--root", self.root] + list(args),
                                  capture_output=True, text=True, env=full, timeout=timeout)
        except subprocess.TimeoutExpired as exc:
            raise kit_time.Hang("HANG: unit_runner %s after %.0f s (last: %r)"
                                % (" ".join(args), timeout, exc.stdout)) from None


def strip_secs(lines):
    return [re.sub(r" \d+(\.\d+)?s ", " Ns ", l) for l in lines]


class Parallel(Runner):
    def test_unit_runner_parallel_results_deterministic(self):
        # the first file is the slowest: finishing order differs from the sorted order
        case(self.root, "tests/test_a.py", "time.sleep(0.6)", "pass")
        case(self.root, "tests/test_b.py", "time.sleep(0.2)")
        case(self.root, "tests/test_c.py", "self.assertEqual(1, 2)", "pass")
        case(self.root, "tests/test_d.py", "pass")
        case(self.root, "tests/lab/test_e.py", "pass")
        write(self.root, "tests/__init__.py", "")
        write(self.root, "tests/lab/__init__.py", "")
        outs = []
        for _ in range(2):
            res = self.run_runner("--by", "file", "--workers", "3",
                                  "--include", "tests/test_*.py", "--exclude", "tests/lab/**")
            self.assertEqual(1, res.returncode, res.stdout + res.stderr)
            outs.append(strip_secs(res.stdout.strip().splitlines()))
        self.assertEqual(outs[0], outs[1])
        self.assertEqual([
            "UNIT tests/test_a.py Ns GREEN tests=2 fail=0",
            "UNIT tests/test_b.py Ns GREEN tests=1 fail=0",
            "UNIT tests/test_c.py Ns RED tests=2 fail=1",
            "UNIT tests/test_d.py Ns GREEN tests=1 fail=0",
            "UNIT-SUMMARY 3/4 Ns RED",
        ], [l.split(" -- ")[0] for l in outs[0]])
        # by dir: one discover run per directory
        res = self.run_runner("--by", "dir", "--workers", "2", "--include", "tests/**/test_*.py",
                              "--include", "tests/test_*.py")
        lines = strip_secs(res.stdout.strip().splitlines())
        self.assertEqual(["UNIT tests Ns RED tests=6 fail=1", "UNIT tests/lab Ns GREEN tests=1 fail=0",
                          "UNIT-SUMMARY 1/2 Ns RED"], [l.split(" -- ")[0] for l in lines])

    def test_unit_runner_workers_use_distinct_slots(self):
        record = ("open(os.path.join(os.environ['OUT_DIR'], __name__), 'w').write("
                  "'%s %s %s %s %f' % (os.environ['MECLAW_SLOT'], os.environ['MECLAW_WORKER'], "
                  "os.environ['SOUL2ME_LAB_SLOT'], time.time(), 0)); time.sleep(0.4)")
        for n in range(6):
            case(self.root, "tests/test_%d.py" % n, record)
        out = os.path.join(self.root, "out")
        os.makedirs(out)
        res = self.run_runner("--by", "file", "--workers", "3", "--include", "tests/test_*.py",
                              "--slots", "7930,7931,7932", "--slot-env", "SOUL2ME_LAB_SLOT",
                              env={"OUT_DIR": out})
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        seen = {}
        for name in os.listdir(out):
            slot, worker, named, _at, _ = pathlib.Path(out, name).read_text().split()
            self.assertEqual(slot, named)
            seen.setdefault(worker, set()).add(slot)
        # worker i holds slots[i] and nothing else; three workers ran
        self.assertEqual({"0": {"7930"}, "1": {"7931"}, "2": {"7932"}}, seen)
        # fewer slots than workers is a usage error, never a shared slot
        res = self.run_runner("--by", "file", "--workers", "3", "--include", "tests/test_*.py",
                              "--slots", "7930,7931", env={"OUT_DIR": out})
        self.assertEqual(2, res.returncode)
        self.assertIn("slots", res.stderr)


    def test_unit_runner_names_itself_to_each_unit(self):
        """GH #1147 (KF4): a satellite's negative test asks THIS runner for its unit list
        (`--list`); on a lane the runner lives in the kit, so it names its own path."""
        case(self.root, "tests/test_0.py",
             "open(os.environ['OUT_FILE'], 'w').write(os.environ['MECLAW_UNIT_RUNNER'])")
        out = os.path.join(self.root, "seen")
        res = self.run_runner("--by", "file", "--workers", "1", "--include", "tests/test_*.py",
                              env={"OUT_FILE": out, "MECLAW_UNIT_RUNNER": "/elsewhere/unit_runner.py"})
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual(os.path.realpath(RUNNER), pathlib.Path(out).read_text())


class Jsonl(Runner):
    def test_unit_runner_emits_test_result_per_file(self):
        case(self.root, "tests/test_a.py", "pass")
        case(self.root, "tests/test_b.py", "self.fail('no')")
        case(self.root, "tests/test_c.py", "pass")
        path = os.path.join(self.root, "results.jsonl")
        res = self.run_runner("--by", "file", "--workers", "2", "--include", "tests/test_*.py",
                              "--jsonl", path, "--run-id", "run-1", "--station", "unit")
        self.assertEqual(1, res.returncode)
        with open(path, encoding="utf-8") as fh:
            rows = list(events.read_jsonl(fh))
        self.assertEqual(["tests/test_a.py", "tests/test_b.py", "tests/test_c.py"],
                         [r["data"]["part"] for r in rows])
        for row in rows:
            self.assertEqual("test_result", row["event"])
            self.assertEqual("note", row["kind"])
            self.assertEqual("run-1", row["run"])
            events.validate(row["event"], row["kind"], row["data"])
            self.assertEqual("unit", row["data"]["station"])
            self.assertIsInstance(row["data"]["secs"], float)
            self.assertTrue(row["at"].endswith("Z"))
        self.assertEqual(["GREEN", "RED", "GREEN"], [r["data"]["verdict"] for r in rows])
        self.assertEqual(1, rows[1]["data"]["fail"])

    def test_unit_runner_keeps_the_full_log_of_every_unit_beside_the_jsonl(self):
        # W10 kit finding K2: the stream gets the cut, the lane keeps the whole
        # output of each unit under `<jsonl>.d/<unit>.log`.
        case(self.root, "tests/test_a.py", "pass")
        case(self.root, "tests/test_b.py", "self.fail('the reason')")
        path = os.path.join(self.root, "results.jsonl")
        res = self.run_runner("--by", "file", "--workers", "1", "--include", "tests/test_*.py",
                              "--jsonl", path, "--run-id", "run-1", "--station", "unit")
        self.assertEqual(1, res.returncode)
        logs = sorted(os.listdir(path + ".d"))
        self.assertEqual(["tests_test_a.py.log", "tests_test_b.py.log"], logs)
        with open(os.path.join(path + ".d", "tests_test_b.py.log"), encoding="utf-8") as fh:
            self.assertIn("the reason", fh.read())

    def test_unit_runner_timeout_is_red_with_reason(self):
        # The kill is the event: a runner that misses it holds past the marker.
        case(self.root, "tests/test_slow.py", "time.sleep(600)")
        case(self.root, "tests/test_fast.py", "pass")
        res = self.run_runner("--by", "file", "--workers", "2", "--include", "tests/test_*.py",
                              "--timeout-s", "1", timeout=kit_time.HANG)
        self.assertEqual(1, res.returncode)
        lines = res.stdout.strip().splitlines()
        self.assertTrue(lines[0].startswith("UNIT tests/test_fast.py "), lines)
        self.assertIn(" RED ", lines[1])
        self.assertIn("timeout after 1s", lines[1])

    def test_unit_runner_without_units_is_red(self):
        res = self.run_runner("--by", "file", "--workers", "2", "--include", "tests/test_*.py")
        self.assertEqual(1, res.returncode)
        self.assertIn("UNIT-SUMMARY 0/0", res.stdout)

    def test_unit_runner_zero_tests_overall_is_red(self):
        # Re-check W10 I2 (GH #997): a run where no test ran must not report
        # GREEN -- each test-less module exits 5 and stays a GREEN unit, but the
        # run as a whole is RED with a loud reason.
        write(self.root, "tests/test_empty_a.py", "import unittest\n")
        write(self.root, "tests/test_empty_b.py", "import unittest\n")
        res = self.run_runner("--by", "file", "--workers", "2", "--include", "tests/test_*.py")
        self.assertEqual(1, res.returncode, res.stdout + res.stderr)
        self.assertEqual([
            "UNIT tests/test_empty_a.py Ns GREEN tests=0 fail=0",
            "UNIT tests/test_empty_b.py Ns GREEN tests=0 fail=0",
            "UNIT-SUMMARY 2/2 Ns RED -- no test ran in 2 units",
        ], strip_secs(res.stdout.strip().splitlines()))
        # one real test makes the run GREEN; the test-less unit stays GREEN
        case(self.root, "tests/test_real.py", "pass")
        res = self.run_runner("--by", "file", "--workers", "2", "--include", "tests/test_*.py")
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertIn("UNIT-SUMMARY 3/3", res.stdout)
        # a script without a summary line counts n/a, its exit code is its verdict
        res = self.run_runner("--by", "file", "--run", "script", "--include", "tests/test_empty_*.py")
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)


class Satellites(Runner):
    """The forms the satellites' registers use (meclaw#1124)."""

    def test_unit_runner_script_mode_runs_each_file(self):
        # soul2me: each file is `<python> <file>`, its exit code is the verdict,
        # the tree is on PYTHONPATH (`from tests.support... import`)
        write(self.root, "tests/__init__.py", "")
        write(self.root, "tests/support/__init__.py", "")
        write(self.root, "tests/support/helper.py", "VALUE = 7\n")
        write(self.root, "tests/a/test_script.py",
              "from tests.support.helper import VALUE\nassert VALUE == 7\nprint('ok')\n")
        write(self.root, "tests/a/test_exit.py", "import sys\nprint('bad')\nsys.exit(3)\n")
        write(self.root, "tests/a/test_main.py", CASE.format(
            body="    def test_0(self):\n        pass\n") + "\nunittest.main()\n")
        res = self.run_runner("--by", "file", "--run", "script", "--workers", "2",
                              "--include", "tests/*/test_*.py", "--exclude", "tests/support/**")
        self.assertEqual(1, res.returncode, res.stdout + res.stderr)
        self.assertEqual([
            "UNIT tests/a/test_exit.py Ns RED tests=n/a fail=1 -- bad",
            "UNIT tests/a/test_main.py Ns GREEN tests=1 fail=0",
            "UNIT tests/a/test_script.py Ns GREEN tests=n/a fail=0",
            "UNIT-SUMMARY 2/3 Ns RED",
        ], strip_secs(res.stdout.strip().splitlines()))
        # a script is a file: by=dir has no script form
        res = self.run_runner("--by", "dir", "--run", "script", "--include", "tests/*/test_*.py")
        self.assertEqual(2, res.returncode)
        self.assertIn("--run script", res.stderr)

    def test_unit_runner_top_unit_discovers_each_dir_alone(self):
        # soul2me's lab dirs: no __init__.py, neighbour imports (`import _setup`)
        write(self.root, "tests/lab_x/_setup.py", "X = 1\n")
        case(self.root, "tests/lab_x/test_a.py", "import _setup; self.assertEqual(1, _setup.X)", "pass")
        write(self.root, "tests/lab_y/_setup.py", "X = 2\n")
        case(self.root, "tests/lab_y/test_a.py", "import _setup; self.assertEqual(2, _setup.X)")
        case(self.root, "tests/lab_ops/test_c.py", "self.fail('excluded')")
        case(self.root, "tests/test_top.py", "self.fail('not a lab dir')")
        res = self.run_runner("--by", "dir", "--top", "unit", "--workers", "2",
                              "--include", "tests/lab_*", "--exclude", "tests/lab_ops")
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual([
            "UNIT tests/lab_x Ns GREEN tests=2 fail=0",
            "UNIT tests/lab_y Ns GREEN tests=1 fail=0",
            "UNIT-SUMMARY 2/2 Ns GREEN",
        ], strip_secs(res.stdout.strip().splitlines()))

    def test_unit_runner_missing_interpreter_is_red_not_a_crash(self):
        # soul2me's unit-portal names a venv a worktree may not have
        case(self.root, "tests/test_a.py", "pass")
        res = self.run_runner("--by", "file", "--include", "tests/test_*.py",
                              "--python", os.path.join(self.root, "no-venv", "bin", "python"))
        self.assertEqual(1, res.returncode, res.stderr)
        lines = res.stdout.strip().splitlines()
        self.assertTrue(lines[0].startswith("UNIT tests/test_a.py "), lines)
        self.assertIn(" RED ", lines[0])
        self.assertIn("cannot start", lines[0])
        self.assertNotIn("Traceback", res.stderr)

    def test_unit_runner_list_prints_units_and_runs_nothing(self):
        marker = "open(os.path.join(os.environ['OUT_DIR'], __name__), 'w').write('ran')"
        for rel in ("tests/a/test_1.py", "tests/a/test_2.py", "tests/b/test_3.py",
                    "tests/lab/test_4.py", "tests/b/fixtures/test_5.py"):
            case(self.root, rel, marker)
        out = os.path.join(self.root, "out")
        os.makedirs(out)
        res = self.run_runner("--by", "file", "--workers", "4", "--include", "tests/*/test_*.py",
                              "--exclude", "tests/lab/**", "--exclude", "tests/*/fixtures/**",
                              "--list", env={"OUT_DIR": out})
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual(["UNIT tests/a/test_1.py", "UNIT tests/a/test_2.py",
                          "UNIT tests/b/test_3.py", "UNIT-LIST 3"],
                         res.stdout.strip().splitlines())
        self.assertEqual([], os.listdir(out))
        res = self.run_runner("--by", "dir", "--top", "unit", "--include", "tests/*",
                              "--exclude", "tests/lab", "--list")
        self.assertEqual(["UNIT tests/a", "UNIT tests/b", "UNIT-LIST 2"],
                         res.stdout.strip().splitlines())
        res = self.run_runner("--by", "file", "--include", "nothing/test_*.py", "--list")
        self.assertEqual(1, res.returncode)
        self.assertIn("UNIT-LIST 0", res.stdout)


class Counts(Runner):
    """GH #1313: a unit is never GREEN when its set-up failed, and `tests=0`
    means that no test ran -- never "the runner could not read the count"."""

    def test_exit_5_with_a_failed_set_up_is_red(self):
        # soul2me X0 receipt: `UNIT tests/lab_dorf ... GREEN tests=0 fail=1` --
        # setUpClass raised, Python 3.12 exits 5 ("no tests ran") with errors=1.
        write(self.root, "tests/test_setup.py", CASE.format(
            body="    @classmethod\n    def setUpClass(cls):\n        raise RuntimeError('lab down')\n\n"
                 "    def test_0(self):\n        pass\n"))
        case(self.root, "tests/test_real.py", "pass")
        res = self.run_runner("--by", "file", "--include", "tests/test_*.py")
        self.assertEqual(1, res.returncode, res.stdout + res.stderr)
        self.assertEqual([
            "UNIT tests/test_real.py Ns GREEN tests=1 fail=0",
            "UNIT tests/test_setup.py Ns RED tests=0 fail=1 -- set-up failed, no test ran",
            "UNIT-SUMMARY 1/2 Ns RED",
        ], strip_secs(res.stdout.strip().splitlines()))

    def test_exit_5_without_failures_stays_green(self):
        write(self.root, "tests/test_empty.py", "import unittest\n")
        case(self.root, "tests/test_real.py", "pass")
        res = self.run_runner("--by", "file", "--include", "tests/test_*.py")
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual([
            "UNIT tests/test_empty.py Ns GREEN tests=0 fail=0",
            "UNIT tests/test_real.py Ns GREEN tests=1 fail=0",
            "UNIT-SUMMARY 2/2 Ns GREEN",
        ], strip_secs(res.stdout.strip().splitlines()))

    def test_script_mode_counts_the_summary_line(self):
        # soul2me tests/member/test_gate.py ran ~800 s and reported tests=0.
        seven = "".join("    def test_%d(self):\n        pass\n" % i for i in range(7))
        write(self.root, "tests/test_ut.py", CASE.format(body=seven) + "\nunittest.main()\n")
        write(self.root, "tests/test_pt.py",
              "import sys\nprint('=' * 10 + ' 4 passed, 1 failed, 2 warnings in 0.31s ' + '=' * 10)\n"
              "sys.exit(1)\n")
        res = self.run_runner("--by", "file", "--run", "script", "--include", "tests/test_*.py")
        self.assertEqual(1, res.returncode, res.stdout + res.stderr)
        self.assertEqual([
            "UNIT tests/test_pt.py Ns RED tests=5 fail=1",
            "UNIT tests/test_ut.py Ns GREEN tests=7 fail=0",
            "UNIT-SUMMARY 1/2 Ns RED",
        ], [l.split(" -- ")[0] for l in strip_secs(res.stdout.strip().splitlines())])

    def test_a_line_shaped_like_pytest_without_its_keys_is_n_a(self):
        # Review KX I1: `12 cases in 85.1s` matched the pytest form and read tests=0.
        write(self.root, "tests/test_cases.py", "print('12 cases in 85.1s')\n")
        res = self.run_runner("--by", "file", "--run", "script", "--include", "tests/test_*.py")
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual([
            "UNIT tests/test_cases.py Ns GREEN tests=n/a fail=0",
            "UNIT-SUMMARY 1/1 Ns GREEN",
        ], strip_secs(res.stdout.strip().splitlines()))

    def test_exit_5_without_a_readable_summary_is_red(self):
        # Review KX M1: exit 5 says "no tests ran" only beside a summary that says 0.
        write(self.root, "tests/test_five.py", "import sys\nprint('bye')\nsys.exit(5)\n")
        case(self.root, "tests/test_real.py", "pass")
        res = self.run_runner("--by", "file", "--include", "tests/test_*.py")
        self.assertEqual(1, res.returncode, res.stdout + res.stderr)
        self.assertEqual([
            "UNIT tests/test_five.py Ns RED tests=n/a fail=1 -- exit 5 without a readable test summary",
            "UNIT tests/test_real.py Ns GREEN tests=1 fail=0",
            "UNIT-SUMMARY 1/2 Ns RED",
        ], strip_secs(res.stdout.strip().splitlines()))

    def test_script_mode_without_a_summary_is_n_a_and_the_exit_code_rules(self):
        write(self.root, "tests/test_ok.py", "print('case 1 ok')\n")
        write(self.root, "tests/test_bad.py", "import sys\nprint('case 2 broken')\nsys.exit(3)\n")
        path = os.path.join(self.root, "counts.jsonl")
        res = self.run_runner("--by", "file", "--run", "script", "--include", "tests/test_*.py",
                              "--jsonl", path)
        self.assertEqual(1, res.returncode, res.stdout + res.stderr)
        self.assertEqual([
            "UNIT tests/test_bad.py Ns RED tests=n/a fail=1 -- case 2 broken",
            "UNIT tests/test_ok.py Ns GREEN tests=n/a fail=0",
            "UNIT-SUMMARY 1/2 Ns RED",
        ], strip_secs(res.stdout.strip().splitlines()))
        with open(path, encoding="utf-8") as fh:
            rows = list(events.read_jsonl(fh))
        self.assertEqual([None, None], [r["data"]["tests"] for r in rows])


from pipeline import unit_runner  # noqa: E402 -- the module under test, in-process


class TestTailKeepsFailures(unittest.TestCase):
    """W10 kit finding K2: the cut of a RED unit's output lost the FAIL and
    `not ok` lines above the last lines; they stay, the rest is the tail."""

    def test_failure_lines_above_the_tail_survive(self):
        lines = ["FAIL: test_a (m.T)", "not ok 3 - b"] + ["noise %d" % i for i in range(100)]
        kept = unit_runner.keep_failures(lines, 5)
        self.assertEqual(["FAIL: test_a (m.T)", "not ok 3 - b"] + lines[-5:], kept)

    def test_the_failure_head_is_capped(self):
        # Review Zb R2 M4: 5000 `not ok` lines went into the stream whole.
        lines = ["not ok %d" % i for i in range(5000)] + ["tail"]
        kept = unit_runner.keep_failures(lines, 1)
        self.assertEqual(unit_runner.FAILURE_HEAD_MAX + 2, len(kept))
        self.assertIn("%d more failure lines" % (5000 - unit_runner.FAILURE_HEAD_MAX), kept[-2])
        self.assertEqual("tail", kept[-1])

    def test_unit_logs_are_capped_and_never_collide(self):
        # Review Zb R2 M4: no size cap; `a/b` and `a_b` wrote one file.
        with tempfile.TemporaryDirectory() as tmp:
            big = "x" * (unit_runner.UNIT_LOG_MAX_B + 100) + "END"
            unit_runner._write_unit_logs(tmp, [{"unit": "a/b", "output": big},
                                               {"unit": "a_b", "output": "two"}])
            names = sorted(os.listdir(tmp))
            self.assertEqual(2, len(names), names)
            with open(os.path.join(tmp, "a_b.log"), encoding="utf-8") as fh:
                first = fh.read()
            self.assertLessEqual(len(first), unit_runner.UNIT_LOG_MAX_B + 200)
            self.assertTrue(first.endswith("END"))

    def test_a_short_output_is_kept_whole(self):
        lines = ["a", "FAIL: x", "b"]
        self.assertEqual(lines, unit_runner.keep_failures(lines, 30))


# --- the diff selection (#1605) -------------------------------------------------
# A station with `"select": "imports"` runs only the test files whose hull --
# imports, transitively, plus the repository paths their text names -- reaches
# a changed file; its `guards` always run; a changed file no hull reaches adds
# nothing, unless it cannot be read or an unresolved import may name it (#1618);
# a data file selects the tests that name its deepest named ancestor directory.
# The cases build a small attrappe repo.

TEST = "import unittest\n{head}\n\nclass T(unittest.TestCase):\n    def test_0(self):\n        pass\n"

# the attrappe: scripts/ on sys.path (as the satellites put it), a support
# package, a test that reads a data file by its path, a tree scanner (guard)
TREE = {
    "scripts/a.py": "A = 1\n",
    "scripts/b.py": "B = 2\n",
    "scripts/run.sh": "echo run\n",
    "lab/data.json": "{}\n",
    "docs/x.md": "# x\n",
    "tests/__init__.py": "",
    "tests/support/__init__.py": "",
    "tests/support/helper.py": "from scripts import b\n",
    "tests/kit/__init__.py": "",
    "tests/kit/test_a.py": TEST.format(
        head="import os, sys\nsys.path.insert(0, os.path.join(os.path.dirname(__file__), '..', '..', "
             "'scripts'))\nimport a"),
    "tests/kit/test_b.py": TEST.format(head="from tests.support import helper"),
    "tests/kit/test_c.py": TEST.format(
        head="import os\nROOT = os.path.dirname(os.path.dirname(os.path.dirname(__file__)))\n"
             "DATA = os.path.join(ROOT, 'lab', 'data.json')"),
    "tests/kit/test_guard.py": TEST.format(head="import os"),
}
ALL = ["tests/kit/test_a.py", "tests/kit/test_b.py", "tests/kit/test_c.py",
       "tests/kit/test_guard.py"]


class Attrappe(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = self._tmp.name
        for rel, text in TREE.items():
            write(self.root, rel, text)

    def tearDown(self):
        self._tmp.cleanup()

    def runner(self, *args):
        try:
            return subprocess.run(
                [sys.executable, RUNNER, "--root", self.root, "--include", "tests/*/test_*.py",
                 "--select", "imports", "--guard", "tests/kit/test_guard.py"] + list(args),
                capture_output=True, text=True, timeout=4 * kit_time.HANG)
        except subprocess.TimeoutExpired as exc:
            raise kit_time.Hang("HANG: unit_runner %s" % " ".join(args)) from exc

    def listed(self, *changed, extra=()):
        res = self.runner("--list", *["--changed=%s" % c for c in changed], *extra)
        lines = res.stdout.splitlines()
        return [l.split(" ", 1)[1] for l in lines if l.startswith("UNIT ")], lines, res


class Select(Attrappe):
    def test_a_diff_at_a_module_runs_exactly_its_tests_plus_the_guards(self):
        got, _, _ = self.listed("scripts/a.py")
        self.assertEqual(["tests/kit/test_a.py", "tests/kit/test_guard.py"], got)
        # transitively through tests.support into scripts/
        got, _, _ = self.listed("scripts/b.py")
        self.assertEqual(["tests/kit/test_b.py", "tests/kit/test_guard.py"], got)
        got, _, _ = self.listed("tests/support/helper.py")
        self.assertEqual(["tests/kit/test_b.py", "tests/kit/test_guard.py"], got)

    def test_a_path_the_test_text_names_is_in_its_hull(self):
        got, _, _ = self.listed("lab/data.json")
        self.assertEqual(["tests/kit/test_c.py", "tests/kit/test_guard.py"], got)

    def test_a_changed_test_file_runs_itself(self):
        got, _, _ = self.listed("tests/kit/test_c.py")
        self.assertEqual(["tests/kit/test_c.py", "tests/kit/test_guard.py"], got)

    def test_a_file_no_hull_reaches_selects_nothing_of_its_own(self):
        # #1618 (OR-w1.reichweite.1): a readable file no test reaches adds no
        # test; its neighbours in the diff and the guards still run
        got, lines, _ = self.listed("scripts/a.py", "scripts/run.sh")
        self.assertEqual(["tests/kit/test_a.py", "tests/kit/test_guard.py"], got, lines[-1:])
        self.assertNotIn("all run", lines[-1])
        self.assertIn("imports reach 1 of 2 changed files", lines[-1])

    def test_a_data_file_selects_the_tests_naming_its_deepest_named_directory(self):
        # Review #1618: the test builds the path below `fixtures/set` from a
        # variable; the directory holds Python, so the hull keeps it out of its
        # data directories. A diff at a data file there selects the tests that
        # name `fixtures/set`, not the ones naming only `fixtures`, not every file
        write(self.root, "tests/kit/fixtures/set/build.py", "B = 1\n")
        write(self.root, "tests/kit/fixtures/set/x.json", "{}\n")
        write(self.root, "tests/kit/test_f.py", TEST.format(
            head="import os\nSET = os.path.join(os.path.dirname(__file__), 'fixtures', 'set')"))
        write(self.root, "tests/kit/test_g.py", TEST.format(
            head="import os\nFIX = os.path.join(os.path.dirname(__file__), 'fixtures')"))
        got, lines, _ = self.listed("tests/kit/fixtures/set/x.json")
        self.assertEqual(["tests/kit/test_f.py", "tests/kit/test_guard.py"], got, lines[-1:])
        self.assertNotIn("all run", lines[-1])

    def test_an_unreadable_file_runs_everything(self):
        path = os.path.join(self.root, "scripts/locked.py")
        write(self.root, "scripts/locked.py", "L = 1\n")
        os.chmod(path, 0)
        if os.access(path, os.R_OK):
            self.skipTest("root reads every file")
        got, lines, _ = self.listed("scripts/locked.py")
        self.assertEqual(ALL, got)
        self.assertIn("scripts/locked.py cannot be read (all run)", lines[-1])

    def test_a_module_an_unresolved_import_may_name_runs_everything(self):
        # test_h imports `hidden` from a sys.path entry the selection cannot
        # see: a changed hidden.py may be what it imports, so every file runs
        write(self.root, "lab/deep/hidden.py", "H = 1\n")
        write(self.root, "tests/kit/test_h.py", TEST.format(
            head="import os, sys\nsys.path.insert(0, os.environ['HIDDEN_DIR'])\nimport hidden"))
        got, lines, _ = self.listed("lab/deep/hidden.py")
        self.assertEqual(sorted(ALL + ["tests/kit/test_h.py"]), sorted(got), lines[-1:])
        self.assertIn("lab/deep/hidden.py may be an unresolved import (all run)", lines[-1])

    def test_a_module_reached_through_a_named_script_selects_that_test_too(self):
        # test_sh reaches scripts/x.py only through the shell script it names,
        # test_imp imports it: a diff at x.py must select both (Review pywahl)
        write(self.root, "scripts/x.py", "X = 1\n")
        write(self.root, "scripts/go.sh", '#!/bin/sh\nexec python3 "$ROOT/scripts/x.py" "$@"\n')
        write(self.root, "tests/kit/test_imp.py", TEST.format(
            head="import os, sys\nsys.path.insert(0, os.path.join(os.path.dirname(__file__), "
                 "'..', '..', 'scripts'))\nimport x"))
        write(self.root, "tests/kit/test_sh.py", TEST.format(
            head="import subprocess\nRUN = ['sh', 'scripts/go.sh']"))
        got, lines, _ = self.listed("scripts/x.py")
        self.assertEqual(["tests/kit/test_guard.py", "tests/kit/test_imp.py",
                          "tests/kit/test_sh.py"], sorted(got), lines[-1:])

    def test_a_script_without_suffix_is_followed_by_its_shebang(self):
        # an executable without a suffix (a `#!` line) runs what it names, so the
        # hull follows it like go.sh (Delta-Check blattwahl)
        write(self.root, "scripts/x.py", "X = 1\n")
        write(self.root, "scripts/go", '#!/bin/sh\nexec python3 "$ROOT/scripts/x.py" "$@"\n')
        write(self.root, "tests/kit/test_sh.py", TEST.format(
            head="import subprocess\nRUN = ['sh', 'scripts/go']"))
        got, lines, _ = self.listed("scripts/x.py")
        self.assertEqual(["tests/kit/test_guard.py", "tests/kit/test_sh.py"], sorted(got), lines[-1:])

    def test_a_data_file_is_a_leaf(self):
        # a data file a test names selects that test only when it is itself in
        # the diff; what the data file names does not widen the hull (Befund #1605)
        write(self.root, "conf/run.json", '{"run": "scripts/b.py", "also": "scripts/a.py"}\n')
        write(self.root, "tests/kit/test_d.py", TEST.format(
            head="import os\nCONF = os.path.join('conf', 'run.json')"))
        got, lines, _ = self.listed("scripts/b.py")
        self.assertEqual(["tests/kit/test_b.py", "tests/kit/test_guard.py"], got, lines[-1:])
        got, lines, _ = self.listed("conf/run.json")
        self.assertEqual(["tests/kit/test_d.py", "tests/kit/test_guard.py"], got, lines[-1:])

    def test_a_deleted_module_counts_as_unknown(self):
        os.remove(os.path.join(self.root, "scripts/b.py"))
        got, _, _ = self.listed("scripts/b.py")
        # still imported by helper.py: the name resolves to the deleted path
        self.assertEqual(["tests/kit/test_b.py", "tests/kit/test_guard.py"], got)
        got, _, _ = self.listed("scripts/gone.py")
        self.assertEqual(ALL, got)

    def test_documentation_alone_runs_only_the_guards(self):
        got, _, _ = self.listed("docs/x.md")
        self.assertEqual(["tests/kit/test_guard.py"], got)

    def test_select_all_runs_everything_and_says_why(self):
        got, lines, _ = self.listed(extra=["--select-all", "release: every file"])
        self.assertEqual(ALL, got)
        self.assertIn("release: every file", lines[-1])

    def test_the_summary_names_k_of_n_files_and_the_reason(self):
        res = self.runner("--changed=scripts/a.py")
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        last = res.stdout.strip().splitlines()[-1]
        self.assertTrue(last.startswith("UNIT-SUMMARY 2/2 "), last)
        self.assertIn("selected 2 of 4 files", last)
        self.assertIn("1 guard", last)

    def test_nothing_selected_is_green_and_says_so(self):
        res = subprocess.run(
            [sys.executable, RUNNER, "--root", self.root, "--include", "tests/*/test_*.py",
             "--select", "imports", "--changed=docs/x.md"],
            capture_output=True, text=True, timeout=4 * kit_time.HANG)
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertIn("selected 0 of 4 files", res.stdout)

    def test_dir_units_are_selected_by_their_files(self):
        res = subprocess.run(
            [sys.executable, RUNNER, "--root", self.root, "--include", "tests/*/test_*.py",
             "--by", "dir", "--list", "--select", "imports", "--changed=scripts/a.py"],
            capture_output=True, text=True, timeout=4 * kit_time.HANG)
        self.assertIn("UNIT tests/kit", res.stdout.splitlines())


def _replay_tree(root, case):
    for rel, text in case["tree"].items():
        write(root, rel, text)
    for i in range(case["fillers"]):
        write(root, "tests/filler/test_%d.py" % i, "")


class Replay(unittest.TestCase):
    """Three real diffs of a satellite, neutralised (every path component mapped
    one-to-one onto a neutral name): the skeleton of every file on the hull of
    the then red test files and the selected ones (their import lines and the
    paths they name), the diff, the red files."""

    def test_every_file_that_was_red_is_selected(self):
        doc = json.loads(REPLAY.read_text(encoding="utf-8"))
        self.assertEqual({"case_a", "case_b", "case_c"}, {c["name"] for c in doc["cases"]})
        for case in doc["cases"]:
            with self.subTest(case=case["name"]), tempfile.TemporaryDirectory() as root:
                _replay_tree(root, case)
                tests = unit_runner.find_files(root, case["include"], case.get("exclude", []))
                picked, reason = unit_runner.select_files(
                    root, tests, case["diff"], case.get("guards", []))
                self.assertEqual(sorted(case["selected"]), sorted(picked), reason)
                for red in case["red"]:
                    self.assertIn(red, picked, reason)
                self.assertEqual(case["tests"], len(tests))
                self.assertLess(len(picked), len(tests), reason)
                self.assertNotIn("all run", reason)
                guards = unit_runner.find_files(root, case.get("guards", []))
                self.assertLessEqual(set(guards), set(picked))
                if "data_only" in case:
                    # Review #1618: a diff only at the data file selects the
                    # tests that name its directory, nothing else, not all
                    only = case["data_only"]
                    picked, reason = unit_runner.select_files(root, tests, only["diff"])
                    self.assertEqual(sorted(only["selected"]), sorted(picked), reason)
                    self.assertNotIn("all run", reason)


# --- the register --------------------------------------------------------------

def _station(**extra):
    st = {"name": "unit", "scope": "all", "stage": ["strand", "integration", "release"],
          "cargo": 0, "inputs": ["scripts/**", "tests/**"], "after": [], "timeout_min": 5,
          "cmds": [{"argv": ["{python}", "{pipeline}/unit_runner.py", "--root", "{root}",
                             "--include", "tests/*/test_*.py"], "cwd": "{root}"}],
          "parallel": {"by": "file", "workers": 2}}
    st.update(extra)
    return st


def _write_register(root, *stations):
    write(root, "pipeline/stations.json", json.dumps(
        {"schema": "meclaw.pipeline.stations/1", "repo": "coding",
         "stations": list(stations)}) + "\n")


class RegisterSelect(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = self._tmp.name

    def tearDown(self):
        self._tmp.cleanup()

    def argv(self, mode, files):
        plan = register.build_plan(self.root, mode, None, files=files)
        return plan["stations"][0]["cmds"][0]["argv"]

    def test_resolve_hands_the_diff_of_the_stations_inputs_to_a_select_station(self):
        _write_register(self.root, _station(select="imports", guards=["tests/kit/test_g*.py"]))
        argv = self.argv("strand", ["docs/a.md", "scripts/a.py", "tests/kit/test_x.py"])
        tail = argv[argv.index("tests/*/test_*.py") + 1:]
        self.assertEqual(["--select=imports", "--changed=scripts/a.py",
                          "--changed=tests/kit/test_x.py", "--guard=tests/kit/test_g*.py"], tail)

    def test_release_and_ci_run_every_file(self):
        _write_register(self.root, _station(select="imports"))
        for mode in ("release", "ci"):
            argv = self.argv(mode, ["scripts/a.py"])
            self.assertIn("--select=imports", argv)
            self.assertFalse([a for a in argv if a.startswith("--changed")], mode)
            self.assertTrue([a for a in argv if a.startswith("--select-all=%s" % mode)], argv)

    def test_a_station_without_select_keeps_its_argv(self):
        _write_register(self.root, _station())
        argv = self.argv("strand", ["scripts/a.py"])
        self.assertEqual("tests/*/test_*.py", argv[-1])

    def test_the_register_refuses_a_bad_select(self):
        for bad in (_station(select="names"), _station(select="imports", guards="tests/x.py"),
                    _station(select="imports", cmds=[{"argv": ["{python}", "-c", "1"]}])):
            _write_register(self.root, bad)
            with self.assertRaisesRegex(register.RegisterError, r"select|guards"):
                register.load_register(self.root)

    def test_the_docstring_names_no_switch_that_does_not_exist(self):
        for path in (REGISTER_PY, pathlib.Path(RUNNER)):
            self.assertFalse("--pair" in path.read_text(encoding="utf-8"), path.name)


# --- the station file's switches for a lab station (d82 satkit, #1695) ------------

LAB_TREE = dict(TREE, **{
    "tests/lab_x/_setup.py": "import os\n",
    "tests/lab_x/test_x.py": TEST.format(head="import _setup\nfrom tests.support import helper"),
    "tests/lab_y/test_y.py": TEST.format(
        head="import os, sys\nsys.path.insert(0, os.path.join(os.path.dirname(__file__), '..', '..', "
             "'scripts'))\nimport a"),
})


def _lab_station(by="dir", **extra):
    shape = (["--by", "dir", "--top", "unit", "--include", "tests/lab_*"] if by == "dir" else
             ["--by", "module", "--include", "tests/lab_*/test_*.py"])
    st = _station(name="lab", inputs=["scripts/**", "tests/**"], cmds=[{"argv": [
        "env", "SOUL2ME_LAB_SLOTS={slots}", "{python}", "{pipeline}/unit_runner.py",
        "--root", "{root}"] + shape + ["--workers", "{workers}", "--slots", "{slots}",
                                       "--slot-env", "SOUL2ME_LAB_SLOT"], "cwd": "{root}"}],
        parallel={"by": by, "workers": 2, "slot_env": "SOUL2ME_LAB_SLOT"}, select="imports")
    st.update(extra)
    return st


class LabSelect(unittest.TestCase):
    """d82 satkit (#1695): the station file asks for the selection by imports for
    any unit-runner station -- a lab per directory or module too -- and for the
    reuse per unit with the repository's key command; the plan names both in one
    line, and a station whose selection reaches no unit does not run."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = self._tmp.name
        for rel, text in LAB_TREE.items():
            write(self.root, rel, text)

    def tearDown(self):
        self._tmp.cleanup()

    def plan(self, st, mode, files):
        _write_register(self.root, st)
        return register.build_plan(self.root, mode, None, files=files, slots=["0", "1"])

    def listed(self, cmd):
        proc = subprocess.run(cmd["argv"] + ["--list"], cwd=cmd["cwd"], capture_output=True,
                              text=True, timeout=4 * kit_time.HANG)
        return [l.split(" ", 1)[1] for l in proc.stdout.splitlines() if l.startswith("UNIT ")]

    def test_a_lab_station_selects_its_directories(self):
        plan = self.plan(_lab_station(), "strand", ["tests/support/helper.py"])
        lab = plan["stations"][0]
        self.assertTrue(lab["run"], plan)
        self.assertEqual(["tests/lab_x"], self.listed(lab["cmds"][0]))
        self.assertIn("lab: select imports -- selected 1 of 2 dirs", " ".join(plan["notes"]))
        # per module as well
        plan = self.plan(_lab_station(by="module"), "strand", ["scripts/a.py"])
        self.assertEqual(["tests/lab_y/test_y.py"], self.listed(plan["stations"][0]["cmds"][0]))
        self.assertIn("lab: select imports -- selected 1 of 2 files", " ".join(plan["notes"]))

    def test_a_station_without_a_reached_unit_does_not_run(self):
        plan = self.plan(_lab_station(), "strand", ["scripts/run.sh"])
        lab = plan["stations"][0]
        self.assertIs(False, lab["run"], plan)
        self.assertIn("select: no unit reached -- selected 0 of 2 dirs",
                      " ".join(plan["plan_reason"]["lab"]))
        self.assertIn("lab: not run -- selected 0 of 2 dirs", " ".join(plan["notes"]))
        self.assertEqual([], plan["critical_path"])
        self.assertNotIn("lab_slots", plan)
        # the full pass asks no selection: every unit runs
        plan = self.plan(_lab_station(), "release", ["scripts/run.sh"])
        self.assertTrue(plan["stations"][0]["run"], plan)
        self.assertEqual(["tests/lab_x", "tests/lab_y"], self.listed(plan["stations"][0]["cmds"][0]))

    def test_a_station_with_another_cmd_runs_without_a_reached_unit(self):
        # only a station whose every cmd is the runner drops out: another cmd
        # (a preparation, a check of its own) still runs
        st = _lab_station()
        st["cmds"] = st["cmds"] + [{"argv": ["{python}", "-c", "1"], "cwd": "{root}"}]
        plan = self.plan(st, "strand", ["scripts/run.sh"])
        self.assertIsNot(False, plan["stations"][0].get("run"), plan)
        self.assertNotIn("lab: not run", " ".join(plan["notes"]))

    def test_the_station_file_names_select_and_reuse(self):
        key = ["{python}", "{root}/scripts/unit_key.py", "lab"]
        plan = self.plan(_lab_station(reuse={"key": key}), "strand", ["tests/support/helper.py"])
        argv = plan["stations"][0]["cmds"][0]["argv"]
        given = [a for a in argv if a.startswith("--reuse-key=")]
        self.assertEqual(1, len(given), argv)
        # the store keeps the units of each station apart: the runner learns its name
        self.assertIn("--station=lab", argv)
        self.assertEqual([sys.executable, os.path.join(os.path.abspath(self.root),
                                                       "scripts/unit_key.py"), "lab"],
                         json.loads(given[0].split("=", 1)[1]))
        self.assertIn("reuse per unit, key: {python} {root}/scripts/unit_key.py lab",
                      " ".join(plan["notes"]))
        # the runner reads the switch: a key command that is no argv is a usage error
        cmd = plan["stations"][0]["cmds"][0]
        self.assertEqual(["tests/lab_x"], self.listed(cmd))
        bad = [a for a in cmd["argv"] if not a.startswith("--reuse-key=")] + ["--reuse-key=x"]
        proc = subprocess.run(bad + ["--list"], cwd=cmd["cwd"], capture_output=True, text=True,
                              timeout=4 * kit_time.HANG)
        self.assertEqual(2, proc.returncode, proc.stdout + proc.stderr)
        # the register refuses a reuse it cannot hand on
        for wrong in ({"key": "x"}, {"key": []}, {"key": ["{python}"], "age": 7}, {"cmd": ["x"]}):
            _write_register(self.root, _lab_station(reuse=wrong))
            with self.assertRaisesRegex(register.RegisterError, "reuse"):
                register.load_register(self.root)
        _write_register(self.root, _station(reuse={"key": ["x"]},
                                            cmds=[{"argv": ["{python}", "-c", "1"]}]))
        with self.assertRaisesRegex(register.RegisterError, "reuse"):
            register.load_register(self.root)

    def test_a_select_all_glob_reaches_every_unit(self):
        st = _lab_station(select_all_on=["tests/support/**", "sets/**"])
        plan = self.plan(st, "strand", ["tests/support/helper.py"])
        lab = plan["stations"][0]
        self.assertTrue(lab["run"], plan)
        self.assertEqual(["tests/lab_x", "tests/lab_y"], self.listed(lab["cmds"][0]))
        self.assertIn("lab: select imports -- selected 2 of 2 dirs: select_all_on:tests/support/**: "
                      "tests/support/helper.py", " ".join(plan["notes"]))
        # a path outside the station's inputs that hits the glob starts the station too
        plan = self.plan(st, "strand", ["sets/0.78.json"])
        self.assertEqual(["tests/lab_x", "tests/lab_y"], self.listed(plan["stations"][0]["cmds"][0]))
        self.assertIn("select_all_on:sets/**: sets/0.78.json", " ".join(plan["plan_reason"]["lab"]))
        # the rule lives in _select_args too: a row with changed paths that hit a glob
        row = dict(st, changed=["tests/support/helper.py"], reason=["glob:tests/**: x"])
        argv = register._select_args(row, st["cmds"][0]["argv"])
        self.assertIn("--select-all=select_all_on:tests/support/**: tests/support/helper.py", argv)
        self.assertFalse([a for a in argv if a.startswith("--changed=")], argv)
        # a path no glob hits selects as before
        plan = self.plan(st, "strand", ["scripts/a.py"])
        self.assertEqual(["tests/lab_y"], self.listed(plan["stations"][0]["cmds"][0]))
        # the register refuses a glob list it cannot read, and one without a selection
        for wrong in ("sets/**", [""], [1]):
            _write_register(self.root, _lab_station(select_all_on=wrong))
            with self.assertRaisesRegex(register.RegisterError, "select_all_on"):
                register.load_register(self.root)
        plain = _lab_station(select_all_on=["sets/**"])
        del plain["select"]
        _write_register(self.root, plain)
        with self.assertRaisesRegex(register.RegisterError, "select_all_on"):
            register.load_register(self.root)


# --- by_module_in: the heaviest directories run by module (d82 satkit, #1695) ---------

MOD_TREE = dict(LAB_TREE, **{
    "tests/lab_x/test_x2.py": TEST.format(head="import _setup"),
})

ARGV_KEY = '''import json, os, sys
with open(os.path.join(os.path.dirname(__file__), "keyargs.log"), "a") as fh:
    fh.write(json.dumps(sys.argv[1:]) + chr(10))
for unit in sys.argv[1:]:
    print(unit, "k")
'''


class ByModuleIn(unittest.TestCase):
    """d82 satkit (#1695): `parallel.by_module_in` names directories of
    a `by: dir` station that run by module; the register hands each as
    `--by-module-in=<dir>`, the other directories stay units by directory. A
    module unit is `<dir>/<module>.py`: selected, keyed and reused by itself."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = self._tmp.name
        for rel, text in MOD_TREE.items():
            write(self.root, rel, text)

    def tearDown(self):
        self._tmp.cleanup()

    def runner(self, *args, env=None):
        try:
            return subprocess.run(
                [sys.executable, RUNNER, "--root", self.root, "--by", "dir", "--top", "unit",
                 "--include", "tests/lab_*"] + list(args),
                capture_output=True, text=True, timeout=4 * kit_time.HANG,
                env=dict(os.environ, **(env or {})))
        except subprocess.TimeoutExpired as exc:
            raise kit_time.Hang("HANG: unit_runner %s" % " ".join(args)) from exc

    @staticmethod
    def units(res):
        return [l.split(" ", 1)[1] for l in res.stdout.splitlines() if l.startswith("UNIT ")]

    def test_a_dir_named_by_module_in_runs_by_module(self):
        res = self.runner("--list", "--by-module-in", "tests/lab_x")
        self.assertEqual(["tests/lab_x/test_x.py", "tests/lab_x/test_x2.py", "tests/lab_y"],
                         self.units(res), res.stdout + res.stderr)
        # each module runs alone, from its own directory as the dir unit did
        res = self.runner("--by-module-in", "tests/lab_x", "--workers", "2")
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        lines = [l.split(" -- ")[0] for l in strip_secs(res.stdout.splitlines())]
        for unit in ("tests/lab_x/test_x.py", "tests/lab_x/test_x2.py", "tests/lab_y"):
            self.assertIn("UNIT %s Ns GREEN tests=1 fail=0" % unit, lines)
        # without the switch the directory stays one unit
        self.assertEqual(["tests/lab_x", "tests/lab_y"], self.units(self.runner("--list")))
        # the module form of a dir station over files (top root) splits the same way
        res = subprocess.run(
            [sys.executable, RUNNER, "--root", self.root, "--by", "dir", "--include",
             "tests/*/test_*.py", "--by-module-in", "tests/kit", "--list"],
            capture_output=True, text=True, timeout=4 * kit_time.HANG)
        self.assertEqual(["tests/kit/test_a.py", "tests/kit/test_b.py", "tests/kit/test_c.py",
                          "tests/kit/test_guard.py", "tests/lab_x", "tests/lab_y"],
                         self.units(res), res.stdout + res.stderr)
        # only a dir station splits its dirs
        res = subprocess.run(
            [sys.executable, RUNNER, "--root", self.root, "--by", "file", "--include",
             "tests/*/test_*.py", "--by-module-in", "tests/kit", "--list"],
            capture_output=True, text=True, timeout=4 * kit_time.HANG)
        self.assertEqual(2, res.returncode, res.stdout + res.stderr)
        # the register hands the switch on and refuses one it cannot read
        st = _lab_station(parallel={"by": "dir", "workers": 2, "slot_env": "SOUL2ME_LAB_SLOT",
                                    "by_module_in": ["tests/lab_x"]})
        _write_register(self.root, st)
        plan = register.build_plan(self.root, "release", None, files=["scripts/a.py"],
                                   slots=["0", "1"])
        argv = plan["stations"][0]["cmds"][0]["argv"]
        self.assertIn("--by-module-in=tests/lab_x", argv)
        proc = subprocess.run(argv + ["--list"], cwd=self.root, capture_output=True, text=True,
                              timeout=4 * kit_time.HANG)
        self.assertEqual(["tests/lab_x/test_x.py", "tests/lab_x/test_x2.py", "tests/lab_y"],
                         self.units(proc), proc.stdout + proc.stderr)
        for par in ({"by": "dir", "by_module_in": "tests/lab_x"},
                    {"by": "dir", "by_module_in": [""]},
                    {"by": "module", "by_module_in": ["tests/lab_x"]}):
            _write_register(self.root, _lab_station(parallel=par))
            with self.assertRaisesRegex(register.RegisterError, "by_module_in"):
                register.load_register(self.root)

    def test_a_dir_with_test_subpackages_is_refused_by_module(self):
        # discover on the directory ran the tests of its subpackages; the
        # modules directly in it would not -- the runner refuses, never drops them
        write(self.root, "tests/lab_x/sub/__init__.py", "")
        write(self.root, "tests/lab_x/sub/test_s.py", TEST.format(head=""))
        res = self.runner("--list", "--by-module-in", "tests/lab_x")
        self.assertEqual(2, res.returncode, res.stdout + res.stderr)
        self.assertIn("tests/lab_x/sub", res.stderr)
        self.assertIn("subpackage", res.stderr)
        with self.assertRaisesRegex(ValueError, "subpackage"):
            unit_runner.units(self.root, "dir", ["tests/lab_*"], top="unit",
                              by_module_in=["tests/lab_x"])
        # without the switch the directory stays one unit, its subpackage with it
        self.assertEqual(["tests/lab_x", "tests/lab_y"], self.units(self.runner("--list")))

    def test_a_module_unit_is_selected_and_reused_by_itself(self):
        # the support package reaches test_x only, not its neighbour test_x2
        res = self.runner("--list", "--by-module-in", "tests/lab_x", "--select", "imports",
                          "--changed=tests/support/helper.py")
        self.assertEqual(["tests/lab_x/test_x.py"], self.units(res), res.stdout + res.stderr)
        self.assertIn("selected 1 of 3 units", res.stdout)
        # a helper of the directory reaches its modules, as it reached the directory
        res = self.runner("--list", "--by-module-in", "tests/lab_x", "--select", "imports",
                          "--changed=tests/lab_x/_setup.py")
        self.assertEqual(["tests/lab_x/test_x.py", "tests/lab_x/test_x2.py"], self.units(res))
        # the key command gets the module units as <dir>/<module>.py; equal keys serve
        write(self.root, "scripts/argv_key.py", ARGV_KEY)
        key = "--reuse-key=" + json.dumps([sys.executable,
                                           os.path.join(self.root, "scripts/argv_key.py")])
        env = {"MECLAW_PIPELINE_DB": os.path.join(self.root, "state", "pipeline.db")}
        for _ in range(2):
            res = self.runner("--by-module-in", "tests/lab_x", "--station", "lab", key, env=env)
            self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        with open(os.path.join(self.root, "scripts", "keyargs.log"), encoding="utf-8") as fh:
            self.assertEqual(["tests/lab_x/test_x.py", "tests/lab_x/test_x2.py", "tests/lab_y"],
                             json.loads(fh.readline()))
        lines = [l.split(" -- ")[0] for l in strip_secs(res.stdout.splitlines())]
        self.assertIn("UNIT tests/lab_x/test_x.py Ns CACHED tests=1 fail=0", lines)
        self.assertIn("UNIT tests/lab_x/test_x2.py Ns CACHED tests=1 fail=0", lines)
        self.assertEqual({"ran": 0, "cached": 3}, {k: v for k, v in
                         unit_runner.reuse_counts(res.stdout).items() if k != "saved_s"})


KEY_SCRIPT = '''import hashlib, sys
for unit in sys.argv[1:]:
    with open(unit, "rb") as fh:
        print(unit, hashlib.sha256(fh.read()).hexdigest())
'''

# a unit that leaves a mark each time it runs: a CACHED unit leaves none
MARK = "open(os.path.join(os.path.dirname(__file__), 'ran.log'), 'a').write(__name__ + chr(10))"


class ReuseBase(Runner):
    """d82 satkit (#1695): the runner asks the kit's store before each
    unit (its own table `unit_reuse`, created here, never by cache.py): an equal
    key, GREEN, at most seven days old -- the unit is CACHED and does not run.
    Only GREEN is stored; `--full` asks no store; the station's numbers stand in
    one `UNIT-REUSE` line and in the jsonl."""

    def setUp(self):
        super().setUp()
        self.db = os.path.join(self.root, "state", "pipeline.db")
        write(self.root, "scripts/unit_key.py", KEY_SCRIPT)
        case(self.root, "tests/test_a.py", MARK)
        case(self.root, "tests/test_b.py", MARK)

    def reuse(self, *extra):
        key = json.dumps([sys.executable, os.path.join(self.root, "scripts/unit_key.py")])
        return self.run_runner("--by", "file", "--include", "tests/test_*.py",
                               "--station", "lab", "--run-id", "r-%d" % len(self.marks()),
                               "--reuse-key=" + key, *extra,
                               env={"MECLAW_PIPELINE_DB": self.db})

    def marks(self):
        path = os.path.join(self.root, "tests", "ran.log")
        if not os.path.exists(path):
            return []
        with open(path, encoding="utf-8") as fh:
            return fh.read().split()

    def rows(self):
        db = unit_runner.reuse_open(self.db)
        try:
            return [dict(r) for r in db.execute(
                "SELECT station, unit, verdict FROM unit_reuse ORDER BY unit")]
        finally:
            db.close()


class Reuse(ReuseBase):
    """The runner's own side of the reuse per unit (a run by hand)."""

    def test_a_unit_with_an_equal_key_is_served_from_the_store(self):
        res = self.reuse()
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual(["tests.test_a", "tests.test_b"], sorted(self.marks()))
        res = self.reuse()
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual(2, len(self.marks()), "a CACHED unit ran")
        lines = [l.split(" -- ")[0] for l in strip_secs(res.stdout.splitlines())]
        self.assertIn("UNIT tests/test_a.py Ns CACHED tests=1 fail=0", lines)
        self.assertIn("UNIT tests/test_b.py Ns CACHED tests=1 fail=0", lines)
        self.assertIn("UNIT-SUMMARY 2/2 Ns GREEN", lines)
        # another key (the repository's command says so) runs the unit again
        case(self.root, "tests/test_b.py", MARK, "pass")
        res = self.reuse()
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual(["tests.test_a", "tests.test_b", "tests.test_b"], sorted(self.marks()))
        # a key command that fails serves nothing: every unit runs (fail-safe)
        res = self.run_runner("--by", "file", "--include", "tests/test_*.py", "--station", "lab",
                              "--reuse-key=" + json.dumps([sys.executable, "-c", "raise SystemExit(3)"]),
                              env={"MECLAW_PIPELINE_DB": self.db})
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual(5, len(self.marks()))
        self.assertIn("reuse: key command failed", res.stdout)

    def test_only_green_units_are_stored(self):
        case(self.root, "tests/test_b.py", MARK + "; self.assertEqual(1, 2)")
        for _ in range(2):
            res = self.reuse()
            self.assertEqual(1, res.returncode, res.stdout + res.stderr)
        # the RED unit ran both times, the GREEN one once
        self.assertEqual(["tests.test_a", "tests.test_b", "tests.test_b"], sorted(self.marks()))
        self.assertEqual([{"station": "lab", "unit": "tests/test_a.py", "verdict": "GREEN"}],
                         self.rows())
        db = unit_runner.reuse_open(self.db)
        try:
            with self.assertRaisesRegex(ValueError, "only .*GREEN.* are stored"):
                unit_runner.reuse_record(db, "meclaw", "lab", {"tests/test_b.py": "k"},
                                         [{"unit": "tests/test_b.py", "verdict": "GREEN",
                                           "secs": 1.0, "tests": 1}], "r", verdicts=("RED",))
        finally:
            db.close()

    def test_full_asks_no_store(self):
        self.assertEqual(0, self.reuse().returncode)
        res = self.reuse("--full")
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual(4, len(self.marks()), "--full served a unit from the store")
        self.assertNotIn("CACHED", res.stdout)
        self.assertIn("UNIT-REUSE ran=2 cached=0 saved=0.0s -- full: the store is not asked",
                      res.stdout)

    def test_the_receipt_counts_ran_cached_and_saved_seconds(self):
        jsonl = os.path.join(self.root, "out.jsonl")
        self.assertEqual(0, self.reuse().returncode)
        first = {r["unit"]: r["secs"] for r in self._stored()}
        case(self.root, "tests/test_b.py", MARK, "pass")
        res = self.reuse("--jsonl", jsonl)
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        counts = unit_runner.reuse_counts(res.stdout)
        self.assertEqual({"ran": 1, "cached": 1, "saved_s": round(first["tests/test_a.py"], 1)},
                         counts)
        with open(jsonl, encoding="utf-8") as fh:
            rows = [json.loads(l)["data"] for l in fh]
        cached = [r for r in rows if r["verdict"] == "CACHED"]
        self.assertEqual(["tests/test_a.py"], [r["part"] for r in cached])
        self.assertEqual(first["tests/test_a.py"], cached[0]["saved_s"])
        for r in rows:
            events.validate("test_result", "note", r)
        self.assertIsNone(unit_runner.reuse_counts("UNIT-SUMMARY 1/1 0.1s GREEN"))

    def test_a_green_unit_of_another_repo_is_not_served(self):
        # the store is the machine's, shared by every repository: a GREEN unit
        # serves only the repository it ran in (as the kit's cache, cache.lookup)
        self.assertEqual(0, self.reuse().returncode)
        db = unit_runner.reuse_open(self.db)
        try:
            rows = [dict(r) for r in db.execute("SELECT * FROM unit_reuse ORDER BY unit")]
            # a tree without a register is the core's
            self.assertEqual({"meclaw"}, {r["repo"] for r in rows})
            keys = {r["unit"]: r["key"] for r in rows}
            with store.tx(db):
                db.execute("UPDATE unit_reuse SET repo='soul2me'")
            self.assertEqual({}, unit_runner.reuse_lookup(db, "meclaw", "lab", keys))
            self.assertEqual(sorted(keys),
                             sorted(unit_runner.reuse_lookup(db, "soul2me", "lab", keys)))
            for fn in (lambda: unit_runner.reuse_lookup(db, "", "lab", keys),
                       lambda: unit_runner.reuse_record(db, None, "lab", keys, [], "r")):
                with self.assertRaisesRegex(ValueError, "repo"):
                    fn()
        finally:
            db.close()
        res = self.reuse()
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual(4, len(self.marks()), "a GREEN unit of another repository was served")
        # --reuse-repo names the repository of a run by hand
        res = self.reuse("--reuse-repo", "soul2me")
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual(4, len(self.marks()), "the repository's own GREEN unit ran")

    def _stored(self):
        db = unit_runner.reuse_open(self.db)
        try:
            return [dict(r) for r in db.execute("SELECT unit, secs FROM unit_reuse")]
        finally:
            db.close()

    def test_an_entry_older_than_seven_days_is_not_served(self):
        now = store.now()
        at = store.parse_at(now)
        stamp = lambda d: (at - d).strftime("%Y-%m-%dT%H:%M:%SZ")  # noqa: E731
        db = unit_runner.reuse_open(self.db)
        try:
            green = lambda u: {"unit": u, "verdict": "GREEN", "secs": 2.0, "tests": 1}  # noqa: E731
            unit_runner.reuse_record(db, "meclaw", "lab", {"tests/test_a.py": "ka"}, [green("tests/test_a.py")],
                                     "old", at=stamp(datetime.timedelta(days=7, seconds=1)))
            unit_runner.reuse_record(db, "meclaw", "lab", {"tests/test_b.py": "kb"}, [green("tests/test_b.py")],
                                     "young", at=stamp(datetime.timedelta(days=7)))
            # an entry stamped after now (another machine's clock) is never served
            unit_runner.reuse_record(db, "meclaw", "lab", {"tests/test_c.py": "kc"},
                                     [green("tests/test_c.py")], "ahead",
                                     at=stamp(-datetime.timedelta(seconds=1)))
            keys = {"tests/test_a.py": "ka", "tests/test_b.py": "kb", "tests/test_c.py": "kc"}
            self.assertEqual(["tests/test_b.py"],
                             sorted(unit_runner.reuse_lookup(db, "meclaw", "lab", keys, now)))
            # another station, another key: no hit
            self.assertEqual({}, unit_runner.reuse_lookup(db, "meclaw", "unit", keys, now))
            self.assertEqual({}, unit_runner.reuse_lookup(db, "meclaw", "lab",
                                                          {"tests/test_b.py": "x"}, now))
            # the runner itself takes its time from the store: the old entry runs
            real = {"tests/test_a.py": None, "tests/test_b.py": None}
            proc = subprocess.run([sys.executable, os.path.join(self.root, "scripts/unit_key.py"),
                                   *real], cwd=self.root, capture_output=True, text=True,
                                  timeout=kit_time.HANG)
            real = dict(l.split(" ", 1) for l in proc.stdout.splitlines())
            unit_runner.reuse_record(db, "meclaw", "lab", real, [green("tests/test_a.py")], "old",
                                     at=stamp(datetime.timedelta(days=8)))
            unit_runner.reuse_record(db, "meclaw", "lab", real, [green("tests/test_b.py")], "young",
                                     at=stamp(datetime.timedelta(days=6)))
        finally:
            db.close()
        res = self.reuse()
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual(["tests.test_a"], self.marks())


class CoordinatorReuse(ReuseBase):
    """d82 satkit (#1695): the store is the coordinator's, not the
    lane's. The register asks the repository's key command in the tree of the
    run and the kit's store at plan time and hands the runner the units with an
    equal GREEN key (`--reuse-hits`); the runner touches no store of its lane,
    and after the run the coordinator stores the GREEN units from the station log."""

    def setUp(self):
        super().setUp()
        self.coord = os.path.join(self.root, "state", "coordinator.db")
        _write_register(self.root, _station(
            name="unit", inputs=["tests/**"], parallel=None,
            cmds=[{"argv": ["{python}", "{pipeline}/unit_runner.py", "--root", "{root}",
                            "--by", "file", "--include", "tests/test_*.py"], "cwd": "{root}"}],
            reuse={"key": ["{python}", "{root}/scripts/unit_key.py"]}))

    def lane_run(self, lane, run, full=False):
        plan = register.build_plan(self.root, "strand", None, files=["tests/test_a.py"],
                                   reuse_store=self.coord, full=full)
        argv = plan["stations"][0]["cmds"][0]["argv"] + ["--run-id", run]
        proc = subprocess.run(argv, cwd=self.root, capture_output=True, text=True,
                              timeout=4 * kit_time.HANG,
                              env=dict(os.environ, MECLAW_PIPELINE_DB=os.path.join(
                                  self.root, "state", "lane-%s.db" % lane)))
        return plan, proc

    def coordinator_rows(self):
        db = unit_runner.reuse_open(self.coord)
        try:
            return [dict(r) for r in db.execute(
                "SELECT station, unit, verdict, run FROM unit_reuse ORDER BY unit")]
        finally:
            db.close()

    def test_a_second_run_on_another_lane_is_served_from_the_store(self):
        plan, res = self.lane_run("a", "r1")
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual(["tests.test_a", "tests.test_b"], sorted(self.marks()))
        self.assertIn("unit: reuse per unit, key: {python} {root}/scripts/unit_key.py -- "
                      "0 of 2 units from the store", " ".join(plan["notes"]))
        # the lane's own store is never asked nor written
        self.assertFalse(os.path.exists(os.path.join(self.root, "state", "lane-a.db")))
        # the coordinator stores the GREEN units from the station log that comes back
        self.assertEqual(2, register.reuse_after(plan["stations"][0], res.stdout, "r1",
                                                 store_path=self.coord))
        self.assertEqual(["r1", "r1"], [r["run"] for r in self.coordinator_rows()])
        # a second run on another lane: served from the coordinator's store
        plan, res = self.lane_run("b", "r2")
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual(2, len(self.marks()), "a unit of the store ran again")
        self.assertIn("UNIT-REUSE ran=0 cached=2", res.stdout)
        self.assertIn("2 of 2 units from the store", " ".join(plan["notes"]))
        self.assertEqual(0, register.reuse_after(plan["stations"][0], res.stdout, "r2",
                                                 store_path=self.coord))
        # the lane checks the key itself: a unit whose tree differs on the lane runs
        plan, _ = self.lane_run("c", "r3-plan")
        case(self.root, "tests/test_b.py", MARK, "pass")
        argv = plan["stations"][0]["cmds"][0]["argv"]
        res = subprocess.run(argv, cwd=self.root, capture_output=True, text=True,
                             timeout=4 * kit_time.HANG)
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual(["tests.test_a", "tests.test_b", "tests.test_b"], sorted(self.marks()))
        # only GREEN comes back into the store; a RED unit never does
        case(self.root, "tests/test_b.py", MARK + "; self.assertEqual(1, 2)")
        plan, res = self.lane_run("d", "r4")
        self.assertEqual(1, res.returncode, res.stdout + res.stderr)
        self.assertEqual(0, register.reuse_after(plan["stations"][0], res.stdout, "r4",
                                                 store_path=self.coord))
        self.assertEqual(["r1", "r1"], [r["run"] for r in self.coordinator_rows()])

    def test_full_plans_ask_no_store(self):
        plan, res = self.lane_run("a", "r1")
        register.reuse_after(plan["stations"][0], res.stdout, "r1", store_path=self.coord)
        plan, res = self.lane_run("b", "r2", full=True)
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertIn("--full", plan["stations"][0]["cmds"][0]["argv"])
        self.assertEqual(4, len(self.marks()), "the full pass served a unit from the store")
        self.assertIn("reuse per unit, key: {python} {root}/scripts/unit_key.py -- full: "
                      "the store is not asked", " ".join(plan["notes"]))
        # its GREEN goes into the store all the same
        self.assertEqual(2, register.reuse_after(plan["stations"][0], res.stdout, "r2",
                                                 store_path=self.coord))

    def test_the_night_switch_asks_no_store(self):
        # the plan way -- MECLAW_SATELLITE_FULL=1 in the planner's
        # environment is the night's full pass: no store, every unit runs.
        plan, res = self.lane_run("a", "r1")
        register.reuse_after(plan["stations"][0], res.stdout, "r1", store_path=self.coord)
        plan = register.build_plan(self.root, "strand", None, files=["tests/test_a.py"],
                                   reuse_store=self.coord,
                                   environ={"MECLAW_SATELLITE_FULL": "1"})
        argv = plan["stations"][0]["cmds"][0]["argv"]
        self.assertIn("--full", argv)
        self.assertIn("--reuse-hits={}", argv)
        self.assertIn("full: the store is not asked", " ".join(plan["notes"]))
        res = subprocess.run(argv + ["--run-id", "r2"], cwd=self.root, capture_output=True,
                             text=True, timeout=4 * kit_time.HANG)
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual(4, len(self.marks()), "the night's pass served a unit from the store")

    def plan_notes(self, mode="strand", **kw):
        plan = register.build_plan(self.root, mode, None, files=["tests/test_a.py"],
                                   reuse_store=self.coord, **kw)
        return plan["stations"][0]["cmds"][0]["argv"], " ".join(plan["notes"])

    def test_the_coordinator_keeps_repositories_apart(self):
        plan, res = self.lane_run("a", "r1")
        self.assertIn("--reuse-repo=coding", plan["stations"][0]["cmds"][0]["argv"])
        self.assertEqual(2, register.reuse_after(plan["stations"][0], res.stdout, "r1",
                                                 store_path=self.coord))
        db = unit_runner.reuse_open(self.coord)
        try:
            self.assertEqual({"coding"}, {r["repo"] for r in db.execute(
                "SELECT repo FROM unit_reuse")})
        finally:
            db.close()
        # a station log without its repository is never stored (fail closed)
        bare = dict(plan["stations"][0], cmds=[
            dict(c, argv=[a for a in c["argv"] if not a.startswith("--reuse-repo=")])
            for c in plan["stations"][0]["cmds"]])
        self.assertEqual(0, register.reuse_after(bare, res.stdout, "r1b", store_path=self.coord))
        # the same tree and keys under another register word: no unit from the store
        path = os.path.join(self.root, "pipeline", "stations.json")
        with open(path, encoding="utf-8") as fh:
            doc = json.load(fh)
        doc["repo"] = "soul2me"
        write(self.root, "pipeline/stations.json", json.dumps(doc) + "\n")
        argv, notes = self.plan_notes()
        self.assertIn("--reuse-repo=soul2me", argv)
        self.assertIn("0 of 2 units from the store", notes)

    def test_release_and_ci_ask_no_store(self):
        # release and ci select nothing (every station, every unit) -- and serve
        # nothing from the store: a release proves its own run
        plan, res = self.lane_run("a", "r1")
        register.reuse_after(plan["stations"][0], res.stdout, "r1", store_path=self.coord)
        self.assertIn("2 of 2 units from the store", self.plan_notes()[1])
        for mode in ("release", "ci"):
            argv, notes = self.plan_notes(mode)
            self.assertIn("--full", argv)
            self.assertIn("--reuse-hits={}", argv)
            self.assertIn("%s: the store is not asked" % mode, notes)
            res = subprocess.run(argv + ["--run-id", "r-" + mode], cwd=self.root,
                                 capture_output=True, text=True, timeout=4 * kit_time.HANG)
            self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual(6, len(self.marks()), "a release or ci pass served a unit from the store")

    def test_the_runner_line_names_why_the_store_is_not_asked(self):
        # D82 close (#1712): the runner said "full" for release, ci and cache off
        for mode in ("release", "ci"):
            argv, _notes = self.plan_notes(mode)
            res = subprocess.run(argv + ["--run-id", "w-" + mode], cwd=self.root,
                                 capture_output=True, text=True, timeout=4 * kit_time.HANG)
            self.assertEqual(0, res.returncode, res.stdout + res.stderr)
            self.assertIn("-- %s: the store is not asked" % mode, res.stdout)

    def test_cache_off_asks_no_store(self):
        # `gate --cache off` reaches the satellite's planner as `cache=` (gate.parse
        # reads MECLAW_GATE_CACHE; the planner reads no cache variable itself)
        plan, res = self.lane_run("a", "r1")
        register.reuse_after(plan["stations"][0], res.stdout, "r1", store_path=self.coord)
        for kw in ({"cache": "off", "environ": {}},
                   {"cache": " off ", "environ": {"MECLAW_GATE_CACHE": "on"}}):
            argv, notes = self.plan_notes(**kw)
            self.assertIn("--full", argv, kw)
            self.assertIn("--reuse-hits={}", argv, kw)
            self.assertIn("cache off: the store is not asked", notes, kw)
        # on (or unset) still serves
        for kw in ({"cache": "on", "environ": {}}, {"environ": {}},
                   {"environ": {"MECLAW_GATE_CACHE": "off"}}):
            self.assertIn("2 of 2 units from the store", self.plan_notes(**kw)[1], kw)


if __name__ == "__main__":
    unittest.main()
