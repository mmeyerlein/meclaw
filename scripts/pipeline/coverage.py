"""`pipeline coverage` -- the coverage map: which test part executes which file (W6, GH #1120).

WHY THIS EXISTS
===============
On crate level a change in a lib crate plans every binary that depends on it
(`rdeps`). The map makes the strand gate file-level without a model: a nightly
profile run (`cargo llvm-cov nextest --no-report`) on a lane, one profile per
test (`coverage_runner.sh` names it after NEXTEST_BINARY_ID/NEXTEST_TEST_NAME),
merged per test PART -- a module of a harness or lib binary, else the whole
binary, the unit the cache runs (V0 section 2 `cache`) -- and exported per part
to the source files it executed (`llvm-cov export -format=lcov -summary-only`).

    {"schema": "meclaw.pipeline.coverage/1", "rev", "built_at", "runner",
     "granularity": "module"|"binary", "secs", "tests": <profiles>,
     "parts": [{"binary", "module"|null, "files": {path: lines_hit}}],
     "binaries_without_tests": [<binary ids of `nextest list` that run no test>]}

The map counts red tests too (their path ran), but red tests make its verdict
RED (welle-tb S1 C-Beleg, KR-TB-1 a): the build on the end tip of a wave is the
full suite of that wave. `aggregate --nextest-log` reads the names of the red
tests from the nextest log; `build` writes `process_finding coverage_red` with
them and exits `RED_EXIT`. A map is GREEN only when complete, RED on nextest exit 100 or a named red
test, else INCOMPLETE. A build never replaces a GREEN map of the same rev with
a RED or INCOMPLETE one (GH #1554): the GREEN map stays installed, the run's
finding and exit are as above, its map lies in `--out-dir` until the next
build there and no `coverage_built` is journaled for it. Older than 7 days, a map is stale
and `impact` falls back to `rdeps`. With no lane up the run switches none on
(rulings.md 2) and says so (exit 3), no finding. A lane without llvm-tools is `TOOL_EXIT` and
`process_finding coverage_tool_missing`, the lane named.

On demand (OR-W1-P-22, owner ruling R-W1-5; it settles the suspension R-79-11):
the night builds a map only when a Rust path moved on master since the last
GREEN map, `wave close` judges none, and a build by hand stays as it is.
"""

import argparse
import concurrent.futures
import datetime
import json
import os
import pathlib
import re
import shlex
import subprocess
import sys
import time

_SCRIPTS = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if _SCRIPTS not in sys.path:
    sys.path.insert(0, _SCRIPTS)

from pipeline import browser_cover, cpus, spawn_closure  # noqa: E402

SCHEMA = "meclaw.pipeline.coverage/1"
STALE_DAYS = 7
# `build` exit for a map with red tests: never 0 (green), 1 (incomplete), 2 (broken
# map), 3 (lane not up) or 5 (refused lane) -- the night and the wave tell it apart.
RED_EXIT = 6
# `build` exit for a lane without the coverage tools (llvm-tools): the host part
# `coverage_host.sh` ends with it, `build` journals `process_finding
# coverage_tool_missing` with the lane and passes it on -- never a silent 0
# (V2-A2, welle-val2: build02 without llvm-tools read as a finished build).
TOOL_EXIT = 7
RED_NEXTEST_EXIT = 100  # nextest: the run finished, tests failed
VERDICTS = ("GREEN", "RED", "INCOMPLETE")
# nextest's final status line of a red test (with or without the `(n/m)` counter or a
# `[try]` slot): `FAIL [ 2.300s] (2/4) <binary-id> <test>`; `TRY n FAIL` lines of a
# retried test are not matched (a later pass makes it FLAKY, a last fail repeats as FAIL)
_RED_LINE = re.compile(r"^\s*(?:FAIL|TIMEOUT|SIGSEGV|SIGABRT|SIGKILL|SIGBUS|SIGILL|ABORT|LEAK-FAIL)"
                       r"\s+\[\s*[\d.]+s\]\s+(?:\[[^\]]*\]\s+)?(?:\(\s*\d+/\d+\)\s+)?"
                       r"(\S+)\s+(\S+)\s*$")
# a retried test's try (`TRY n FAIL|PASS ...`) and its FLAKY end line: a test
# whose LAST such line is a fail is red (retries from a flake override, S4)
_TRY_LINE = re.compile(r"^\s*(?:TRY\s+\d+\s+(PASS|FAIL|TIMEOUT|SIGSEGV|SIGABRT|SIGKILL|ABORT)"
                       r"|(FLAKY)\s+\d+/\d+)"
                       r"\s+\[\s*[\d.]+s\]\s+(?:\[[^\]]*\]\s+)?(?:\(\s*\d+/\d+\)\s+)?"
                       r"(\S+)\s+(\S+)\s*$")
DEADLINE_S = 7200   # the outer `timeout` of a lane run: LANE_DEADLINE_S + 200
# d59-2 local V3 e: the host part's deadline per transport -- 7 000 s on a lane
# as before, 4 h on `local` (`MECLAW_COVERAGE_DEADLINE_S` overrides both; no
# measurement of a full local run yet, step `messung`); a local run waits at
# most LOCK_WAIT_S for the machine's cargo lock (`MECLAW_COVERAGE_LOCK_WAIT_S`)
LANE_DEADLINE_S = 7000
LOCAL_DEADLINE_S = 4 * 3600
LOCK_WAIT_S = 3600
# `timeout --kill-after` of the lane run: the build may live this long past
# its outer timeout, and the outer timeout starts after the token check
KILL_AFTER_S = 60
# covlane review m1: the lane lease outlives the kill of the build by this
# much beyond `KILL_AFTER_S` (the token check before the lane run)
LEASE_MARGIN_S = 60
RUNNER = "scripts/pipeline/coverage_runner.sh"
LANE_SCRIPT = "scripts/pipeline/coverage_lane.sh"


# --- parsing ----------------------------------------------------------------

def parse_lcov(text, root=None):
    """`{repo-relative path: lines hit}` of an lcov export (LH, else DA > 0).

    Files outside `root` (the registry, the toolchain) are dropped; with no
    `root`, paths are kept as they stand.
    """
    out = {}
    cur, hit, da = None, None, 0
    prefix = (str(root).rstrip("/") + "/") if root else None
    for line in text.splitlines():
        if line.startswith("SF:"):
            cur, hit, da = line[3:], None, 0
        elif line.startswith("LH:") and cur is not None:
            hit = int(line[3:] or 0)
        elif line.startswith("DA:") and cur is not None:
            try:
                if int(line.split(",")[1]) > 0:
                    da += 1
            except (IndexError, ValueError):
                pass
        elif line == "end_of_record" and cur is not None:
            path = cur
            if prefix:
                if not path.startswith(prefix):
                    cur = None
                    continue
                path = path[len(prefix):]
            out[path] = hit if hit is not None else da
            cur = None
    return out


def granularity_of(binary, harness_bins):
    """`module` for lib unit-test binaries and harness binaries, `binary` for a flat test file."""
    return "module" if ("::" not in binary or binary in harness_bins) else "binary"


def profile_parts(base, harness_bins=()):
    """`{(binary, module|None): [profile files]}` under the runner's profile directory."""
    base = pathlib.Path(base)
    parts = {}
    if not base.is_dir():
        return parts
    for bdir in sorted(p for p in base.iterdir() if p.is_dir() and not p.name.startswith("_")):
        binary = bdir.name.replace("@", "/")  # the runner writes `/` of a bin id as `@`
        fine = granularity_of(binary, set(harness_bins)) == "module"
        for mdir in sorted(p for p in bdir.iterdir() if p.is_dir()):
            module = mdir.name if fine and mdir.name != "_binary" else None
            files = sorted(str(f) for f in mdir.rglob("*") if f.suffix in (".profdata", ".profraw"))
            if files:
                parts.setdefault((binary, module), []).extend(files)
    return parts


# --- aggregation (runs on the lane, next to the instrumented binaries) ------

def _export_part(key, files, objects, work, profdata, llvm_cov, root):
    binary, module = key
    obj = objects.get(binary)
    if not obj:
        # a profile without its binary is a part the map cannot measure: an
        # error, never a silently empty part (review C1)
        raise LookupError("no object for %s (not in `nextest list`)" % binary)
    tag = re.sub(r"[^A-Za-z0-9_.-]", "_", "%s__%s" % (binary, module or "_"))
    merged = os.path.join(work, tag + ".profdata")
    subprocess.run([profdata, "merge", "-sparse", "-o", merged] + files,
                   check=True, capture_output=True)
    extra = []
    for other in objects.get("_bins", []):
        extra += ["-object", other]
    out = subprocess.run([llvm_cov, "export", "-format=lcov", "-summary-only",
                          "-instr-profile", merged, obj] + extra,
                         check=True, capture_output=True, text=True)
    os.remove(merged)
    return key, parse_lcov(out.stdout, root)


def aggregate(base, objects, root, jobs=None, profdata="llvm-profdata", llvm_cov="llvm-cov",
              harness_bins=()):
    """Merge every part's profiles and export them: `(parts, errors)`.

    `parts` is the `parts` list of the map; `errors` names every part that
    could not be measured (no object, a failed merge or export). They are
    COUNTED, never dropped: a map with one error is not complete (review C1).
    """
    parts = profile_parts(base, harness_bins)
    work = os.path.join(base, "_merged")
    os.makedirs(work, exist_ok=True)
    out, errors = [], []
    with concurrent.futures.ThreadPoolExecutor(max_workers=jobs or cpus.threads()) as pool:
        futs = {pool.submit(_export_part, k, v, objects, work, profdata, llvm_cov, root): k
                for k, v in sorted(parts.items())}
        for f in concurrent.futures.as_completed(futs):
            binary, module = futs[f]
            try:
                _, files = f.result()
            except LookupError as exc:
                errors.append(str(exc))
                continue
            except subprocess.CalledProcessError as exc:
                errors.append("%s %s: exit %s" % (binary, module or "_", exc.returncode))
                continue
            except OSError as exc:
                errors.append("%s %s: %s" % (binary, module or "_", exc))
                continue
            out.append({"binary": binary, "module": module,
                        "files": {p: n for p, n in sorted(files.items()) if n > 0}})
    return sorted(out, key=lambda p: (p["binary"], p["module"] or "")), sorted(errors)


def expected_binaries(doc):
    """The test binaries of `nextest list` that run >= 1 test: the map must measure each."""
    out = []
    for bid, suite in sorted((doc.get("rust-suites") or {}).items()):
        for case in (suite.get("testcases") or {}).values():
            if case.get("ignored"):
                continue
            if (case.get("filter-match") or {}).get("status") == "mismatch":
                continue
            out.append(bid)
            break
    return out


def binaries_without_tests(doc):
    """The test binaries of `nextest list` that run no test: the counterpart of
    `expected_binaries`. Their ignored tests (the `*_measure` perf binaries, a
    binary of browser locks only) leave them out of every map; the map names
    them, so `night.binaries_changed` stops calling them new every night
    (d59-2 V8, #1487; Dossier 59 section 7a)."""
    return sorted(set(doc.get("rust-suites") or {}) - set(expected_binaries(doc)))


def run_ok(rc):
    """Did nextest run to its end, green? Only exit 0 counts: red tests (100), a
    timeout (124), a kill (137, negative) or any other exit make the map incomplete."""
    return rc == 0


def _foreign_exit(rc):
    """A child's exit passed on: RED_EXIT is ours alone (the night reads it as
    RED and journals coverage_red) -- a foreign 6 (rsync) is a failed build, 1
    (re-check H2 m2)."""
    return 1 if rc == RED_EXIT else rc


def red_tests_from_log(path):
    """The red tests of a nextest log as `<binary-id> <test>`, in log order, each once;
    None when the log cannot be read (the caller then knows no names, never "none")."""
    try:
        with open(path, encoding="utf-8", errors="replace") as fh:
            lines = fh.read().splitlines()
    except OSError:
        return None
    order, red, tried = [], set(), {}
    for line in lines:
        m = _RED_LINE.match(line)
        if m:
            name = "%s %s" % (m.group(1), m.group(2))
            red.add(name)
        else:
            m = _TRY_LINE.match(line)
            if not m:
                continue
            # re-check H2 m4: the last try of a retried test decides
            name = "%s %s" % (m.group(3), m.group(4))
            tried[name] = m.group(1) not in (None, "PASS")
        if name not in order:
            order.append(name)
    return [n for n in order if n in red or tried.get(n)]


def verdict_of(cov):
    """GREEN, RED or INCOMPLETE of a map. GREEN needs `complete` (a map's own GREEN
    word never stands in for it); RED is a map with red tests; else INCOMPLETE."""
    if not cov:
        return "INCOMPLETE"
    if cov.get("verdict") == "RED" or cov.get("red_tests"):
        return "RED"
    return "GREEN" if is_complete(cov) else "INCOMPLETE"


def _shown(names, n=5):
    return ", ".join(names[:n]) + (" (+%d)" % (len(names) - n) if len(names) > n else "")


def objects_from_nextest_list(doc):
    """`{binary_id: path, "_bins": [workspace executables]}` from `cargo nextest list --message-format json`.

    The executables (`non-test-binaries`, e.g. `meclaw`) go to every export as
    extra objects: tests that boot a colony run them as child processes, and
    the child writes its profile into the test's directory (it inherits
    LLVM_PROFILE_FILE).
    """
    out, bins = {}, []
    for bid, suite in sorted((doc.get("rust-suites") or {}).items()):
        if suite.get("binary-path"):
            out[bid] = suite["binary-path"]
    meta = doc.get("rust-build-meta") or {}
    target = meta.get("target-directory") or ""
    for entries in (meta.get("non-test-binaries") or {}).values():
        for e in entries:
            # nextest names a bin target `bin-exe` (S1b, #1165: asking for
            # `bin` left this list empty and every child unmeasured)
            if e.get("kind") in ("bin", "bin-exe") and e.get("path"):
                path = e["path"]
                bins.append(path if os.path.isabs(path) else os.path.join(target, path))
    out["_bins"] = sorted(set(bins))
    return out


def profiles_per_binary(base):
    """`{binary: n}` -- the profile files each binary left under the runner's directory."""
    out = {}
    for (binary, _), files in profile_parts(base).items():
        out[binary] = out.get(binary, 0) + len(files)
    return out


def incomplete_reasons(run_ok, nextest_exit, errors, measured, expected, expected_ids,
                       profiles, measured_ids=None):
    """Why a map is not complete -- empty when it is."""
    out = []
    if not run_ok:
        out.append("nextest exit %s" % nextest_exit if nextest_exit is not None
                   else "run not finished")
    if errors:
        out.append("%d part errors" % len(errors))
    if expected_ids is not None and measured_ids is not None:
        # by set, not by count (review minor): a measured binary nobody
        # expected never stands in for an expected one that is missing
        missing = sorted(set(expected_ids) - set(measured_ids))
        if missing:
            shown = ", ".join(missing[:5]) + (" (+%d)" % (len(missing) - 5)
                                              if len(missing) > 5 else "")
            want = len(set(expected_ids))
            out.append("%d/%d binaries measured (missing: %s)"
                       % (want - len(missing), want, shown))
    elif measured < expected:
        out.append("%d/%d binaries measured" % (measured, expected))
    if profiles is not None:
        if not sum(profiles.values()):
            out.append("0 profiles")
        ids = list(expected_ids or [])
        empty = [b for b in ids if not profiles.get(b)]
        if empty:
            shown = ", ".join(empty[:5]) + (" (+%d)" % (len(empty) - 5) if len(empty) > 5 else "")
            out.append("no profiles for %d/%d binaries: %s" % (len(empty), len(ids), shown))
    return out


def coverage_map(rev, runner, parts, secs, tests, built_at=None, expected=None, errors=(),
                 run_ok=True, expected_ids=None, profiles=None, nextest_exit=None,
                 red_tests=None, without_tests=None):
    """The map. `complete` only when the run finished green (`run_ok`), no part
    had an error, every expected binary was measured and -- given `profiles`
    (`profiles_per_binary`) -- left >= 1 profile; `incomplete` names each
    reason. `impact` narrows by a complete map of the matching rev only (review C1).
    `red_tests` (`red_tests_from_log`; None = no log read) and nextest exit 100
    make the `verdict` RED; a RED run without a name in the log says so.
    `without_tests` (`binaries_without_tests`; None = not known) becomes the
    field `binaries_without_tests`; a map without it behaves as before."""
    mods = any(p["module"] for p in parts)
    measured_ids = {p["binary"] for p in parts}
    measured = len(measured_ids)
    if expected is None:
        expected = measured if expected_ids is None else len(expected_ids)
    errors = list(errors)
    why = incomplete_reasons(run_ok, nextest_exit, errors, measured, expected, expected_ids,
                             profiles, measured_ids=measured_ids)
    reds = list(red_tests or [])
    red = bool(reds) or nextest_exit == RED_NEXTEST_EXIT
    if reds:
        why.append("%d red tests: %s" % (len(reds), _shown(reds)))
    elif red and red_tests is not None:
        why.append("red tests (no name found in the nextest log)")
    cov = {"schema": SCHEMA, "rev": rev,
           "built_at": built_at or time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
           "runner": runner, "granularity": "module" if mods else "binary",
           "secs": round(secs, 1), "tests": tests, "parts": parts,
           "binaries_expected": expected, "binaries_measured": measured,
           "errors": len(errors), "error_list": errors[:50], "run_ok": bool(run_ok),
           "incomplete": why, "complete": not why, "red_tests": reds,
           "verdict": "RED" if red else ("INCOMPLETE" if why else "GREEN")}
    if without_tests is not None:
        cov["binaries_without_tests"] = sorted(without_tests)
    return cov


def load_map(path):
    """`(map, None)`, or `(None, why)` for a file that is missing, no JSON or
    no map (review minor: a broken file was a traceback) -- one line for the
    caller to print, never a half-read map."""
    try:
        with open(path, encoding="utf-8") as fh:
            cov = json.load(fh)
    except OSError as exc:
        return None, "no coverage map %s (%s)" % (path, exc.strerror or exc)
    except ValueError as exc:
        return None, "broken coverage map %s (%s)" % (path, str(exc).splitlines()[0])
    if not isinstance(cov, dict) or not isinstance(cov.get("parts"), list) or "rev" not in cov:
        return None, "broken coverage map %s (no `rev` or `parts`)" % path
    return cov, None


def map_path(rev, map_dir=None):
    """Where `build` writes `coverage-<rev>.json`: `map_dir`, else the directory
    `narrow.newest_map()` reads (`narrow.coverage_dir()`). The lane output
    (`--out-dir`, coverage.json and the rest) stays where it is."""
    from pipeline import narrow
    return pathlib.Path(map_dir or narrow.coverage_dir()) / ("coverage-%s.json" % rev)


def keeps_green(path, cov):
    """True when the map at `path` is GREEN (`verdict_of`, the reading of `wave
    close`) and `cov` of the same rev is not: `build` never replaces a GREEN map
    with a RED or INCOMPLETE one (GH #1554). A GREEN run replaces as before."""
    if verdict_of(cov) == "GREEN":
        return False
    old, _why = load_map(path)
    return bool(old) and old.get("rev") == cov.get("rev") and verdict_of(old) == "GREEN"


def is_complete(cov):
    """A map proved complete. A map without the field (older than C1) is not."""
    return bool(cov) and cov.get("complete") is True


def count_profiles(base):
    return sum(1 for f in pathlib.Path(base).rglob("*.profdata") if "_merged" not in f.parts)


# --- staleness and findings -------------------------------------------------

def age_days(cov, now=None):
    now = now or datetime.datetime.now(datetime.timezone.utc)
    at = datetime.datetime.fromisoformat(cov["built_at"].replace("Z", "+00:00"))
    return (now - at).total_seconds() / 86400.0


def check_stale(cov, now=None, db=None, db_path=None):
    """True when the map is older than 7 days. No finding (OR-W1-P-22): a stale
    map blocks nothing, the narrowing plans wider and says so in one line.
    `db`/`db_path` are accepted for the callers and read by nothing."""
    return age_days(cov, now) > STALE_DAYS


def _finding(rule, subject, value, threshold, since, db=None, db_path=None, extra=None):
    from pipeline import events, store
    own = db is None
    if own:
        db = store.open(db_path)
    try:
        with store.tx(db):
            events.emit(db, "process_finding", "finding",
                        dict(extra or {}, rule=rule, subject=subject, value=value,
                             threshold=threshold, since=since))
    finally:
        if own:
            store.close(db)


def built(cov, db=None, db_path=None):
    """Journal `coverage_built` (V0 section 3) for a finished map."""
    from pipeline import events, store
    own = db is None
    if own:
        db = store.open(db_path)
    data = {"rev": cov["rev"], "runner": cov["runner"], "secs": cov["secs"],
            "tests": cov["tests"], "files": len({f for p in cov["parts"] for f in p["files"]}),
            "edges": sum(len(p["files"]) for p in cov["parts"]),
            "granularity": cov["granularity"]}
    if cov.get("browsers_opt_out") is not None:  # re-check tv-bn M7c M1: the hole is named
        data["browsers_opt_out"] = cov["browsers_opt_out"]
    if cov.get("carried_from"):  # GH #1461: a carried map names the run that measured it
        data["carried_from"] = cov["carried_from"]
    if cov.get("host"):  # d59-2 local V5: the limits a local run ran under
        data["host"] = cov["host"]
    try:
        with store.tx(db):
            events.emit(db, "coverage_built", "status", data)
    finally:
        if own:
            store.close(db)
    return data


# --- carry (GH #1461) ---------------------------------------------------------
# The night of 2026-11-10 re-measured the whole suite on a lane for 41 min
# (2 447 s, 45 min with sync and export) because master had moved -- by 324 files under `plans/`, a diff the
# resolver selects no test for (`gate_plan.test_terms` -> {}). When no test is
# selected, no test part can execute anything else than it did at the map's
# rev: the newest clean GREEN map is carried to HEAD without a run. Every doubt
# -- no clean GREEN base, a rev outside the repository, HEAD not the named
# branch, one selected term -- carries nothing and the caller builds as before.

def _rev(repo, name):
    """The commit `name` names in `repo`, or None."""
    r = subprocess.run(["git", "-C", str(repo), "rev-parse", "--verify", "-q", name + "^{commit}"],
                       capture_output=True, text=True)
    return (r.stdout.strip() or None) if r.returncode == 0 else None


def _tree_metadata(repo):
    """The cached `cargo metadata` of `repo` (`gate.metadata_path`), or None --
    without it `night.binaries_changed` claims nothing and `map_fits` still
    refuses a map whose binaries HEAD lacks."""
    from pipeline import gate as _gate
    try:
        with open(_gate.metadata_path(str(repo)), encoding="utf-8") as fh:
            meta = json.load(fh)
    except (OSError, ValueError):
        return None
    return meta if isinstance(meta, dict) else None


def carry(repo, map_dir=None, db=None, db_path=None, now=None, branch=None, metadata=None,
          write=True):
    """`(map, line)` of the map on HEAD of `repo`, carried from the newest clean
    GREEN map when the diff between them selects no test, or `(None, why)`.

    `branch`: HEAD must be that branch's tip -- the resolver reads the
    checked-out tree, so a diff to any other rev would be judged against files
    it never looked at. `metadata`: the tree's `cargo metadata` (default: the
    cached one); a binary list that no longer matches the base is measured.
    The carried map keeps the parts of its base, says `runner` "carry" and
    `secs` 0, names the measuring run in `carried_from` and is journaled
    `coverage_built`; a map already on HEAD is returned as it is, nothing written.
    `write=False` only judges (`wave close --dry-run`, d59-2 V7): the map it
    would carry, a line that says "would carry", no file, no journal row."""
    from pipeline import narrow
    base, why = narrow.newest_map(map_dir)
    if base is None:
        return None, why
    verdict = verdict_of(base)
    if verdict != "GREEN":
        return None, "the newest map %s is %s -- no base to carry" % (str(base["rev"])[:9], verdict)
    head = _rev(repo, "HEAD")
    if head is None:
        return None, "no HEAD in %s" % repo
    if branch and _rev(repo, branch) != head:
        return None, ("HEAD of %s is not %s -- the resolver reads the checked-out tree, "
                      "no carry to another rev" % (repo, branch))
    if base["rev"] == head:
        return base, "map %s is already on HEAD -- nothing to carry" % head[:9]
    from pipeline import night as _night  # noqa: PLC0415 -- night imports this module
    _changed, gone, _new = _night.binaries_changed(
        base, metadata if metadata is not None else _tree_metadata(repo))
    # review M1: a binary the map names and the tree lacks (a fold, a deleted
    # test) is measured, never carried. `new` does not refuse: a test file added
    # since the base selects its own binary in the resolver, and the tree holds
    # binaries no map ever measures (the three `*_measure` perf binaries, probe
    # of 2026-11-10 against 21a4766d1) -- refusing on them would never carry.
    if gone:
        return None, "the binary list changed since map %s (gone %s)" % (
            str(base["rev"])[:9], ", ".join(gone[:3]))
    # `--no-renames` (review I1): with git's rename detection a moved file named its
    # target only -- `templates/access/config.json` moved under `plans/` selected
    # nothing, its old place 240 terms. The gate diffs the same way (plan.py).
    # The tracked changes of the checked-out tree join the diff (review M2): the
    # resolver reads that tree, so a reader edited there is judged, not assumed.
    def _names(*argv):
        r = subprocess.run(["git", "-C", str(repo), "diff", "--no-renames", "--name-only", "-z"]
                           + list(argv) + ["--"], capture_output=True)
        if r.returncode != 0:
            return None
        return {p for p in r.stdout.decode("utf-8", "surrogateescape").split("\0") if p}
    paths = _names(base["rev"], head)
    if paths is None:
        return None, "map rev %s is not in %s -- no diff to judge" % (str(base["rev"])[:9], repo)
    overlay, gone_here = _names("HEAD"), _names("--diff-filter=D", "HEAD")
    if overlay is None or gone_here is None:
        return None, "the tracked changes of %s cannot be read -- no carry" % repo
    if gone_here:
        # re-check N1: a file deleted in the tree is invisible to the resolver,
        # which reads the tree -- a test reader gone there would select nothing
        return None, "the checked-out tree deletes tracked files (%s) -- no carry" % (
            _shown(sorted(gone_here), 3))
    committed = len(paths)
    paths |= overlay
    import gate_plan  # noqa: PLC0415 -- the resolver only when there is a diff to judge
    terms = gate_plan.test_terms(sorted(paths), repo=str(repo))
    if terms:
        return None, "the diff %s..%s selects tests: %s" % (str(base["rev"])[:9], head[:9],
                                                             _shown(sorted(terms), 3))
    # review M3: a carry is no lane run; the measuring run lives on in `carried_from`
    origin = base.get("carried_from") or {"rev": base["rev"], "built_at": base.get("built_at"),
                                          "runner": base.get("runner"), "secs": base.get("secs")}
    cov = dict(base, rev=head, carried_from=origin, runner="carry", secs=0.0,
               built_at=now or time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()))
    line = ("carried from %s to %s without a run (%d files changed%s, the resolver selects "
            "no test)" % (str(origin["rev"])[:9], head[:9], committed,
                          " + %d in the tree" % len(overlay) if overlay else ""))
    if not write:
        return cov, "would carry" + line[len("carried"):]
    final = map_path(head, map_dir)
    final.parent.mkdir(parents=True, exist_ok=True)
    tmp = final.with_name(final.name + ".tmp")
    tmp.write_text(json.dumps(cov, sort_keys=True), encoding="utf-8")
    os.replace(tmp, final)
    built(cov, db=db, db_path=db_path)
    return cov, line


# --- lanes ------------------------------------------------------------------

def lanes_file():
    """The kit's host file: `MECLAW_LANES_FILE`, else `~/.config/meclaw/lanes` (strand.sh lanes_file)."""
    return os.environ.get("MECLAW_LANES_FILE") or os.path.expanduser("~/.config/meclaw/lanes")


def lane_entry(name, hosts=None):
    """`(ssh_target, {key: value})` of lane `name` from the host file, or `(None, {})`."""
    try:
        with open(hosts or lanes_file(), encoding="utf-8") as fh:
            for line in fh:
                cols = line.split("#", 1)[0].split()
                if cols and cols[0] == name and len(cols) > 1:
                    opts = dict(c.split("=", 1) for c in cols[2:] if "=" in c)
                    return cols[1], opts
    except OSError:
        pass
    return None, {}


def lane_ssh(name, hosts=None):
    """The ssh target of lane `name` from the host file (never hard-coded)."""
    return lane_entry(name, hosts)[0]


def lane_refused(ssh, opts):
    """Why the coverage run never goes to this lane, or None. R-59-2 (d59-2
    local V2): the owner's machine is a place for the map when the host file
    names it with transport `local` -- the engine then runs it inside the
    machine's limits (V3). An ssh lane of class egon would reach the owner's
    machine past them (review I2): refused."""
    if ssh != "local" and opts.get("class") == "egon":
        return "the lane is class egon over ssh (the owner's machine past its limits; transport local only)"
    return None


def _posint_env(name, default):
    v = os.environ.get(name, "")
    return int(v) if v.isdigit() and int(v) > 0 else default


def lane_deadlines(ssh):
    """`(host deadline, outer timeout)` in seconds for transport `ssh` (V3 e):
    the outer `timeout` carries the host deadline, on `local` also the wait
    cap of the cargo lock and the scope's margin of 120 s -- the deadline of
    the host part counts from the lock, never from the start of the wait."""
    if ssh == "local":
        host = _posint_env("MECLAW_COVERAGE_DEADLINE_S", LOCAL_DEADLINE_S)
        return host, host + _posint_env("MECLAW_COVERAGE_LOCK_WAIT_S", LOCK_WAIT_S) + 120 + 200
    host = _posint_env("MECLAW_COVERAGE_DEADLINE_S", LANE_DEADLINE_S)
    return host, host + (DEADLINE_S - LANE_DEADLINE_S)


def lane_env(name, opts):
    """The environment of the engine for lane `name` (d59-2 local V2): the
    settings of the host file as `strand.sh lane_settings` and `merge._lane`
    hand them over -- root (transport local), class, name, jobs, threads --
    plus `mem=<n>G` (the scope's MemoryMax, V3 d). Without them the engine's
    root fell back to /srv/target and its class to `box`."""
    from pipeline import merge
    env = dict(os.environ)
    env.pop("MECLAW_LANE_ROOT", None)   # the host file is the one truth
    try:
        env.update(merge._lane(name)[1])
    except merge.Refused:
        pass
    mem = str(opts.get("mem", "")).upper().rstrip("G")
    if mem.isdigit():
        env["MECLAW_LANE_MEM_G"] = mem
    return env


def resolve_rev(rev, repo=None):
    """The full SHA of commit `rev` in `repo` (default: this tree), or None when
    the repository does not have it (d59-2 local V1, O6). Popen, not `run`: the
    one resolution of a build, before anything leaves this tree."""
    repo = repo or os.path.dirname(_SCRIPTS)
    try:
        proc = subprocess.Popen(["git", "-C", repo, "rev-parse", "--verify", "--quiet",
                                 "%s^{commit}" % rev], stdout=subprocess.PIPE,
                                stderr=subprocess.DEVNULL, text=True)
        out, _ = proc.communicate(timeout=60)
    except (OSError, subprocess.TimeoutExpired):
        return None
    sha = out.strip()
    return sha if proc.returncode == 0 and re.fullmatch(r"[0-9a-f]{40}", sha) else None


def lane_up(ssh):
    """True when `ssh` answers; `local` is up without ssh (d59-2 local V2), an
    unknown lane never."""
    if ssh is None:
        return False
    if ssh == "local":
        return True
    try:
        from pipeline import lane  # the kit's narrow point (re-check tv-bn M7e B-M1)
        r = subprocess.run(lane.ssh_argv(ssh, "true", connect_timeout=5), capture_output=True, timeout=20)
        return r.returncode == 0
    except (OSError, subprocess.TimeoutExpired):
        return False


# --- CLI --------------------------------------------------------------------

def _holder(args):
    """The lease key of the build's strand: `--strand` in its `<wave>/<strand>`
    form (the night's and the kit's), "" otherwise -- no git process (the
    build's own subprocess calls stay the only ones)."""
    return args.strand if args.strand and "/" in args.strand else ""


def _refused(args, msg, code):
    """GH #1199 (kit find V2-A8): a build refused before its lane run says so
    on stderr AND stdout and at the lease; `code` is never 0."""
    from . import progress
    return progress.refuse("coverage build", msg, out=sys.stdout, err=sys.stderr,
                           holder=_holder(args), code=code, lane=getattr(args, "lane", "") or "")


def _pass(args, done, red):
    """`HH:MM:SS pass <done>/1 ...` flushed into the log and noted at the lease."""
    from . import progress
    line = progress.pass_line(done, 1, done, red)
    progress.emit(line, sys.stderr, sys.stdout)
    progress.beat(_holder(args), line, lane=getattr(args, "lane", "") or "")


def _cmd_coverage(args):
    if args.op == "aggregate":
        with open(args.objects, encoding="utf-8") as fh:
            objects = objects_from_nextest_list(json.load(fh))
        objects["_bins"] = spawn_closure.child_objects(objects["_bins"])   # S1b, #1165
        t0 = time.monotonic()
        harness = [b for b in (args.harness or "").split(",") if b]
        with open(args.objects, encoding="utf-8") as fh:
            listed = json.load(fh)
        expected = expected_binaries(listed)
        parts, errors = aggregate(args.profiles, objects, args.root, jobs=args.jobs,
                                  profdata=args.profdata, llvm_cov=args.llvm_cov,
                                  harness_bins=harness)
        cov = coverage_map(args.rev or "worktree", args.runner, parts,
                           args.secs + (time.monotonic() - t0), count_profiles(args.profiles),
                           expected=len(expected), errors=errors,
                           run_ok=run_ok(args.nextest_exit), expected_ids=expected,
                           profiles=profiles_per_binary(args.profiles),
                           nextest_exit=args.nextest_exit,
                           red_tests=(red_tests_from_log(args.nextest_log)
                                      if args.nextest_log else None),
                           without_tests=binaries_without_tests(listed))
        # S1b (#1165): which spawned bins the map proves -- only the build sets it
        cov[spawn_closure.FIELD] = spawn_closure.marker(parts, objects["_bins"], args.root)
        if getattr(args, "browser_junit", None):   # S1b ruling 10.10.: only the build proves a lock
            cov[browser_cover.FIELD] = browser_cover.marker(parts, args.browser_junit)
        pathlib.Path(args.out).write_text(json.dumps(cov, sort_keys=True), encoding="utf-8")
        print(json.dumps({k: cov[k] for k in ("rev", "granularity", "secs", "tests", "complete",
                                              "verdict", "red_tests",
                                              "binaries_expected", "binaries_measured",
                                              "errors", "incomplete")}))
        return 0
    if args.op == "carry":   # GH #1461: no run when the diff selects no test
        try:
            cov, line = carry(getattr(args, "repo", None) or os.path.dirname(_SCRIPTS),
                              map_dir=getattr(args, "map_dir", None), db_path=args.db,
                              branch=getattr(args, "branch", None))
        except Exception as exc:  # noqa: BLE001 -- review M6: a reason, never a traceback
            cov, line = None, "carry failed: %s" % exc
        if cov is None:
            print("coverage: not carried: %s" % line, file=sys.stderr)
            return 1
        print("coverage: %s" % line)
        return 0
    if args.op in ("stale", "journal"):
        cov, why = load_map(args.map)
        if why:
            print("coverage: %s" % why, file=sys.stderr)
            return 2
    if args.op == "stale":
        stale = check_stale(cov, db_path=args.db)
        print("stale" if stale else "fresh")
        return 1 if stale else 0
    if args.op == "journal":
        print(json.dumps(built(cov, db_path=args.db)))
        return 0
    # build: on a lane or the owner's machine (transport local, R-59-2), never
    # switching a lane on
    # d59-2 local V1 (O6): the map measures a commit, never the calling tree --
    # 25 of 72 maps in the store were `-dirty` and no reader took them. `--rev`
    # resolves ONCE to a full SHA here and travels down to the host part; the
    # probe of the browser locks alone keeps the tree with its overlay.
    rev = getattr(args, "rev", None)
    sha = None
    if args.scope == "browser":
        if rev is not None:
            return _refused(args, "--scope browser measures the tree with its overlay; "
                                  "it takes no --rev", 2)
    else:
        sha = resolve_rev(rev or "HEAD", os.path.dirname(_SCRIPTS))
        if sha is None:
            return _refused(args, "rev %s: the repository does not have this commit -- "
                                  "not built" % (rev or "HEAD"), 2)
    ssh, opts = lane_entry(args.lane)
    why = lane_refused(ssh, opts)
    if why:
        return _refused(args, "lane refused: %s" % why, 5)
    if not lane_up(ssh):
        # OR-W1-P-22: a lane that is not up is a skipped build, said in one line, no finding
        return _refused(args, "lane %s is not up -- skipped" % args.lane, 3)
    # d54s lanekit (Nr. 59): the lane by lease, never beside a live pass --
    # 21.11. the night built on build01 beside a soul2me gate, both went red
    lease, why = _take_lane(args)
    if lease is None:
        return _refused(args, why, 3)
    try:
        return _build_on_lane(args, ssh, opts, sha)
    finally:
        lease()


def _lease_holder(args):
    """The holder of the build's lane lease: its strand, else the night."""
    return _holder(args) or "night/coverage"


def _take_lane(args):
    """`(release, "")` once `lane:<lane>` is leased to this build, else
    `(None, why)`: another holder's unexpired lease or a live pass on the lane
    (the store's workpackages). The lease carries the outer deadline as TTL, so
    a killed build frees it; `release()` gives it back."""
    from pipeline import schedule as _schedule, store
    db = store.open(args.db)
    resource, holder = "lane:%s" % args.lane, _lease_holder(args)
    live = [r for r in _schedule._live_runs(db, time.time()) if r["lane"] == args.lane]
    if live:
        db.close()
        return None, "lane %s runs %s -- skipped, never beside a live pass" % (args.lane, live[0]["run"])
    _host_s, outer_s = lane_deadlines(lane_entry(args.lane)[0])
    # covlane review m1: the lease counts from the take, the build's timeout only
    # after the token check and it lives `--kill-after` past it -- a TTL of
    # `outer_s` let the pool put a pass on the lane beside the dying build
    if not store.lease_take(db, resource, holder,
                            ttl_s=int(outer_s) + KILL_AFTER_S + LEASE_MARGIN_S):
        who = (store.lease_who(db, resource) or {}).get("holder")
        db.close()
        return None, "lane %s is leased to %s -- skipped" % (args.lane, who)

    def release():
        try:
            store.lease_release(db, resource, holder)
            # covlane review m2: the end of the lease wakes the pool's waiters
            # (`take --wait`, `gate --wait-admission`), not their 30 s watchdog
            _schedule._wake(_schedule._db_path(db))
        finally:
            db.close()
    return release, ""


def _build_on_lane(args, ssh, opts, sha):
    """The lane run of `coverage build` under the build's lane lease."""
    # the cargo token of the wave, through the kit (review I1): an armed wave
    # without a token for this strand and lane never starts the build
    tok = subprocess.run(["scripts/strand.sh", "token", "check", "--pid", str(os.getpid()),
                          "--lane", args.lane], cwd=os.path.dirname(_SCRIPTS))
    if tok.returncode != 0:
        return _refused(args, "no cargo token for lane %s (strand.sh token check exit %d) -- not built"
                        % (args.lane, tok.returncode), _foreign_exit(tok.returncode))
    host_s, outer_s = lane_deadlines(ssh)
    env = lane_env(args.lane, opts)
    env["MECLAW_COVERAGE_DEADLINE_S"] = str(host_s)
    cmd = ["timeout", "--kill-after=%d" % KILL_AFTER_S, str(outer_s), "scripts/pipeline/coverage_lane.sh",
           ssh, args.strand, args.out_dir] + (["browser"] if args.scope == "browser" else ["full", sha])
    print("coverage: %s" % " ".join(shlex.quote(c) for c in cmd), file=sys.stderr)
    _pass(args, 0, 0)   # GH #1199: the one pass of a build, said before the lane runs
    try:
        r = subprocess.run(cmd, cwd=os.path.dirname(_SCRIPTS), env=env)
    finally:
        # K9 (welle-validierung-2): `seen` once more after the lane run, whatever
        # its exit -- checked in only before it, a long build left `seen` at its
        # start and the idle reclaim took the lane back as "idle" right after it.
        # On the abort too (re-check v2-fix-b M4): a ^C or an exception in the
        # run goes on up, after the kit heard `seen`.
        subprocess.run(["scripts/strand.sh", "token", "check", "--pid", "0", "--lane", args.lane],
                       cwd=os.path.dirname(_SCRIPTS), stdout=subprocess.DEVNULL,
                       stderr=subprocess.DEVNULL)
    _pass(args, 1, int(r.returncode != 0))
    if r.returncode == TOOL_EXIT:
        _finding("coverage_tool_missing", args.lane, 0, 1,
                 time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), db_path=args.db,
                 extra={"tool": "llvm-tools"})
        print("coverage: lane %s has no llvm-tools (rustup component add llvm-tools there) --"
              " no map (process_finding coverage_tool_missing)" % args.lane, file=sys.stderr)
        return TOOL_EXIT
    if r.returncode != 0:
        return _foreign_exit(r.returncode)
    path = pathlib.Path(args.out_dir) / "coverage.json"
    cov, why = load_map(path)  # W6 M5: a broken lane map is one line, no traceback
    if cov is None:
        print("coverage: %s" % why, file=sys.stderr)
        return 2
    if args.scope == "browser":   # S1b: the probe of the locks -- never installed, never journaled
        rc, line = browser_cover.probe_report(cov)
        print(line)
        return rc
    if cov["rev"] != sha:   # V1: only the commit the lane tree held is installed
        print("coverage: the map names rev %s, the lane measured commit %s -- not installed"
              % (cov["rev"], sha), file=sys.stderr)
        return 2
    cov["runner"] = args.lane
    final = map_path(cov["rev"], getattr(args, "map_dir", None))
    # `kept` is the suffix of the RED/INCOMPLETE line below and stays text in both
    # branches: as a bool it printed `impact keeps rdepsFalse` into every red night
    # report without a GREEN map (review I1, the night copies the last stderr line).
    kept = ""
    if keeps_green(final, cov):
        # GH #1554: the night rebuilt a master tip that already had a GREEN map; under
        # load the rerun came out red (289 red tests, 5 binaries without profiles),
        # overwrote it, and `wave close` refused a commit that was GREEN an hour
        # before. The GREEN map stays; this run is reported and journaled below,
        # and no `coverage_built` claims it. Its lane map lies in `--out-dir` only
        # until the next build there overwrites it (review M2); the journal holds
        # the finding.
        kept = " -- the GREEN map of %s stays installed, this run's map is at %s until" \
            " the next build" % (cov["rev"], path)
    else:
        final.parent.mkdir(parents=True, exist_ok=True)
        final.write_text(json.dumps(cov, sort_keys=True), encoding="utf-8")
        print(json.dumps(built(cov, db_path=args.db)))
    if verdict_of(cov) == "RED":
        reds = list(cov.get("red_tests") or [])
        _finding("coverage_red", cov["rev"], len(reds), 0, cov["built_at"], db_path=args.db,
                 extra={"tests": reds[:50]})
        print("coverage: map %s is RED: %s -- a finding (coverage_red), impact keeps rdeps%s"
              % (cov["rev"], ("%d red tests: %s" % (len(reds), _shown(reds, 20))) if reds
                 else "red tests, no name found in the nextest log", kept), file=sys.stderr)
        return RED_EXIT
    if not is_complete(cov):
        _finding("coverage_incomplete", cov["rev"], cov.get("binaries_measured", 0),
                 cov.get("binaries_expected", 0), cov["built_at"], db_path=args.db)
        print("coverage: map %s is NOT complete (%s/%s binaries, %s errors, run_ok=%s: %s) --"
              " impact keeps rdeps%s" % (cov["rev"], cov.get("binaries_measured"),
                                         cov.get("binaries_expected"), cov.get("errors"),
                                         cov.get("run_ok"),
                                         "; ".join(cov.get("incomplete") or ["no reason recorded"]),
                                         kept),
              file=sys.stderr)
        return 1
    return 0


def register(sub):
    """`pipeline coverage build --lane <name>|aggregate|stale|journal|carry` (V0 section 9)."""
    p = sub.add_parser("coverage", help="the coverage map (test part -> files it executes)")
    p.add_argument("op", choices=("build", "aggregate", "stale", "journal", "carry"))
    p.add_argument("--repo", default=None,
                   help="carry: the tree whose HEAD gets the map (default: this tree)")
    p.add_argument("--branch", default=None,
                   help="carry: refuse unless HEAD is this branch's tip (the night passes master)")
    p.add_argument("--lane", help="build: the lane (a name from the host file)")
    p.add_argument("--strand", default="coverage", help="build: the strand name on the lane")
    p.add_argument("--out-dir", default=os.path.expanduser("~/.local/state/meclaw/pipeline/graph"))
    p.add_argument("--map-dir", default=None,
                   help="build: where coverage-<rev>.json goes (default: where narrowing reads,"
                        " $MECLAW_PIPELINE_COVERAGE_DIR or ~/.local/state/meclaw/pipeline/coverage)")
    p.add_argument("--map", help="stale/journal: the coverage map")
    p.add_argument("--profiles", help="aggregate: the runner's profile directory")
    p.add_argument("--objects", help="aggregate: `cargo nextest list --message-format json` output")
    p.add_argument("--root", help="aggregate: the tree root (paths become relative to it)")
    p.add_argument("--rev", default=None,
                   help="build: the commit the map measures (default HEAD; never with "
                        "--scope browser); aggregate: the rev the map names")
    p.add_argument("--runner", default="local")
    p.add_argument("--secs", type=float, default=0.0, help="aggregate: seconds the run took")
    p.add_argument("--jobs", type=int, default=None)
    p.add_argument("--nextest-exit", type=int, default=0,
                   help="aggregate: the exit of the nextest run (anything but 0 -> incomplete)")
    p.add_argument("--harness", default="", help="aggregate: comma list of harness binary ids")
    p.add_argument("--nextest-log", default=None,
                   help="aggregate: the nextest log; its red tests make the verdict RED, by name")
    p.add_argument("--out", help="aggregate: the map file to write")
    p.add_argument("--browser-junit", default=None,
                   help="aggregate: junit of the browser-lock call (S1b): sets `browser_locks`")
    p.add_argument("--scope", choices=("full", "browser"), default="full",
                   help="build: `browser` probes the browser locks alone; the map is never installed")
    p.add_argument("--profdata", default=os.environ.get("MECLAW_LLVM_PROFDATA", "llvm-profdata"))
    p.add_argument("--llvm-cov", default=os.environ.get("MECLAW_LLVM_COV", "llvm-cov"))
    p.add_argument("--db", default=None, help="store path (default $MECLAW_PIPELINE_DB)")
    p.set_defaults(func=_cmd_coverage)
