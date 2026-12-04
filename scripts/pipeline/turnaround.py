#!/usr/bin/env python3
"""meclaw -- gate a strand once (GH #1167): the code tree, not the commit.

WHY THIS EXISTS
===============
Landing one strand cost pre, strand gate, re-check, report commit, pre again,
gate again and the merge-queue gate: every commit after the receipt (report,
review verdict, ledger line) and every head `strand.sh report` rewrote broke
the receipt (`receipt_not_branch_head`) or the pre stamp (`pre_stamp`), and
the queue named one missing precondition per attempt. A gate judges a TREE:
what it reads. Files nobody reads cannot change its verdict.

GATE-NEUTRAL PATHS
==================
A path is gate-neutral when BOTH hold (fail-closed: anything else is code):

  1. it lies in the allowlist `NEUTRAL` -- `POST_GATE` of a wave (reports,
     strand files, RESTLISTE.md, re-check scripts); `plans/**` as a
     whole is NOT neutral: the corridor drift lock reads
     `plans/**/expected_*_body.txt`, `check_adr_anchors.py` reads `plans/adr/`;
  2. no reader rule knows a reader of it: the classes of `gate_plan.py` are
     exactly `{docs}`, no test names it (rule 8 literal) or reads it at
     runtime (rule 8 runtime, GH #1138), and no Python or shell file under
     `scripts/` and no Python file under `workshop/` names it (rule 8 python:
     the path, its wave directory -- `test_wave_retro` joins
     `REPO / "plans" / "<wave>"` -- or its file name unless every wave
     carries it, `GENERIC_NAMES`; the file name of a file under
     `plans/<wave>/` only in a file that also names the wave, its directory
     or branch prefix `<wave>/`, `_wave_token`: the kit's tests build
     `plans/<test wave>/berichte/S1.md` and read no live wave's S1 report,
     GH #1343).

RECEIPT REUSE (`code_equal_revs`)
=================================
A strand receipt on rev `a` still covers the tip `b` by CONSTRUCTION, with no
link resolution and no tree materialisation (Koordinator-3, fix round 7, after
six rounds of reader-rule leaks B-N1..B-N4 around symlinks, attributes and
`..`): every path of `a..b`

  * lies on `POST_GATE` of the strand's own wave (`plans/<wave>/`
    berichte/, straenge/, RESTLISTE.md, recheck/), with no `.`/`..`/empty
    component;
  * is a regular 100644 file in the tip, and a regular 100644 file or
    absent in the gated rev and master, and no component above it is
    anything but a directory there -- a symlink, a submodule or a mode
    change anywhere on the path re-gates; a new file keeps the receipt, a
    deleted one re-gates (Koordinator-3 ruling on "100644 on both sides");
  * is named by no script or test of the tip or of master (`reuse_readers`:
    `git grep` over the committed files, rule 8 python plus
    `crates/**`) -- a report `test_wave_retro` reads re-gates; a fixture
    of another wave naming the same file name does not (GH #1343: the merge
    refused a live wave's S1 over a report-only commit, read by
    `test_pipeline_{merge,pre,turnaround}.py`).

Only the paths of the diff count; other links of the tree do not.

WHAT USES IT
============
  * `pre.stamp_status`: a stamp holds while the worktree is code-equal to the
    stamped tree (the stamp records HEAD and the overlay digests) -- in the
    wave of the strand's branch only (`branch_wave`); no wave, nothing neutral.
  * `merge.preconditions`: the strand receipt holds while the branch tip is
    code-equal to the gated rev.
  * `merge`: the merge gate plans from the strand tip (`gate_base`) when the
    strand receipt covers the tip, comes from a FULL strand gate on a clean
    tree (`partial_receipt`: not dirty, no `--only`, no owner decision, every planned station run) and its base lies on master: only
    master's move and the merge point's own edits are gated. In doubt: full.
  * `merge`: a branch whose diff is gate-neutral only merges without gate and
    without report (plan-only).
  * `pre` checks `main_tree` (the fast-forward would hit `main_tree_dirty`)
    and `owner` (author and committer of `<default branch>..HEAD`, `default_branch`).
"""

import hashlib
import os
import re
import sqlite3
import subprocess
import sys

# The ONE list of what the chain writes, documented, after the strand gate,
# relative to `plans/<wave>/` (GH #1199 (e)): the reports, the strand files,
# and since Konvergenz A (PREAMBLE § 6.13) the RESTLISTE.md and the re-check
# scripts the delta check writes. Two copies (`NEUTRAL` globs, a
# `REUSE_DIRS` of names) knew only the first two: v2-p1082 refused
# `receipt_not_branch_head` on 14.10. with RESTLISTE.md alone changed after
# its gate. Globs of `gate_plan._matches` (`**` crosses `/`, `*` does not);
# nothing outside `plans/<wave>/`.
POST_GATE = ("berichte/**", "straenge/**", "RESTLISTE.md", "recheck/**")

NEUTRAL = tuple("plans/welle-*/" + g for g in POST_GATE)

# Receipt reuse (`code_equal_revs`): a receipt survives `POST_GATE` of its
# wave (above); the committed files whose naming a changed path
# re-gates (rule 8 python plus every crate file -- integration tests and the
# `#[cfg(test)]` modules of `src/` alike; `git grep` reads the commit, no
# symlink is followed, no attribute applies). Measured on master 10.10.:
# one such `git grep` over all 1 982 crate files takes 0.9 s.
REUSE_TESTS = (":(glob)crates/**",)

OWNER_ENV = "MECLAW_OWNER"

# Rule 8 python (B1 of the re-check): where a reader of `plans/` may live
# outside the Rust tests. Shell scripts count: a station may be one.
PY_READERS = (":(glob)scripts/**/*.py", ":(glob)scripts/**/*.sh", ":(glob)workshop/**/*.py")
# File names every wave carries: they name no one wave's file, the path and
# the wave directory still do. The session markers count (re-check I-1/m-3):
# DISPATCH-BAU.md of the build session, HANDOVER-PLANUNG.md of the planning
# session (`retro.transcripts.PLANNING`) -- a prompt naming another wave's
# marker reads no file of this one.
# GH #1199 (e): `RESTLISTE.md` (PREAMBLE § 6.13) and the re-check entry
# `run_all.sh` (DISPATCH-BAU § 1; 6 on master 15.10.) are wave-generic too --
# `POST_GATE` itself names RESTLISTE.md, which made this module its reader.
GENERIC_NAMES = frozenset(("ledger.md", "README.md", "summary.txt", "receipt.json",
                           "plan.json", "events.jsonl", "latest",
                           "DISPATCH-BAU.md", "HANDOVER-PLANUNG.md",
                           "RESTLISTE.md", "run_all.sh"))

# A gate run's archive directory (`<ts>-<sha8>`, `gate.py` `archive`).
RUN_DIR = re.compile(r"^\d{8}T\d{6}Z-[0-9a-f]{8}$")

# Verdicts of a planned station that count as run (GREEN, a cache hit, a
# flake with an issue, a finding to read). SKIP, RED, ABORTED, ASK do not.
RAN = frozenset(("GREEN", "CACHED", "NOTE"))   # FLAKY: only a legacy one (OR-TV-2)


def _git(repo, *args):
    res = subprocess.run(["git", "-C", repo] + list(args), capture_output=True)
    return res.returncode, res.stdout


def _lines(repo, *args):
    rc, raw = _git(repo, *args)
    if rc != 0:
        return None
    return [l for l in raw.decode("utf-8", "surrogateescape").split("\n") if l]


def _gate_plan():
    scripts = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    if scripts not in sys.path:
        sys.path.insert(0, scripts)
    import gate_plan
    return gate_plan


# --- gate-neutral paths --------------------------------------------------------

def allowlisted(path, wave=None):
    """In `NEUTRAL`; with `wave` (a `plans/` directory name) in THAT wave only --
    a strand's receipt is not kept by another wave's bookkeeping."""
    gp = _gate_plan()
    globs = NEUTRAL if not wave else tuple(g.replace("welle-*", wave) for g in NEUTRAL)
    return any(gp._matches(path, g) for g in globs)


def veto(path, repo, wave=None, python=True, allow=None):
    """Why `path` is NOT gate-neutral, or None. Fail closed: a reader rule
    that errors vetoes. `python=False` leaves rule 8 python to the caller
    (`offending` runs it once over every path). `allow` replaces the
    allowlist (`plan_allowlisted` for the plan of a new wave, Fund V-1)."""
    if not (allow or allowlisted)(path, wave):
        return "outside the allowlist"
    gp = _gate_plan()
    try:
        classes = set(gp.classify([path]))
        # GH #1199 (e): `shell` plans shellcheck over `SHELL_GLOBS` alone; a
        # re-check's `run_all.sh` under plans/<wave>/recheck/ is none of them.
        if "shell" in classes and not any(gp._matches(path, g) for g in gp.SHELL_GLOBS):
            classes = (classes - {"shell"}) or {"docs"}
        if classes != {"docs"}:
            return "classes %s" % ",".join(sorted(classes))
        lit = gp._tests_reading_path(repo, path)
        if lit:
            return "rule 8 literal: %s" % ",".join(sorted(lit)[:3])
        run = gp._tests_reading_at_runtime(repo, path)
        if run:
            return "rule 8 runtime: %s" % ",".join(sorted(run)[:3])
        py = python_readers(repo, path) if python else []
        if py:
            return "rule 8 python: %s" % ",".join(py[:3])
    except Exception as exc:  # noqa: BLE001 -- fail closed on any reader error
        return "reader rules failed: %s" % exc
    return None


def _needles(path):
    """What a reader of `path` would have to name, as `(needle, whole)`: the
    path and -- unless every wave carries it -- its file name (`whole`
    False: matched at a path boundary), and each directory between `plans/`
    and the file (`whole` True: only where the name ENDS the component run,
    `_bounded`). A reader naming the wave directory alone (`Path("plans") /
    "<wave>"`) or a directory of it (`"plans/<wave>/berichte/*.md"`) reads
    every file below it; a text naming `plans/<wave>/berichte/<other>.md`
    names that one file, not the directory -- as a wave-directory needle it
    made every report commit of the wave non-neutral (K-R2: a doc comment in
    `writer.rs`). Under `receipts/` the runner names every file
    (`summary.txt`, `logs/<mode>-<station>.log`): there the run directory
    stands in for the file name."""
    parts = path.split("/")
    out = {(path, False)}
    if len(parts) > 2 and parts[0] == "plans":
        for i in range(2, len(parts)):
            out.add(("/".join(parts[1:i]), True))
    if len(parts) > 3 and parts[0] == "plans" and parts[2] == "receipts":
        out.update((c, False) for c in parts[3:-1] if RUN_DIR.match(c))
        return sorted(out)
    name = parts[-1]
    if name not in GENERIC_NAMES and not (name.startswith("last-") and name.endswith(".json")):
        out.add((name, False))
    return sorted(out)


def _bounded(needle, whole=False):
    """An ERE matching `needle` only as a whole path component run: a plain
    substring match made a comment naming `recheck-<name>` a reader of
    `berichte/<name>` (re-check m-N7) -- over-selection that cost a re-gate.
    `whole`: the run must also END there -- `/` plus a further component
    name after it is a deeper path, not this directory (`/*`, `/"`, `/`
    at the end still are)."""
    lit = "".join("\\" + c if c in ".[]()*+?{}|^$\\" else c for c in needle)
    tail = "([^A-Za-z0-9_/]|/?$|/[^A-Za-z0-9_.-])" if whole else "([^A-Za-z0-9_]|$)"
    return "(^|[^A-Za-z0-9_.-])" + lit + tail


# GH #1343: the file name of a wave's post-gate file names that file only next
# to its wave. The kit's tests build `plans/<test wave>/berichte/S1.md`
# (`test_pipeline_{merge,pre,turnaround}.py`), crate comments name reports of
# closed waves (`plans/<old wave>/berichte/<S>.md`); with the bare name as a
# needle every one of them read every real `berichte/S1.md` -- on 28.10. the
# merge refused a strand S1 of a live wave `receipt_not_branch_head` over a
# commit of its report alone (GH #1343). A file the name hits reads the file only when it also
# names the wave: its directory or the branch prefix `<wave>/` (`_wave_token`).
WAVE_DATE = re.compile(r"-\d{4}-\d{2}-\d{2}$")


def _wave_token(path):
    """`(name, token)` when the file-name needle of `path` (`_needles`) counts
    only beside its wave -- `path` lies under `plans/<wave>/` outside
    `receipts/` -- with `token` the wave's branch prefix (`<prefix>-<yyyy-mm-dd>`
    -> `<prefix>`; matched at a path boundary it also hits the directory);
    None otherwise."""
    parts = path.split("/")
    if len(parts) < 4 or parts[0] != "plans" or parts[2] == "receipts":
        return None
    name = parts[-1]
    if (name, False) not in _needles(path):
        return None
    return name, WAVE_DATE.sub("", parts[1])


def _grep_files(repo, needles, rev, specs):
    """The files under `specs` (of commit `rev`, else tracked and untracked)
    naming any of `needles` (`(needle, whole)`, `_bounded`), verbatim (`-z`)."""
    if not needles:
        return []
    args = ["grep", "-l", "-z", "-E"] + ([] if rev else ["--untracked"])
    for n, whole in sorted(needles):
        args += ["-e", _bounded(n, whole)]
    rc, raw = _git(repo, *(args + ([rev] if rev else []) + ["--"] + list(specs)))
    if rc == 1:
        return []
    if rc != 0:
        raise ValueError("git grep for readers failed (rc %d)" % rc)
    got = [l for l in raw.decode("utf-8", "surrogateescape").split("\0") if l]
    if rev:
        got = [l[len(rev) + 1:] if l.startswith(rev + ":") else l for l in got]
    return sorted(got)


def python_readers(repo, path, rev=None, specs=PY_READERS):
    """Rule 8 python: the files under `PY_READERS` (tracked or untracked)
    that name `path` (`_needles`, each at a path boundary, `_bounded`); with
    `rev`, the files of that commit; `specs` the pathspecs searched; `path`
    may be a list (the files naming any of them). A
    failing `git grep` raises -- `veto` turns that into a veto.

    The file name of a file under `plans/<wave>/` counts only in a file that
    also names the wave (`_wave_token`, GH #1343): one grep over every needle,
    and only on a hit that no other needle explains, one grep per wave over
    the hit files.

    Names come verbatim (`-z`): without it git quotes a name with non-ASCII,
    `"` or `\\` (`"HEAD:scripts/\\303\\244.py"`), the `rev:` prefix stayed on
    and the `:(literal)<hit>` grep of `offending`/`reuse_readers` matched
    nothing -- the reader fell through (re-check I-h1, wave validation 2)."""
    paths = [path] if isinstance(path, str) else list(path)
    every = {n for q in paths for n in _needles(q)}
    by_wave, plain = {}, set()
    for q in paths:
        nt = _wave_token(q)
        for n in _needles(q):
            if nt and n == (nt[0], False):
                by_wave.setdefault(nt[1], set()).add(n)
            else:
                plain.add(n)
    hits = _grep_files(repo, every, rev, specs)
    gated = set().union(*by_wave.values()) - plain if by_wave else set()
    if not hits or not gated:
        return hits
    lit = lambda files: tuple(":(literal)" + f for f in files)  # noqa: E731
    out = set(_grep_files(repo, plain, rev, lit(hits)))
    for token, names in sorted(by_wave.items()):
        rest = [f for f in hits if f not in out]
        named = _grep_files(repo, names - plain, rev, lit(rest)) if rest else []
        out.update(_grep_files(repo, {(token, False)}, rev, lit(named)) if named else [])
    return sorted(out)


def branch_wave(repo):
    """The wave directory of the strand's branch `<wave>/<strand>`, as
    `strand.sh` resolves it (`branch_wave_dir`): `plans/<wave>` itself when it
    exists (a wave without a date suffix), the one `plans/<wave>-*`, else
    the one holding `berichte/<strand>.md`; None in doubt."""
    got = _lines(repo, "rev-parse", "--abbrev-ref", "HEAD")
    if not got:
        return None
    return key_wave(os.path.join(repo, "plans"), got[0])


def key_wave(plans, key):
    """The wave directory under `plans` of a strand key `<wave>/<strand>` (a
    branch or a `--strand <wave>/<S>`): the one rule of `branch_wave` for every
    Python reader (GH #1294, K2: `pipeline.py test` kept a copy that knew only
    `plans/<wave>-*`); None without a `/` or in doubt."""
    if "/" not in key:
        return None
    prefix, strand = key.split("/", 1)[0], key.rsplit("/", 1)[-1]
    if os.path.isdir(os.path.join(plans, prefix)):
        return prefix   # GH #1294: a wave without a date suffix is its own directory
    try:
        hits = sorted(d for d in os.listdir(plans)
                      if d.startswith(prefix + "-") and os.path.isdir(os.path.join(plans, d)))
    except OSError:
        return None
    if len(hits) == 1:
        return hits[0]
    owners = [d for d in hits if os.path.isfile(os.path.join(plans, d, "berichte", strand + ".md"))]
    return owners[0] if len(owners) == 1 else None


def offending(paths, repo, wave=None, allow=None):
    """`{path: why}` of the paths that are not gate-neutral. Rule 8 python
    runs ONE `git grep` over every path the other rules let through and, only
    on a hit, one per path over the hit files (K-R1: one `--untracked` grep
    per diff path cost a merge preparation 16 min)."""
    out, rest = {}, []
    for p in sorted(set(paths)):
        why = veto(p, repo, wave, python=False, allow=allow)
        if why:
            out[p] = why
        else:
            rest.append(p)
    try:
        hits = python_readers(repo, rest) if rest else []
        for p in rest if hits else ():
            py = python_readers(repo, [p], specs=tuple(":(literal)" + h for h in hits))
            if py:
                out[p] = "rule 8 python: %s" % ",".join(py[:3])
    except Exception as exc:  # noqa: BLE001 -- fail closed on any reader error
        for p in rest:
            out.setdefault(p, "reader rules failed: %s" % exc)
    return out


def neutral_only(paths, repo, wave=None):
    return bool(paths) and not offending(paths, repo, wave)


def describe(bad, limit=5):
    items = ["%s (%s)" % (p, w) for p, w in sorted(bad.items())]
    more = len(items) - limit
    return ", ".join(items[:limit]) + (" and %d more" % more if more > 0 else "")


# --- code-equal trees -----------------------------------------------------------

def changed(repo, a, b):
    """The paths of `a..b`, unquoted (`-z`)."""
    rc, raw = _git(repo, "diff", "--no-renames", "--name-only", "-z", a, b)
    if rc != 0:
        raise ValueError("git diff %s %s failed" % (a[:9], b[:9]))
    return [p for p in raw.decode("utf-8", "surrogateescape").split("\0") if p]


def reuse_path(path, wave):
    """Why `path` is outside the receipt-reuse allowlist of `wave`, or None."""
    parts = path.split("/")
    if any(c in ("", ".", "..") for c in parts):
        return "a '.', '..' or empty path component"
    if not wave or parts[:2] != ["plans", wave] or not post_gate(parts[2:]):
        return "outside plans/%s/{%s}" % (wave or "<no wave>", ",".join(POST_GATE))
    return None


def post_gate(rest):
    """Is `rest` (the components below `plans/<wave>/`) on `POST_GATE`?"""
    gp = _gate_plan()
    return bool(rest) and any(gp._matches("/".join(rest), g) for g in POST_GATE)


# Fund V-1 (welle-validierung, GH #1203): the plan of a NEW wave -- a wave
# directory the merge base does not hold -- comes on the branch
# `<prefix>/plan` with its README, ledger, plan-parts and PLAN-*.md, none of
# them under berichte/ or straenge/. With `reuse_path` as its rule it never
# merged plan-only (14.10. 00:27: `no_report/no_strand_receipt/pre_stamp`,
# landed by hand as 8fdfa581b). For that branch alone the plan-only check
# takes every file of plans/<wave>/ but the gate archive receipts/, under the
# same construction (`reuse_tree`, `reuse_readers`) and the reader rules
# (`offending`). A wave master holds keeps the allowlist (fix round 7).
PLAN_STRAND = "plan"


def plan_path(path, wave):
    """Why `path` is outside the plan of the new wave `wave`, or None."""
    parts = path.split("/")
    if any(c in ("", ".", "..") for c in parts):
        return "a '.', '..' or empty path component"
    if not wave or len(parts) < 3 or parts[:2] != ["plans", wave] or parts[2] == "receipts":
        return "outside plans/%s/ (without receipts/)" % (wave or "<no wave>")
    return None


def plan_allowlisted(path, wave=None):
    return plan_path(path, wave) is None


def reuse_tree(repo, rev, paths, label, present=False):
    """`{path: why}` of the `paths` that in commit `rev` are not a regular
    100644 file (or absent, unless `present`) or have a component above them
    that is not a directory -- a symlink or a submodule on the path. Raises
    ValueError when the tree is unreadable.

    `present` is the tip's half (Koordinator-3 ruling on "100644 on both
    sides"): a path new since the gate keeps the receipt, a path the tip
    lacks is a deletion and re-gates."""
    above = {}
    for p in paths:
        parts = p.split("/")
        for i in range(1, len(parts)):
            above.setdefault("/".join(parts[:i]), []).append(p)
    if not paths:
        return {}
    rc, raw = _git(repo, "--literal-pathspecs", "ls-tree", "-z", "--full-tree", rev, "--",
                   *sorted(set(paths) | set(above)))
    if rc != 0:
        raise ValueError("git ls-tree %s failed (rc %d)" % (rev[:9], rc))
    out, own, seen = {}, set(paths), set()
    for entry in raw.decode("utf-8", "surrogateescape").split("\0"):
        if not entry:
            continue
        meta, name = entry.split("\t", 1)
        mode = meta.split()[0]
        if name in own and mode != "100644":
            out.setdefault(name, "mode %s in %s %s" % (mode, label, rev[:9]))
        if name in above and mode != "040000":
            for p in above[name]:
                out.setdefault(p, "%s is mode %s in %s %s" % (name, mode, label, rev[:9]))
        seen.add(name)
    if present:
        for p in sorted(own - seen):
            out.setdefault(p, "absent in %s %s, a deletion" % (label, rev[:9]))
    return out


def reuse_readers(repo, paths, revs):
    """`{path: why}` of the `paths` a committed script or test of a commit in
    `revs` names (`python_readers` over `PY_READERS` + `REUSE_TESTS`, read off
    the commit; one `git grep` per commit, per path only on a hit and only
    over the hit files). Raises ValueError when `git grep` fails.

    V2-A10 (h, wave validation 2): the per-path grep read every script and
    test of the rev -- 614 greps, 984 s for the 310 re-check files of v2-fix-b
    (`/tmp/claude-v2fixc-h/probe2.log`). A file that names one path is a hit
    of the grep over all of them, so the hit files are the whole search."""
    out, specs = {}, PY_READERS + REUSE_TESTS
    for rev, label in revs:
        hits = python_readers(repo, paths, rev, specs) if paths else []
        if not hits:
            continue
        only = tuple(":(literal)" + h for h in hits)
        for p in paths:
            got = python_readers(repo, [p], rev, only)
            if got:
                out.setdefault(p, "read by %s in %s" % (", ".join(got[:3]), label))
    return out


def code_equal_revs(repo, a, b, wave=None, rule=None):
    """`(ok, offending)` -- does a receipt on `a` still cover `b`? Only when
    every path of `a..b` passes `reuse_path` and `reuse_tree` in the gated rev
    `a`, the tip `b` and master (`repo`'s HEAD), and `reuse_readers` of `b`
    and master names none of them (module doc, RECEIPT REUSE). Fail closed:
    a git error is a refusal. `rule` replaces `reuse_path` for the plan-only
    check of a new wave's plan (`plan_path`, Fund V-1); a receipt is never
    judged by it."""
    rule = rule or reuse_path
    if not a or not b:
        return False, {"?": "no rev"}
    try:
        paths = changed(repo, a, b)
        bad = {p: why for p in paths for why in [rule(p, wave)] if why}
        rest = [p for p in paths if p not in bad]
        for rev, label, present in ((a, "the gated rev", False), (b, "the tip", True),
                                    ("HEAD", "master", False)):
            for p, why in reuse_tree(repo, rev, rest, label, present).items():
                bad.setdefault(p, why)
        rest = [p for p in rest if p not in bad]
        for p, why in reuse_readers(repo, rest, ((b, "the tip"), ("HEAD", "master"))).items():
            bad.setdefault(p, why)
    except ValueError as exc:
        return False, {"?": str(exc)}
    return not bad, bad


def _file_digest(repo, rel):
    path = os.path.join(repo, rel)
    if os.path.islink(path):
        return "link:" + os.readlink(path)
    if os.path.isfile(path):
        with open(path, "rb") as fh:
            return hashlib.sha256(fh.read()).hexdigest()
    return "deleted"


def overlay_digests(repo, paths):
    """`{rel: digest}` of the overlay paths -- the digests `pre.tree_hash` hashes."""
    return {rel: _file_digest(repo, rel) for rel in paths}


def _rev_digest(repo, rev, rel):
    """The digest a file of commit `rev` has in the working tree form."""
    got = _lines(repo, "ls-tree", rev, "--", rel)
    if not got:
        return "deleted"
    mode, _, rest = got[0].partition(" ")
    sha = rest.split("\t", 1)[0].split()[-1]
    rc, data = _git(repo, "cat-file", "blob", sha)
    if rc != 0:
        return "unreadable"
    if mode == "120000":
        return "link:" + data.decode("utf-8", "surrogateescape")
    return hashlib.sha256(data).hexdigest()


def stamp_aliases(repo, head, differ, s_over, overlay):
    """`{path: why}` of the symlink cases the stamp's digests miss, for the
    changed paths `differ` of `code_equal_stamp` (tb-s7 open point, tb-s10
    w7). A symlink's digest is `link:<target>`, so neither a new target nor
    a change behind it moves it. Fail closed, resolved in the worktree the
    gate would see (`os.path.realpath`, chains and directory links included):

      * a changed path that is a symlink on either side re-gates;
      * a changed path with a symlink above it in the worktree re-gates;
      * a changed path some symlink of the worktree resolves to (or to a
        directory above it) re-gates -- the link is an alias;
      * a symlink outside `plans/` resolving out of the tree re-gates: the
        content behind it is in no digest (as `tree_at`; master carries four
        links under `plans/welle-loop-2026-10-03/` into the coding repo, no
        code reads them).

    The links checked are those of `head`'s tree plus the overlay of the
    stamp and of now, present as links in the worktree. Raises ValueError
    when `head`'s tree is unreadable."""
    root = os.path.realpath(repo)
    out, real = {}, {}
    for p in differ:
        sides = (s_over.get(p, ""), overlay.get(p, ""))
        if any(d.startswith("link:") for d in sides) or os.path.islink(os.path.join(root, p)):
            out[p] = "a symlink (its target is not stamped)"
            continue
        real[p] = os.path.join(root, p)
        if os.path.realpath(real[p]) != real[p]:
            out[p] = "a symlink above it in the worktree"
    rc, raw = _git(repo, "ls-tree", "-r", "-z", "--full-tree", head)
    if rc != 0:
        raise ValueError("git ls-tree %s failed (rc %d)" % (head[:9], rc))
    links = {e.split("\t", 1)[1] for e in raw.decode("utf-8", "surrogateescape").split("\0")
             if e.startswith("120000 ")}
    links |= set(s_over) | set(overlay)
    for link in sorted(links):
        path = os.path.join(root, link)
        if not os.path.islink(path):
            continue
        to = os.path.realpath(path)
        if to != root and not to.startswith(root + os.sep):
            if link.startswith("plans/"):
                continue
            out.setdefault(link, "a symlink out of the tree (the content behind it is not stamped)")
            continue
        for p, at in real.items():
            if at == to or at.startswith(to + os.sep):
                out.setdefault(p, "aliased by the symlink %s" % link)
    return out


def code_equal_stamp(repo, stamp, head, overlay, wave):
    """`(ok, offending)` -- is the tree `head` + `overlay` code-equal to the
    stamped tree, with only `wave`'s bookkeeping neutral? A stamp without
    `head`/`overlay` (older pre) never is; without a wave nothing is neutral."""
    s_head, s_over = stamp.get("head"), stamp.get("overlay")
    if not s_head or not isinstance(s_over, dict):
        return False, {"stamp": "no head/overlay recorded (pre before #1167)"}
    try:
        paths = set(changed(repo, s_head, head)) if s_head != head else set()
    except ValueError as exc:
        return False, {"?": str(exc)}
    paths |= set(s_over) | set(overlay)
    differ = []
    for p in sorted(paths):
        was = s_over[p] if p in s_over else _rev_digest(repo, s_head, p)
        now = overlay[p] if p in overlay else _rev_digest(repo, head, p)
        if was != now:
            differ.append(p)
    bad = offending(differ, repo, wave)
    if differ:
        try:
            got = stamp_aliases(repo, head, differ, s_over, overlay)
        except ValueError as exc:
            got = {"?": str(exc)}
        for p, why in got.items():
            bad.setdefault(p, why)
    if not wave:
        for p in differ:
            bad.setdefault(p, "no strand wave: only a strand's own wave is neutral")
    return not bad, bad


# --- the merge gate base (b) -----------------------------------------------------

def is_ancestor(repo, a, b):
    return _git(repo, "merge-base", "--is-ancestor", a, b)[0] == 0


def partial_receipt(doc, plan_doc):
    """Why the strand receipt `doc` (with its `plan.json` `plan_doc`) is NOT a
    full strand gate on a clean tree, or None. Fail closed: a receipt that
    does not SAY it was clean and complete is partial."""
    doc = doc or {}
    if doc.get("dirty") is not False:
        return "dirty tree" if doc.get("dirty") else "the receipt records no clean tree"
    if not isinstance(plan_doc, dict):
        return "no plan.json beside the receipt"
    for d in (doc, plan_doc):
        only = d.get("only") or d.get("+only")
        if only:
            return "--only %s" % ",".join(only if isinstance(only, list) else [str(only)])
    # Re-check H1 m-N2: no `cache` criterion -- neither receipt nor plan.json
    # carries one and the gate has no cache-off switch. The cache only turns
    # a station into CACHED (a green run on the same source closure, browser
    # duty in the key, OR-TB.S7.10), which the station check below counts.
    decisions = doc.get("owner_decisions")
    if decisions:
        return "owner decision(s): %s" % ", ".join(
            "%s %s" % (x.get("station"), x.get("decision")) if isinstance(x, dict) else str(x)
            for x in decisions)
    plan = doc.get("plan")
    if not isinstance(plan, list) or not plan:
        return "the receipt names no planned stations"
    ran = {}
    for st in doc.get("stations") or []:
        if isinstance(st, dict) and st.get("name"):
            ran[st["name"]] = ("CACHED" if st.get("verdict") == "FLAKY" and st.get("legacy") is True
                               else st.get("verdict"))
    for name in plan:
        if ran.get(name) not in RAN:
            return "planned station %s %s" % (name, ran.get(name) or "missing")
    return None


def merge_gate_base(repo, master, tip, receipt_doc):
    """`(base, why)`: the rev the merge gate plans from.

    The strand tip when the strand receipt covers it (`gated` code-equal to the
    tip, checked by the preconditions), is a full gate on a clean tree
    (`partial` None, set by the preconditions) and its base lies on master:
    the diff tip..candidate is then exactly master's move since the strand base
    plus the merge point's edits. Otherwise `master` (the full strand diff) --
    fail closed."""
    receipt_doc = receipt_doc or {}
    if "partial" not in receipt_doc or receipt_doc["partial"]:
        return master, "full: the strand receipt is partial (%s)" % (
            receipt_doc.get("partial") or "coverage unknown")
    base = receipt_doc.get("base")
    if not base:
        return master, "full: the strand receipt names no base"
    if not is_ancestor(repo, base, master):
        return master, "full: strand base %s is not on master" % base[:9]
    if not is_ancestor(repo, base, tip):
        return master, "full: strand base %s is not below the tip" % base[:9]
    moved = "master unmoved" if base == master else "master moved %s..%s" % (base[:9], master[:9])
    return tip, "reuse: strand receipt %s covers the tip, %s" % (
        (receipt_doc.get("rev") or "?")[:9], moved)


# --- the release record (RT2, GH #1385) ----------------------------------------------
#
# ONE rule for "this commit only records a release": the release cut the merge
# point writes (`merge --release`, `versions.release_cut`), the test count
# `pipeline.py release count --write` writes after the release gate, and the
# battery lock (`release_matches_battery.py`) all change only these places.
# Three readers spoke it before -- `release_matches_battery` (its own
# `RECORD_FILES`/`RECORD_PREFIXES` and version patterns), the export
# (`make_export --gate-receipt`, rev equality only) and nobody for the count,
# which forced the count into the tree BEFORE the release gate or a second gate
# run (wave live-2, rel-0770: three hand-computed counts in one release).
#
# `POST_GATE` above stays the strand list (berichte/, straenge/, ...). This is
# a separate, named set: it holds a RELEASE receipt (mode `release`) only
# (`release_record_equal`), never a strand receipt.
#
#   * records, added or modified, regular 100644 files only (no deletion, no
#     rename, no symlink, no 100755): `RELEASE_RECORD_FILES` (CHANGELOG, the
#     status test count) and a wave's own records `plans/<wave>/{berichte,
#     straenge,receipts}/**` (`RELEASE_RECORD_WAVE`) -- a wave record a
#     committed script or test names is a test input and no record
#     (`reuse_readers`). Every other `plans/**` path (export fixtures, goldens,
#     corridor fixtures, scripts) is no record: review C1 of RT2 let
#     `plans/export-fixtures/make_export.py`, a golden and a new 100755 file
#     past the release gate under `plans/`. Release 0.77.0 wrote ROADMAP.md and
#     the wave ledger after the battery (6946a6ab..064ec541c): that cut is
#     refused now, fail closed on purpose;
#   * ROADMAP.md (station `roadmap-anchors`), modified, 100644, only when the
#     change adds release lines under `## Shipped` and nothing else
#     (`shipped_only`): `release.sh prepare` writes the release's line there
#     (GH #1518) after the release gate, on top of the test-count commit
#     (GH #1533), so the release receipt on master and a battery measured on
#     the cut both cover it. An added line is a
#     bullet `- vX.Y.Z: ...` (or the indented continuation of one it adds) whose
#     version is not under § Shipped before and stands there once after. A line
#     above or below § Shipped, prose, a heading, a twin or copy of a version, a
#     changed or deleted line is foreign;
#   * version places, only when nothing but the version string moves:
#     `Cargo.toml` / `crates/*/Cargo.toml` (`[workspace.package]`/`[package]`
#     version, `meclaw-*` path pins), `Cargo.lock` (versions of `meclaw*`
#     packages), `templates/**/template.json` (top-level `"version"`);
#   * everything else, an added or deleted file outside the records and a mode
#     change are foreign.
#
# The rule is ONE function, `release_offending`: the battery lock calls it, the
# export calls it through `release_record_equal` (review I1: no copy).
RELEASE_RECORD_FILES = frozenset(("CHANGELOG.md", "docs/status.en.md"))
RELEASE_RECORD_WAVE = re.compile(r"^plans/([^/]+)/(?:berichte|straenge|receipts)/[^/].*$")
RECORD_MODE = "100644"

SEMVER = r"\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?"
PACKAGE_VERSION = re.compile(r'^version = "%s"$' % SEMVER)
MECLAW_PATH_DEP = re.compile(
    r'^(meclaw-[a-z-]+ = \{ path = "\.\./meclaw-[a-z-]+", version = ")%s(".*)$' % SEMVER)
LOCK_DEP_REF = re.compile(r'"(meclaw[a-z-]*) %s' % SEMVER)


def is_wave_record(path):
    m = RELEASE_RECORD_WAVE.match(path)
    return bool(m) and not m.group(1).endswith("fixtures")


def is_release_record(path):
    return path in RELEASE_RECORD_FILES or is_wave_record(path)


def norm_cargo_toml(text):
    """The manifest with the bump's own places blanked."""
    out, section = [], None
    for line in text.splitlines():
        s = line.strip()
        if s.startswith("[") and s.endswith("]"):
            section = s.strip("[]").strip()
        if section in ("package", "workspace.package") and PACKAGE_VERSION.match(s):
            out.append('version = "<bump>"')
            continue
        m = MECLAW_PATH_DEP.match(line)
        out.append(m.group(1) + "<bump>" + m.group(2) if m else line)
    return out


def norm_cargo_lock(text):
    """The lock with the versions of meclaw* packages blanked."""
    out, name = [], None
    for line in text.splitlines():
        if line == "[[package]]":
            name = None
        elif line.startswith("name = "):
            name = line[len("name = "):].strip('"')
        elif name and name.startswith("meclaw") and PACKAGE_VERSION.match(line):
            out.append('version = "<bump>"')
            continue
        out.append(LOCK_DEP_REF.sub(r'"\1 <bump>', line))
    return out


def norm_template_json(text):
    import json
    try:
        doc = json.loads(text)
    except ValueError:
        return text
    if isinstance(doc, dict):
        doc["version"] = "<bump>"
    return doc


def release_normaliser(path):
    """The normaliser of a version place, or None for any other file."""
    if path == "Cargo.toml" or re.fullmatch(r"crates/[^/]+/Cargo\.toml", path):
        return norm_cargo_toml
    if path == "Cargo.lock":
        return norm_cargo_lock
    if path.startswith("templates/") and path.endswith("/template.json"):
        return norm_template_json
    return None


def release_changes(repo, a, b):
    """`[(status, old mode, new mode, path)]` of `a..b`, renames split (`-z`)."""
    rc, raw = _git(repo, "diff", "--raw", "--no-renames", "--no-abbrev", "-z", a, b)
    if rc != 0:
        raise ValueError("git diff %s %s failed" % (a[:9], b[:9]))
    parts = raw.decode("utf-8", "surrogateescape").split("\0")
    out = []
    for i in range(0, len(parts) - 1, 2):
        meta, path = parts[i], parts[i + 1]
        if not meta.startswith(":"):
            break
        old_mode, new_mode, _, _, status = meta[1:].split(" ")
        out.append((status[0], old_mode, new_mode, path))
    return out


def _blob(repo, rev, path):
    rc, raw = _git(repo, "show", "%s:%s" % (rev, path))
    if rc != 0:
        raise ValueError("git show %s:%s failed" % (rev[:9], path))
    return raw.decode("utf-8", "replace")


ROADMAP_FILE = "ROADMAP.md"
SHIPPED_HEAD = re.compile(r"^##\s+Shipped\b")
SHIPPED_LINE = re.compile(r"^- v(%s):" % SEMVER)
SHIPPED_MORE = re.compile(r"^  \S")


def shipped_versions(lines):
    """The versions of the `- vX.Y.Z:` lines under `## Shipped`, in order."""
    head = next((i for i, row in enumerate(lines) if SHIPPED_HEAD.match(row)), None)
    if head is None:
        return []
    end = next((i for i in range(head + 1, len(lines)) if lines[i].startswith("## ")), len(lines))
    return [m.group(1) for m in map(SHIPPED_LINE.match, lines[head + 1:end]) if m]


def shipped_only(old, new):
    """True when `new` is `old` with release lines added under `## Shipped` and
    nothing else: no line changed or deleted; every added block lies between
    the § Shipped heading of `new` and the next `## ` heading, starts with a
    `- vX.Y.Z:` line and goes on only with such lines or their indented
    continuation; every added version is new to § Shipped and stands there once
    (re-check R2 A: no twin, no copy, no prose, no heading)."""
    import difflib
    a, b = old.split("\n"), new.split("\n")
    head = next((i for i, row in enumerate(b) if SHIPPED_HEAD.match(row)), None)
    if head is None or a == b:
        return False
    end = next((i for i in range(head + 1, len(b)) if b[i].startswith("## ")), len(b))
    added = []
    for op, _, _, j1, j2 in difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes():
        if op == "equal":
            continue
        if op != "insert" or j1 <= head or j2 > end:
            return False
        if not SHIPPED_LINE.match(b[j1]):
            return False
        for row in b[j1:j2]:
            m = SHIPPED_LINE.match(row)
            if m:
                added.append(m.group(1))
            elif not SHIPPED_MORE.match(row):
                return False
    before, after = shipped_versions(a), shipped_versions(b)
    return all(v not in before and after.count(v) == 1 for v in added)


def release_foreign(repo, a, b, status, old_mode, new_mode, path):
    """None when the change of `path` in `a..b` is one a release record may
    make, else the reason (the rule above; the readers half is in
    `release_offending`)."""
    if is_release_record(path):
        if status not in ("A", "M"):
            return "record %s (only added or modified)" % ("deleted" if status == "D" else status)
        if new_mode != RECORD_MODE or old_mode not in (RECORD_MODE, "000000"):
            return "mode %s -> %s (a record is a regular 100644 file)" % (old_mode, new_mode)
        return None
    if status in ("A", "D"):
        return "added" if status == "A" else "deleted"
    if old_mode != new_mode:
        return "mode %s -> %s" % (old_mode, new_mode)
    if path == ROADMAP_FILE and new_mode == RECORD_MODE:
        if shipped_only(_blob(repo, a, path), _blob(repo, b, path)):
            return None
        return "changes more than lines added under ## Shipped"
    norm = release_normaliser(path)
    if norm is None:
        return "not a version or CHANGELOG file"
    if norm(_blob(repo, a, path)) != norm(_blob(repo, b, path)):
        return "changes more than the version"
    return None


def release_offending(repo, a, b, first=False):
    """`{path: why}` of the changes of `a..b` no release cut may make -- THE
    rule, for the battery lock and the export alike. `first` (D82 #1686,
    Fix-Runde 1): stop at the first foreign change, `{path: why}` of that one
    alone and no record read -- for a caller that needs "empty or not"
    (`release_stand`). Raises ValueError on a git error (callers fail closed)."""
    bad, records = {}, []
    for status, om, nm, path in release_changes(repo, a, b):
        why = release_foreign(repo, a, b, status, om, nm, path)
        if why:
            bad[path] = why
            if first:
                return bad
        elif is_wave_record(path):
            records.append(path)
    for path, why in reuse_tree(repo, b, records, "the release", present=True).items():
        bad.setdefault(path, why)
    rest = [p for p in records if p not in bad]
    for path, why in reuse_readers(repo, rest, ((b, "the release"),)).items():
        bad.setdefault(path, why)
    return bad


def release_record_equal(repo, a, b):
    """`(ok, {path: why})` -- does a release receipt on `a` still cover `b`?
    Only when `a` is an ancestor of `b` (a receipt never covers a sibling or an
    older tree) and `release_offending(a, b)` is empty. Fail closed: a git
    error is a refusal."""
    if not a or not b:
        return False, {"?": "no rev"}
    if a == b:
        return True, {}
    if not is_ancestor(repo, a, b):
        return False, {"?": "%s is not an ancestor of %s" % (a[:9], b[:9])}
    try:
        bad = release_offending(repo, a, b)
    except ValueError as exc:
        return False, {"?": str(exc)}
    return not bad, bad


# --- `pipeline.py release count` (RT2, OR-RT-6) ---------------------------------------
#
# The status page's test count is the run total of the nextest station `tests`
# of the pass: rel-0766/rel-0770 took `11765 tests run` of the integration
# receipt's `tests` station and added the `#[test]`s of the later diff by hand
# (plans/live-2-2026-10-29/berichte/rel-0770.md). Read off the release receipt
# instead, no estimate: a station served partly from the cache counts only the
# parts it ran (relgate-0770 run 2: 2951 of 11841), so the cached parts are
# resolved through the store (`cache_hit` -> the source run's `test_result`).
COUNT_STATION = "tests"
COUNT_EXIT = 2
STATUS_FILE = "docs/status.en.md"
# `The\n0.77.0 integration pass ran 11841 tests.` (the form up to 0.77.0) or
# the form this command writes; the whitespace before the verb stays.
STATUS_SENTENCE = re.compile(
    r"(?P<v>\d+\.\d+\.\d+)(?P<ws>\s+)(?:integration pass|release gate) ran \d+ tests\.")


class CountError(Exception):
    pass


def _station_total(db, run, station, part=None, depth=0):
    """The tests of `station` in `run` (only `part`, if given), cached parts
    followed to their source run; raises CountError when one cannot be read."""
    from . import events as _events
    if depth > 8:
        raise CountError("cache chain of %s deeper than 8 runs" % run)
    rows = _events.read_run(db, run)
    if not rows:
        raise CountError("run %s is not in the store" % run)
    total, found = 0, False
    for r in rows:
        d = r.get("data") or {}
        if d.get("station") != station:
            continue
        if r["event"] == "station_started":
            total, found = 0, False     # the last round counts, as in the receipt
        elif r["event"] == "test_result" and (part is None or d.get("part") == part):
            t = d.get("tests") or {}
            if t.get("total") is None:
                raise CountError("run %s, %s part %s carries no test count"
                                 % (run, station, d.get("part") or "?"))
            total, found = total + int(t["total"]), True
        elif r["event"] == "cache_hit" and (part is None or d.get("part") in (part, "")):
            if not d.get("from_run"):
                raise CountError("run %s: a cache hit of %s names no source run" % (run, station))
            total += _station_total(db, d["from_run"], station, d.get("part") or part, depth + 1)
            found = True
    if not found:
        raise CountError("run %s has no test result for %s%s"
                         % (run, station, " part %s" % part if part else ""))
    return total


def release_count(doc, db=None):
    """The test count of the release receipt `doc`; raises CountError."""
    if not isinstance(doc, dict):
        raise CountError("the receipt is no JSON object")
    if doc.get("mode") != "release":
        raise CountError("receipt of mode %s, not release" % (doc.get("mode") or "?"))
    if doc.get("verdict") != "GREEN":
        raise CountError("receipt verdict %s, not GREEN" % (doc.get("verdict") or "?"))
    st = next((s for s in doc.get("stations") or []
               if isinstance(s, dict) and s.get("name") == COUNT_STATION), None)
    if st is None:
        raise CountError("the receipt has no station %s" % COUNT_STATION)
    # A NOTE that carries load_flake is a green station (every triage step
    # green, red only under the gate's full load); any other NOTE stays refused.
    ran = st.get("verdict") == "GREEN" or (st.get("verdict") == "NOTE" and bool(st.get("load_flake")))
    if not ran and st.get("verdict") != "CACHED":
        raise CountError("station %s is %s" % (COUNT_STATION, st.get("verdict")))
    if not st.get("cache_from") and ran:
        t = st.get("tests") or {}
        if t.get("total") is None:
            raise CountError("station %s carries no test count" % COUNT_STATION)
        return int(t["total"])
    if db is None:
        raise CountError("station %s is served from the cache (%s) -- the store is needed "
                         "to count its cached parts (--db)" % (COUNT_STATION,
                                                               st.get("cache_from")))
    if not doc.get("run"):
        raise CountError("the receipt names no run to resolve its cached parts")
    return _station_total(db, doc["run"], COUNT_STATION)


def _cached_parts(db, run, station, part, depth=0):
    """`(parts, secs)` of `station` in `run` (only `part`, unless "") -- the
    test seconds a cache hit on that run saves, its own cache hits followed to
    their source (as `_station_total`); raises CountError when one cannot be read."""
    from . import events as _events
    if depth > 8:
        raise CountError("cache chain of %s deeper than 8 runs" % run)
    rows = _events.read_run(db, run)
    if not rows:
        raise CountError("run %s is not in the store" % run)
    parts, secs, found = 0, 0.0, False
    for r in rows:
        d = r.get("data") or {}
        if d.get("station") != station:
            continue
        if r["event"] == "station_started":
            parts, secs, found = 0, 0.0, False     # the last round counts
        elif r["event"] == "test_result" and (not part or d.get("part") == part):
            parts, secs, found = parts + 1, secs + float(d.get("secs") or 0), True
        elif r["event"] == "cache_hit" and (not part or d.get("part") in (part, "")):
            if not d.get("from_run"):
                raise CountError("run %s: a cache hit of %s names no source run" % (run, station))
            n, s = _cached_parts(db, d["from_run"], station, d.get("part") or part, depth + 1)
            parts, secs, found = parts + n, secs + s, True
    if not found:
        raise CountError("run %s has no test result for %s%s"
                         % (run, station, " part %s" % part if part else ""))
    return parts, secs


def release_cache(doc, db=None):
    """`{"parts", "parts_cached", "cached_secs"}` of a gate receipt (D82 #1686):
    the parts its stations ran, the parts the cache served and the test seconds
    those took in their source runs -- the release state's gate line. A receipt
    with no cache hit needs no store; raises CountError otherwise."""
    stations = [s for s in (doc.get("stations") or []) if isinstance(s, dict)]
    out = {"parts": sum(int(s.get("parts") or 0) for s in stations),
           "parts_cached": 0, "cached_secs": 0.0}
    if not any(s.get("cache_from") or s.get("verdict") == "CACHED" for s in stations):
        return out
    if db is None:
        raise CountError("the receipt has cached stations -- the store is needed")
    if not doc.get("run"):
        raise CountError("the receipt names no run to resolve its cached parts")
    from . import events as _events
    hits = {}
    for r in _events.read_run(db, doc["run"]):
        d = r.get("data") or {}
        if r["event"] == "station_started":
            hits.pop(d.get("station"), None)
        elif r["event"] == "cache_hit":
            hits.setdefault(d.get("station"), []).append(d)
    for station, got in sorted(hits.items()):
        for d in got:
            if not d.get("from_run"):
                raise CountError("a cache hit of %s names no source run" % station)
            n, s = _cached_parts(db, d["from_run"], station, d.get("part") or "")
            out["parts_cached"] += n
            out["cached_secs"] += s
    out["cached_secs"] = round(out["cached_secs"], 1)
    return out


# --- `pipeline.py release stand <commit>` (D82 #1686, OR-D82-P-7) ------------------
#
# The stand of a commit is its tree with the release record read neutrally: the
# tree of the oldest commit of its first-parent line from which it differs only
# in the record -- `release_offending`, the rule the release receipt already
# uses (one rule, no copy). The rule is a relation of two commits (ROADMAP's
# added § Shipped lines, a record a script reads), so the stand walks back
# instead of blanking one tree. Two commits with one stand are both
# record-equal to that commit: they differ only in the record. Commits equal
# off the first-parent line (a sibling) get two stands -- in doubt, different.
STAND_HORIZON = 400


def release_stand(repo, rev):
    """The stand of commit `rev` (a tree id); raises ValueError (fail closed)."""
    rc, raw = _git(repo, "rev-parse", "--verify", "-q", "%s^{commit}" % rev)
    if rc != 0:
        raise ValueError("%s is no commit" % rev)
    tip = raw.decode().strip()
    rc, raw = _git(repo, "rev-list", "--first-parent", "-n", str(STAND_HORIZON), tip)
    if rc != 0:
        raise ValueError("git rev-list %s failed" % tip[:9])
    base = tip
    for older in raw.decode().split()[1:]:
        if release_offending(repo, older, tip, first=True):
            break
        base = older
    rc, raw = _git(repo, "rev-parse", "%s^{tree}" % base)
    if rc != 0:
        raise ValueError("git rev-parse %s^{tree} failed" % base[:9])
    return raw.decode().strip()


def _cmd_release_stand(args):
    try:
        print(release_stand(args.repo, args.commit))
    except ValueError as exc:
        print("release-stand: REFUSED -- %s" % exc, file=sys.stderr)
        return COUNT_EXIT
    return 0


def write_status(repo, count):
    """Set the count sentence of `docs/status.en.md` to the workspace version
    of `repo` and `count`; returns the new sentence. Raises CountError."""
    from . import versions as _versions
    try:
        with open(os.path.join(repo, "Cargo.toml"), encoding="utf-8") as fh:
            version = _versions.workspace_version(fh.read())
    except OSError as exc:
        raise CountError("Cargo.toml not readable: %s" % exc)
    if not version:
        raise CountError("Cargo.toml has no workspace version")
    path = os.path.join(repo, STATUS_FILE)
    try:
        with open(path, encoding="utf-8") as fh:
            text = fh.read()
    except OSError as exc:
        raise CountError("%s not readable: %s" % (STATUS_FILE, exc))
    hits = list(STATUS_SENTENCE.finditer(text))
    if len(hits) != 1:
        raise CountError("%s carries %d count sentences, expected one" % (STATUS_FILE, len(hits)))
    m = hits[0]
    new = "%s%srelease gate ran %d tests." % (version, m.group("ws"), count)
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(text[:m.start()] + new + text[m.end():])
    return new


def _cmd_release_count(args):
    import json
    try:
        with open(args.receipt, encoding="utf-8") as fh:
            doc = json.load(fh)
    except (OSError, ValueError) as exc:
        print("release-count: REFUSED -- receipt not readable: %s" % exc, file=sys.stderr)
        return COUNT_EXIT
    db = None
    try:
        st = next((s for s in (doc.get("stations") if isinstance(doc, dict) else None) or []
                   if isinstance(s, dict) and s.get("name") == COUNT_STATION), {})
        if st.get("cache_from") or st.get("verdict") == "CACHED":
            from . import store as _store
            db = _store.open(args.db) if args.db else _store.open()
        count = release_count(doc, db)
        line = "release-count: %d tests (release %s)" % (count, str(doc.get("rev") or "?")[:12])
        if args.write:
            write_status(args.write, count)
            line += " -> %s" % STATUS_FILE
    except (CountError, OSError, ValueError, sqlite3.Error) as exc:
        # Review M1: a bad total, an unwritable status page or a broken store is
        # exit 2 like every other gap, never a traceback.
        print("release-count: REFUSED -- %s (never estimated)" % exc, file=sys.stderr)
        return COUNT_EXIT
    finally:
        if db is not None:
            db.close()
    print(line)
    return 0


def register(sub):
    p = sub.add_parser("release", help="release helpers (RT2): count, stand")
    rs = p.add_subparsers(dest="release_cmd", required=True)
    c = rs.add_parser("count", help="the test count of a release receipt (exit 2: not provable)")
    c.add_argument("--receipt", required=True, help="the release gate receipt (JSON)")
    c.add_argument("--write", metavar="REPO",
                   help="write the count sentence of docs/status.en.md in REPO")
    c.add_argument("--db", help="the pipeline store (cached parts)")
    c.set_defaults(func=_cmd_release_count)
    s = rs.add_parser("stand", help="the stand of a commit: its tree, the release record "
                                    "read neutrally (exit 2: no commit, git error)")
    s.add_argument("commit")
    s.add_argument("--repo", default=".", help="the repository (default: here)")
    s.set_defaults(func=_cmd_release_stand)


# --- pre checks (e) and (f) --------------------------------------------------------

def owner(repo):
    """`Name <email>` of the owner: `$MECLAW_OWNER`, else the identity git
    itself commits with in `repo` (`git config` with includes and a
    repo-local setting, re-check H2 m3)."""
    env = os.environ.get(OWNER_ENV)
    if env:
        return env.strip()
    name = _lines(repo, "config", "--includes", "user.name")
    mail = _lines(repo, "config", "--includes", "user.email")
    if not name or not mail:
        return None
    return "%s <%s>" % (name[0], mail[0])


def foreign_commits(repo, rng, who=None):
    """`(owner, [(sha, author, committer)])` of the commits in `rng` whose
    author OR committer is not the owner. Without an owner every commit is."""
    who = who or owner(repo)
    got = _lines(repo, "log", "--format=%H%x09%an <%ae>%x09%cn <%ce>", rng)
    if got is None:
        return who, [("?", "git log %s failed" % rng, "")]
    bad = []
    for line in got:
        sha, a, c = (line.split("\t") + ["", ""])[:3]
        if who is None or a != who or c != who:
            bad.append((sha, a, c))
    return who, bad


DEFAULT_BRANCHES = ("master", "main")


def default_branch(repo):
    """The repo's default branch, or None: local `master`, else local `main`, else
    the name `origin/HEAD` points at (its local branch, else `origin/<name>`), else
    `origin/master`, else `origin/main` (K13-1: orga-hive and soul2me have only
    `main`). A local branch comes first (fix round 5 v2-r3-kit, M7): meclaw-core's
    origin is the export mirror, and a set `origin/HEAD` would name its `main`."""
    def has(ref):
        return _lines(repo, "rev-parse", "--verify", "--quiet", ref) is not None

    for name in DEFAULT_BRANCHES:
        if has("refs/heads/" + name):
            return name
    head = _lines(repo, "symbolic-ref", "--quiet", "refs/remotes/origin/HEAD")
    names = ([head[0].rsplit("/", 1)[-1]] if head else []) + list(DEFAULT_BRANCHES)
    for name in names:
        for ref, shown in (("refs/heads/" + name, name),
                           ("refs/remotes/origin/" + name, "origin/" + name)):
            if has(ref):
                return shown
    return None


def owner_check(repo, rng=None):
    """`(verdict, reason)` of check (f): author and committer of
    `<default branch>..HEAD` (`default_branch`), or of `rng`."""
    if rng is None:
        base = default_branch(repo)
        if base is None:
            return "RED", ("no default branch in %s (looked for master, main, origin/HEAD) -- "
                           "the owner check has no range" % repo)
        rng = "%s..HEAD" % base
    who, bad = foreign_commits(repo, rng)
    if who is None:
        return "RED", "no owner identity (set git config --global user.name/user.email or $%s)" % OWNER_ENV
    if bad:
        shown = "; ".join("%s author %s committer %s" % (s[:9], a, c) for s, a, c in bad[:5])
        more = " and %d more" % (len(bad) - 5) if len(bad) > 5 else ""
        return "RED", ("%d commit(s) in %s not by %s: %s%s -- rewrite them "
                       "(git rebase --exec 'git commit --amend --no-edit --reset-author')"
                       % (len(bad), rng, who, shown, more))
    return "GREEN", ""


def main_root(repo):
    got = _lines(repo, "rev-parse", "--path-format=absolute", "--git-common-dir")
    return os.path.dirname(got[0].rstrip("/")) if got else None


def main_tree_check(repo, paths):
    """`(verdict, reason)` of check (e): files of the main tree under the strand's
    paths that would stop the fast-forward (`main_tree_dirty`). An untracked file
    byte-equal to the strand's is fine -- the merge sets it aside."""
    root = main_root(repo)
    if not root:
        return "RED", "the main tree of %s is unknown (git rev-parse failed)" % repo
    if os.path.realpath(root) == os.path.realpath(repo):
        return "GREEN", ""
    # `-z`: names verbatim; quoted (`"templates/a/\\303\\244.txt"`) a strand
    # path never met its status key and the check stayed GREEN (I-h1).
    rc, raw = _git(root, "status", "--porcelain=v1", "-z", "--untracked-files=all",
                   "--no-renames")
    if rc != 0:
        return "RED", "git status in the main tree %s failed" % root
    dirty = {}
    for line in raw.decode("utf-8", "surrogateescape").split("\0"):
        if line:
            dirty[line[3:]] = line[:2]
    want = set(paths)
    bad, tracked = [], []
    for rel in sorted(want & set(dirty)):
        code = dirty[rel]
        if code == "??" and _file_digest(root, rel) == _file_digest(repo, rel):
            continue
        (bad if code == "??" else tracked).append("%s [%s]" % (rel, code.strip() or "?"))

    def listed(items):
        return ", ".join(items[:8]) + (" ..." if len(items) > 8 else "")
    if bad:
        return "RED", ("%d main-tree file(s) under the strand's paths would stop the merge "
                       "(main_tree_dirty): %s -- move them out of %s"
                       % (len(bad + tracked), listed(bad + tracked), root))
    if tracked:
        # Re-check H2 m5: a tracked change in the main tree is often the
        # orchestrator's own, gone by the merge hours later -- a finding
        # here; the queue's fast-forward still refuses it (main_tree_dirty).
        return "NOTE", ("%d tracked main-tree change(s) under the strand's paths: %s -- "
                        "the merge stops on them if they are still there"
                        % (len(tracked), listed(tracked)))
    return "GREEN", ""


# --- command line (strand.sh new, g) ----------------------------------------------

def main(argv=None):
    argv = list(sys.argv[1:] if argv is None else argv)
    if len(argv) == 3 and argv[0] == "foreign":
        repo, rng = argv[1], argv[2]
        who, bad = foreign_commits(repo, rng)
        if who is None:
            print("no owner identity (git config --global user.name/user.email or $%s)"
                  % OWNER_ENV, file=sys.stderr)
            return 1
        for sha, a, c in bad:
            print("%s author %s committer %s" % (sha[:9], a, c))
        return 1 if bad else 0
    print("usage: turnaround.py foreign <repo> <range>", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())
