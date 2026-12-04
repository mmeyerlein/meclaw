#!/usr/bin/python3 -I
"""meclaw -- `pre`, the builder's pre-run before a strand gate.

WHY THIS EXISTS
===============
Thirty-six expensive red strand runs in five days (7.0 h of lane time), and
two of the five red passes of 2026-10-08 would have been red in seconds: a
pin a bump left behind and a test line that did not compile. Both are cheap
to find and expensive to find late. Verification belongs in the builder's own
loop, in front of the pipeline -- and as a duty with a stamp, because an
agent skips a step that leaves no trace.

TWO HALVES, <= 120 s together (p90)
===================================
LOCAL (this machine, no cargo, <= 15 s): every check of `scripts/precheck.py`
(the same functions the gate station `precheck` runs), the locks of
`scripts/pipeline/locks.py`, the dry version cascade (`cascade_dry.py`,
GH #1173), `hygiene.py check --local` where it exists,
`shellcheck` on touched `.sh`, and the merge's refusal `lifted_bans` as the
check `lifted-bans` (`merge.lifted_problem` over the worktree, GH #1199 R1.2;
`--lifted-check` runs it alone for `strand.sh report`). Beside it, the
gate's cheap stations (`gate_checks`, d82 prebreit): `claims` with the
gate's argv, export-selftest's script-roots case on a scripts/ diff, R8 and
R2b-R2d of the dry export audit over the diff's exported files when the gate
plans `export-audit`, and the meta tests of gate-selftest on a scripts/
diff (`gate_plan.SELFTEST_META`, one process per test module). Beside them a repo
with a register of its own (`pipeline/stations.json`) gets its guards: the
files its `pre_guards` names, each run from the repo root in the kit's Python,
width 4 under one deadline, at most PRE_GUARDS_MAX (`guards_check`); and
the one line of `pipeline.py tests longfirst --check` as a NOTE, never red
(`longfirst_check`). The local arms stay under two minutes (`budget_s`).
`--why` prints what the diff runs and what not, and why, and runs nothing.
Beside it, in
parallel, the unit tests of the
CHANGED `scripts/tests/test_*.py` modules (only those -- `test_gate_sh` and
`test_strand_sh` alone take minutes), through `selftest_shard.py` like
gate-selftest: side by side, at most 4 shards next to the live egon, a heavy
module split by TestCase class, RED unless every shard says OK (#1160).

LANE (the held lane, warm, <= 100 s), only for a Rust diff: the gate
station clippy's own argv (`lint_command`: `gate_plan.plan` asked, never a
copy of its switches) in the lane's clippy target -- a compile error or a
lint the gate would red in seconds (d82 prebreit: 7 of 24 red core runs were
lints `cargo check` let through) -- and the test
binaries of the changed test files with cargo targets `-p <crate> --test
<stem>`, never a bare filterset (`nextest run -E` alone builds every test
binary of the workspace). A harness (#1119) the diff names modules of runs
those modules only, each with its unit term (`gate_plan.test_file_unit`,
GH #1130): adding a test touches main.rs and the module, and the whole
harness ran -- misc_2 + misc_3 are 646 tests, 45 s of run on build03. With
main.rs in the diff that is narrower than the gate's rule 3 (main.rs is the
unit `<h>/main` there, the whole binary), so pre narrows only while main.rs
differs from the base in `mod` lines of the named modules alone -- a moved
`#[path]` helper, a `pub use`, a new main.rs or no base run the whole binary
(re-check RC-P1 I1). main.rs alone, a module main.rs does not fold or a
helper runs the whole binary too, and the whole binary wins over a module of
it. Without a lane the half is skipped with a NOTE and the stamp says
`lane_half: false`.

THE STAMP
=========
`<git-dir>/pipeline-pre.ok` = `{tree_hash, at, verdict, lane_half, reasons,
secs}` (`secs`: every check's seconds) and `pre.json` beside it (its `why`:
the selection, as `--why` prints it). `tree_hash` = sha256 over HEAD and the overlay
(every tracked change against HEAD, every untracked file that is not
ignored). `strand.sh gate` in mode strand from a strand worktree refuses
without a GREEN stamp of the same tree younger than 24 h.

LINES
=====
    PRE <check> <secs>s GREEN|RED|NOTE [reason]
    PRE-SUMMARY <tree_hash8> <green>/<total> <secs>s GREEN|RED
    WHY <check> RUN|SKIP <reason>          (--why only)

Every RED line names `path:line` (where the check has one) and the fix in
one sentence. Exit 0 GREEN, 1 RED, 2 usage.

STORE AND METRIC
================
A pre-run is a workpackage `mode: pre` in the W0 store (`store.py`, path
`$MECLAW_PIPELINE_DB`): one task per check with its `task_runs` row, and the
journal events of a pass (`pass_planned`, `run_dispatched`, `station_ended`
per check, `pass_ended`), so `pipeline receipt <run>` reads it like any other
pass. The metric `pipe_pre {repo, strand, verdict} secs` (V0 section 8) goes
through the W0 emitter (`metrics.py`: `url`, `line`, `post`); a failed push
is the event `metrics_failed`, without an emitter a NOTE says so. Neither
ever blocks a pre-run.
"""

import argparse
import concurrent.futures
import datetime
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse
import uuid

_HERE = os.path.dirname(os.path.abspath(__file__))
_SCRIPTS = os.path.dirname(_HERE)
if _SCRIPTS not in sys.path:
    sys.path.insert(0, _SCRIPTS)

from pipeline import cascade_dry, events, gitenv, locks, store  # noqa: E402
import precheck  # noqa: E402

REPO_ROOT = os.path.dirname(_SCRIPTS)
STAMP = "pipeline-pre.ok"
STAMP_TTL_S = 24 * 3600
RUST_CLASSES = frozenset({"rust_src", "rust_test", "crate_file", "workspace"})


# --- the tree ---------------------------------------------------------------

def _git(repo, *args, check=False):
    # `-C repo` names the tree; an inherited GIT_DIR would name another one
    # (re-check tb-s2 h2 m4: `git_dir` gave the caller's log directory).
    res = subprocess.run(["git", "-C", repo] + list(args),
                         capture_output=True, text=True, env=gitenv.without_repo_env(os.environ))
    if check and res.returncode != 0:
        raise RuntimeError("git %s: %s" % (" ".join(args), res.stderr.strip()))
    return res.stdout if res.returncode == 0 else ""


def overlay_paths(repo):
    """Tracked changes against HEAD (deletions included) plus untracked files."""
    paths = set(_git(repo, "diff", "--no-renames", "--name-only", "HEAD").split("\n"))
    paths |= set(_git(repo, "ls-files", "-o", "--exclude-standard").split("\n"))
    return sorted(p for p in paths if p)


def tree_hash(repo, head=None):
    """sha256 over HEAD (or `head`) and the overlay -- the tree a gate would see."""
    h = hashlib.sha256()
    head = head or _git(repo, "rev-parse", "HEAD").strip()
    h.update(("HEAD %s\n" % head).encode())
    for rel in overlay_paths(repo):
        path = os.path.join(repo, rel)
        if os.path.islink(path):
            digest = "link:" + os.readlink(path)
        elif os.path.isfile(path):
            with open(path, "rb") as fh:
                digest = hashlib.sha256(fh.read()).hexdigest()
        else:
            digest = "deleted"
        h.update(("%s %s\n" % (rel, digest)).encode())
    return h.hexdigest()


def diff_paths(repo, base):
    """What a strand gate reads: the diff against the merge base, dirty tree included."""
    paths = set()
    if base:
        paths |= set(_git(repo, "diff", "--no-renames", "--name-only", base).split("\n"))
    paths |= set(overlay_paths(repo))
    return sorted(p for p in paths if p)


# w1 fruehrot (#1607): the bound of the corpus check in `tree_deviation`
# (Regel 12; the check itself takes about a quarter of a second).
CORPUS_CHECK_TIMEOUT_S = 120


def strand_worktree(repo):
    """A strand worktree: a branch with a `/` in a linked worktree (W4,
    `strand.sh` `pre_applies`) -- where the pre stamp and the check `tree` apply."""
    branch = _git(repo, "symbolic-ref", "--short", "-q", "HEAD").strip()
    if not branch or "/" not in branch:
        return False
    gd = _git(repo, "rev-parse", "--git-dir").strip()
    common = _git(repo, "rev-parse", "--git-common-dir").strip()
    if not gd or not common:
        return False
    return (os.path.realpath(os.path.join(repo, gd))
            != os.path.realpath(os.path.join(repo, common)))


def _wave_dirs(repo):
    """The wave directories of the strand's branch: `turnaround.branch_wave`, and
    the branch prefix itself when that cannot say (no report there yet)."""
    from pipeline import turnaround
    branch = _git(repo, "symbolic-ref", "--short", "-q", "HEAD").strip()
    prefix = branch.split("/", 1)[0] if "/" in branch else None
    return {w for w in (turnaround.branch_wave(repo), prefix) if w}


def _stale_corpus(repo):
    """The seed corpus when it does not match its sources (`corpus-committed`'s
    check, `plan.CORPUS_TOOL --check`), else None; a tree without the tool has none."""
    from pipeline import lane, plan as plan_mod
    tool = os.path.join(repo, plan_mod.CORPUS_TOOL)
    if not os.path.isfile(tool):
        return None
    try:
        res = subprocess.run(lane.python_argv(tool, "--check"), cwd=repo, capture_output=True,
                             text=True, timeout=CORPUS_CHECK_TIMEOUT_S,
                             env=gitenv.without_repo_env(os.environ))
    except subprocess.TimeoutExpired:
        return "%s (its check did not end within %d s)" % (plan_mod.CORPUS, CORPUS_CHECK_TIMEOUT_S)
    return None if res.returncode == 0 else "%s (stale against its sources)" % plan_mod.CORPUS


def tree_deviation(repo):
    """w1 fruehrot (#1607): where a strand worktree differs from its commit -- the
    overlay (tracked changes, untracked files) without the wave's post-gate paths
    (`plans/<wave>/` `turnaround.POST_GATE` and `receipts/`), plus the seed corpus
    when it is stale. In d54s two strand gates ran 1 631 s and 1 431 s red on such
    a tree; the strand gate refuses it (`gate._tree_refusal`), pre grades it RED."""
    from pipeline import turnaround
    waves = _wave_dirs(repo)
    out = []
    for p in overlay_paths(repo):
        parts = p.split("/")
        if (len(parts) > 2 and parts[0] == "plans" and parts[1] in waves
                and (parts[2] == "receipts" or turnaround.post_gate(parts[2:]))):
            continue
        out.append(p)
    stale = _stale_corpus(repo)
    return out + ([stale] if stale else [])


def describe_deviation(paths, limit=8):
    """The paths of `tree_deviation` for one line: the first `limit` and a count."""
    more = len(paths) - limit
    return ", ".join(paths[:limit]) + (" and %d more" % more if more > 0 else "")


def tree_check(repo):
    """pre's check `tree` (w1 fruehrot, #1607): a strand worktree that differs from
    its commit is RED -- the strand gate would refuse it (`gate._tree_refusal`)."""
    if not strand_worktree(repo):
        return []
    t0 = time.monotonic()
    bad = tree_deviation(repo)
    why = ("the tree differs from its commit: %s -- commit or restore it; a strand gate "
           "grades a commit" % describe_deviation(bad)) if bad else ""
    return [Result("tree", time.monotonic() - t0, "RED" if bad else "GREEN", why)]


def git_dir(repo):
    d = _git(repo, "rev-parse", "--git-dir").strip()
    return d if os.path.isabs(d) else os.path.join(repo, d)


# --- the plan ---------------------------------------------------------------

_MOD_LINE = re.compile(r"(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;")


def main_rs_folds_only(repo, base, path, mods):
    """True when the harness `path` (a main.rs) differs from `base` in blank
    lines and `mod <m>;` lines of the modules `mods` alone -- the shape of
    "add a test". Anything else may change what every module of the harness
    sees (a `#[path]` helper, a `pub use`, an attribute), so the caller runs
    the whole binary: no base, a main.rs the base lacks, any other line
    (re-check RC-P1 I1)."""
    if not base or subprocess.run(
            ["git", "-C", repo, "cat-file", "-e", "%s:%s" % (base, path)],
            capture_output=True, env=gitenv.without_repo_env(os.environ)).returncode:
        return False
    in_hunk = False
    for line in _git(repo, "diff", "--no-renames", "-U0", base, "--", path).split("\n"):
        if line.startswith("@@"):
            in_hunk = True
            continue
        if not in_hunk or line[:1] not in ("+", "-") or not line[1:].strip():
            continue
        m = _MOD_LINE.fullmatch(line[1:].strip())
        if not m or m.group(1) not in mods:
            return False
    return True


def plan(paths, repo, base=None):
    """`{classes, crates, lane_half, unittests, test_targets, test_modules}` of
    a diff against `base` (the merge base; it proves a main.rs change a fold)."""
    import gate_plan
    classes = set(gate_plan.classify(paths))
    try:
        crates = sorted(gate_plan.crates_of(paths, repo))
    except gate_plan.GatePlanError:
        crates = []
    lane_half = bool(classes & RUST_CLASSES)
    lint, lint_error = [], ""
    if lane_half:
        try:
            lint = lint_command(paths, repo)
        except gate_plan.GatePlanError as exc:
            lint_error = str(exc)
    unittests = []
    if "gate_infra" in classes or any(p.startswith("scripts/") for p in paths):
        for p in paths:
            name = os.path.basename(p)
            if (p.startswith("scripts/tests/") and name.startswith("test_")
                    and p.endswith(".py") and p.count("/") == 2
                    and os.path.isfile(os.path.join(repo, p))):
                unittests.append("scripts.tests." + name[:-3])
    targets, whole, modules, mains = set(), set(), {}, {}
    for p in paths:
        parts = p.split("/")
        if not (parts[0] == "crates" and len(parts) in (4, 5) and parts[2] == "tests"
                and parts[-1].endswith(".rs")):
            continue
        if len(parts) == 4:
            if os.path.isfile(os.path.join(repo, p)):
                targets.add((parts[1], parts[3][:-3]))
                whole.add((parts[1], parts[3][:-3]))
            continue
        if parts[4] == "main.rs":
            # main.rs builds its harness; it runs whole only when the diff
            # names no module of it (a new test is main.rs + its module)
            targets.add((parts[1], parts[3]))
            mains[(parts[1], parts[3])] = p
            continue
        # a module of a harness (#1119): the unit rule 3 runs (GH #1130), a
        # file in a directory without main.rs is no binary of its own
        if not (os.path.isfile(os.path.join(repo, p))
                and os.path.isfile(os.path.join(repo, *parts[:4], "main.rs"))):
            continue
        crate, unit = gate_plan.test_file_unit(p, repo)
        harness, mod = unit.split("/", 1)
        targets.add((crate, harness))
        if mod == "main":
            whole.add((crate, harness))
        else:
            modules.setdefault((crate, harness), set()).add(mod)
    for t, mods in modules.items():
        if t in mains and not main_rs_folds_only(repo, base, mains[t], mods):
            whole.add(t)
    narrow = {"%s::%s" % t: sorted(m) for t, m in modules.items() if t not in whole}
    return {"classes": sorted(classes), "crates": crates, "lane_half": lane_half,
            "unittests": sorted(set(unittests)), "test_targets": sorted(targets),
            "test_modules": narrow, "lint": lint, "lint_error": lint_error}


def lint_command(paths, repo):
    """The argv of the gate station `clippy` for this diff in mode strand, from
    the gate's own plan: its selector, `--all-targets`, the test-hook feature
    and `-D warnings` live there once (d82 prebreit, one source of the
    switches). [] when the gate plans no clippy for the diff."""
    import gate_plan
    for st in gate_plan.plan(paths, "strand", repo):
        if st.name == "clippy":
            return list(st.cmds[0])
    return []


def lane_commands(p, repo=None):
    """The cargo argv lists of the lane half: the gate's clippy, one run per changed test target.

    With `repo`, each test run carries the test-hook feature the gate's build
    station gives the same selection (GH #1208, `executor.test_features`):
    without it the run skips the `#![cfg(feature = "test-hooks")]` tests and
    builds a second variant of meclaw-colony; the lint carries the gate's
    flags already (`lint_command`). The rule is
    `meclaw_test_features` of scripts/cargo-target.sh, asked here directly:
    pre runs without the executor module (its fixtures copy pre alone)."""
    cmds = _lane_commands(p)
    if repo is None:
        return cmds
    return [c if c[1] == "clippy" else c + _test_features(repo, c[1:]) for c in cmds]


def _test_features(repo, argv):
    lib = os.path.join(repo, "scripts", "cargo-target.sh")
    if not os.path.isfile(lib):
        lib = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                           "cargo-target.sh")
    res = subprocess.run(
        ["bash", "-c", '. "$1" || exit 2; shift; meclaw_test_features "$@"', "_", lib, repo] + list(argv),
        capture_output=True, text=True, timeout=30)
    if res.returncode:
        raise RuntimeError("meclaw_test_features failed (exit %d): %s"
                           % (res.returncode, res.stderr.strip()))
    return [ln for ln in res.stdout.splitlines() if ln]


def _lane_commands(p):
    if not p["lane_half"]:
        return []
    # the lint first: a red lint stops the half before a test binary builds
    cmds = [list(p["lint"])] if p.get("lint") else []
    by_crate = {}
    for crate, stem in p["test_targets"]:
        by_crate.setdefault(crate, []).append(stem)
    for crate in sorted(by_crate):
        # `--no-tests=warn`: an all-ignored browser lock runs zero tests
        # here (its station runs it with `--run-ignored all`); no source
        # heuristic guesses which files those are (review W7 I2).
        argv = ["cargo", "nextest", "run", "--no-fail-fast", "--no-tests=warn", "-p", crate]
        for stem in sorted(by_crate[crate]):
            argv += ["--test", stem]
        # GH #1130: a harness the diff names modules of runs those modules
        # only, with rule 3's term; `--test` keeps the build to these binaries
        narrow = p.get("test_modules") or {}
        if any("%s::%s" % (crate, s) in narrow for s in by_crate[crate]):
            import gate_plan
            terms = []
            for stem in sorted(by_crate[crate]):
                mods = narrow.get("%s::%s" % (crate, stem))
                terms += ([gate_plan._binary_id(crate, "%s/%s" % (stem, m)) for m in mods]
                          if mods else [gate_plan._binary_id(crate, stem)])
            argv += ["-E", " | ".join(terms)]
        cmds.append(argv)
    return cmds


# --- running ----------------------------------------------------------------

class Result:
    def __init__(self, check, secs, verdict, text="", tests=None, seed=None):
        self.check, self.secs, self.verdict, self.text = check, secs, verdict, text
        # Kit find C4 (Welle Testing): the red unit tests and the seed of their
        # order, for the store row (`station_ended`), not only for the console.
        self.tests, self.seed = list(tests or []), seed

    def line(self):
        tail = " " + self.text if self.text else ""
        return "PRE %s %ds %s%s" % (self.check, round(self.secs), self.verdict, tail)

    def as_json(self):
        out = {"check": self.check, "secs": round(self.secs, 3),
               "verdict": self.verdict, "text": self.text}
        if self.tests:
            out["tests"] = self.tests
        if self.seed is not None:
            out["seed"] = self.seed
        return out


def _from_findings(check, secs, findings):
    if not findings:
        return [Result(check, secs, "GREEN")]
    return [Result(check, secs, f.verdict, locks.render(f)) for f in findings]


def shellcheck_first(text):
    """The first finding of `shellcheck -f gcc` as `path:line:col level: message [SCnnnn]`."""
    for l in text.splitlines():
        parts = l.split(":", 4)
        if len(parts) == 5 and parts[1].isdigit() and parts[2].isdigit():
            body = parts[4].strip()
            msg, sep, code = body.rpartition(" [SC")
            if sep:
                body = "%s [SC%s" % (msg.rstrip("."), code)
            return "%s:%s:%s %s: %s" % (parts[0], parts[1], parts[2], parts[3].strip(), body)
    return (text.strip().splitlines() or ["shellcheck failed"])[0][:200]


def local_half(paths, repo, ctx):
    out = []
    for fn in precheck.NATIVE_CHECKS:
        t0 = time.monotonic()
        found = list(fn(paths, repo))
        secs = time.monotonic() - t0
        name = fn.__name__[len("check_"):].replace("_", "-")
        if not found:
            out.append(Result(name, secs, "GREEN"))
        for f in found:
            out.append(Result(f.check, secs, f.level, f.message))
    for name, fn in locks.LOCKS:
        t0 = time.monotonic()
        found = fn(paths, repo, ctx)
        out.extend(_from_findings(name, time.monotonic() - t0, found))
    # GH #1173: the merge point's cascade, dry -- a pin it cannot raise or a
    # version literal beside a template path failed 7 tests of tb-s8's queue
    # candidate with this pre-run green.
    t0 = time.monotonic()
    found, skipped = cascade_dry.check(paths, repo, ctx)
    out.extend([Result(cascade_dry.CHECK, time.monotonic() - t0, "GREEN", skipped)] if skipped
               else _from_findings(cascade_dry.CHECK, time.monotonic() - t0, found))
    sh = [p for p in paths if p.endswith(".sh") and os.path.isfile(os.path.join(repo, p))]
    if sh and shutil.which("shellcheck"):
        t0 = time.monotonic()
        res = subprocess.run(["shellcheck", "-S", "warning", "-f", "gcc"] + sh, cwd=repo,
                             capture_output=True, text=True)
        verdict = "GREEN" if res.returncode == 0 else "RED"
        out.append(Result("shellcheck", time.monotonic() - t0, verdict,
                          "" if verdict == "GREEN" else
                          "%s -- run `shellcheck %s`" % (shellcheck_first(res.stdout + res.stderr),
                                                         " ".join(sh))))
    hyg = os.path.join(repo, "scripts", "pipeline", "hygiene.py")
    if os.path.isfile(hyg):
        t0 = time.monotonic()
        from pipeline import lane
        res = subprocess.run(lane.python_argv(hyg, "check", "--local"), cwd=repo,
                             capture_output=True, text=True)
        out.append(Result("hygiene", time.monotonic() - t0,
                          "GREEN" if res.returncode == 0 else "RED",
                          "" if res.returncode == 0 else
                          (res.stdout.strip().splitlines() or ["exit %d" % res.returncode])[-1]))
    return out


# --- the gate's cheap stations, here (d82 prebreit, Auftrag 2) ----------------
#
# 15 of 24 red core runs of the last waves were static and cheap, red on the
# lane after 5-1 609 s: claims (halbduplex), export-selftest (slotclaim: a new
# scripts/ file not in ROOT_FILES), the export audit's R8 German scan and R2b
# template literal in a test (gehoert, tuerweg, namen, anstoss), the meta
# tests of gate-selftest (montyprobe, pydeps: a new test module no station of
# its own diff runs). pre runs them locally, from the gate's own plan, the
# export's own functions and gate_plan.SELFTEST_META -- never a copy of a rule. The gate still runs every
# station; it only no longer reds first on them.

# the deadline of one gate check in pre: the budget of all local arms
# (`PRE_BUDGET_S`; D82 close #1712 -- 300 s let a hung claims hold pre)
GATE_CHECK_TIMEOUT_S = 120
DRIFT_GATE = "plans/export-fixtures/test_drift_gate.py"
MAKE_EXPORT = "plans/export-fixtures/make_export.py"

# The script-roots case of the export self-test (test_drift_gate.py
# `exported_scripts_cases`, its real-tree check) over the working tree: the
# tracked scripts/ files plus the diff's untracked ones -- pre runs before the
# commit. Its own functions, loaded from the tree; the synthetic fixture cases
# and the mutation rounds stay in the gate (export-selftest measured 50 s +
# 149 s here on 2026-11-27, the script-roots case alone 16 s).
_EXPORT_ROOTS = r'''
import os, subprocess, sys
repo, extra = sys.argv[1], sys.argv[2:]
sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(repo, "plans", "export-fixtures"))
import test_drift_gate as dg
mx = dg.mx
out = subprocess.run(["git", "-C", repo, "ls-files", "-z", "scripts"],
                     capture_output=True, text=True, check=True).stdout
tracked = {p for p in out.split("\0") if p} | {p for p in extra if os.path.isfile(os.path.join(repo, p))}
read = lambda rel: open(os.path.join(repo, rel), encoding="utf-8").read()
gaps = dg.missing_script_roots(set(mx.ROOT_FILES), tracked, read, dg.ci_plan_scripts(tracked))
for g in gaps:
    print("GAP " + g)
sys.exit(1 if gaps else 0)
'''

# R2b/R2c/R2d and R8 (dry) of the export audit over the diff's exported files:
# make_export's own rules (`receipt_test_refs`, `receipt_r8_dry`) over an index
# of those files alone. The export index of the whole tree costs 238-344 s
# here (one update-index per file); the rules judge per file under
# --diff-paths/--r8-paths, so the files of the diff are all they read.
# Exit 3: the diff touches the rules themselves (whole tree) -- the gate's.
_EXPORT_SCANS = r'''
import os, subprocess, sys, tempfile
repo, paths = sys.argv[1], sys.argv[2:]
sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(repo, "plans", "export-fixtures"))
import make_export as mx
mx.KEEP_GOING = True
tests = [p for p in paths if mx._is_exported_test(p)]
r8 = [p for p in paths if mx.r8_scans(p)]
mx.SCOPE, mx.R8_SCOPE = mx.audit_scope(tests), mx.r8_scope(r8)
if mx.SCOPE is None or mx.R8_SCOPE is None:
    print("the diff touches the export rules: the gate judges the whole tree")
    sys.exit(3)
judged = sorted({p for p in tests + r8 if p not in mx.BLOCKLIST and not mx.is_forbidden(p)
                 and os.path.isfile(os.path.join(repo, p))})
fd, index = tempfile.mkstemp(prefix="meclaw-pre-export-", suffix=".idx")
os.close(fd)
os.unlink(index)
try:
    mx.git("read-tree", "--empty", index=index)
    for p in judged:
        sha = subprocess.run(["git", "-C", repo, "hash-object", "-w", "--", p], capture_output=True,
                             text=True, check=True).stdout.strip()
        mx.git("update-index", "--add", "--cacheinfo", "100644,%s,%s" % (sha, p), index=index)
    tree = mx.git("write-tree", index=index).strip()
    report = []
    mx.receipt_test_refs(tree, report)
    mx.receipt_r8_dry(tree, judged, report)
finally:
    if os.path.exists(index):
        os.unlink(index)
for r in mx.REDS:
    print("RED " + " | ".join(l.strip() for l in r.splitlines() if l.strip()))
print("JUDGED %d" % len(judged))
sys.exit(1 if mx.REDS else 0)
'''


def _py(repo, argv, timeout=GATE_CHECK_TIMEOUT_S):
    """(exit, output) of a kit-Python start in `repo`; a timeout is exit 124."""
    from pipeline import lane
    try:
        res = subprocess.run(lane.python_argv(*argv), cwd=repo, capture_output=True, text=True,
                             timeout=timeout, env=gitenv.without_repo_env(os.environ))
    except subprocess.TimeoutExpired:
        return 124, "timed out after %d s" % timeout
    return res.returncode, (res.stdout or "") + (res.stderr or "")


def _last(text, needle=""):
    """The last line of `text`; with `needle`, the first line holding it."""
    lines = [l.strip() for l in text.splitlines() if l.strip() and needle in l]
    return (lines or ["no output"])[-1 if not needle else 0][:300]


def _gate_stations(paths, repo):
    """{name: station} of the gate's strand plan for this diff; {} when the plan
    refuses it (the lane half names that as `lint-plan`)."""
    import gate_plan
    try:
        return {st.name: st for st in gate_plan.plan(paths, "strand", repo)}
    except gate_plan.GatePlanError:
        return {}


def claims_check(stations, repo):
    """The gate station `claims` as the gate plans it (halbduplex: a rewritten
    claims.tsv anchor, red after 5 s on the lane)."""
    st = stations.get("claims")
    if st is None or not os.path.isfile(os.path.join(repo, "scripts", "check_claims.py")):
        return []
    t0, rc, out = time.monotonic(), 0, ""
    for cmd in st.cmds:
        rc, out = _py(repo, cmd[1:] if cmd[0].startswith("python") else cmd)
        if rc:
            break
    return [Result("claims", time.monotonic() - t0, "GREEN" if rc == 0 else "RED",
                   "" if rc == 0 else "%s -- run `python3 scripts/check_claims.py`"
                   % (_last(out, "claims.tsv:") if "claims.tsv:" in out else _last(out)))]


def export_roots_check(paths, repo):
    """export-selftest's script-roots case (slotclaim: a new scripts/ file the
    export does not carry), when the diff touches scripts/."""
    scripts = [p for p in paths if p.startswith("scripts/")]
    if not scripts or not os.path.isfile(os.path.join(repo, DRIFT_GATE)):
        return []
    t0 = time.monotonic()
    rc, out = _py(repo, ["-c", _EXPORT_ROOTS, repo] + scripts)
    text = "" if rc == 0 else ("%s -- add it to ROOT_FILES (or BLOCKLIST) in %s"
                               % (_last(out, "GAP ")[4:] if "\nGAP " in "\n" + out else _last(out),
                                  MAKE_EXPORT))
    return [Result("export-selftest", time.monotonic() - t0, "GREEN" if rc == 0 else "RED", text)]


def export_scans_check(stations, paths, repo):
    """R8 (German text) and R2b-R2d (template and private paths in tests) of the
    dry export audit over the diff, when the gate plans `export-audit`."""
    if "export-audit" not in stations or not os.path.isfile(os.path.join(repo, MAKE_EXPORT)):
        return []
    t0 = time.monotonic()
    rc, out = _py(repo, ["-c", _EXPORT_SCANS, repo] + list(paths))
    secs = time.monotonic() - t0
    if rc == 3:
        return [Result("export-scans", secs, "NOTE", _last(out))]
    text = "" if rc == 0 else ("%s -- translate it, or declare it in german_scan.py / "
                               "ALLOWED_HITS of %s" % (_last(out, "RED ")[4:] if "\nRED " in "\n" + out
                                                       else _last(out), MAKE_EXPORT))
    return [Result("export-scans", secs, "GREEN" if rc == 0 else "RED", text)]


def _selftest_meta(repo):
    """The meta tests of gate-selftest (`gate_plan.SELFTEST_META`, the one
    source), () when one of their modules is not in this tree."""
    import gate_plan
    meta = tuple(gate_plan.SELFTEST_META)
    if not all(os.path.isfile(os.path.join(repo, *t.split(".")[:3]) + ".py") for t in meta):
        return ()
    return meta


# what _meta_run returns for pre's own deadline: no exit code of the runner
# (its exit 124 is a verdict of its tests; d82 closefix review Minor 1)
META_TIMED_OUT = None


def _meta_run(repo, ids):
    """(exit, output) of the kit's shard runner over `ids` in `repo`, at
    pre's unit-test width (`unittest_width`): the gate's runner, so a
    module-wide meta test spreads over its classes."""
    from pipeline import lane, plan as shard_plan, selftest_shard
    env = gitenv.without_repo_env(os.environ)
    env.update({shard_plan.SELFTEST_SHARDS_ENV: str(unittest_width()),
                selftest_shard.LOG_DIR_ENV: unittest_logs(repo)})
    try:
        res = subprocess.run(lane.python_argv(os.path.join(_HERE, "selftest_shard.py"), "unittest")
                             + list(ids), cwd=repo, capture_output=True, text=True, env=env,
                             timeout=GATE_CHECK_TIMEOUT_S)
    except subprocess.TimeoutExpired:
        return META_TIMED_OUT, "timed out after %d s" % GATE_CHECK_TIMEOUT_S
    return res.returncode, (res.stdout or "") + "\n" + (res.stderr or "")


def _meta_units(repo, meta):
    """The meta tests as the runner's units: a module-wide one as its TestCase
    classes (`selftest_shard.discover`), so its classes spread over the shards
    -- the runner weighs the method ids of the list, unknown to its table, at
    the median of the module-wide ones and would keep test_lane_engstelle
    whole on one shard (49 s here). Kept whole where the runner's class mode
    keeps a module whole (no discovery, `load_tests`, < 2 classes, a count
    that does not add up)."""
    from pipeline import selftest_shard

    def units(t):
        if t.count(".") != 2:
            return [t]
        info = selftest_shard.discover(t, repo)
        classes = (info or {}).get("classes") or {}
        if (not info or info.get("fixture") or len(classes) < 2
                or sum(classes.values()) != info.get("total")):
            return [t]
        return ["%s.%s" % (t, c) for c in sorted(classes)]
    with concurrent.futures.ThreadPoolExecutor(max_workers=len(meta)) as pool:
        return [u for us in pool.map(units, meta) for u in us]


def selftest_meta_check(paths, repo):
    """The meta tests of gate-selftest (`gate_plan.SELFTEST_META`, all of
    them), when the diff touches scripts/: pre's unit-test half runs only the
    changed modules."""
    if not any(p.startswith("scripts/") for p in paths):
        return []
    meta = _selftest_meta(repo)
    if not meta:
        return []
    from pipeline import flakes, selftest_shard
    t0 = time.monotonic()
    rc, out = _meta_run(repo, _meta_units(repo, meta))
    if rc is META_TIMED_OUT:
        # a timeout judges no test (d82 closefix, #1712): the gate's station runs them
        return [Result("selftest-meta", time.monotonic() - t0, "NOTE",
                       "%s -- past pre's budget; the gate's gate-selftest runs the meta tests"
                       % out)]
    verdict, _ran, _failed, reason = selftest_shard.judge(rc, out)
    fails = sorted(flakes.parse_unittest_output(out)["failed"]) if verdict != "GREEN" else []
    text = "" if verdict == "GREEN" else ("%s -- %s" % (", ".join(fails) or reason or _last(out),
                                                        "a meta test of gate-selftest is red: "
                                                        "the gate's selftest reds the same"))
    return [Result("selftest-meta", time.monotonic() - t0,
                   "GREEN" if verdict == "GREEN" else "RED", text)]


def gate_checks(paths, repo, stations=None):
    """The gate's cheap stations, side by side (each a process of its own)."""
    if stations is None:
        stations = cheap_stations(paths, repo)
    jobs = [lambda: claims_check(stations, repo), lambda: export_roots_check(paths, repo),
            lambda: export_scans_check(stations, paths, repo),
            lambda: selftest_meta_check(paths, repo)]
    with concurrent.futures.ThreadPoolExecutor(max_workers=len(jobs)) as pool:
        futures = [pool.submit(j) for j in jobs]
        return [r for f in futures for r in f.result()]


# --- the satellites' guards, the long-first hint, --why, the budget ----------
# (d82 prebreit, Auftrag 3)
#
# Ten red soul2me runs were guards -- tree scanners that start no colony --
# red only at the end of station unit after 547-2 100 s (leser-gatezeit
# section 2). A repo with a register of its own names them as `pre_guards`
# in `pipeline/stations.json` (the list is the repo's, its station `guards`
# runs the same files); pre runs each as a file from the repo root in the kit's
# Python (`_GUARD_BOOT`), the repo on its path. No list, no guard.
#
# The budget: pre stays under two minutes locally. Its local arms run side by
# side -- the local half (<= 15 s), the gate's cheap stations (each a process,
# the slowest claims 5-9 s), the guards (width 4 under one deadline; a guard
# past it is a NOTE, the gate's station still runs it) and the long-first
# hint. At most PRE_GUARDS_MAX guards: the rest are the gate's, `--why` names
# them. soul2me's 11 guards took 78.5 s one by one, 39.6 s at width 4 here
# (2026-11-27, under load; the slowest, test_lab_inputs, 44 s).
PRE_BUDGET_S = 120
PRE_GUARDS_MAX = 12
GUARD_WIDTH = 4
PRE_GUARDS_DEADLINE_S = 90
LONGFIRST_TIMEOUT_S = 20
# the declared bound of each local arm (measured once, Auftrag 2 and 3);
# selftest-meta: the seven meta tests of gate_plan.SELFTEST_META at width 4,
# 39-42 s wall at load 25-33 on 8 cores (2026-11-27), its floor one test
# (KitShellClass.test_every_exclusion_binds_its_level_and_its_text, 27 s there;
# the class weighs 17.3 s in the duration table). The eighth, KitImports
# (d82 vorlauf, Fund K), adds 0.6-1.2 s wall (13.9-15.4 s without, 15.1-16.0 s
# with, load 11-14, 2026-12-01): the bound stands.
# The graph pre-build's wait (its rev's lock, a build of about 45 s): past it
# pre goes on and the gate builds the graph (D82 close #1712).
GRAPH_PREBUILD_DEADLINE_S = 60
CHECK_BOUND_S = {"local": 15, "claims": 10, "export-selftest": 10, "export-scans": 1,
                 "selftest-meta": 45}
GATE_CHECK_NAMES = ("claims", "export-selftest", "export-scans", "selftest-meta")


def pre_guards(repo):
    """The `pre_guards` a repo's register names (repo-relative files), [] without one."""
    from pipeline import register
    try:
        with open(os.path.join(repo, register.REGISTER_PATH), encoding="utf-8") as fh:
            doc = json.load(fh)
    except (OSError, ValueError):
        return []
    names = doc.get("pre_guards") if isinstance(doc, dict) else None
    return [n for n in names if isinstance(n, str) and n] if isinstance(names, list) else []


# A guard in the kit's Python (`lane.PYTHON`, isolated: it reads no PYTHONPATH):
# the bootstrap puts back what `python3 <file>` gives a guard -- the file's
# directory first, then the repo (the PYTHONPATH contract of the guards; the
# environment keeps it for the guard's own children) -- and runs the file as
# __main__ with its own argv.
_GUARD_BOOT = r'''
import os, runpy, sys
repo, rel = sys.argv[1], sys.argv[2]
sys.argv = [rel]
sys.path[:0] = [os.path.dirname(os.path.abspath(rel)), repo]
runpy.run_path(rel, run_name="__main__")
'''


def _guard(repo, rel, deadline):
    t0 = time.monotonic()
    left = deadline - t0
    late = "%s -- past pre's budget (%s s); the gate's guards station runs it" % (
        rel, PRE_GUARDS_DEADLINE_S)
    if left <= 0:
        return Result("guards", 0, "NOTE", late)
    if not os.path.isfile(os.path.join(repo, rel)):
        return Result("guards", 0, "RED", "%s: no such file -- fix pre_guards in pipeline/stations.json"
                      % rel)
    env = gitenv.without_repo_env(os.environ)
    env["PYTHONPATH"] = repo + (os.pathsep + env["PYTHONPATH"] if env.get("PYTHONPATH") else "")
    from pipeline import lane
    proc = subprocess.Popen(lane.python_argv("-c", _GUARD_BOOT, repo, rel), cwd=repo, env=env,
                            stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                            start_new_session=True)
    try:
        out, _ = proc.communicate(timeout=left)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        proc.communicate()
        return Result("guards", time.monotonic() - t0, "NOTE", late)
    secs = time.monotonic() - t0
    if proc.returncode == 0:
        return Result("guards", secs, "GREEN", rel)
    fails = re.findall(r"^(?:FAIL|ERROR): (\S+(?: \([^)]*\))?)", out or "", re.M)
    return Result("guards", secs, "RED", "%s: %s -- run `python3 %s` in the repo root"
                  % (rel, ", ".join(fails) or _last(out or ""), rel))


def guards_check(repo):
    """The repo's `pre_guards`, GUARD_WIDTH side by side under one deadline."""
    names = pre_guards(repo)
    if not names:
        return []
    run, over = names[:PRE_GUARDS_MAX], names[PRE_GUARDS_MAX:]
    deadline = time.monotonic() + PRE_GUARDS_DEADLINE_S
    with concurrent.futures.ThreadPoolExecutor(max_workers=GUARD_WIDTH) as pool:
        out = list(pool.map(lambda rel: _guard(repo, rel, deadline), run))
    if over:
        out.append(Result("guards", 0, "NOTE", "%d more over pre's budget (%d guards): the gate's "
                          "guards station runs them -- `pre --why` names them"
                          % (len(over), PRE_GUARDS_MAX)))
    return out


def longfirst_check(repo):
    """The one line of `pipeline.py tests longfirst --check` (d82 mess) as a
    NOTE, never red; a tree without the verb says nothing."""
    script = os.path.join(repo, "scripts", "pipeline.py")
    if not os.path.isfile(script):
        return []
    t0 = time.monotonic()
    rc, out = _py(repo, [script, "tests", "longfirst", "--check"], timeout=LONGFIRST_TIMEOUT_S)
    line = next((l.strip() for l in out.splitlines() if l.strip()), "")
    if rc != 0 or not line:
        return []
    return [Result("longfirst", time.monotonic() - t0, "NOTE", line[:300])]


def cheap_stations(paths, repo):
    """The gate's strand plan for the cheap stations, {} where the tree has none."""
    if not any(os.path.isfile(os.path.join(repo, f)) for f in ("scripts/check_claims.py",
                                                                 MAKE_EXPORT)):
        return {}
    return _gate_stations(paths, repo)


def selection(paths, repo, p, stations, fast=False, lane=False):
    """What pre runs for this diff and what not, and why: [{check, run, why, what}]
    (`pre --why`, `pre.json` key `why`)."""
    def has(rel):
        return os.path.isfile(os.path.join(repo, rel))

    scripts = any(x.startswith("scripts/") for x in paths)
    out = [{"check": "local", "run": True, "why": "always: precheck, locks, cascade, shellcheck, "
            "hygiene, tree, lifted-bans, turnaround"}]
    if not has("scripts/check_claims.py"):
        out.append({"check": "claims", "run": False, "why": "no scripts/check_claims.py in this tree"})
    else:
        run = "claims" in stations
        out.append({"check": "claims", "run": run, "why": "the gate plans station claims for this "
                    "diff" if run else "the gate plans no station claims for this diff"})
    if not has(DRIFT_GATE):
        out.append({"check": "export-selftest", "run": False, "why": "no %s in this tree" % DRIFT_GATE})
    else:
        out.append({"check": "export-selftest", "run": scripts, "why": "the diff touches scripts/: "
                    "the script-roots case" if scripts else "the diff touches no scripts/ file"})
    if not has(MAKE_EXPORT):
        out.append({"check": "export-scans", "run": False, "why": "no %s in this tree" % MAKE_EXPORT})
    else:
        run = "export-audit" in stations
        out.append({"check": "export-scans", "run": run, "why": "the gate plans export-audit: R8 and "
                    "R2b-R2d over the diff" if run else "the gate plans no export-audit for this diff"})
    meta = bool(_selftest_meta(repo))
    out.append({"check": "selftest-meta", "run": scripts and meta,
                "why": ("the diff touches scripts/: the meta tests of gate-selftest" if scripts
                        else "the diff touches no scripts/ file") if meta
                else "the meta tests' modules are not in this tree"})
    if fast:
        out.append({"check": "unittests", "run": False, "why": "--fast"})
    else:
        mods = p.get("unittests") or []
        out.append({"check": "unittests", "run": bool(mods), "why": "the changed kit test modules: %s"
                    % ", ".join(mods) if mods else "no changed scripts/tests/test_*.py module"})
    if not p.get("lane_half"):
        out.append({"check": "lane", "run": False, "why": "no Rust in the diff"})
    else:
        run = lane and not fast
        out.append({"check": "lane", "run": run, "why": "Rust in the diff: clippy and the changed test "
                    "binaries on the lane" if run else "Rust in the diff, but %s"
                    % ("--fast" if fast else "no lane held")})
    names = pre_guards(repo)
    if not names:
        out.append({"check": "guards", "run": False, "why": "no pre_guards in pipeline/stations.json"})
    for i, rel in enumerate(names):
        out.append({"check": "guards", "run": i < PRE_GUARDS_MAX, "what": rel,
                    "why": "%s -- named in pre_guards" % rel if i < PRE_GUARDS_MAX else
                    "%s -- over pre's budget (%d guards): the gate's guards station runs it"
                    % (rel, PRE_GUARDS_MAX)})
    run = has("scripts/pipeline.py")
    out.append({"check": "longfirst", "run": run, "why": "the hint of `pipeline.py tests longfirst "
                "--check` (never red)" if run else "no scripts/pipeline.py in this tree"})
    return out


def budget_s(sel):
    """The declared bound of pre's local arms for a selection: they run side by
    side, so the slowest arm bounds it. The unit-test half (the strand's own
    changed modules, bounded by selftest_durations.json) and the lane half are
    not local arms of this budget."""
    ran = {s["check"] for s in sel if s["run"]}
    arms = [CHECK_BOUND_S["local"], GRAPH_PREBUILD_DEADLINE_S]
    gate = [CHECK_BOUND_S[c] for c in GATE_CHECK_NAMES if c in ran]
    if gate:
        arms.append(max(gate))
    if "guards" in ran:
        arms.append(PRE_GUARDS_DEADLINE_S)
    if "longfirst" in ran:
        arms.append(LONGFIRST_TIMEOUT_S)
    return max(arms)


# pre runs on mm-os01 next to the live egon: never wider than this (#1160).
UNITTEST_SHARDS_MAX = 4
# The bound of the unit-test half (re-check tb-s2 h2 m5: a hung test held pre
# without end): a floor plus three times the serial seconds of the modules in
# the duration table (an unknown module counts UNITTEST_UNKNOWN_S). Far above
# a run under load -- the kit cases measured 1.6-1.7x serial at width 4.
UNITTEST_TIMEOUT_FLOOR_S = 300
UNITTEST_TIMEOUT_FACTOR = 3
UNITTEST_UNKNOWN_S = 60
# One log directory per run under <git-dir>/pre-unittest (re-check tb-s2 h2
# m4: two runs wrote the same shard-k.log); older than this they go.
UNITTEST_LOG_KEEP_S = 24 * 3600


def _nproc():
    from pipeline import selftest_shard
    return selftest_shard._nproc()


def unittest_width(env=None, nproc=None):
    """Shards of the unit-test half: the selftest width, at most 4 and nproc.
    A malformed `MECLAW_SELFTEST_SHARDS` falls back to the default width."""
    from pipeline import plan as shard_plan
    env = os.environ if env is None else env
    nproc = _nproc() if nproc is None else nproc
    try:
        n = shard_plan.selftest_shards(nproc, env)
    except ValueError:
        n = shard_plan.selftest_shards(nproc, {})
    return max(1, min(n, UNITTEST_SHARDS_MAX, nproc))


def unittest_timeout(modules):
    """Seconds the unit-test half may take (see UNITTEST_TIMEOUT_FLOOR_S)."""
    from pipeline import selftest_shard
    table = selftest_shard.load_durations(selftest_shard.DURATIONS)
    return UNITTEST_TIMEOUT_FLOOR_S + UNITTEST_TIMEOUT_FACTOR * sum(
        table.get(m, UNITTEST_UNKNOWN_S) for m in set(modules))


def unittest_logs(repo):
    """A fresh log directory of this run; run directories older than a day go."""
    base = os.path.join(git_dir(repo), "pre-unittest")
    os.makedirs(base, exist_ok=True)
    now = time.time()
    for name in os.listdir(base):
        path = os.path.join(base, name)
        try:
            old = name.startswith("run-") and now - os.path.getmtime(path) > UNITTEST_LOG_KEEP_S
        except OSError:
            continue
        if old:
            shutil.rmtree(path, ignore_errors=True)
    return tempfile.mkdtemp(prefix="run-", dir=base)


def unittest_rerun(modules, seed, width):
    """The command that runs `modules` again (re-check tv-kit fix15 M1): with a
    seed the runner itself, seed AND width -- bare unittest reads neither, and
    the width decides which shard a unit lands in; without one plain unittest.
    Both in the kit's Python (`lane.PYTHON`, M7p): a bare `python3` is refused
    by every test that reaches the narrow point in its own process."""
    from pipeline import lane
    py = " ".join(lane.PYTHON)
    if seed is None:
        return "run `%s scripts/pipeline/hang_dump.py -m unittest %s`" % (py, " ".join(modules))
    from pipeline import plan as shard_plan, selftest_shard
    return "replay: `%s=%d %s=%d %s scripts/pipeline/selftest_shard.py unittest %s`" % (
        selftest_shard.SEED_ENV, seed, shard_plan.SELFTEST_SHARDS_ENV, width, py, " ".join(modules))


def _seed_of(out):
    """The runner's `SELFTEST-SEED <n>` in `out` (str, or bytes of a timeout)."""
    if isinstance(out, bytes):
        out = out.decode("utf-8", "replace")
    seeds = re.findall(r"^SELFTEST-SEED (\d+)$", out or "", re.M)
    return int(seeds[0]) if seeds else None


def unittest_half(modules, repo):
    """The changed script tests through the selftest shard (#1160): the same
    modules side by side, one line, fail-closed (`selftest_shard.judge`)."""
    if not modules:
        return []
    from pipeline import flakes, plan as shard_plan, selftest_shard
    t0 = time.monotonic()
    width = unittest_width()
    logs = unittest_logs(repo)
    limit = unittest_timeout(modules)
    # Never the caller's repository, and the repository stays as it was:
    # config, commit and branch of the tree (pd-1155, re-check pd-legacy m-3).
    # The guard sits here, around the whole shard run: the one-shard path of
    # the runner is a single child as well (re-check tb-s2 h2 M1).
    snap = gitenv.snapshot(repo)
    env = gitenv.without_repo_env(os.environ)
    env.update({shard_plan.SELFTEST_SHARDS_ENV: str(width), selftest_shard.LOG_DIR_ENV: logs})
    try:
        from pipeline import lane
        res = subprocess.run(lane.python_argv(os.path.join(_HERE, "selftest_shard.py"), "unittest")
                             + modules, cwd=repo, capture_output=True, text=True, env=env,
                             timeout=limit)
    except subprocess.TimeoutExpired as exc:
        # The runner got SIGKILL; its shards and its single child die with it
        # (PR_SET_PDEATHSIG). RED, and the guard still speaks. The seed was
        # printed (flushed) before the hang: an order-bound hang replays too
        # (re-check tv-kit fix15 H2).
        drift, note = gitenv.drift(snap)
        seed = _seed_of(exc.stdout)
        out = [Result("unittest", time.monotonic() - t0, "RED",
                      "%s timeout after %ds -- %s%s"
                      % (" ".join(modules), limit, unittest_rerun(modules, seed, width),
                         " -- %s" % drift if drift else ""), seed=seed)]
        if note:
            out.append(Result("repo-config", 0.0, "NOTE", note))
        return out
    except BaseException:
        # An interrupted half still names what it changed (re-check m-2).
        drift, _ = gitenv.drift(snap)
        if drift:
            print("PRE unittest RED -- %s" % drift, file=sys.stderr)
        raise
    text = (res.stdout or "") + "\n" + (res.stderr or "")
    verdict, _ran, _failed, reason = selftest_shard.judge(res.returncode, text)
    ran = [int(m) for m in re.findall(r"^SHARD \d+/(\d+) ", res.stdout or "", re.M)]
    shards = ran[0] if ran else 1
    why = re.findall(r"^SELFTEST-VERDICT RED (.*)$", res.stdout or "", re.M)
    drift, note = gitenv.drift(snap)
    # Kit find C4 (Welle Testing, tv-bn-layout-c run-d6651526d325): a red
    # unittest left `station_ended verdict=RED` in the store and nothing else;
    # the red test came back only from the shard log (24 h under the git dir),
    # the seed of the order not at all. Both are read here, from the runner's
    # output (one shard prints no verdict line of its own), and go into the
    # line and the store row.
    tests, seed = [], None
    if verdict != "GREEN":
        tests = sorted(flakes.parse_unittest_output(text)["failed"])
        seed = _seed_of(res.stdout)
    detail = why[-1] if why else reason
    if tests and " -- red " not in detail:
        detail += " -- red %s" % ",".join(tests)
    if seed is not None and "; seed %d" % seed not in detail:
        detail += "; seed %d" % seed
    hint = "" if verdict == "GREEN" else " %s -- %s" % (detail, unittest_rerun(modules, seed, width))
    out = [Result("unittest", time.monotonic() - t0, "RED" if drift else verdict,
                  "%s shards=%d%s%s" % (" ".join(modules), shards, hint,
                                        " -- %s" % drift if drift else ""),
                  tests=tests, seed=seed)]
    if note:
        out.append(Result("repo-config", 0.0, "NOTE", note))
    # The runner's own NOTE on its measured shard seconds (a stale duration
    # table), one line; never the verdict (re-check tb-s2 h2 m-N8).
    for text in re.findall(r"^SELFTEST-NOTE (shard imbalance .*)$", res.stdout or "", re.M):
        out.append(Result("unittest-balance", 0.0, "NOTE", text))
    return out


def ssh_runner(lane_target, strand, repo, exec_=subprocess.run, popen=subprocess.Popen):
    """Push the tree onto the lane once, then run each cargo step there THROUGH THE KIT.

    Everything lane-side is `scripts/lane_sync.sh` (W1): the push checks the
    commit out in the lane's build path, `clippy` runs the lint there in the
    lane's clippy target (build path, floor, the lane's environment), and
    `test` runs the test binaries (`test-tier.sh filter` on the host). pre
    knows no lane path of its own (review I2); the lane's settings come from
    `strand.sh pre` (`lane_settings`) in the environment."""
    state = {"pushed": False, "hold": None, "env": None}
    sync = os.path.join(repo, "scripts", "lane_sync.sh")

    def take():
        # Delta C I-neu-1: the gate's lock on the build path (`<tree>.lock`,
        # `lane.hold`) from the push to the last step -- no token skip
        # bypasses it, a held path is exit 5 before anything travels.
        # Own process group (review Z-A R3 M1): the kill after the deadline
        # takes the ssh child of `lane_sync.sh` along, not only the shell.
        proc = popen([sync, "hold", lane_target, strand], cwd=repo, stdin=subprocess.PIPE,
                     stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                     start_new_session=True)
        word = proc.stdout.readline().split()
        if word[:1] == ["held"] and len(word) == 2:
            state["hold"] = proc
            state["env"] = dict(os.environ, MECLAW_LANE_HOLD=word[1])
            return 0, ""
        proc.stdin.close()
        err = proc.stderr.read()
        proc.wait()
        proc.stdout.close()
        proc.stderr.close()
        if word[:1] == ["busy"]:
            return 5, ("lane push refused: the build path of %s on %s is in use "
                       "(a gate holds its lock) -- wait for it, then `strand.sh pre` again"
                       % (strand, lane_target))
        return proc.returncode or 2, "lane hold failed: " + err.strip()[-200:]

    def release():
        proc, state["hold"] = state["hold"], None
        if proc is not None:
            proc.stdin.close()
            # Z5: never unbounded -- a lane that keeps the ssh open would keep
            # `strand.sh pre` with it (same deadline as `lane.Hold.release`).
            try:
                proc.wait(timeout=30)
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except OSError:
                    proc.kill()
                proc.wait()
                print("pre: lane hold of %s on %s: hold not released in 30 s, killed"
                      % (strand, lane_target), file=sys.stderr)
            proc.stdout.close()
            proc.stderr.close()

    def run(argv):
        if not state["pushed"]:
            rc, text = take()
            if rc:
                return rc, text
            res = exec_([sync, "push", lane_target, strand], cwd=repo, env=state["env"],
                        capture_output=True, text=True)
            if res.returncode != 0:
                return res.returncode, "lane push failed: " + res.stderr.strip()[-200:]
            state["pushed"] = True
        if argv[1] == "nextest":
            pairs, crate, opts, expr, i = [], None, [], None, 3
            while i < len(argv):
                if argv[i] == "-p":
                    crate = argv[i + 1]
                    i += 1
                elif argv[i] == "-E":
                    # the narrowed filterset (GH #1130) is lane_sync's own
                    # word: a second `-E` among the options would be OR-ed
                    expr = argv[i + 1]
                    i += 1
                elif argv[i] == "--test":
                    if crate is None:
                        pairs = []
                        break
                    pairs.append((crate, argv[i + 1]))
                    i += 1
                else:
                    opts.append(argv[i])
                i += 1
            if not pairs:
                # an empty filterset would run nothing -- or everything
                return 2, "error: no (-p, --test) pair in %s" % " ".join(argv)
            expr = expr or " | ".join("binary_id(=%s::%s)" % cs for cs in pairs)
            cmd = [sync, "test", lane_target, strand, expr] + opts
            for _, stem in pairs:
                cmd += ["--test", stem]
            res = exec_(cmd, cwd=repo, env=state["env"], capture_output=True, text=True)
            return res.returncode, res.stdout + res.stderr
        # `cargo clippy <args>` is lane_sync's verb of the same name
        res = exec_([sync, argv[1], lane_target, strand] + list(argv[2:]), cwd=repo,
                    env=dict(state["env"], MECLAW_LANE_EXPECTED_G=str(expected_g())),
                    capture_output=True, text=True)
        return res.returncode, res.stdout + res.stderr
    run.release = release
    return run


def _first_error(text):
    for l in text.splitlines():
        if l.startswith("error"):
            idx = text.splitlines().index(l)
            loc = next((m.strip() for m in text.splitlines()[idx:idx + 4]
                        if m.strip().startswith("-->")), "")
            return ("%s %s" % (loc[3:].strip(), l)).strip()
    return (text.strip().splitlines() or [""])[-1][:200]


def expected_g():
    """What the lane hygiene reserves for pre's lint: it builds in the lane's
    clippy target and reserves what the gate books for it
    (`schedule.AUX_EXPECTED_G`, GH #1419), not the 35 G of a cold target
    (W4 delta); the verb `check` and its reservation are gone (d82 platte)."""
    from pipeline import schedule
    return schedule.AUX_EXPECTED_G

# lane_sync.sh's refusal of a gate step on a class egon lane (exit 2).
EGON_REFUSAL = "a class egon lane runs 'test' only"


def _egon_refused(text):
    """lane_sync's own refusal line -- never the text quoted elsewhere (review Zb M1)."""
    return any(l.startswith("lane_sync: " + EGON_REFUSAL) for l in text.splitlines())


# test-tier.sh exits 6 with `no tests matched` when a filter ran no test.
NO_TESTS_EXIT = 6


def lane_half(cmds, runner):
    try:
        return _lane_steps(cmds, runner)
    finally:
        release = getattr(runner, "release", None)
        if release is not None:
            release()  # the build path's lock (Delta C I-neu-1)


def _opt_out_in(text):
    """`lane.opt_out_in`, imported when a lane half ran: a stamp check (`--stamp-check`)
    runs in trees that carry only part of `pipeline/` (test_pipeline_pre Gate)."""
    from pipeline import lane
    return lane.opt_out_in(text)


# The check line of a cargo verb of the lane half.
LANE_STEP_NAMES = {"clippy": "clippy"}


def _lane_steps(cmds, runner):
    out = []
    for argv in cmds:
        t0 = time.monotonic()
        rc, text = runner(argv)
        name = LANE_STEP_NAMES.get(argv[1], "test-binaries")
        # Re-check tv-bn M7c M1: `lane_sync.sh test` requires the browsers
        # unless the caller opted out; the opt-out stood only in its text.
        mark = _opt_out_in(text) if name == "test-binaries" else ""
        if rc == 0:
            out.append(Result(name, time.monotonic() - t0, "GREEN",
                              " ".join(argv[2:] + ([mark] if mark else []))))
        elif name != "test-binaries" and rc == 2 and _egon_refused(text):
            # W4 re-check: the lane refuses a check by its class -- no verdict
            # about the tree; the gate's lane runs check and tests.
            out.append(Result(name, time.monotonic() - t0, "NOTE",
                              "the lane is class egon (test only) -- the gate's lane checks"))
            break
        elif name == "test-binaries" and rc == NO_TESTS_EXIT and "no tests matched" in text:
            out.append(Result(name, time.monotonic() - t0, "NOTE",
                              "zero tests ran (all ignored?) -- the gate station runs them"))
        else:
            out.append(Result(name, time.monotonic() - t0, "RED",
                              "%s -- fix it, then `strand.sh pre` again" % _first_error(text)))
            if name != "test-binaries":
                break
    return out


# --- stamp, store, summary --------------------------------------------------

def _now():
    return datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0)


def write_stamp(repo, doc):
    d = git_dir(repo)
    with open(os.path.join(d, STAMP), "w", encoding="utf-8") as fh:
        keep = {k: doc[k] for k in ("tree_hash", "at", "verdict", "lane_half", "reasons")}
        # GH #1167: HEAD and the overlay digests let a later check tell a
        # doc-only change (the report head) from a code change.
        keep.update({k: doc[k] for k in ("head", "overlay") if k in doc})
        # d82 prebreit: every check's seconds (its lines summed)
        secs = {}
        for c in doc.get("checks") or []:
            secs[c["check"]] = round(secs.get(c["check"], 0) + c.get("secs", 0), 3)
        keep["secs"] = secs
        json.dump(keep, fh, indent=1, sort_keys=True)
        fh.write("\n")
    with open(os.path.join(d, "pre.json"), "w", encoding="utf-8") as fh:
        json.dump(doc, fh, indent=1, sort_keys=True)
        fh.write("\n")
    return os.path.join(d, STAMP)


def read_stamp(repo):
    try:
        with open(os.path.join(git_dir(repo), STAMP), encoding="utf-8") as fh:
            return json.load(fh)
    except (OSError, ValueError):
        return None


def stamp_status(repo, now=None, head=None):
    """`(ok, line)` -- what `strand.sh gate` asks before a strand gate."""
    st = read_stamp(repo)
    if not st:
        return False, "gate: run strand.sh pre first (no stamp)"
    at = st.get("at", "?")
    try:
        when = datetime.datetime.fromisoformat(at.replace("Z", "+00:00"))
    except ValueError:
        return False, "gate: run strand.sh pre first (stamp unreadable)"
    age = ((now or _now()) - when).total_seconds()
    note = ""
    if st.get("tree_hash") != tree_hash(repo, head):
        ok, changed = _code_equal(repo, st)
        if not ok:
            from pipeline import turnaround
            return False, "gate: run strand.sh pre first (tree changed since %s: %s)" % (
                at, turnaround.describe(changed))
        note = " (code tree unchanged, doc-only changes since)"
    if st.get("verdict") != "GREEN":
        return False, "gate: run strand.sh pre first (last pre at %s was %s)" % (at, st.get("verdict"))
    if age > STAMP_TTL_S:
        return False, "gate: run strand.sh pre first (stamp from %s is older than 24 h)" % at
    note += "" if st.get("lane_half") else " (lane half skipped)"
    return True, "gate: pre stamp %s GREEN at %s%s" % (st["tree_hash"][:8], at, note)


def _code_equal(repo, st):
    """GH #1167: is the worktree code-equal to the stamped tree?"""
    from pipeline import turnaround
    paths = overlay_paths(repo)
    return turnaround.code_equal_stamp(repo, st, _git(repo, "rev-parse", "HEAD").strip(),
                                       turnaround.overlay_digests(repo, paths),
                                       turnaround.branch_wave(repo))


def turnaround_checks(repo, paths):
    """GH #1167 (e) and (f): the merge's later refusals, found before the gate."""
    from pipeline import turnaround
    out = []
    for check, fn in (("main-tree", lambda: turnaround.main_tree_check(repo, paths)),
                      ("owner", lambda: turnaround.owner_check(repo))):
        t0 = time.monotonic()
        verdict, why = fn()
        out.append(Result(check, time.monotonic() - t0, verdict, why))
    return out


def worktree_rev(repo):
    """HEAD, or a commit of the worktree on top of it (HEAD and the overlay, in
    a scratch index) -- the tree a gate would see, for a check that reads
    commits. The commit stays unreferenced; git's gc takes it."""
    head = _git(repo, "rev-parse", "HEAD").strip()
    if not overlay_paths(repo):
        return head
    env = dict(gitenv.without_repo_env(os.environ), GIT_AUTHOR_NAME="kit",
               GIT_AUTHOR_EMAIL="kit@invalid", GIT_COMMITTER_NAME="kit",
               GIT_COMMITTER_EMAIL="kit@invalid")
    with tempfile.TemporaryDirectory(prefix="meclaw-pre-") as tmp:
        index = os.path.join(tmp, "index")
        own = _git(repo, "rev-parse", "--path-format=absolute", "--git-path", "index").strip()
        if os.path.isfile(own):
            shutil.copyfile(own, index)   # the stat cache: `add -A` hashes changes only
        env["GIT_INDEX_FILE"] = index

        def git(*args):
            res = subprocess.run(["git", "-C", repo] + list(args), capture_output=True,
                                 text=True, env=env)
            if res.returncode != 0:
                raise RuntimeError("git %s: %s" % (args[0], res.stderr.strip()))
            return res.stdout.strip()
        if not os.path.isfile(own):
            git("read-tree", head)
        git("add", "-A")
        return git("commit-tree", git("write-tree"), "-p", head, "-m", "pre: worktree")


def lifted_check(repo, strand, wave=None):
    """GH #1199 R1.2: the merge's refusal `lifted_bans` before the gate -- the
    same code (`merge.lifted_problem`), over the worktree. The gh877 merge
    (16.10.) met its 13 hits only at the merge point. [] outside a wave strand
    (no wave knows `strand`): there is nothing the merge would grade. Files and
    declarations come from one tree, the worktree commit: an uncommitted
    `lifted` or `flaky_fix` counts here as it will at the merge (I1 of the
    v2-r3-bans re-check)."""
    if not strand:
        return []
    from pipeline import merge, turnaround
    t0 = time.monotonic()
    try:
        rev = worktree_rev(repo)
    except RuntimeError as exc:
        return [Result("lifted-bans", time.monotonic() - t0, "RED",
                       "cannot grade the lifted files: %s" % exc)]
    try:
        s = merge.Strand(repo, merge.strand_name(strand),
                         wave or turnaround.branch_wave(repo), rev=rev)
    except merge.Refused as exc:
        if exc.reason == "no_wave":
            return []
        return [Result("lifted-bans", time.monotonic() - t0, "RED", exc.text)]
    why = merge.lifted_problem(s, rev)
    return [Result("lifted-bans", time.monotonic() - t0, "RED" if why else "GREEN", why or "")]


REPO = "meclaw"


def _by_check(checks):
    """One verdict and one duration per check: RED wins, a check of NOTEs is NOTE."""
    out = {}
    for c in checks:
        cur = out.setdefault(c["check"], {"verdicts": [], "secs": 0.0, "red": [], "tests": [],
                                          "seed": None})
        cur["verdicts"].append(c["verdict"])
        cur["secs"] += c["secs"]
        if c["verdict"] == "RED":
            cur["red"].append(c.get("text") or "")
            cur["tests"] += c.get("tests") or []
            if c.get("seed") is not None:
                cur["seed"] = c["seed"]
    for cur in out.values():
        v = cur.pop("verdicts")
        cur["verdict"] = "RED" if "RED" in v else ("NOTE" if set(v) == {"NOTE"} else "GREEN")
        cur["secs"] = round(cur["secs"], 3)
    return out


LANE_CHECKS = ("clippy", "test-binaries")


def record_pre(db, doc, repo):
    """The pre-run as a workpackage `mode: pre` through the W0 store API; returns its run.

    One transaction (W4 re-check): a break halfway left the workpackage
    `active` without `pass_ended`; now the pre-run is in the store whole or
    not at all."""
    with store.tx(db):
        return _record_pre(db, doc, repo)


def _record_pre(db, doc, repo):
    run = "run-%s" % uuid.uuid4().hex[:12]
    at = doc["at"]
    checks = _by_check(doc["checks"])
    runner = doc.get("lane") or "local"
    rev = _git(repo, "rev-parse", "HEAD").strip()
    dirty = bool(overlay_paths(repo))
    wp_doc = {"repo": REPO, "mode": "pre", "stage": "pre", "strand": doc.get("strand"),
              "wave": None, "rev": rev, "base": doc["base"], "tree": doc["tree_hash"],
              "dirty": dirty, "lane": doc.get("lane"), "archive": None,
              "plan": sorted(checks), "owner_decisions": [], "plan_reason": {},
              "run": run}
    wp = store.item_create(db, "workpackage", "pre %s %s" % (doc.get("strand") or "-",
                                                             doc["tree_hash"][:8]),
                           doc=wp_doc, at=at)
    ver = store.item_transition(db, wp["id"], "planned", "active", wp["version"], at=at)
    events.emit(db, "pass_planned", "status",
                {"run": run, "mode": "pre", "repo": REPO, "rev": rev, "base": doc["base"],
                 "stations": sorted(checks), "reason": {}, "cache_known": 0, "dirty": dirty},
                run=run, item=wp["id"], at=at)
    events.emit(db, "run_dispatched", "note",
                {"run": run, "runner": runner, "tree": doc["tree_hash"], "attempt": 1,
                 "round": 1, "deadline_at": None, "ws": None},
                run=run, item=wp["id"], at=at)
    counts, lane_s = {}, 0.0
    for name in sorted(checks):
        c = checks[name]
        task = store.item_create(db, "task", name, parent=wp["id"], at=at)
        tr = store.run_open(db, task["id"], runner, key=task["key"], at=at)
        state = store.run_close(db, tr, c["verdict"], run_s=c["secs"], at=at)
        tver = store.item_transition(db, task["id"], "open", "in_progress", task["version"], at=at)
        store.item_transition(db, task["id"], "in_progress", store.TASK_AFTER_RUN[state], tver,
                              reason=None if state == "done" else "red", at=at)
        scope = runner if name in LANE_CHECKS else "local"
        if name in LANE_CHECKS:
            lane_s += c["secs"]
        ended = {"run": run, "station": name, "verdict": c["verdict"], "secs": c["secs"],
                 "exit": 1 if c["verdict"] == "RED" else 0, "scope": scope}
        # Kit find C4: a red station keeps why (the gate's `reason`), and a
        # red unittest its tests and seed.
        if c["red"]:
            ended["reason"] = "; ".join(t for t in c["red"] if t)
        if name == "unittest" and c["verdict"] == "RED" and not c["tests"]:
            # No red test named: marked like the gate's C1, never "unknown" (fix15 H1).
            from pipeline import flakes
            ended["reason"] = "%s: %s" % (flakes.UNEXPLAINED, ended.get("reason", ""))
        if c["tests"]:  # names; the receipt's `tests` is a count dict (fix15 H3)
            ended["red_tests"] = sorted(set(c["tests"]))
        if c["seed"] is not None:
            ended["seed"] = c["seed"]
        events.emit(db, "station_ended", "status", ended, run=run, item=task["id"], at=at)
        counts[c["verdict"].lower()] = counts.get(c["verdict"].lower(), 0) + 1
    events.emit(db, "pass_ended", "status",
                {"run": run, "verdict": doc["verdict"], "secs": doc["secs"],
                 "lane_seconds": round(lane_s, 3), "critical_path_s": doc["secs"],
                 "rounds": 1, "cache_hits": 0, "stations": counts},
                run=run, item=wp["id"], at=at)
    store.item_transition(db, wp["id"], "active",
                          "finished" if doc["verdict"] == "GREEN" else "stopped", ver,
                          reason=None if doc["verdict"] == "GREEN" else "red", at=at)
    return run


def _emitter():
    """The W0 metrics emitter (`scripts/pipeline/metrics.py`), or None where it is absent."""
    try:
        from pipeline import metrics
    except ImportError:
        return None
    return metrics


def emit_pipe_pre(db, doc, run):
    """`pipe_pre {repo, strand, verdict} secs` through the W0 emitter; a NOTE text or ''."""
    m = _emitter()
    if m is None:
        return "pipe_pre not sent -- no W0 emitter (scripts/pipeline/metrics.py)"
    target = m.url()
    if not target:
        return ""
    try:
        m.post(target, [m.line("pipe_pre", (("repo", REPO), ("strand", doc.get("strand")),
                                            ("verdict", doc["verdict"])),
                               (("secs", doc["secs"]),), doc["at"])])
    except Exception as exc:  # metrics never fail a run (V0 section 8)
        if db is not None and run:
            events.emit(db, "metrics_failed", "finding",
                        {"run": run, "url_host": urllib.parse.urlsplit(target).hostname or "?",
                         "error": ("%s: %s" % (type(exc).__name__, exc))[:200]}, run=run)
        return ""
    return ""


def record_in_store(doc, repo):
    """Store and metric of a pre-run; the NOTE lines for what did not happen."""
    notes, db, run = [], None, None
    try:
        db = store.open()
        run = record_pre(db, doc, repo)
    except Exception as exc:  # the store never blocks a pre-run
        notes.append(("store", "store write failed: %s" % exc))
    doc["run"] = run
    try:
        note = emit_pipe_pre(db, doc, run)
    except Exception as exc:  # nor does the metric
        note = "pipe_pre failed: %s" % exc
    if note:
        notes.append(("metrics", note))
    if db is not None:
        store.close(db)
    return notes


def summarize(results, th, secs):
    # A NOTE is a finding to read, not a verdict (V0 section 5): a check that
    # only produced NOTEs is neither green nor part of the total (review M1).
    by_check = {}
    for r in results:
        if r.verdict != "NOTE":
            by_check.setdefault(r.check, []).append(r.verdict)
    green = sum(1 for v in by_check.values() if "RED" not in v)
    verdict = "GREEN" if green == len(by_check) else "RED"
    # re-check tv-bn M7c M1: an opt-out of the browser switch on the lane half
    mark = next((m for r in results if r.check == "test-binaries"
                 for m in [_opt_out_in(r.text)] if m), "")
    return green, len(by_check), verdict, "PRE-SUMMARY %s %d/%d %ds %s%s" % (
        th[:8], green, len(by_check), round(secs), verdict, " " + mark if mark else "")


def run_pre(repo, base=None, runner=None, allow_bump=None, strand=None, lane=None, out=print,
            fast=False):
    t0 = time.monotonic()
    repo = os.path.abspath(repo)
    base = base or locks.merge_base(repo)
    paths = diff_paths(repo, base)
    p = plan(paths, repo, base=base)
    ctx = {"base": base, "mode": "pre", "allow_bump": allow_bump}
    cmds = lane_commands(p, repo)
    if fast:
        # the local half only: no unit tests, and never the lane (review M2)
        p["unittests"] = []
        runner = None
    from pipeline import graph as graph_mod   # d82 vorlauf (#1689): the gate finds it
    stations = cheap_stations(paths, repo)
    why = selection(paths, repo, p, stations, fast=fast, lane=runner is not None)
    # D82 close (#1712): the graph is a daemon thread with a deadline -- a
    # held rev lock no longer holds pre (a pool joins its workers at the end)
    graph_box = {}
    graph_t = threading.Thread(target=lambda: graph_box.update(doc=graph_mod.prebuild(repo)),
                               daemon=True)
    graph_t.start()
    with concurrent.futures.ThreadPoolExecutor(max_workers=6) as pool:
        ut = pool.submit(unittest_half, p["unittests"], repo)
        gc = pool.submit(gate_checks, paths, repo, stations)
        gd = pool.submit(guards_check, repo)
        lf = pool.submit(longfirst_check, repo)
        lane_f = pool.submit(lane_half, cmds, runner) if (cmds and runner) else None
        results = local_half(paths, repo, ctx)
        results += turnaround_checks(repo, paths)
        results += tree_check(repo)
        results += lifted_check(repo, strand)
        results += gc.result()
        results += gd.result()
        results += lf.result()
        results += ut.result()
        if lane_f is not None:
            results += lane_f.result()
        graph_t.join(max(0.0, GRAPH_PREBUILD_DEADLINE_S - (time.monotonic() - t0)))
        prebuilt = graph_box.get("doc") or {
            "state": "skipped", "rev": None, "secs": round(time.monotonic() - t0, 3),
            "line": "not ready within %d s of pre's budget -- the gate builds it"
                    % GRAPH_PREBUILD_DEADLINE_S}
        results.append(Result("graph", prebuilt["secs"], "NOTE", prebuilt["line"]))
    if p.get("lint_error"):
        # the gate's plan refused this diff: the gate station would refuse too
        results.append(Result("lint-plan", 0, "RED", "gate plan: %s -- fix it, then "
                              "`strand.sh pre` again" % p["lint_error"]))
    lane_done = bool(cmds) and runner is not None
    reasons = []
    if cmds and runner is None:
        skipped = "--fast" if fast else "no lane held"   # `why` stays the selection
        results.append(Result("lane", 0, "NOTE", "pre: %s, cargo half skipped" % skipped))
        reasons.append("%s, cargo half skipped" % skipped)
    if allow_bump:
        reasons.append("allow-bump: %s" % allow_bump)
    if fast:
        reasons.append("fast: local half only")
    th = tree_hash(repo)
    from pipeline import turnaround
    head = _git(repo, "rev-parse", "HEAD").strip()
    overlay = turnaround.overlay_digests(repo, overlay_paths(repo))
    secs = time.monotonic() - t0
    green, total, verdict, summary = summarize(results, th, secs)
    doc = {"tree_hash": th, "at": _now().isoformat().replace("+00:00", "Z"),
           "verdict": verdict, "lane_half": lane_done or not cmds, "reasons": reasons,
           "mode": "pre", "stage": "pre", "strand": strand, "lane": lane, "base": base,
           "secs": round(secs, 3), "green": green, "total": total,
           "diff_lines": locks.diff_lines(repo, base), "plan": p,
           "checks": [r.as_json() for r in results], "head": head, "overlay": overlay,
           "graph": prebuilt, "why": why}
    for check, note in record_in_store(doc, repo):
        results.append(Result(check, 0, "NOTE", note))
    for r in results:
        out(r.line())
    write_stamp(repo, doc)
    out(summary)
    return doc


def register(sub):
    sp = sub.add_parser("pre", help="the pre-run before a strand gate (stamp)")
    _args(sp)
    sp.set_defaults(func=_cmd)


def _args(ap):
    ap.add_argument("--repo", default=None)
    ap.add_argument("--base", default=None)
    ap.add_argument("--strand", default=None)
    ap.add_argument("--lane", default=None, help="the held lane's name")
    ap.add_argument("--lane-target", default=None, help="its ssh target")
    ap.add_argument("--no-lane", action="store_true")
    ap.add_argument("--fast", action="store_true",
                    help="the local half only: no lane, no unit tests")
    ap.add_argument("--allow-bump", default=None, metavar="REASON")
    ap.add_argument("--tree-hash", action="store_true", help="print the tree hash and exit")
    ap.add_argument("--stamp-check", action="store_true",
                    help="exit 0 with a fresh GREEN stamp of this tree, 2 otherwise")
    ap.add_argument("--lifted-check", action="store_true",
                    help="the check lifted-bans alone (strand.sh report): its line, "
                         "exit 1 on RED")
    ap.add_argument("--wave", default=None, help="the strand's wave (--lifted-check)")
    ap.add_argument("--why", action="store_true",
                    help="say what this diff runs and what not, and why; runs nothing")


def _cmd(args):
    repo = os.path.abspath(args.repo or _git(os.getcwd(), "rev-parse", "--show-toplevel").strip()
                           or REPO_ROOT)
    if args.tree_hash:
        print(tree_hash(repo))
        return 0
    if args.stamp_check:
        ok, line = stamp_status(repo)
        print(line, file=sys.stdout if ok else sys.stderr)
        return 0 if ok else 2
    if args.lifted_check:
        got = lifted_check(repo, args.strand, args.wave)
        for r in got:
            print(r.line())
        return 1 if any(r.verdict == "RED" for r in got) else 0
    if args.why:
        base = args.base or locks.merge_base(repo)
        paths = diff_paths(repo, base)
        p = plan(paths, repo, base=base)
        lane_ = bool(args.lane_target) and not args.no_lane
        for s in selection(paths, repo, p, cheap_stations(paths, repo), fast=args.fast, lane=lane_):
            print("WHY %s %s %s" % (s["check"], "RUN" if s["run"] else "SKIP", s["why"]))
        return 0
    runner = None
    if args.lane_target and not args.no_lane and not args.fast:
        runner = ssh_runner(args.lane_target, args.strand or "pre", repo)
    doc = run_pre(repo, base=args.base, runner=runner, allow_bump=args.allow_bump,
                  strand=args.strand, lane=args.lane, fast=args.fast)
    return 0 if doc["verdict"] == "GREEN" else 1


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    _args(ap)
    return _cmd(ap.parse_args(argv))


if __name__ == "__main__":
    sys.exit(main())
