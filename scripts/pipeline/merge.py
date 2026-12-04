"""meclaw -- `pipeline.py merge` and `close`: the one operation that moves master.

WHY THIS EXISTS
===============
Merges were prose: "tree free" on the coordinator's word, numbers assigned by
hand, pins found by a red scenario twenty-five minutes later (GH #1108), and a
close comment that listed fifty commits of other strands (GH #1107). A merge
is now a task with a resource lease, a version step and a tested candidate
(bors' not-rocket-science rule: master is always green because the CANDIDATE
is tested, not the branch):

    1. lease `tree:master@<repo>` (TTL 2 h). Held by somebody else -> the merge
       is `queued` (exit 3); the release OFFERS the lease to the oldest queued
       merge (past a `--wait` whose process ended, `_sweep_gone`), which takes it on its next call -- or at once with `--wait`,
       which blocks on the pool's wake file the release rings and says its
       reason and queue place at the start and on each change (`wait_s` in
       the merge receipt, V2-A10). With `--wait` the candidate gate waits for
       its lane too (`gate --wait-admission`, K13); without it a lane it
       cannot have ends the merge at once (ABORTED, no queue place). A merge
       that waits holds no lane (OR-TM-6): each wait round gives a lane lease
       of its gate holder back (`give_back_lanes`; one whose run lives stays
       until the run ends), and the candidate gate takes its lane only under
       the lease, ahead of the waiting strands (K14) -- a `token take` before
       `merge --wait` (workaround K13-3) is superfluous.
    2. preconditions: the newest strand receipt is GREEN on the branch head
       (its base may be older than master -- that is what the merge gate is
       for), the strand's pre stamp is fresh, the report has its head block
       and a `## Review` section whose last verdict line says yes
       (`REVIEW_VERDICT`, `no_review_verdict`), and the line
       `Outsourced findings: none` or `... #<n> (owner-ruling <reference>)`
       (`OUTSOURCED`, `no_outsourced_findings`, GH #1196). Missing ->
       `merge_refused` with the reason.
    3. candidate: a detached worktree of the main tree OUTSIDE `.git` and
       outside the tree (`~/.local/state/meclaw/pipeline/merge/<S>`),
       `git merge --no-ff --no-commit <branch>`; a conflict refuses -- except
       in the generated corpus, which is never merged but regenerated, and
       pure additions under `## [Unreleased]` of CHANGELOG.md (OR-TM-7: a list
       conflict cost a strand a full re-gate): both sides stay, master first,
       a section both open stands once, a heading twice stays two sections
       (`changelog_union`, a list of members: one strand or every strand of
       a batch, D82 #1684), and the merge says so in one line --
       `merge: resolved ...`, `resolved` in the receipt and the
       journal. Has master cut a release since a strand's base (OR-W3-29),
       the strand's entries follow into the new `[Unreleased]` and the
       released section stays as master has it; a released line the strand
       changes refuses `released_changed` by name. A changed or dropped
       line, a conflict outside that body or in any other file still refuse. Then every
       released `## [x.y.z]` of CHANGELOG.md must read as on master
       (`keep_released`, OR-TM-12: a strand branched before a release cut
       merged without a conflict, and git set its lines into the released
       section): pure additions there move under `[Unreleased]` (master
       first, into the section of the same heading and occurrence, the same
       resolution line), any other change refuses `released_changed`, naming
       the cause.
    4. versions + pin cascade (`versions.assign`, kinds from
       `plans/<wave>/straenge/<S>.json`), the corpus when docs moved, the
       `[Unreleased]` line, `ROADMAP.md` § Now without the strand's issues;
       commit `Merge <S> (#n): <title>` with the version and pin lines.
       When the merge point's own writes touch the closure of a hash golden
       (`GOLDENS`), the golden's generator runs on the candidate and the
       commit is amended with what it rewrote (step `golden`, V2-A17).
    5. merge gate on the committed candidate. GREEN -> `git merge --ff-only`
       in the main tree (moves master AND its working tree; never
       `update-ref`, which would leave the checked-out tree behind as a
       backwards diff), `merges` -> `merged`, `merge_done`, lease free, issue
       close (`close`). RED/ABORTED -> candidate discarded, `merge_refused`,
       lease free, the strand gets the finding.

Each step ends with a line `merge: step <name> <start> <secs>s` (lease,
preconditions, candidate, gate, ref-update, close; ` RED` after the one that
refused) and the merge receipt lists them as `steps` (`Steps`, V2-A10 h).

`--batch S1,S2` puts several strands into ONE octopus candidate; a red batch
bisects (halves as candidates, at most three levels). This module never
pushes: the export stays `make_export.py`.

THE GATE HOOK
=============
`run_gate(tree, ctx)` is the one narrow interface to the gate: the engine
(`gate.sh strand --base <master>`, with `--host <lane>` on that lane -- the
engine pushes the candidate itself and refuses a foreign overlay, GH #1141),
or `MECLAW_MERGE_GATE_CMD`. Either way the content-keyed cache the strand run
filled answers every station whose inputs the merge point left alone; the
strand runs travel as `MECLAW_GATE_CACHE_FROM` (`ctx["cache_from"]`), and the
plan line counts the hits they answered (`offer=`).
`MECLAW_PIPELINE_FAKE_GATE=green|red|aborted|red-if:<S>,..` answers without
running anything (the tests). Fail closed: a verdict counts only when the
lane push and the `GATE-SUMMARY` line name the candidate's own rev; any other
rev refuses the merge (`gate_foreign_rev`).
"""

import datetime
import importlib.util
import io
import json
import os
import re
import select
import shlex
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time
import uuid

from . import events, gitenv, lifted, schedule, store, turnaround, versions
from .lane import GOLDEN_SWITCHES, own_name, python_argv
from .register import main_branch

TTL_S = 7200
# An offer is short: a queued caller that does not come back within it (a
# crashed or abandoned run) loses its row instead of locking the tree for TTL_S.
OFFER_TTL_S = 600
REFUSE_EXIT, QUEUED_EXIT = 1, 3
CORPUS = ("templates/builder-librarian/store/seed/docs.jsonl",)
CORPUS_TOOL = "workshop/tools/build_librarian_seed.py"
MAX_BISECT = 3

# The register of owner rulings that open a testing ban (VORGABEN § 5.4).
TESTING_REGISTER = ".config/testing-rulings.toml"


class Refused(Exception):
    """A merge that does not happen; `reason` is the journal's code."""

    def __init__(self, reason, text=""):
        super().__init__(text or reason)
        self.reason = reason
        self.text = text or reason
        self.reasons = [reason]
        # every (code, text) on its own -- `merge --check` lists each one (w1 antrag)
        self.missing = [(reason, self.text)]

    @classmethod
    def all_of(cls, missing):
        """ONE refusal for every missing precondition (GH #1167 c): the first
        reason is the journal's code, the text lists them all."""
        if len(missing) == 1:
            return cls(*missing[0])
        exc = cls(missing[0][0], "%d preconditions missing: %s" % (
            len(missing), " | ".join("[%s] %s" % m for m in missing)))
        exc.reasons = [m[0] for m in missing]
        exc.missing = list(missing)
        return exc


# --- git and paths ------------------------------------------------------------------

def git(cwd, *args, check=False, env=None):
    """`git -C cwd <args>` of the merge point and `revert`, rerere off (OR-TM-11):
    a merge decides from its own conflict, never from a recorded resolution."""
    res = subprocess.run(gitenv.git_argv(cwd, *args), capture_output=True, text=True,
                         env=env)
    if check and res.returncode != 0:
        raise Refused("git_failed", "git %s: %s" % (" ".join(args[:3]), res.stderr.strip()[:300]))
    return res


def out(cwd, *args):
    res = git(cwd, *args)
    return res.stdout.strip() if res.returncode == 0 else ""


def main_root(start):
    common = out(start, "rev-parse", "--path-format=absolute", "--git-common-dir")
    if not common:
        raise Refused("no_repository", "%s is not in a git repository" % start)
    return os.path.dirname(common.rstrip("/"))


def state_dir():
    base = os.environ.get("XDG_STATE_HOME") or os.path.join(os.path.expanduser("~"), ".local", "state")
    return os.path.join(base, "meclaw", "pipeline")


def wave_dir(root, strand, wave=None):
    """`plans/<wave>` of a strand: given, or the one wave that knows the strand.

    A given wave the main tree lacks is the strand's when its branch
    `<prefix>/<strand>` carries `plans/<wave>/` -- the plan of a new wave
    brings the directory with its merge (Fund V-1, 14.10. 00:27: `no_wave`)."""
    plans = os.path.join(root, "plans")
    if wave:
        path = wave if os.path.isabs(wave) else os.path.join(plans, wave)
        if not os.path.isdir(path) and not (
                not os.path.isabs(wave) and "/" not in wave
                and on_branch(root, default_branch(path, strand), "plans/%s" % wave)):
            raise Refused("no_wave", "no wave directory %s" % path)
        return path
    def knows(d):
        branch = default_branch(d, strand)
        return any(os.path.isfile(os.path.join(plans, d, rel)) or on_branch(
            root, branch, "plans/%s/%s" % (d, rel))
            for rel in ("straenge/%s.json" % strand, "berichte/%s.md" % strand))
    hits = sorted(os.path.join(plans, d) for d in os.listdir(plans) if knows(d)) \
        if os.path.isdir(plans) else []
    if len(hits) != 1:
        raise Refused("no_wave", "%d waves know %s -- pass --wave" % (len(hits), strand))
    return hits[0]


def strand_name(name):
    """`welle-x/S` -> `S`: the merge takes the branch or the strand name (Z-I 2c (1))."""
    return name.rstrip("/").rsplit("/", 1)[-1]


# The date suffix of a wave directory, `<wave>-YYYY-MM-DD` -> `<wave>`; a name
# without one is the whole prefix (GH #1294). `wave_name` in `strand.sh` cuts
# the same suffix.
WAVE_DATE = re.compile(r"-\d{4}-\d{2}-\d{2}$")


def default_branch(wave, strand):
    """`<wave prefix>/<strand>` -- the branch `strand.sh new` creates."""
    return "%s/%s" % (WAVE_DATE.sub("", os.path.basename(wave.rstrip("/"))), strand)


def on_branch(root, branch, rel):
    return git(root, "cat-file", "-e", "refs/heads/%s:%s" % (branch, rel)).returncode == 0


def tree_text(root, branch, rel, rev=None):
    """`rel` as the branch tip (or the commit `rev`) carries it, else as the
    main tree has it, else None.

    Strands commit their report and strand file on the branch; the main tree
    holds them only when `plans/` is not tracked there. `rev` is the tree pre
    and report grade (`pre.worktree_rev`): the declarations come from the same
    tree as the files (I1 of the v2-r3-bans re-check)."""
    ref = rev or (branch and "refs/heads/%s" % branch)
    if ref:
        res = git(root, "show", "%s:%s" % (ref, rel))
        if res.returncode == 0:
            return res.stdout
    try:
        with open(os.path.join(root, rel), encoding="utf-8") as fh:
            return fh.read()
    except OSError:
        return None


def head_block(report):
    try:
        with open(report, encoding="utf-8") as fh:
            text = fh.read()
    except OSError:
        return None, ""
    return parse_head(text)


def parse_head(text):
    """`(head, body)` of a report text; `(None, "")` without a text."""
    if text is None:
        return None, ""
    m = re.match(r"^---\n(.*?)\n---\n", text, re.S)
    if not m:
        return None, text
    head = {}
    for line in m.group(1).splitlines():
        key, _, value = line.partition(":")
        head[key.strip()] = value.strip()
    return head, text[m.end():]


def list_field(value):
    return [v.strip().strip('"').lstrip("#") for v in (value or "").strip("[]").split(",")
            if v.strip()]


class Strand:
    """Everything the merge reads about one strand: report and strand file from
    the branch tip -- or from `rev`, the worktree commit of pre and report --
    (the main tree as fallback), receipts from the main tree."""

    def __init__(self, root, name, wave=None, rev=None):
        self.root, self.name = root, name
        self.wdir = wave_dir(root, name, wave)
        self.report = os.path.join(self.wdir, "berichte", "%s.md" % name)
        self.archive = os.path.join(self.wdir, "receipts", name)
        rel = os.path.relpath(self.wdir, root)
        report_rel = os.path.join(rel, "berichte", "%s.md" % name)
        default = default_branch(self.wdir, name)
        self.head, self.body = parse_head(tree_text(root, default, report_rel, rev))
        self.branch = (self.head or {}).get("branch") or default
        if self.branch != default and not rev:
            self.head, self.body = parse_head(tree_text(root, self.branch, report_rel))
        path = versions.strand_file(self.wdir, name)
        try:
            self.doc = versions.strand_doc(
                tree_text(root, self.branch, os.path.relpath(path, root), rev), path)
        except versions.VersionError as exc:
            raise Refused("strand_file_invalid", str(exc))
        head = self.head or {}
        self.issues = versions.issues_of(self.doc) or list_field(head.get("issues"))
        self.title = self.doc.get("title") or name
        self.strand_file = path
        self.migrations = versions.migrations_of(self.doc)


# --- receipts --------------------------------------------------------------------------

def strand_receipts(archive):
    """Run directories of `archive` that hold a STRAND receipt, newest first.

    A run id is `<UTC second>-<sha8>`: two runs in one second at two commits
    sort by their hash, not by time. The second orders, and within it the
    later-written directory is the newer run (fix round 2 of v2-r3-kit: report
    read the older receipt as the head's)."""
    if not os.path.isdir(archive):
        return []

    def newest_first(d):
        try:
            written = os.stat(os.path.join(archive, d)).st_mtime_ns
        except OSError:
            written = 0
        return d.split("-", 1)[0], written, d

    found = []
    for d in sorted(os.listdir(archive), key=newest_first, reverse=True):
        path = os.path.join(archive, d)
        if d == "latest" or not os.path.isdir(path) or os.path.islink(path):
            continue
        doc = None
        for fn in ("last-strand.json", "receipt.json"):
            try:
                with open(os.path.join(path, fn), encoding="utf-8") as fh:
                    cand = json.load(fh)
            except (OSError, ValueError):
                continue
            if cand.get("mode", cand.get("stage")) == "strand":
                doc = cand
                break
        if doc is not None:
            found.append((path, doc))
    return found


def summary_line(path, mode="strand"):
    try:
        with open(os.path.join(path, "summary.txt"), encoding="utf-8") as fh:
            lines = [l.strip() for l in fh if l.startswith("GATE-SUMMARY %s " % mode)]
    except OSError:
        return ""
    return lines[-1] if lines else ""


def latest_strand_receipt(archive):
    """`(path, doc, line)` of the newest strand receipt (not the newest file)."""
    found = strand_receipts(archive)
    if not found:
        return None, None, ""
    path, doc = found[0]
    return path, doc, summary_line(path)


# --- preconditions ---------------------------------------------------------------------

def worktree_of(root, branch):
    path = None
    for line in out(root, "worktree", "list", "--porcelain").splitlines():
        if line.startswith("worktree "):
            path = line[len("worktree "):]
        elif line == "branch refs/heads/%s" % branch:
            return path
    return None


def pre_ok(root, branch, tip, gated=None):
    """The strand's pre stamp: (ok, line). Without a worktree there is no stamp.

    `gated` is the rev of the strand receipt when only a report commit follows
    it: the stamp of that rev counts (the stamp hashes HEAD)."""
    wt = worktree_of(root, branch)
    if not wt:
        return False, "no worktree of %s carries a pre stamp" % branch
    if out(wt, "rev-parse", "HEAD") != tip:
        return False, "the worktree of %s is not at the branch head" % branch
    from . import pre
    ok, why = pre.stamp_status(wt)
    if not ok and gated and gated != tip:
        ok2, why2 = pre.stamp_status(wt, head=gated)
        if ok2:
            return ok2, why2
    return ok, why


# The review sections: `## Review` (the scaffold of `strand.sh new`), the form
# the reports write, `## Fix-Runde Review <sha>` (Z-I 2c (2)), and every other
# `## ... Review ...` heading (Rebase/Mini-Runde/Minor-Runde/Vor-Batch Review):
# reading only the first two passed a later `nein` under another one over and
# merged on the earlier `ja` -- fail-open (kit find, v2-r3-kit2 rebase round).
# `Review` is a word: `## Reviewer-Notizen` is no review section. The word is
# case-blind (re-check Kette Minor 3): `## Fix-Runde review <sha>` is one too.
REVIEW_HEADING = re.compile(r"^## [^\n]*\bReview\b[^\n]*$", re.M | re.I)
# A verdict line (review Z-I gap I1): `Verdikt: ja`, `**Verdikt: JA**`,
# `reviews-cc-xhigh/<file>.md: Verdikt ja` -- `nein`/`no` is a verdict too.
REVIEW_VERDICT = re.compile(r"\b(?:Verdikt|Verdict)\b[\s:*_`]*(ja|yes|nein|no)\b", re.I)


def review_approved(body):
    """True when the LAST verdict line under the LAST review heading says
    `ja`/`yes`. The section runs to the next `## ` heading. An empty
    section, a section without a verdict and a final `nein` are refused:
    the heading alone is no review (`strand.sh new` writes it empty)."""
    heads = list(REVIEW_HEADING.finditer(body))
    if not heads:
        return False
    rest = body[heads[-1].end():]
    nxt = re.search(r"^## ", rest, re.M)
    section = rest[:nxt.start()] if nxt else rest
    verdicts = [m.group(1).lower() for m in REVIEW_VERDICT.finditer(section)]
    return bool(verdicts) and verdicts[-1] in ("ja", "yes")


def review_problem(body):
    """None when `review_approved`, else why not, in words. A section without
    a verdict names the `## ` heading that ended it: in d54s (OR-54s-35) a
    review wrote `## Critical` ... `## Minor` under `## Review` and
    `Verdikt: ja` below them -- the section ended at `## Critical`, and the
    refusal said only "no verdict" (w1 antrag, contract 3)."""
    body = body or ""
    heads = list(REVIEW_HEADING.finditer(body))
    if not heads:
        return "no `## Review` section"
    if review_approved(body):
        return None
    rest = body[heads[-1].end():]
    nxt = re.search(r"^## [^\n]*", rest, re.M)
    section = rest[:nxt.start()] if nxt else rest
    verdicts = [m.group(1).lower() for m in REVIEW_VERDICT.finditer(section)]
    if verdicts:
        return "the last verdict line under the last review heading says `%s`, not " \
               "`Verdikt: ja`" % verdicts[-1]
    if nxt:
        line = body[:heads[-1].end() + nxt.start()].count("\n") + 1
        return ("the review section ends at `%s` (line %d) before any verdict line -- "
                "headings inside the review are `###`" % (nxt.group(0).strip(), line))
    return "the review section has no verdict line `Verdikt: ja`"


def edt_problem(s):
    """None when the report names a known `E-DT-<n>` of the wave's
    `orga-eingaben.md` or says `E-DT: keine`/`none` -- the rule of
    `wave close` (`wave.check_edt`), which refused 24 reports at the end of
    d54s (OR-54s-83). Asked at the merge, the gap costs one line, not a
    round over every report of the wave (w1 antrag)."""
    from .wave import EDT_DEFINED, EDT_ID, EDT_NONE
    body = s.body or ""
    if EDT_NONE.search(body):
        return None
    named = set(EDT_ID.findall(body))
    try:
        with open(os.path.join(s.wdir, "orga-eingaben.md"), encoding="utf-8") as fh:
            defined = set(EDT_DEFINED.findall(fh.read()))
    except OSError:
        defined = set()
    if named & defined:
        return None
    if named:
        return "%s names E-DT-%s, which orga-eingaben.md of the wave does not define" % (
            s.report, ", E-DT-".join(sorted(named, key=int)))
    return "%s names no E-DT line -- write `E-DT: keine` or the `E-DT-<n>` it answers" % s.report


# GH #1196: the report says what the strand moved into issues -- nothing, or
# each issue with the owner ruling that allows it. Findings moved into fresh
# issues to get a strand green only shift the cost to a later reader. The LAST
# such line decides; the scaffold's placeholder (`<...>`) never passes.
OUTSOURCED = re.compile(r"^[ \t]*(?:[-*][ \t]*)?\**Outsourced findings:\**[ \t]*(.*?)[ \t]*$",
                        re.M | re.I)
OUTSOURCED_ITEM = re.compile(r"#\d+ \(owner-ruling [^()<>\s][^()<>]*\)")


def outsourced_findings_ok(body):
    """True when the last `Outsourced findings:` line says `none` or lists
    only `#<n> (owner-ruling <reference>)` items (comma-separated)."""
    lines = OUTSOURCED.findall(body or "")
    if not lines:
        return False
    value = lines[-1]
    if value.lower() == "none":
        return True
    items = [i.strip() for i in value.split(",")]
    return all(OUTSOURCED_ITEM.fullmatch(i) for i in items)


def new_wave_plan(s, rev):
    """Fund V-1: is `s` the plan strand of a wave `rev` does not hold yet?
    Then plan-only takes every file of plans/<wave>/ but receipts/
    (`turnaround.plan_path`); any other strand, or a wave `rev` holds, keeps
    the allowlist of fix round 7. Fail closed: no rev, no new wave."""
    wave = os.path.basename(s.wdir)
    return (s.name == turnaround.PLAN_STRAND and s.branch == default_branch(s.wdir, s.name)
            and bool(rev)
            and git(s.root, "cat-file", "-e", "%s:plans/%s" % (rev, wave)).returncode != 0)


def _neutral(s, rev):
    """`(allowlisted, offending kwargs, code_equal_revs kwargs)` for `s` at `rev`."""
    if new_wave_plan(s, rev):
        return (turnaround.plan_allowlisted, {"allow": turnaround.plan_allowlisted},
                {"rule": turnaround.plan_path})
    return turnaround.allowlisted, {}, {}


def review_first(s, base, tip, no_pre=None):
    """K-R3: the review preconditions BEFORE anything that costs -- the
    reader rules of `plan_only` (minutes over a large diff), the migration
    scan, the merge gate's plan. A refusal there cost a whole merge
    preparation (16 min) and a gate cycle. A review that is there and not
    `Verdikt: ja` refuses always (plan-only or not); a branch without a
    report or review merges only plan-only, and one path outside the
    gate-neutral allowlist (`turnaround.allowlisted`, a string match) rules
    that out without reading a file. Such a refusal is `preconditions`',
    with every other missing precondition beside it (GH #1167 c); what stays
    open, `preconditions` and the plan-only branch decide as before."""
    if s.head is not None and REVIEW_HEADING.search(s.body or ""):
        if not review_approved(s.body):
            preconditions(s, tip, no_pre)
        return
    mb = out(s.root, "merge-base", base, tip)
    try:
        paths = turnaround.changed(s.root, mb, tip) if mb else []
    except ValueError:
        return
    wave = os.path.basename(s.wdir)
    allowed = _neutral(s, mb)[0]
    if any(not allowed(p, wave) for p in paths):
        preconditions(s, tip, no_pre)


def title_ok(s):
    """Runde 3 R3 (3): the strand file names the merge commit (`Merge <S> (#n): <title>`).
    `strand.sh new` writes `"title": ""` and the merge filled the gap with the strand's
    name -- "Merge v2-r2-pre (#1199, #1130, #1112): v2-r2-pre" and nine more on master by
    15.10. An empty title, one of blanks, or the bare strand name is no title."""
    title = (s.doc or {}).get("title")
    return isinstance(title, str) and title.strip() not in ("", s.name)


def preconditions(s, tip, no_pre=None):
    """Every failing precondition in ONE `Refused` (GH #1167 c); returns the receipt.

    The strand receipt holds for the CODE tree (GH #1167 a/h): commits after it
    that touch only regular report and strand files of the strand's own wave
    keep it (`turnaround.code_equal_revs`, by construction: no symlink or mode
    change on the path, in the gated rev, the tip or master, and no committed
    reader); any other path refuses with the path named. The commits of `master..tip` must be the owner's (f)."""
    wave = os.path.basename(s.wdir)
    missing = []
    if s.head is None:
        missing.append(("no_report", "%s has no report with a head block" % s.report))
    elif not REVIEW_HEADING.search(s.body):
        missing.append(("no_review", "%s has no `## Review` section" % s.report))
    elif not review_approved(s.body):
        missing.append(("no_review_verdict", "%s: %s (regex %s)" % (
            s.report, review_problem(s.body), REVIEW_VERDICT.pattern)))
    if not title_ok(s):
        missing.append(("strand_title_missing", "%s has no title (empty, or only the strand name "
                        "%s) -- write the English one-line title of the merge commit" % (
                            s.strand_file, s.name)))
    if s.head is not None and not outsourced_findings_ok(s.body):
        missing.append(("no_outsourced_findings", "%s has no line `Outsourced findings: none` or "
                        "`Outsourced findings: #<n> (owner-ruling <reference>)`" % s.report))
    path, doc, line = latest_strand_receipt(s.archive)
    gated = None
    if doc is None:
        missing.append(("no_strand_receipt", "no strand receipt under %s" % s.archive))
    elif doc.get("verdict") != "GREEN" or not line.endswith(" GREEN"):
        missing.append(("strand_gate_not_green", "newest strand receipt is %s, its summary %s" % (
            doc.get("verdict") or "?", line or "missing")))
    else:
        gated = doc.get("rev")
        if gated != tip:
            same, bad = turnaround.code_equal_revs(s.root, gated, tip, wave)
            if not same:
                missing.append(("receipt_not_branch_head",
                                "strand receipt on %s, branch head %s; code changed since: %s" % (
                                    (gated or "?")[:9], tip[:9], turnaround.describe(bad))))
    if no_pre is None:
        ok, why = pre_ok(s.root, s.branch, tip, gated)
        if not ok:
            missing.append(("pre_stamp", why))
    missing += branch_gaps(s.root, tip)
    why = lifted_problem(s, tip)
    if why:
        missing.append(("lifted_bans", why))
    if missing:
        raise Refused.all_of(missing)
    # `run`: the store run of a v2 receipt (the `run` the cache rows carry,
    # GH #1141), else the run directory of a legacy one.
    return {"path": path, "rev": doc.get("rev"), "line": line,
            "run": doc.get("run") or os.path.basename(path), "no_pre": no_pre,
            "base": doc.get("base"),
            # B2 of the re-check: only a full strand gate on a clean tree
            # lets the queue plan from the tip (`turnaround.merge_gate_base`).
            "partial": turnaround.partial_receipt(doc, _plan_doc(path))}


def branch_gaps(root, tip, unknown_owner_ok=False):
    """[(code, why)] of what the merge refuses in the branch's own commits --
    `foreign_commits` and `testing_register`; `preconditions` and
    `strand.sh report` (D82 close #1712: it stands before the review) ask it.
    `unknown_owner_ok`: a reader without an owner identity (the report in a
    bare environment) leaves `foreign_commits` to the merge."""
    gaps = []
    rng = "master..%s" % tip
    if not (unknown_owner_ok and turnaround.foreign_commits(root, rng)[0] is None):
        verdict, why = turnaround.owner_check(root, rng)
        if verdict != "GREEN":
            gaps.append(("foreign_commits", why))
    # VORGABEN § 5.4 (B4): the testing-rulings register is written by the owner
    # or the coordinator on master alone; a strand that touches it is refused.
    # Fail-closed: a git error is a refusal, not an empty diff (re-check tv-p0 B1).
    reg = git(root, "diff", "--name-only", "master...%s" % tip, "--", TESTING_REGISTER)
    if reg.returncode != 0:
        gaps.append(("testing_register", "cannot diff %s against master (git exit %d: %s)" % (
            TESTING_REGISTER, reg.returncode, (reg.stderr or "").strip()[:200])))
    elif reg.stdout.strip():
        gaps.append(("testing_register", "the branch changes %s -- only the owner or the "
                     "coordinator commits the register, on master" % TESTING_REGISTER))
    return gaps


def lifted_problem(s, tip):
    """V2-A6 (GH #1199): why the strand's lifted or FLAKY-fixed files fail the
    testing bans over the whole file (`lifted.check`), or None. Fail-closed: a
    git error or a malformed declaration is a refusal, never a pass.

    The base is the merge base with the tree's main branch, resolved as the
    register does (`register.main_branch`: `main` or `master`, whichever
    exists): a fixed `master` refused every strand of a tree whose main branch
    is `main` with "cannot find the merge base" (GH #1265)."""
    ref = main_branch(s.root)
    if not ref:
        return "cannot find the merge base of %s: no main or master branch" % tip[:9]
    mb = out(s.root, "merge-base", ref, tip)
    if not mb:
        return "cannot find the merge base of %s and %s" % (ref, tip[:9])
    try:
        found, paths, notes = lifted.check(s.root, mb, tip, s.doc, s.head)
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        return "cannot grade the lifted files: %s" % exc
    if not found:
        return None
    return ("lifted or FLAKY-fixed files must meet the testing bans over the whole file "
            "(docs/development-rules.md § 11); %d hit(s) in %s: %s%s" % (
                len(found), ", ".join(paths), "; ".join(found),
                (" [%s]" % "; ".join(notes)) if notes else ""))


def _plan_doc(run_dir):
    """The `plan.json` beside a strand receipt, or None."""
    try:
        with open(os.path.join(run_dir, "plan.json"), encoding="utf-8") as fh:
            got = json.load(fh)
    except (OSError, ValueError):
        return None
    return got if isinstance(got, dict) else None


def plan_only(s, base, tip):
    """GH #1167 (d): the branch touches gate-neutral paths only -- it merges
    without gate and without report. Fail closed: no diff, a failing git or
    one path outside the neutral set is no plan-only branch. The neutral set
    is the receipt reuse's (`code_equal_revs`) AND the reader rules'
    (`offending`): a plan-only merge has no gate behind it."""
    mb = out(s.root, "merge-base", base, tip)
    if not mb:
        return False
    try:
        paths = turnaround.changed(s.root, mb, tip)
    except ValueError:
        return False
    wave = os.path.basename(s.wdir)
    _allowed, off_kw, reuse_kw = _neutral(s, mb)
    # V2-A10 (h): one path outside the rule decides it -- the merge of
    # v2-fix-b held tree:master 826 s before its gate (journal seq 116541 ->
    # 116542) for the reader greps of 310 re-check files, with 53 code paths
    # beside them. The string rule first, the greps only for a candidate.
    rule = reuse_kw.get("rule") or turnaround.reuse_path
    if any(rule(p, wave) for p in paths):
        return False
    return (bool(paths) and turnaround.code_equal_revs(s.root, mb, tip, wave, **reuse_kw)[0]
            and not turnaround.offending(paths, s.root, wave, **off_kw))


def open_migrations(root, base):
    """`{strand: [n, ...]}` of every strand whose branch is not merged into
    `base` and whose strand file names store migrations (OR-DT.store-migrations)."""
    unmerged = set(out(root, "branch", "--no-merged", base,
                       "--format=%(refname:short)").split())
    plans = os.path.join(root, "plans")
    found = {}
    for d in sorted(os.listdir(plans)) if os.path.isdir(plans) else []:
        prefix = default_branch(d, "")
        names = {b[len(prefix):] for b in unmerged if b.startswith(prefix)}
        sdir = os.path.join(plans, d, "straenge")
        if os.path.isdir(sdir):
            names |= {f[:-5] for f in os.listdir(sdir) if f.endswith(".json")}
        for name in sorted(names):
            branch = default_branch(d, name)
            if branch not in unmerged:
                continue
            rel = "plans/%s/straenge/%s.json" % (d, name)
            try:
                nums = versions.migrations_of(versions.strand_doc(
                    tree_text(root, branch, rel), rel))
            except versions.VersionError:
                continue  # refused on its own merge, never here
            if nums:
                found[name] = nums
    return found


def migration_order(name, mine, others):
    """Raise `Refused` when another open strand shares a migration number with
    `mine` or carries a smaller one (it merges first)."""
    if not mine:
        return
    for other, nums in sorted(others.items()):
        common = sorted(set(mine) & set(nums))
        if common:
            raise Refused("migration_collision", "%s and %s both carry store migration %s"
                          " -- renumber one (OR-DT.store-migrations)" % (name, other, common))
    for other, nums in sorted(others.items()):
        if min(nums) < min(mine):
            raise Refused("migration_order", "%s carries store migration %d, %s only %d --"
                          " merge %s first (OR-DT.store-migrations)"
                          % (other, min(nums), name, min(mine), other))


# --- the lease --------------------------------------------------------------------------

def resource(repo):
    return "tree:master@%s" % repo


def _merge_row(db, mid):
    row = db.execute("SELECT * FROM merges WHERE id=?", (mid,)).fetchone()
    return dict(row) if row else None


def _set_merge(db, mid, **cols):
    with store.tx(db):
        sets = ", ".join("%s=?" % k for k in cols)
        db.execute("UPDATE merges SET %s WHERE id=?" % sets,
                   [store._dump(v) if isinstance(v, (dict, list)) else v
                    for v in cols.values()] + [mid])


def _new_merge(db, repo, strand, base, state, at):
    mid = "mg-%s" % uuid.uuid4().hex[:12]
    with store.tx(db):
        db.execute("INSERT INTO merges (id, repo, strand, base, state, at) VALUES (?,?,?,?,?,?)",
                   (mid, repo, strand, base, state, at))
    return mid


def _queued(db, repo):
    return [dict(r) for r in db.execute(
        "SELECT * FROM merges WHERE repo=? AND state='queued' ORDER BY at, rowid", (repo,))]


def mark_wait(db, repo, mids, wait):
    """w2 batchgolden (#1639): the queue rows `mids` ({strand: merge id}) belong
    to this call -- with `wait` its process stands at them (`lease_waiters`)
    beside every other live one, without it none does: exit 3 ends the call and
    another one comes back (`schedule.renew_waiters`)."""
    schedule._ensure(db)
    res = resource(repo)
    with store.tx(db):
        marks = schedule.waiter_marks(db, res)
        for name, mid in mids.items():
            db.execute("DELETE FROM lease_waiters WHERE pool=? AND holder=? AND since=?",
                       (res, name, mid))
            schedule.enter_waiters(db, res, name, mid, schedule.renew_waiters(
                marks.get((name, mid)) or [], wait))


def unmark_wait(db, repo, mids, err):
    """The wait ended at its limit, still queued: nobody blocks at the rows any
    more. A locked store is outlasted (`schedule.while_locked`, RELEASE_WAIT_S);
    then the mark stays and the place goes with this process -- said, exit 3."""
    try:
        schedule.while_locked(lambda: mark_wait(db, repo, mids, False),
                              end=time.monotonic() + float(RELEASE_WAIT_S),
                              reset=lambda: schedule._rollback(db))
    except (sqlite3.OperationalError, store.StoreWriteError) as exc:
        if not schedule.store_locked(exc):
            raise
        err.write("merge: the store stayed locked (%s) -- the queue place goes with this "
                  "process\n" % exc)


def pick_row(db, repo, strand, base, clock, wait):
    """`(merge id, created)` of the queue row of `strand`: the queued one, else a
    new one -- marked in the same transaction, so no sweep of another call
    abandons the row of a dead waiter between the two (review M2)."""
    schedule._ensure(db)
    with store.tx(db):
        row = db.execute("SELECT id FROM merges WHERE repo=? AND strand=? AND state='queued'"
                         " ORDER BY at DESC LIMIT 1", (repo, strand)).fetchone()
        mid = row["id"] if row else _new_merge(db, repo, strand, base, "queued", clock())
        mark_wait(db, repo, {strand: mid}, wait)
    return mid, not row


def _sweep_gone(db, repo, mine):
    """Inside the caller's tx: abandon the queued rows whose blocking process
    ended (`merge --wait`); `[(strand, id, base)]`. Never those of `mine` and
    of the lease holder -- its rows stay queued until its gate. Marks of rows
    that are queued no more go with them."""
    res = resource(repo)
    row = db.execute("SELECT holder FROM leases WHERE resource=?", (res,)).fetchone()
    mine = mine | _members(row["holder"] if row is not None else "")
    marks = {since: m for (_, since), m in schedule.waiter_marks(db, res).items()}
    gone = [(q["strand"], q["id"], q["base"]) for q in _queued(db, repo)
            if q["strand"] not in mine and schedule.waiters_gone(marks.get(q["id"]))]
    for _, mid, _ in gone:
        db.execute("UPDATE merges SET state='abandoned' WHERE id=?", (mid,))
    db.execute("DELETE FROM lease_waiters WHERE pool=? AND since NOT IN "
               "(SELECT id FROM merges WHERE repo=? AND state='queued')", (res, repo))
    return gone


def _say_gone(db, gone):
    for strand, mid, base in gone:
        _event(db, "merge_abandoned", mid, strand, base, reason="waiter_gone")


def _offer_tree(db, res, strand, at):
    db.execute("UPDATE leases SET holder='', run=NULL, taken_at=?, ttl_s=?, offered_to=? "
               "WHERE resource=?", (at, OFFER_TTL_S, strand, res))


def _members(holder):
    """The strands a holder speaks for: `S1+S2` (a batch) is S1 and S2 -- the
    queue rows and the offer name single strands, never the batch label."""
    return {holder} | set(holder.split("+"))


def take_tree(db, repo, holder, at=None):
    """True when `holder` holds the tree lease now; False = wait in the queue.

    A queue row whose blocking process ended goes first (`_sweep_gone`); an
    offer to it passes on to the oldest row left, or is free without one."""
    at = at or store.now()
    res = resource(repo)
    mine = _members(holder)
    lapsed, offered, passed, taken = [], None, None, False
    schedule._ensure(db)
    with store.tx(db):
        gone = _sweep_gone(db, repo, mine)
        row = db.execute("SELECT * FROM leases WHERE resource=?", (res,)).fetchone()
        live = row is not None and row["holder"] != "" and not store._expired(row, at)
        if live and _members(row["holder"]) & mine:
            # The same strand twice would share the candidate path, and the
            # first release would free the lease under the second.
            raise Refused("already_merging", "%s is being merged right now (lease holder %s)"
                          % (holder, row["holder"]))
        if not live:
            offered = row["offered_to"] if row is not None and row["holder"] == "" else None
            taken = not offered or offered in mine
            queue = [] if taken else [q["strand"] for q in _queued(db, repo)]
            if not taken and store._expired(row, at):
                lapsed, taken = _abandon(db, repo, offered), True
            elif not taken and offered not in queue and offered in [g[0] for g in gone]:
                passed = queue[0] if queue and queue[0] not in mine else None
                taken = passed is None
        if passed:
            _offer_tree(db, res, passed, at)
        # The queue speaks only through the offer: a free tree without a live
        # offer is first come -- queued rows nobody will wake (parallel callers
        # that queued each other, a lapsed offer) must not block it for good.
        if taken:
            db.execute("INSERT OR REPLACE INTO leases VALUES (?,?,?,?,?,NULL)",
                       (res, holder, None, at, TTL_S))
    _say_gone(db, gone)
    if passed:
        events.emit(db, "lease_offered", "note", {"resource": res, "holder": passed, "run": None,
                                                  "ttl_s": OFFER_TTL_S}, at=at)
        _ring(db)
    if not taken:
        return False
    for mid, base in lapsed:
        _event(db, "merge_abandoned", mid, offered, base, reason="offer_lapsed")
    events.emit(db, "lease_taken", "note", {"resource": res, "holder": holder, "run": None,
                                            "ttl_s": TTL_S}, at=at)
    # V2-A10: a new holder moves the waiting merges up the queue -- they say so.
    _ring(db)
    return True


def hold_tree(db, repo, holder, at=None):
    """Before each gate run and right before the fast-forward: the lease is
    still `holder`'s and live -- renewed then; `Refused("lease_lost")` otherwise."""
    at = at or store.now()
    res = resource(repo)
    with store.tx(db):
        row = db.execute("SELECT * FROM leases WHERE resource=?", (res,)).fetchone()
        if row is None or row["holder"] != holder or store._expired(row, at):
            raise Refused("lease_lost", "the lease tree:master is no longer %s's (%s)" % (
                holder, (row["holder"] or "offered") if row is not None else "free"))
        db.execute("UPDATE leases SET taken_at=? WHERE resource=?", (at, res))


def trap_term():
    """SIGTERM ends the run through its `finally` (the lease is released), not
    mid-air with the lease standing for TTL_S. Returns the handler to restore."""
    def stop(signum, _frame):
        raise SystemExit(128 + signum)
    try:
        return signal.signal(signal.SIGTERM, stop)
    except ValueError:  # not the main thread: nothing to trap
        return None


def untrap_term(prev):
    if prev is not None:
        signal.signal(signal.SIGTERM, prev)


def _abandon(db, repo, strand):
    """Mark the queued rows of `strand` abandoned (inside the caller's tx); their ids."""
    rows = [(r["id"], r["base"]) for r in db.execute(
        "SELECT id, base FROM merges WHERE repo=? AND strand=? AND state='queued'",
        (repo, strand))]
    for mid, _ in rows:
        db.execute("UPDATE merges SET state='abandoned' WHERE id=?", (mid,))
    return rows


def dequeue(db, repo, strand, at=None):
    """`merge --dequeue`: drop the queued rows of `strand`; an offer to it passes
    on to the next queued merge (or the lease goes). Its train request goes
    too (`withdrawn`, D82 close #1712): an open one, and a `riding` one no
    live train holds; a live train keeps its riders. Returns the rows dropped."""
    at = at or store.now()
    res = resource(repo)
    with store.tx(db):
        # review Minor: asked inside the transaction -- a train starting in
        # between kept no riding row from `withdrawn`
        rides = train_rides(db, repo)
        states = REQUEST_SHOWN + (() if rides else ("riding",))
        reqs = db.execute("UPDATE merge_requests SET state='withdrawn', reason='dequeued',"
                          " updated_at=? WHERE repo=? AND strand=? AND state IN (%s)"
                          % ",".join("?" * len(states)), (at, repo, strand) + states).rowcount
        ids = _abandon(db, repo, strand)
        row = db.execute("SELECT * FROM leases WHERE resource=?", (res,)).fetchone()
        nxt = None
        if row is not None and row["holder"] == "" and row["offered_to"] == strand:
            nxt = next((q["strand"] for q in _queued(db, repo)), None)
            if nxt:
                db.execute("UPDATE leases SET taken_at=?, ttl_s=?, offered_to=? "
                           "WHERE resource=?", (at, OFFER_TTL_S, nxt, res))
            else:
                db.execute("DELETE FROM leases WHERE resource=?", (res,))
    for mid, base in ids:
        _event(db, "merge_abandoned", mid, strand, base, reason="dequeued")
    if nxt:
        events.emit(db, "lease_offered", "note", {"resource": res, "holder": nxt, "run": None,
                                                  "ttl_s": OFFER_TTL_S}, at=at)
    if ids or nxt:
        # V2-A10: a dropped row moves every merge behind it up the queue, and
        # an offer passed on moves the next one to the head (re-check f+g).
        _ring(db)
    return len(ids) + reqs


def release_tree(db, repo, holder, at=None):
    """Free the lease; the oldest queued merge gets it OFFERED (no poll wakes it),
    past a row whose blocking process ended (`_sweep_gone`)."""
    at = at or store.now()
    res = resource(repo)
    schedule._ensure(db)
    with store.tx(db):
        row = db.execute("SELECT * FROM leases WHERE resource=?", (res,)).fetchone()
        if row is None or row["holder"] != holder:
            return False
        gone = _sweep_gone(db, repo, _members(holder))
        nxt = next((q["strand"] for q in _queued(db, repo)
                    if q["strand"] not in _members(holder)), None)
        if nxt:
            _offer_tree(db, res, nxt, at)
        else:
            db.execute("DELETE FROM leases WHERE resource=?", (res,))
    _say_gone(db, gone)
    events.emit(db, "lease_released", "note", {"resource": res, "holder": holder, "run": None,
                                               "ttl_s": TTL_S}, at=at)
    if nxt:
        events.emit(db, "lease_offered", "note", {"resource": res, "holder": nxt, "run": None,
                                                  "ttl_s": OFFER_TTL_S}, at=at)
    _ring(db)
    return True


# d58-2 Z (#1500, OR-58-187): the close-kit merge died on `database is locked`
# in its `finally`; the tree lease stood for TTL_S and the next run read
# `already_merging` from it. The release outlasts a locked store this long.
RELEASE_WAIT_S = "120"


def release_tree_surely(db, repo, holder, err, who="merge", clock=time):
    """The `finally` of a run that took the tree lease (`merge`, `revert`):
    `release_tree`, retried while the store answers locked or busy
    (`schedule.while_locked`) up to `MECLAW_TREE_RELEASE_WAIT_SECS`
    (RELEASE_WAIT_S). Gives up loudly: the lease stands, `err` names the
    command that frees it by hand; `who` starts each line. A refusal after
    the commit (an event of the release) leaves the lease free; the retry
    then finds it gone and still rings the waiters. `clock` (`monotonic()`,
    `sleep()`) is the clock of the wait limit, injected by the tests."""
    try:
        limit = schedule.wait_secs(os.environ, "MECLAW_TREE_RELEASE_WAIT_SECS", RELEASE_WAIT_S)
    except schedule.ScheduleError as exc:
        err.write("%s: %s -- the release waits %ss\n" % (who, exc, RELEASE_WAIT_S))
        limit = float(RELEASE_WAIT_S)
    refused = []

    def once():
        try:
            return release_tree(db, repo, holder)
        except (sqlite3.OperationalError, store.StoreWriteError) as exc:
            if schedule.store_locked(exc):
                refused.append(exc)
            raise
    try:
        released = schedule.while_locked(once, end=clock.monotonic() + limit,
                                         reset=lambda: schedule._rollback(db), clock=clock)
    except (sqlite3.OperationalError, store.StoreWriteError) as exc:
        if not schedule.store_locked(exc):
            raise
        scripts = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
        code = ("import sys; sys.path.insert(0, %r); from pipeline import merge, store; "
                "print(merge.release_tree(store.open(%r), %r, %r))"
                % (scripts, schedule._db_path(db) or str(store.default_path()), repo, holder))
        err.write("%s: the tree lease NOT RELEASED -- %s stays with %s until its TTL "
                  "(%d s): the store answered locked for %.0f s (%s). Free it by hand:\n"
                  "  python3 -c %s\n"
                  % (who, resource(repo), holder, TTL_S, limit, exc, shlex.quote(code)))
        return False
    if refused and not released:
        _ring(db)
    return released


def _ring(db):
    """Wake every `merge --wait` (and every other waiter of the pool) after
    the commit: the tree lease is free or offered now (V2-P1196-3)."""
    schedule._wake(schedule._db_path(db))


def wait_state(db, repo, holder):
    """`(who, position)` of a merge waiting for the tree lease (V2-A10): who
    holds the lease (`held by X`, `offered to X`) and the merge's place among
    the queued rows that wait behind it -- the holder's own rows do not count
    (they stay `queued` until its candidate is gated)."""
    who = store.lease_who(db, resource(repo)) or {}
    if who.get("holder"):
        state, ahead_of = "held by %s" % who["holder"], _members(who["holder"])
    elif who.get("offered_to"):
        state, ahead_of = "offered to %s" % who["offered_to"], set()
    else:
        state, ahead_of = "free", set()
    mine = _members(holder)
    queue = [q["strand"] for q in _queued(db, repo) if q["strand"] not in ahead_of]
    return state, next((i + 1 for i, n in enumerate(queue) if n in mine), len(queue) + 1)


def wait_line(repo, holder, state):
    return "merge: waiting -- the merge lease %s is %s; %s is #%d in the queue (queued, --wait)" % (
        resource(repo), state[0], holder, state[1])


def take_tree_waiting(db, repo, holder, on_queued=None, clock=None):
    """`take_tree` until `holder` holds the lease (`merge --wait`, V2-P1196-3).

    Wave validation 2: two merges at once ended with exit 3 for the second and
    a retry by hand -- master moves before the lease is free, and a ref move
    wakes nobody. This is the wait of `gate --wait-admission` and `token take
    --wait` (`schedule.admit_waiting`, R-AG-1, no retry clock): the pool's wake
    file is opened before each round and blocked on after a queued one;
    `release_tree` and `dequeue` ring it (`_ring`). One watchdog per round
    (`MECLAW_TOKEN_WAIT_SECS`, 30 s) covers what rings nothing (a TTL or an
    offer running out); the whole wait ends after `MECLAW_ADMISSION_WAIT_SECS`
    (4 h) -- False, still queued. `on_queued(first)` hears every queued
    round (V2-A10: the merge says its wait and each change of it -- a round
    follows a ring, or the watchdog); a `Refused` from it ends the wait as it
    is. `clock` is the kit clock of the take (`store.now`). A locked store
    holds the wait up to its limit (`schedule.while_locked`, tm-orch4)."""
    secs = schedule.wait_secs(os.environ, "MECLAW_TOKEN_WAIT_SECS", "30")
    limit = schedule.wait_secs(os.environ, "MECLAW_ADMISSION_WAIT_SECS", "14400")
    end, path, said = time.monotonic() + limit, schedule._db_path(db), False
    clock = clock or store.now

    def take():
        at = clock()
        try:
            return take_tree(db, repo, holder, at=at)
        except (sqlite3.OperationalError, store.StoreWriteError) as exc:
            # refused after the lease committed (its events): the lease is ours,
            # a second take would read `already_merging` from it
            if schedule.store_locked(exc) and _took(db, repo, holder, at):
                _ring(db)
                return True
            raise
    while True:
        fd = schedule._wake_open(path)
        try:
            if schedule.while_locked(take, end=end, reset=lambda: schedule._rollback(db)):
                return True
            if on_queued:
                schedule.while_locked(lambda: on_queued(not said), end=end,
                                      reset=lambda: schedule._rollback(db))
            said = True
            left = end - time.monotonic()
            if left <= 0:
                return False
            select.select([fd] if fd is not None else [], [], [], min(secs, left))
        finally:
            if fd is not None:
                os.close(fd)


def lane_holders(strands):
    """The lane leases the merge gate of `strands` runs on: its holder
    (`gate_holder`) and, for a batch `<wave>/S1+S2`, each member's lease the
    admission speaks for (`schedule._batch_speaker`)."""
    key = gate_holder(strands)
    prefix, _, names = key.rpartition("/")
    if "+" not in names:
        return [key]
    return [key] + ["%s/%s" % (prefix, n) if prefix else n for n in names.split("+")]


def give_back_lanes(db, repo, strands, err, said):
    """OR-TM-6 (K15, 16.10. 20:03): a merge that waits for `tree:master` holds
    no lane. The lane lease of its gate holder -- the `token take` before
    `merge --wait` (workaround K13-3) or one the strand kept -- stood leased and
    idle while the merge waited: two of four lanes, strand gates in the queue.
    Each wait round gives such a lease back (`schedule.lease_release`, no
    force: a lease whose run lives stays until that run ends, GH #1228) and
    rings the pool; the candidate gate takes a lane only under the merge lease,
    ahead of the waiting strands (`gate --wait-admission`, K14). `said` keeps
    each line to once."""
    if not schedule._armed(db):
        return
    for holder in lane_holders(strands):
        lane = schedule.lease_lane(db, holder).lane
        if not lane:
            continue
        res = schedule.lease_release(db, holder, branch=holder)
        if res.code == 0:
            _ring(db)
            line = "merge: lane %s of %s given back while the merge waits for %s -- the " \
                   "candidate gate takes a lane under the merge lease" % (lane, holder,
                                                                         resource(repo))
        else:
            why = (res.err or res.out).strip().splitlines()
            line = "merge: lane %s of %s stays while the merge waits (%s)" % (
                lane, holder, why[-1] if why else "release exit %d" % res.code)
        if line not in said:
            said.append(line)
            err.write(line + "\n")
            err.flush()


def _took(db, repo, holder, at):
    """Did the take at `at` commit `holder`'s tree lease? (`take_tree` writes `at`.)

    A refused COMMIT leaves its transaction open, so it is rolled back first
    and only the committed state is read (re-check Kette m1, both COMMITs):
    the lease's own COMMIT refused -- the row was a phantom no other
    connection sees, now gone: not taken, the next round takes again (lease
    re-check m1); the journal's COMMIT refused after the lease's went through
    -- the committed lease is ours: taken, no second take that reads
    `already_merging` from it."""
    schedule._rollback(db)
    row = store.lease_who(db, resource(repo)) or {}
    return row.get("holder") == holder and row.get("taken_at") == at


def lease_resolves(strands, base, no_pre):
    """`merge --wait` waits only when the lease can change the end: a strand
    whose branch is gone, whose review check refuses (K-R3, `review_first`)
    or whose own preconditions fail (strand receipt missing, RED or not on
    the head, pre stamp, report) is refused after any wait too -- re-check
    v2-fix-c I1: with `Verdikt: ja` a strand without receipt waited the
    holder's whole merge (rc 3 at the limit) instead of `no_strand_receipt`.
    A plan-only branch needs no receipt (GH #1167 d), so its refusal counts
    only off plan-only, as under the lease. When that holds for every
    strand, the refusal is raised here -- exit 1 at once, as without `--wait`."""
    missing = []
    for s in strands:
        try:
            tip = out(s.root, "rev-parse", "--verify", "--quiet", "%s^{commit}" % s.branch)
            if not tip:
                raise Refused("no_branch", "no branch %s" % s.branch)
            review_first(s, base, tip, no_pre)
            try:
                preconditions(s, tip, no_pre)
            except Refused:
                if not plan_only(s, base, tip):
                    raise
            return
        except Refused as exc:
            missing.append((exc.reason, exc.text))
    raise Refused.all_of(missing)


# --- the merge request: every gap before any lease (w1 antrag, #1602) -----------------
#
# In d54s three merge requests were refused at their first try for form
# (OR-54s-16, -18, -35: title, verdict line, heading level), two merge gates
# aborted on a lane's disk reserve (OR-54s-18, -43) and `wave close` refused
# 24 reports without an E-DT line (OR-54s-83) -- each found one at a time,
# under the lease. `merge --check` runs the same reads as the merge
# (`Strand`, `review_first`, `preconditions`, `migration_order`) for every
# member, plus the E-DT line and the lanes' reserve, without a lease and
# without the store, and lists every gap at once; the merge starts with it.

GAP_LANES = "lanes"
# `lane_sync.sh status` says `free 95G` (measured 23.11. on build01)
LANE_FREE = re.compile(r"\bfree (\d+)G?\b")


def lane_status(host=None):
    """`(rc, text, err)`: one line `<lane>  <lane_sync.sh status line>` per lane
    of the host file (or the one named), as `lanes status` prints them -- read
    straight from the lanes, never through the store (`--check` writes
    nothing; `lanes status` books runner rows)."""
    from . import lane as lane_mod
    path = lane_mod.lanes_file()
    if not os.path.isfile(path):
        return 2, "", "no lane host file at %s" % path
    lanes = [ln for ln in lane_mod.load_lanes(path) if not host or ln.name == host]
    if not lanes:
        return 2, "", "no lane %s in %s" % (host, path)
    return 0, "".join("%s  %s\n" % (ln.name, lane_mod.status(ln)) for ln in lanes), ""


def _hygiene_cmd(name):
    try:
        target = _lane_target(name)
    except Refused:
        target = "<ssh target of %s>" % name
    return "scripts/lane_sync.sh hygiene --kit %s generations" % target


def lane_room(host=None):
    """`(gaps, notes)` of the lanes' disk reserve: the floor a lane run refuses
    below (`MECLAW_LANE_FLOOR_G`, 60 G; 0 = off, as `lane_sync.sh lane_floor`).
    A gap only when no lane (or not the one named) holds it -- a lane that does
    not answer may boot, its floor is judged when it runs (a note)."""
    raw = os.environ.get("MECLAW_LANE_FLOOR_G", "60")
    floor = int(raw) if raw.isdigit() else 60
    if floor == 0:
        return [], ["lanes: MECLAW_LANE_FLOOR_G=0 -- the reserve is off"]
    rc, text, errtext = lane_status(host)
    lines = [ln for ln in text.splitlines() if ln.strip()]
    if not lines:
        # no host file: the gate runs here or on what the caller names --
        # nothing to judge; a named lane the file lacks the merge refuses anyway
        if host and "host file at" not in errtext:
            return [(GAP_LANES, "no_lane", errtext or "lane %s answered nothing" % host)], []
        return [], ["lanes: %s -- the reserve is not checked" % (errtext or "no lanes")]
    room, low, notes = [], [], []
    for line in lines:
        words = line.split()
        name, m = words[0], LANE_FREE.search(line)
        if "unreachable" in words[1:2] or not m:
            notes.append("%s: no free figure (%s) -- its floor is judged when it runs"
                         % (name, " ".join(words[1:4])))
            room.append(name)
        elif int(m.group(1)) >= floor:
            room.append(name)
        else:
            low.append((name, int(m.group(1))))
            notes.append("%s free %sG < reserve %dG" % (name, m.group(1), floor))
    if room or not low:
        return [], notes
    return [(GAP_LANES, "lane_reserve", "no lane holds the reserve of %dG free (%s) -- %s"
             % (floor, ", ".join("%s %dG" % lw for lw in low),
                "; ".join("free %s with `%s`" % (n, _hygiene_cmd(n)) for n, _ in low)))], []


def gaps_of(root, strands, base, no_pre=None, host=None, lanes=True):
    """`[(strand, code, text)]` and notes: every gap a merge of `strands` would
    be refused at before its candidate, read-only, no lease. The order is the
    merge's: `review_first`, then plan-only or `preconditions`, then
    `migration_order` against the open strands; the E-DT line beside them.
    `lanes` False leaves the lanes' reserve out (a train request: the form only)."""
    gaps, tips = [], {}
    for s in strands:
        try:
            tip = out(root, "rev-parse", "--verify", "--quiet", "%s^{commit}" % s.branch)
            if not tip:
                raise Refused("no_branch", "no branch %s" % s.branch)
            review_first(s, base, tip, no_pre)
            tips[s.name] = tip
        except Refused as exc:
            gaps += [(s.name, c, t) for c, t in exc.missing]
    migrating = open_migrations(root, base) if tips else {}
    earlier = set()
    for s in strands:
        if s.name not in tips:
            continue
        tip = tips[s.name]
        try:
            if plan_only(s, base, tip):
                why = review_problem(s.body) if s.head is not None \
                    and REVIEW_HEADING.search(s.body or "") else None
                if why:
                    gaps.append((s.name, "no_review_verdict", "%s: %s" % (s.report, why)))
                verdict, why = turnaround.owner_check(s.root, "%s..%s" % (base, tip))
                if verdict != "GREEN":
                    gaps.append((s.name, "foreign_commits", why))
            else:
                preconditions(s, tip, no_pre)
                migration_order(s.name, s.migrations, {
                    n: m for n, m in migrating.items() if n != s.name and n not in earlier})
                earlier.add(s.name)
        except Refused as exc:
            gaps += [(s.name, c, t) for c, t in exc.missing]
    for s in strands:
        why = edt_problem(s) if s.head is not None else None
        if why:
            gaps.append((s.name, "no_edt", why))
    lane_gaps, notes = lane_room(host) if lanes else ([], [])
    return gaps + lane_gaps, notes


def say_gaps(gaps, notes, stream):
    """The lines of a merge request: `NOTE …`, `GAP <strand> [<code>] <text>`,
    then `merge request: ready` or `merge request: <n> gap(s)`."""
    for n in notes:
        stream.write("NOTE %s\n" % n)
    for name, code, text in gaps:
        stream.write("GAP %s [%s] %s\n" % (name, code, text))
    stream.write("merge request: %s\n" % ("%d gap(s)" % len(gaps) if gaps else "ready"))


def contained_strands(root, wdir, branch):
    """The strands of the wave whose branch head lies below `branch` and is not
    on master yet -- the members a stack carries (orga-hive `contained_heads`)."""
    tip = out(root, "rev-parse", "--verify", "--quiet", "%s^{commit}" % branch)
    found = []
    folder = os.path.join(wdir, "berichte")
    for fn in sorted(os.listdir(folder)) if tip and os.path.isdir(folder) else []:
        if not fn.endswith(".md"):
            continue
        head, _ = head_block(os.path.join(folder, fn))
        other = (head or {}).get("branch", "")
        if not other or other == branch:
            continue
        head_of = out(root, "rev-parse", "--verify", "--quiet", "%s^{commit}" % other)
        if head_of and head_of != tip \
                and git(root, "merge-base", "--is-ancestor", head_of, tip).returncode == 0 \
                and git(root, "merge-base", "--is-ancestor", head_of, "master").returncode != 0:
            found.append(fn[:-3])
    return found


def check(names, start=None, wave=None, host=None, no_pre=None, out_=None, err=None,
          if_stack=False):
    """`merge --check`: exit 0 when a merge of `names` would be refused at none
    of the gaps `gaps_of` reads, else 1 with every gap listed. No lease, no
    store, no candidate: conflicts, versions, goldens and the gate itself stay
    the merge's. `if_stack` (the end of `strand.sh gate`) speaks only for a
    branch that carries other strands of the wave."""
    out_, err = out_ or sys.stdout, err or sys.stderr
    root = main_root(start or os.getcwd())
    base = out(root, "rev-parse", "master")
    strands, gaps = [], []
    for n in [strand_name(n) for n in names]:
        try:
            strands.append(Strand(root, n, wave))
        except Refused as exc:
            gaps += [(n, c, t) for c, t in exc.missing]
    if if_stack and not (strands and contained_strands(root, strands[0].wdir, strands[0].branch)):
        return 0
    found, notes = gaps_of(root, strands, base, no_pre, host)
    gaps += found
    say_gaps(gaps, notes, out_)
    return REFUSE_EXIT if gaps else 0


# --- the train's queue (D82 zug, #1684) ---------------------------------------------------
#
# `merge <S>` files a request and returns: the row lives in the store
# (`merge_requests`, store migration 5) and outlasts the session that filed
# it; `merge --queue` lists the open requests in queue order with the state of
# each. A request whose form fails (`gaps_of` without the lanes: the receipt
# covers the head, review, title, ...) stands `blocked` with its first reason
# and every text beside it; the train takes only the `waiting` ones. A request
# again for an open strand keeps its place and reads head and state anew, as
# `--queue` does for every open request.

REQUEST_OPEN = ("waiting", "blocked")
# D82 zug, Auftrag 3: a culprit a red train handed back stands `returned` with
# its station and log path -- shown by `merge --queue`, taken by no train,
# until its requester files it anew (`merge <S>`, at the end of the queue).
REQUEST_SHOWN = REQUEST_OPEN + ("returned",)
# Fix round 1 (I2, minor): `merge --queue` lists the riders of a train too.
REQUEST_LISTED = REQUEST_SHOWN + ("riding",)


def request_queue(db, repo, states=REQUEST_OPEN):
    """The requests of `repo` in `states` (the open ones) in queue order (filed
    first, first)."""
    return [dict(r) for r in db.execute(
        "SELECT * FROM merge_requests WHERE repo=? AND state IN (%s) ORDER BY at, rowid"
        % ",".join("?" * len(states)), (repo,) + tuple(states))]


def request_state(root, name, wave, base):
    """`(wave, head, state, reason, text)` of a request for `name` now."""
    try:
        s = Strand(root, name, wave)
    except Refused as exc:
        return wave, "", "blocked", exc.reason, exc.text
    head = out(root, "rev-parse", "--verify", "--quiet", "%s^{commit}" % s.branch)
    gaps, _ = gaps_of(root, [s], base, lanes=False)
    if not gaps:
        return os.path.basename(s.wdir), head, "waiting", None, None
    return (os.path.basename(s.wdir), head, "blocked", gaps[0][1],
            " | ".join(t for _, _, t in gaps))


def file_request(db, repo, name, state, at, reopen=False):
    """Write `state` (`request_state`) into the open request of `name`, or a
    new one at the end of the queue; `(id, created)`. With `reopen` (a new
    `merge <S>`) a `returned` request of `name` is filed anew at the end."""
    wave, head, verdict, reason, text = state
    with store.tx(db):
        # D82 close (#1712): `riding` is read in the same transaction -- a
        # train that took the row between the caller's look and this write
        # made a second row of the same head (vorlauf, mr-5bd88e43f781).
        row = db.execute("SELECT id, state FROM merge_requests WHERE repo=? AND strand=? AND state"
                         " IN (?, ?, ?, ?) ORDER BY at DESC LIMIT 1",
                         (repo, name) + REQUEST_SHOWN + ("riding",)).fetchone()
        if row and row["state"] == "riding":
            return row["id"], False
        if row and row["state"] == "returned" and reopen:
            db.execute("UPDATE merge_requests SET wave=?, head=?, state=?, reason=?, text=?,"
                       " at=?, updated_at=? WHERE id=?",
                       (wave, head, verdict, reason, text, at, at, row["id"]))
            return row["id"], False
        if row and row["state"] != "returned":
            db.execute("UPDATE merge_requests SET wave=?, head=?, state=?, reason=?, text=?,"
                       " updated_at=? WHERE id=?", (wave, head, verdict, reason, text, at, row["id"]))
            return row["id"], False
        rid = "mr-%s" % uuid.uuid4().hex[:12]
        db.execute("INSERT INTO merge_requests (id, repo, strand, wave, head, state, reason, text,"
                   " at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?)",
                   (rid, repo, name, wave, head, verdict, reason, text, at, at))
    return rid, True


def _request_line(state):
    _, _, verdict, reason, text = state
    return verdict if verdict == "waiting" or not reason else "%s [%s] %s" % (verdict, reason, text)


# --- the one train (D82 zug, fix round 1: I1, I2) -----------------------------------------
#
# One train at a time: a train holds the lease `train:<repo>` from its start
# -- through a wait in a cut -- to its end. Its holder names host, pid and a
# nonce (`train_holder`); a holder whose process on this host is gone holds
# nothing (`holder_alive`), so a killed train neither blocks the next one
# nor keeps its riders: the next train takes the lease over and settles every
# request still `riding` (`settle_riders`).

def train_resource(repo):
    """The lease of the one train of `repo`."""
    return "train:%s" % repo


def train_holder():
    """`<host>:<pid>:<nonce>` -- one per train, even within one process."""
    return "%s:%d:%s" % (own_name(), os.getpid(), uuid.uuid4().hex[:8])


def holder_alive(holder):
    """False only when `holder` (`train_holder`) names a process of this host
    that is gone; a holder of another host or of another form counts as alive
    (fail closed: never a second train)."""
    host, _, rest = (holder or "").partition(":")
    pid = rest.partition(":")[0]
    if host != own_name() or not pid.isdigit():
        return True
    try:
        os.kill(int(pid), 0)
    except ProcessLookupError:
        return False
    except OSError:
        return True
    return True


def take_train(db, repo, holder, at):
    """Take the train lease of `repo` for `holder`; False while a live
    holder has it (a dead one's is taken over)."""
    res = train_resource(repo)
    with store.tx(db):
        row = db.execute("SELECT holder FROM leases WHERE resource=?", (res,)).fetchone()
        if row is not None and row["holder"] != holder and holder_alive(row["holder"]):
            return False
        db.execute("INSERT OR REPLACE INTO leases (resource, holder, run, taken_at, ttl_s,"
                   " offered_to) VALUES (?,?,NULL,?,NULL,NULL)", (res, holder, at))
    return True


def train_rides(db, repo):
    """The holder of the riding train of `repo`, or None (none, or a dead one)."""
    holder = (store.lease_who(db, train_resource(repo)) or {}).get("holder")
    return holder if holder and holder_alive(holder) else None


def landed_merge(db, root, repo, row):
    """The merge commit that landed request `row` (fix round 1, I3): a
    `merges` row of its strand in state `merged` whose `merge_sha` is on
    master and carries the request's head -- else None. Nothing else counts
    as landed, least of all the absence of a refusal."""
    head = row.get("head")
    if not head:
        return None
    for m in db.execute("SELECT merge_sha FROM merges WHERE repo=? AND strand=? AND state='merged'"
                        " AND merge_sha IS NOT NULL ORDER BY at DESC, rowid DESC",
                        (repo, row["strand"])):
        sha = m["merge_sha"]
        if git(root, "merge-base", "--is-ancestor", head, sha).returncode == 0 \
                and git(root, "merge-base", "--is-ancestor", sha, "master").returncode == 0:
            return sha
    return None


def settle_riders(db, root, repo, at, out_):
    """Every request still `riding` once a train holds the lease belongs to a
    train that is gone: landed with its merge commit, else waiting again."""
    for row in request_queue(db, repo, ("riding",)):
        if landed_merge(db, root, repo, row):
            _set_requests(db, [row["id"]], "landed", at)
            continue
        _set_requests(db, [row["id"]], "waiting", at)
        out_.write("TRAIN takes back %s -- its train ended without landing it\n" % row["strand"])


def request(names, repo="meclaw", start=None, wave=None, db=None, out_=None, clock=None,
            starter=None, db_path=None):
    """`merge <S> ...`: one request per strand into the queue, then return (0).
    No lease, no candidate, no gate: the train does that (D82 zug). With
    `starter` (the CLI: `spawn_train`) a train starts in the background when
    none rides; a riding one takes the request on its next round."""
    out_, clock = out_ or sys.stdout, clock or store.now
    root = main_root(start or os.getcwd())
    base = out(root, "rev-parse", "master")
    own_db = db is None
    db = db or store.open()
    try:
        filed = [strand_name(n) for n in names]
        for name in filed:
            # fix round 1 (minor): a strand that rides keeps its one row
            if any(r["strand"] == name for r in request_queue(db, repo, ("riding",))):
                out_.write("REQUESTED %s riding -- its train has it\n" % name)
                continue
            state = request_state(root, name, wave, base)
            file_request(db, repo, name, state, clock(), reopen=True)
            out_.write("REQUESTED %s %s\n" % (name, _request_line(state)))
        if starter:
            if train_rides(db, repo):
                out_.write("TRAIN rides -- %s takes the next one\n" % ",".join(filed))
            else:
                log = starter(repo=repo, wave=wave, start=root, db_path=db_path)
                out_.write("TRAIN started%s\n" % (" (log %s)" % log if log else ""))
        return 0
    finally:
        if own_db:
            store.close(db)


def show_queue(repo="meclaw", start=None, wave=None, db=None, out_=None, clock=None):
    """`merge --queue`: every open request, its state read anew, and every
    returned one as the train left it (reason, station, log), one line each:
    `QUEUE <n> <S> <state> <head> since <at>[ [<reason>] <text>]`."""
    out_, clock = out_ or sys.stdout, clock or store.now
    root = main_root(start or os.getcwd())
    base = out(root, "rev-parse", "master")
    own_db = db is None
    db = db or store.open()
    try:
        rows = request_queue(db, repo, REQUEST_LISTED)
        for n, row in enumerate(rows, 1):
            if row["state"] in ("returned", "riding"):
                state = (row["wave"], row["head"], row["state"], row["reason"], row["text"] or "")
            else:
                state = request_state(root, row["strand"], row["wave"] or wave, base)
                file_request(db, repo, row["strand"], state, clock())
            line = _request_line(state)
            verdict, _, rest = line.partition(" ")
            out_.write("QUEUE %d %s %s %s since %s%s\n" % (
                n, row["strand"], verdict, (state[1] or "-")[:9], row["at"],
                " " + rest if rest else ""))
        if not rows:
            out_.write("QUEUE empty\n")
        return 0
    finally:
        if own_db:
            store.close(db)


def _set_requests(db, ids, state, at, reasons=None):
    """Set the train's own state (`riding`, `landed`, `returned`, `waiting`) of
    the requests `ids`; `reasons` maps an id to `(reason, text)`."""
    with store.tx(db):
        for rid in ids:
            reason, text = (reasons or {}).get(rid, (None, None))
            db.execute("UPDATE merge_requests SET state=?, reason=?, text=?, updated_at=?"
                       " WHERE id=?", (state, reason, text, at, rid))


def _refusals_since(db, seq):
    """`{strand: (reason, text)}` of every `merge_refused` journaled after `seq`
    (the text of a red culprit names its station and the gate log)."""
    got = {}
    for row in db.execute("SELECT data FROM journal WHERE event='merge_refused' AND seq>?"
                          " ORDER BY seq", (seq,)):
        data = json.loads(row["data"])
        got[data.get("strand")] = (data.get("reason"), data.get("text"))
    return got


def train(repo="meclaw", start=None, wave=None, host=None, close=True, db=None, out_=None,
          err=None, clock=None, sleep=None, wait=False):
    """`merge --train` (D82 zug, #1684): every request waiting at the start whose
    form is green (`request_state`, read anew) rides one train -- one candidate
    with one merge commit per member in queue order, one gate planned from
    master over their union, the tree lease for the whole ride (`merge` with
    `train=True`). Requests filed during the ride take the next train, which
    starts by itself once this one has landed. Returns 0, 1 (a member refused)
    or 3 (the tree is held: the requests wait on; `wait` waits for it instead).

    Auftrag 4: while a release cut is open (`cut_open`, between
    `merge --release` and `publish`) the train waits without the tree,
    looking again every `cut_poll_s` (`sleep`), and rides by itself once the
    cut is out. A master move during the ride with paths no gate reads keeps
    the verdict (`follow_master` in `land`)."""
    out_, err = out_ or sys.stdout, err or sys.stderr
    clock = clock or store.now
    root = main_root(start or os.getcwd())
    own_db = db is None
    db = db or store.open()
    me = train_holder()
    try:
        # fix round 1, I1: one train at a time, through its wait in a cut too
        if not take_train(db, repo, me, clock()):
            out_.write("TRAIN rides already (%s) -- it takes the queue\n"
                       % train_rides(db, repo))
            return 0
        settle_riders(db, root, repo, clock(), out_)
        n, rc, said = 0, 0, None
        sleep = sleep or time.sleep
        while True:
            cut = cut_open(root)
            if cut:
                if cut != said:
                    out_.write("TRAIN waits: the release cut %s is open (merge --release .. "
                               "publish)\n" % cut)
                    out_.flush()
                    said = cut
                sleep(cut_poll_s())
                continue
            base = out(root, "rev-parse", "master")
            members = []
            for row in request_queue(db, repo):
                # D82 close (#1712): a strand already on master (the direct
                # path, an old second row) is landed, never ridden again
                if landed_merge(db, root, repo, row):
                    _set_requests(db, [row["id"]], "landed", clock())
                    continue
                state = request_state(root, row["strand"], row["wave"] or wave, base)
                file_request(db, repo, row["strand"], state, clock())
                if state[2] == "waiting":
                    # its wave and head as read now (fix round 1, I3)
                    members.append(dict(row, wave=state[0], head=state[1]))
            if not members:
                # a request filed while this train still held the lease
                # started none: look once more after letting go
                store.lease_release(db, train_resource(repo), me)
                if not request_queue(db, repo, ("waiting",)) \
                        or not take_train(db, repo, me, clock()):
                    if not n:
                        out_.write("TRAIN empty\n")
                    return rc
                continue
            n += 1
            ids = [r["id"] for r in members]
            names = [r["strand"] for r in members]
            _set_requests(db, ids, "riding", clock())
            out_.write("TRAIN %d %s\n" % (n, ",".join(names)))
            out_.flush()
            seq = db.execute("SELECT COALESCE(MAX(seq), 0) FROM journal").fetchone()[0]
            got = merge(names, repo=repo, start=root,
                        wave={r["strand"]: r["wave"] or wave for r in members},
                        host=host, close=close, db=db, out_=out_, err=err, clock=clock,
                        train=True, wait=wait)
            if got == QUEUED_EXIT:
                _set_requests(db, ids, "waiting", clock())
                return QUEUED_EXIT
            refused = _refusals_since(db, seq)
            # Auftrag 3: the culprit goes back to its requester with the
            # reason, the red station and the gate log. Fix round 1, I3: a
            # member landed only with its merge commit on master; one that
            # has neither a commit nor a refusal goes back too.
            landed, back = [], {}
            for r in members:
                if landed_merge(db, root, repo, r):
                    landed.append(r["id"])
                elif r["strand"] in refused:
                    back[r["id"]] = refused[r["strand"]]
                else:
                    back[r["id"]] = ("not_landed", "train %d ended (exit %s) without a merge "
                                     "commit of %s on master" % (n, got, r["strand"]))
            _set_requests(db, list(back), "returned", clock(), back)
            _set_requests(db, landed, "landed", clock())
            if got != 0 or back:
                rc = REFUSE_EXIT
    finally:
        store.lease_release(db, train_resource(repo), me)
        if own_db:
            store.close(db)


# --- D82 zug, Auftrag 4: a move no gate reads, the cut ---------------------------------

# How many times a train follows master's plans-only moves before the
# fast-forward decides (`master_moved` as today): a move between the last
# look and the ref update is caught there.
FOLLOW_ROUNDS = 5


def no_gate_reads(path, wave=None):
    """The allowlist of a master move a train follows (`turnaround.offending`
    with its reader rules on top): plans and reports under `plans/` -- the
    corridor fixtures, `plans/adr/` and every path a test or script names
    fail the reader rules, fail closed."""
    parts = path.split("/")
    return (len(parts) >= 2 and parts[0] == "plans"
            and not any(c in ("", ".", "..") for c in parts))


def plans_only_move(root, base, now):
    """`(paths, bad)` of master's move `base..now`: `bad` (`{path: why}`)
    names every path some gate reads; empty `bad` = the move is plans-only."""
    try:
        paths = turnaround.changed(root, base, now)
    except ValueError as exc:
        return [], {"?": str(exc)}
    return paths, turnaround.offending(paths, root, allow=no_gate_reads)


def rebase_candidate(cand, base, now, head, paths):
    """Set the candidate's commits `base..head` (first parent: the members'
    merge commits, the goldens, a cut) on `now`: each again with its own tree
    plus master's move of `paths`, its other parents, author and message.
    Returns `{old: new}`. A path the candidate writes as well is no plans-only
    follow: Refused `master_moved`."""
    try:
        both = sorted(set(turnaround.changed(cand, base, head)) & set(paths))
    except ValueError as exc:
        raise Refused("master_moved", "master moved %s..%s: %s" % (base[:9], now[:9], exc))
    if both:
        raise Refused("master_moved", "master moved %s..%s on paths the train writes too: %s"
                      % (base[:9], now[:9], ", ".join(both[:5])))
    revs = out(cand, "rev-list", "--first-parent", "--reverse", "%s..%s" % (base, head)).split()
    moved = {}
    for p in paths:
        entry = out(cand, "ls-tree", now, "--", p)
        moved[p] = entry.split("\t", 1)[0].split() if entry else None
    tmp = tempfile.mkdtemp(prefix="train-rebase-")
    env = dict(os.environ, GIT_INDEX_FILE=os.path.join(tmp, "index"))
    mapped = {base: now}
    try:
        for rev in revs:
            git(cand, "read-tree", rev, check=True, env=env)
            for p, entry in moved.items():
                if entry:
                    git(cand, "update-index", "--add", "--cacheinfo",
                        "%s,%s,%s" % (entry[0], entry[2], p), check=True, env=env)
                else:
                    git(cand, "update-index", "--force-remove", "--", p, check=True, env=env)
            tree = git(cand, "write-tree", check=True, env=env).stdout.strip()
            parents = out(cand, "rev-list", "--parents", "-n", "1", rev).split()[1:]
            who = out(cand, "log", "-1", "--format=%an%x00%ae%x00%aI", rev).split("\0")
            msg = os.path.join(tmp, "msg")
            with open(msg, "w", encoding="utf-8") as fh:
                fh.write(git(cand, "log", "-1", "--format=%B", rev).stdout)
            argv = ["commit-tree", tree]
            for par in parents:
                argv += ["-p", mapped.get(par, par)]
            cenv = dict(os.environ, GIT_AUTHOR_NAME=who[0], GIT_AUTHOR_EMAIL=who[1],
                        GIT_AUTHOR_DATE=who[2]) if len(who) == 3 else None
            mapped[rev] = git(cand, *(argv + ["-F", msg]), check=True, env=cenv).stdout.strip()
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    return mapped


def follow_master(ctx, cand, base, head, per):
    """Before the ref update of a train: has master moved since `base` only
    with paths no gate reads (`plans_only_move`), the candidate is set on the
    new master (`rebase_candidate`) and the verdict stays -- the gated code
    tree is the landed one. `per` (member -> merge commit, ...) follows in
    place; returns `(head, base)`. Any other move: Refused `master_moved`."""
    root = ctx["root"]
    for _ in range(FOLLOW_ROUNDS):
        now = out(root, "rev-parse", "master")
        if not now or now == base:
            break
        paths, bad = plans_only_move(root, base, now)
        if bad:
            raise Refused("master_moved", "master moved %s..%s under the lease with paths a "
                          "gate reads: %s" % (base[:9], now[:9], turnaround.describe(bad)))
        mapped = rebase_candidate(cand, base, now, head, paths)
        for name, row in list(per.items()):
            per[name] = (mapped.get(row[0], row[0]),) + tuple(row[1:])
        ctx["err"].write("merge: master moved %s..%s with paths no gate reads (%s) -- the "
                         "candidate is set on %s, the verdict stays\n" % (
                             base[:9], now[:9], ", ".join(paths[:5]), now[:9]))
        got = ctx.setdefault("rebased", {"from": base, "paths": []})
        got["onto"] = now
        got["paths"] = sorted(set(got["paths"]) | set(paths))
        base, head = now, mapped.get(head, head)
    return head, base


def cut_open(root):
    """The version x.y.z of an open release cut, else None: master's workspace
    version has its released `## [x.y.z]` section (`merge --release`) and no
    tag `vx.y.z` yet (`release.sh publish` tags it, after its fast-forward
    of master). Between the two a train waits (D82 zug, Auftrag 4)."""
    cargo = git(root, "show", "master:Cargo.toml")
    ws = versions.workspace_version(cargo.stdout) if cargo.returncode == 0 else None
    if not ws:
        return None
    log = git(root, "show", "master:%s" % CHANGELOG)
    if log.returncode != 0 or ws not in (_released(log.stdout) or {}):
        return None
    if git(root, "rev-parse", "-q", "--verify", "refs/tags/v%s" % ws).returncode == 0:
        return None
    return ws


def cut_poll_s():
    """Seconds between two looks of a train waiting through a cut
    (`MECLAW_TRAIN_CUT_POLL_SECS`, default 60)."""
    try:
        return max(1, int(os.environ.get("MECLAW_TRAIN_CUT_POLL_SECS", "60")))
    except ValueError:
        return 60


def spawn_train(repo="meclaw", wave=None, start=None, db_path=None):
    """Start `merge --train --wait` in the background (its own session) and
    return its log path: the requester returns at once, the train rides and
    waits for a held tree instead of exit 3."""
    stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    log = os.path.join(state_dir(), "merge", "train-%s-%s.log" % (stamp, uuid.uuid4().hex[:6]))
    os.makedirs(os.path.dirname(log), exist_ok=True)
    script = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                          "pipeline.py")
    argv = [sys.executable, script, "merge", "--train", "--wait", "--repo", repo]
    argv += ["--wave", wave] if wave else []
    argv += ["--db", db_path] if db_path else []
    with open(log, "ab") as fh:
        subprocess.Popen(argv, cwd=start or os.getcwd(), stdin=subprocess.DEVNULL, stdout=fh,
                         stderr=subprocess.STDOUT, start_new_session=True)
    return log


def self_start():
    """The CLI's starter of a request (`spawn_train`), or None when
    `MECLAW_TRAIN_SELF_START=0` (the kit's tests)."""
    return None if os.environ.get("MECLAW_TRAIN_SELF_START", "1") == "0" else spawn_train


def _event(db, name, mid, strand, base, **extra):
    data = {"merge": mid, "strand": strand, "base": base}
    data.update({k: v for k, v in extra.items() if v is not None})
    events.emit(db, name, "status", data)


def _events(db, name, rows, base):
    """`_event` for each `(mid, strand)` of `rows` in one write transaction: a
    caller that repeats after a locked store (`schedule.while_locked`, whose
    `fn` must be safe to repeat) finds all of them written or none -- one
    transaction per event journaled the first member twice when the second
    found the store locked (re-check stack fr m2)."""
    with store.tx(db):
        for mid, strand in rows:
            _event(db, name, mid, strand, base)


# --- the candidate ----------------------------------------------------------------------

def candidate_path(label):
    return os.path.join(state_dir(), "merge", label)


def open_candidate(root, base, label):
    path = candidate_path(label)
    if os.path.exists(path):
        git(root, "worktree", "remove", "--force", path)
        if os.path.exists(path):
            shutil.rmtree(path)
    git(root, "worktree", "prune")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    git(root, "worktree", "add", "--detach", path, base, check=True)
    return path


def close_candidate(root, path):
    git(root, "worktree", "remove", "--force", path)
    if os.path.exists(path):
        shutil.rmtree(path, ignore_errors=True)
    git(root, "worktree", "prune")


def merge_into(cand, refs):
    """`git merge --no-ff --no-commit` of `refs`; the corpus is regenerated, never merged,
    a conflict under `## [Unreleased]` of CHANGELOG.md is resolved by `changelog_union`
    (OR-TM-7; any number of refs, across a release cut of master, D82 #1684), and every
    released `## [x.y.z]` stays master's (`keep_released`, OR-TM-12). Returns the
    resolution line, or None."""
    res = git(cand, "merge", "--no-ff", "--no-commit", *refs)
    if res.returncode == 0:
        return keep_released(cand)
    if len(refs) > 1:
        return _batch_union(cand, refs, res)
    conflicts = out(cand, "diff", "--name-only", "--diff-filter=U").split()
    union = None
    if conflicts and CHANGELOG in conflicts:
        union = _union_or_abort(cand, _stage(cand, 2, CHANGELOG),
                                [(_stage(cand, 1, CHANGELOG), _stage(cand, 3, CHANGELOG))])
    if (conflicts and all(c in CORPUS or c == CHANGELOG for c in conflicts)
            and (union or CHANGELOG not in conflicts)):
        for c in conflicts:
            if c == CHANGELOG:
                with open(os.path.join(cand, c), "w", encoding="utf-8") as fh:
                    fh.write(union[0])
            else:
                git(cand, "checkout", "--ours", "--", c, check=True)
            git(cand, "add", "--", c, check=True)
        moved = keep_released(cand)
        return "; ".join(x for x in ((union or (None, None))[1], moved) if x) or None
    git(cand, "merge", "--abort")
    raise Refused("merge_conflict",
                  "conflict in %s" % (", ".join(conflicts) or res.stderr.strip()[:200]))


def _union_or_abort(cand, ours, members):
    """`changelog_union`; its refusal aborts the merge in `cand` first."""
    try:
        return changelog_union(ours, members)
    except Refused:
        git(cand, "merge", "--abort")
        git(cand, "reset", "-q", "--hard", "HEAD")
        raise


def _batch_union(cand, refs, failed):
    """The octopus of `refs` failed (it leaves no stages and takes no merge driver).
    Merge once more with each ref's CHANGELOG.md set to master's, so git merges
    every other file as the batch would; then the merge of the real refs takes that
    tree and CHANGELOG.md is `changelog_union` of master and every member (its
    text and its merge base with master). A conflict anywhere else refuses
    `batch_conflict`, as before."""
    git(cand, "merge", "--abort")
    git(cand, "reset", "-q", "--hard", "HEAD")

    def refuse(why):
        git(cand, "merge", "--abort")
        git(cand, "reset", "-q", "--hard", "HEAD")
        raise Refused("batch_conflict", "conflict in %s" % why)

    first = failed.stderr.strip()[:200]
    blob = out(cand, "rev-parse", "--verify", "-q", "HEAD:%s" % CHANGELOG)
    ours = _show(cand, "HEAD", CHANGELOG)
    if not blob or ours is None:
        refuse(first)
    members, alias = [], []
    for ref in refs:
        mb = out(cand, "merge-base", "HEAD", ref)
        members.append((_show(cand, mb, CHANGELOG) if mb else None, _show(cand, ref, CHANGELOG)))
        alias.append(_with_changelog(cand, ref, blob))
        if alias[-1] is None:
            refuse(first)
    if git(cand, "merge", "--no-ff", "--no-commit", *alias).returncode != 0:
        refuse(first)
    tree = out(cand, "write-tree")
    git(cand, "merge", "--abort")
    git(cand, "reset", "-q", "--hard", "HEAD")
    union = _union_or_abort(cand, ours, members)
    if union is None:
        refuse(CHANGELOG)
    git(cand, "merge", "--no-ff", "--no-commit", "-s", "ours", *refs, check=True)
    git(cand, "read-tree", "-u", "--reset", tree, check=True)
    with open(os.path.join(cand, CHANGELOG), "w", encoding="utf-8") as fh:
        fh.write(union[0])
    git(cand, "add", "--", CHANGELOG, check=True)
    moved = keep_released(cand)
    return "; ".join(x for x in (union[1], moved) if x)


def _show(cand, rev, rel):
    res = git(cand, "show", "%s:%s" % (rev, rel))
    return res.stdout if res.returncode == 0 else None


def _with_changelog(cand, ref, blob):
    """A dangling commit on `ref` whose CHANGELOG.md is the blob `blob`, or None."""
    index = os.path.join(out(cand, "rev-parse", "--absolute-git-dir"), "changelog-union.index")
    env = dict(os.environ, GIT_INDEX_FILE=index)
    try:
        if (git(cand, "read-tree", ref, env=env).returncode != 0
                or git(cand, "update-index", "--add", "--cacheinfo",
                       "100644,%s,%s" % (blob, CHANGELOG), env=env).returncode != 0):
            return None
        tree = git(cand, "write-tree", env=env).stdout.strip()
    finally:
        if os.path.exists(index):
            os.remove(index)
    return out(cand, "commit-tree", tree, "-p", ref, "-m", "changelog union") or None


CHANGELOG = "CHANGELOG.md"
UNRELEASED = "## [Unreleased]"


def _stage(cand, n, rel):
    """The text of `rel` at index stage `n` (1 base, 2 ours, 3 theirs), or None."""
    res = git(cand, "show", ":%d:%s" % (n, rel))
    return res.stdout if res.returncode == 0 else None


def _unreleased(text):
    """`(head, body, tail)` lines around the body of the one `## [Unreleased]`; the body
    ends at the next `## ` heading. None without exactly one such section."""
    if text is None:
        return None
    lines = text.split("\n")
    at = [i for i, line in enumerate(lines) if line.startswith(UNRELEASED)]
    if len(at) != 1:
        return None
    end = next((i for i in range(at[0] + 1, len(lines)) if lines[i].startswith("## ")),
               len(lines))
    return lines[:at[0] + 1], lines[at[0] + 1:end], lines[end:]


def _trim(lines):
    lines = list(lines)
    while lines and not lines[0].strip():
        lines.pop(0)
    while lines and not lines[-1].strip():
        lines.pop()
    return lines


def _parse(body):
    """`_sections` without the write-back check."""
    pre, secs, seen = [], [], {}
    for line in body:
        if line.startswith("### "):
            seen[line] = seen.get(line, -1) + 1
            secs.append(((line, seen[line]), []))
        else:
            (secs[-1][1] if secs else pre).append(line)
    return (_trim(pre), [(key, _trim(lines)) for key, lines in secs])


def _sections(body):
    """`(preamble, [((heading, n), lines)])` of an `[Unreleased]` body (`### `
    headings; `#### ` stays content): a section is keyed by its heading and the
    heading's occurrence index `n`, so a heading twice keeps both sections apart
    (OR-V2.v2-r3-unreldup.1). None for a body this form would not write back byte
    for byte -- the union never reformats what it keeps."""
    doc = _parse(body)
    return doc if _body(doc) == body else None


def _body(doc):
    pre, secs = doc
    body = [""] + (pre + [""] if pre else [])
    for (heading, _), lines in secs:
        body += [heading, ""] + lines + [""]
    return body


def _gaps(base, side):
    """What `side` adds before each line of `base` and after its last
    (`len(base) + 1` lists), or None when `side` changes or drops a base line."""
    gaps, k = [[] for _ in range(len(base) + 1)], 0
    for line in side:
        if k < len(base) and line == base[k]:
            k += 1
        else:
            gaps[k].append(line)
    return gaps if k == len(base) else None


def _join(base, ours, theirs):
    """`base` with each gap's additions, master's first, then the strand's (an
    identical addition once); `(lines, ours_added, theirs_added)`, or None when a
    side is not purely additive."""
    og, tg = _gaps(base, ours), _gaps(base, theirs)
    if og is None or tg is None:
        return None
    lines = []
    for k in range(len(base) + 1):
        lines += og[k] + (tg[k] if tg[k] != og[k] else [])
        lines += base[k:k + 1]
    return lines, sum(og, []), sum(tg, [])


def _entries(lines):
    return sum(1 for line in lines if line.startswith(("- ", "* ")))


def changelog_union(ours, members):
    """`(text, line)` of CHANGELOG.md: master's text `ours` with the additions of every
    member under `## [Unreleased]` (OR-TM-7, K15: a list conflict cost a full strand
    re-gate; D82 #1684: any number of members, W2 batch_conflict), or None.
    `members` is a list of `(base, text)`: a member's CHANGELOG.md and the one it
    branched from; they fold into master one after the other, in order (`_fold`).
    Has master cut a release since a member's base (OR-W3-29: 0.90.3 cut, every
    waiting strand pulled master and gated again), the member's entries follow
    into the new `[Unreleased]` and the released section stays as master has it;
    a member that changes or drops a line master released refuses
    `released_changed`, naming the version and the line. `line` names the
    file, a cut, and the entries each side added."""
    text, master, added, cuts = ours, None, [], []
    for base, theirs in members:
        step = _fold(base, text, theirs)
        if step is None:
            return None
        text, ours_added, theirs_added, cut = step
        master = ours_added if master is None else master
        added.append(theirs_added)
        cuts += [v for v in cut if v not in cuts]
    strands = ("strand +%d" % added[0] if len(added) == 1
               else "strands %s" % ", ".join("+%d" % n for n in added))
    if cuts:
        return text, "%s [Unreleased]: master cut [%s], %s entries follow into the new [Unreleased]" % (
            CHANGELOG, "], [".join(cuts), strands)
    return text, "%s [Unreleased]: %s kept, master +%d, %s entries" % (
        CHANGELOG, "both sides" if len(added) == 1 else "all sides", master or 0, strands)


def _fold(base, ours, theirs):
    """One member into `ours`: `(text, ours_added, theirs_added, cut)` -- entry
    counts and the versions master released since `base` --, or None. Without a
    cut every line of the base body stays where it is, both sides' additions
    around it (master first); outside that body at most one side changes. Across
    a cut `_follow` takes the member's additions."""
    parts = [_unreleased(t) for t in (base, ours, theirs)]
    if None in parts:
        return None
    rel = _released(base), _released(ours)
    if None in rel:
        return None
    cut = [v for v in rel[1] if v not in rel[0]]
    if cut:
        return _follow(base, ours, theirs, parts, cut)
    (bh, bb, bt), (oh, ob, ot), (th, tb, tt) = parts
    outside = [(bh, bt), (oh, ot), (th, tt)]
    if outside[1] != outside[0] and outside[2] != outside[0] and outside[1] != outside[2]:
        return None
    head, tail = outside[1] if outside[2] == outside[0] else outside[2]
    docs = [_sections(b) for b in (bb, ob, tb)]
    if None in docs:
        return None
    (bp, bs), (op, os_), (tp, ts) = docs
    known = dict(bs)
    keys = _join([k for k, _ in bs], [k for k, _ in os_], [k for k, _ in ts])
    pre = _join(bp, op, tp)
    if keys is None or pre is None:
        return None
    ours_d, theirs_d = dict(os_), dict(ts)
    secs, added = [], [pre[1], pre[2]]
    for k in dict.fromkeys(keys[0]):
        joined = _join(known.get(k, []), ours_d.get(k, known.get(k, [])),
                       theirs_d.get(k, known.get(k, [])))
        if joined is None:
            return None
        secs.append((k, joined[0]))
        added[0], added[1] = added[0] + joined[1], added[1] + joined[2]
    text = "\n".join(head + _body((pre[0], secs)) + tail)
    return text, _entries(added[0]), _entries(added[1]), []


def _follow(base, ours, theirs, parts, cut):
    """A member from before master's cut of `cut`: master's text, its pure additions
    to the base body taken into master's `[Unreleased]` (`_take`). A base line
    the member changes or drops, now released by master, refuses
    `released_changed` by name; so does a member's change of a released section
    of its base. Any other change outside the body: None."""
    (bh, bb, bt), (oh, ob, ot), (th, tb, tt) = parts
    if (th, tt) != (bh, bt):
        mine, yours = _released(base), _released(theirs)
        for version, lines in (mine or {}).items():
            if yours is not None and yours.get(version) != lines:
                raise Refused(RELEASED_CHANGED, _changed_line(
                    version, lines, yours.get(version, [])))
        return None
    docs = [_sections(b) for b in (bb, ob, tb)]
    if None in docs:
        return None
    (bp, bs), into, (tp, ts) = docs
    known, moved = dict(bs), []
    for key, b_lines, t_lines in [(None, bp, tp)] + [
            (k, known.get(k, []), lines) for k, lines in ts]:
        gaps = _gaps(b_lines, t_lines)
        if gaps is None:
            released = _released(ours)
            line = _first_dropped(b_lines, t_lines)
            version = next((v for v in cut if line in released[v]), cut[0])
            raise Refused(RELEASED_CHANGED, "%s [%s] has `%s` released; the strand changes it, "
                          "a merge moves only its additions to [Unreleased]"
                          % (CHANGELOG, version, line))
        moved.append((key, sum(gaps, [])))
    dropped = [k for k, _ in bs if k not in dict(ts)]
    if dropped:
        raise Refused(RELEASED_CHANGED, "%s [%s] has `%s` released; the strand drops it"
                      % (CHANGELOG, cut[0], dropped[0][0]))
    moved = [(k, lines) for k, lines in moved if lines]
    text = "\n".join(oh + _body(_take(into, moved)) + ot)
    return text, _entries(ob), _entries(sum((x for _, x in moved), [])), cut


def _first_dropped(base, side):
    """The first line of `base` that `side` does not keep in order."""
    k = 0
    for line in side:
        if k < len(base) and line == base[k]:
            k += 1
    return base[k] if k < len(base) else ""


def _changed_line(version, master, cand):
    """The refusal text of a released section `[version]` the strand changed: the
    first line of master's section it does not keep."""
    line = _first_dropped(master, cand) or next(
        (a for a, b in zip(master, cand) if a != b), master[0] if master else "")
    return ("%s [%s] differs from master at `%s`; a merge moves only pure additions of a "
            "released section to [Unreleased]" % (CHANGELOG, version, line))


def _take(doc, moved):
    """`doc` (`_sections` of an `[Unreleased]` body) with `moved` -- `[(key, lines)]`,
    key None for the lines above the first `### ` -- taken in: into the section of
    the same heading and occurrence, a new one at the end, an entry it carries
    already once."""
    pre, secs = list(doc[0]), [(h, list(lines)) for h, lines in doc[1]]
    for heading, lines in moved:
        into = pre if heading is None else next((x for h, x in secs if h == heading), None)
        if into is None:
            into = []
            secs.append((heading, into))
        into += [line for line in lines if not line.strip() or line not in into]
    return pre, secs


RELEASED_CHANGED = "released_changed"


def _chunks(lines):
    """The lines before the first `## ` heading, then one list per `## ` section."""
    chunks = [[]]
    for line in lines:
        if line.startswith("## "):
            chunks.append([])
        chunks[-1].append(line)
    return chunks


def _released_key(chunk):
    """The version of a released `## [x.y.z]` section, else None."""
    if not chunk or not chunk[0].startswith("## [") or chunk[0].startswith(UNRELEASED):
        return None
    end = chunk[0].find("]")
    return chunk[0][4:end] if end > 4 else None


def _released(text):
    """`{version: lines}` of every released section, or None for a version twice."""
    secs = {}
    for chunk in _chunks(text.split("\n"))[1:]:
        key = _released_key(chunk)
        if key is not None:
            if key in secs:
                return None
            secs[key] = chunk
    return secs


def _added(master, cand):
    """`[(key, lines)]` a released section `cand` adds to `master` (`key` a
    `_sections` key -- heading and occurrence --, None for the lines above its
    first `### `), or None for any other change: a changed heading line, a
    changed or dropped line or `### ` heading, a form `_sections` would not write
    back byte for byte."""
    if master[0] != cand[0]:
        return None
    docs = _sections(master[1:]), _sections(cand[1:])
    if None in docs:
        return None
    (mp, ms), (cp, cs) = docs
    heads, pre = _gaps([h for h, _ in ms], [h for h, _ in cs]), _gaps(mp, cp)
    if heads is None or pre is None:
        return None
    known, added = dict(ms), [(None, sum(pre, []))]
    for heading, lines in cs:
        gaps = _gaps(known.get(heading, []), lines)
        if gaps is None:
            return None
        added.append((heading, sum(gaps, [])))
    return [(h, lines) for h, lines in added if lines]


def keep_released(cand):
    """OR-TM-12 (K17, H4 merge c3f784b25): after the git merge, before the commit,
    every released `## [x.y.z]` of CHANGELOG.md is byte for byte master's (`HEAD`).
    A strand branched before a release cut merges without a conflict, and git sets
    its `[Unreleased]` lines into the released section that heading became: pure
    additions there move under `## [Unreleased]` (master first, into the section
    of the same heading and occurrence -- `_sections`, as the union keys them --,
    a new one at the end, an identical entry once) and the section is master's
    again; the resolution line, or None when nothing moved. Any other change of a
    released section of master (changed, dropped, a heading line, a form the
    resolver would not write back) refuses `released_changed`, the merge aborted;
    so does an `[Unreleased]` that cannot take the additions (none, twice, a form
    the merge would not write back), the refusal naming it with its line. A
    released section master does not have is the strand's own release cut."""
    head = git(cand, "show", "HEAD:%s" % CHANGELOG)
    if head.returncode != 0:
        return None
    master, path = head.stdout, os.path.join(cand, CHANGELOG)
    try:
        with open(path, encoding="utf-8") as fh:
            text = fh.read()
    except FileNotFoundError:
        text = None
    if text == master:
        return None
    ours = _released(master)
    theirs = _released(text) if text is not None else None
    if ours is not None and theirs is not None and all(
            theirs.get(v) == lines for v, lines in ours.items()):
        return None

    def refuse(what, why=None, line=None):
        git(cand, "merge", "--abort")
        raise Refused(RELEASED_CHANGED, line if line is not None else
                      "%s %s differs from master; a merge moves only pure "
                      "additions of a released section to [Unreleased]" % (CHANGELOG, what)
                      if why is None else "%s %s: the strand's additions cannot move, %s"
                      % (CHANGELOG, what, why))

    if ours is None or theirs is None:
        refuse("(gone)" if text is None else "(a released version twice)")
    moved, versions_ = [], []
    for version, lines in ours.items():
        if theirs.get(version) == lines:
            continue
        added = _added(lines, theirs[version]) if version in theirs else None
        if added is None:
            refuse("[%s]" % version, line=_changed_line(version, lines, theirs.get(version, [])))
        moved += added
        versions_.append(version)
    chunks = _chunks(text.split("\n"))
    at = [i for i, c in enumerate(chunks) if c[0:1] and c[0].startswith(UNRELEASED)]
    doc = _sections(chunks[at[0]][1:]) if len(at) == 1 else None
    if doc is None:
        refuse("[%s]" % "], [".join(versions_), _no_target(chunks, at))
    chunks[at[0]] = chunks[at[0]][:1] + _body(_take(doc, moved))
    chunks = [ours[_released_key(c)] if _released_key(c) in versions_ else c for c in chunks]
    with open(path, "w", encoding="utf-8") as fh:
        fh.write("\n".join(sum(chunks, [])))
    git(cand, "add", "--", CHANGELOG, check=True)
    return "%s [%s]: strand +%d entries moved to [Unreleased]" % (
        CHANGELOG, "], [".join(versions_), _entries(sum((x for _, x in moved), [])))


def _no_target(chunks, at):
    """Why the `## [Unreleased]` of `chunks` (at the chunk indexes `at`) takes no
    moved line: none, twice (each heading's line), or the first line of its body
    the `_sections` form would not write back."""
    starts = [sum(len(c) for c in chunks[:i]) + 1 for i in at]
    if not at:
        return "no [Unreleased] to take them"
    if len(at) > 1:
        return "[Unreleased] twice (%s:%s)" % (CHANGELOG, ", :".join(map(str, starts)))
    body = chunks[at[0]][1:]
    back = _body(_parse(body))
    n = next((k for k, (a, b) in enumerate(zip(body, back)) if a != b),
             min(len(body), len(back)))
    return "[Unreleased] at %s:%d (`%s`) is a form the merge would not write back byte for byte" % (
        CHANGELOG, starts[0] + 1 + n, body[n] if n < len(body) else "")


def regenerate_corpus(cand):
    """Rewrite the corpus when its sources moved; returns the paths it changed."""
    tool = os.path.join(cand, CORPUS_TOOL)
    if os.environ.get("MECLAW_MERGE_CORPUS") == "skip" or not os.path.isfile(tool):
        return []
    check = subprocess.run([sys.executable, tool, "--check"], cwd=cand, capture_output=True)
    if check.returncode == 0:
        return []
    regen = subprocess.run([sys.executable, tool], cwd=cand, capture_output=True, text=True)
    if regen.returncode != 0:
        raise Refused("corpus_failed", "%s exit %d: %s" % (
            CORPUS_TOOL, regen.returncode, regen.stderr.strip()[-300:]))
    again = subprocess.run([sys.executable, tool, "--check"], cwd=cand, capture_output=True,
                           text=True)
    if again.returncode != 0:
        raise Refused("corpus_failed", "%s --check still fails after the regeneration: %s"
                      % (CORPUS_TOOL, (again.stdout + again.stderr).strip()[-300:]))
    return [p for p in out(cand, "diff", "--name-only").split() if p in CORPUS]


# --- the goldens that follow the cascade (V2-A17) ---------------------------------------
#
# A committed golden that HASHES template trees cannot follow the cascade: the
# cascade raises pin strings, never a hash of the file that holds them. On
# 15.10. the merge point raised `collector@5.1.1 -> 5.1.2` in
# `templates/{talky,cogny}/collector/config.json` and the candidate gate went
# RED in the two gh277 byte-identity tests; no strand can write those goldens
# right beforehand (rule 6: numbers only at the merge point). So the merge
# point runs the goldens' own generator on the candidate whenever its own
# writes touched a golden's closure, and the rewritten goldens go into the
# merge commit before the gate compares byte for byte.
#
# One row per golden directory: the generator (a nextest filterset of the
# `#[ignore]`d writer and the nextest words it needs -- one package built,
# ignored tests only) and the switch it refuses to run without. The closure
# is read from the tree, never listed here: every `<name><suffix>` in `dir`
# names `templates/<name>`, plus every template a JSON pin under a closure
# directory names, transitively (talky -> collector, curator, dispatcher, ...).
GOLDENS = (
    {"dir": "plans/composition-reference/golden", "suffix": ".manifest",
     "switch": "GH277_WRITE_GOLDEN",
     "filter": "test(/(^|::)write_golden_manifests$/)",
     "args": ["-p", "meclaw-colony", "--run-ignored", "only"]},
)

_JSON_PIN = re.compile(r'"([a-z][a-z0-9-]*)@[0-9]+\.[0-9]+\.[0-9]+"')


def golden_closure(tree, spec):
    """`["templates/<dir>/", ...]`: the template trees the goldens of `spec` stage."""
    gdir = os.path.join(tree, spec["dir"])
    try:
        names = sorted(n[:-len(spec["suffix"])] for n in os.listdir(gdir)
                       if n.endswith(spec["suffix"]))
    except OSError:
        return []
    by_name = {n: d for d, n in versions.template_dirs(tree).items()}
    seen, todo = set(), [by_name[n] for n in names if n in by_name]
    while todo:
        d = todo.pop()
        if d in seen:
            continue
        seen.add(d)
        for dirpath, _dirs, files in os.walk(os.path.join(tree, "templates", d)):
            for fn in files:
                if not fn.endswith(".json"):
                    continue
                try:
                    with open(os.path.join(dirpath, fn), encoding="utf-8") as fh:
                        text = fh.read()
                except (OSError, UnicodeDecodeError):
                    continue
                todo += [by_name[m] for m in _JSON_PIN.findall(text) if m in by_name]
    return sorted("templates/%s/" % d for d in seen)


def golden_hits(tree, paths):
    """`[(spec, [path, ...])]`: the goldens whose closure a path of `paths` lies in."""
    hits = []
    for spec in GOLDENS:
        closure = golden_closure(tree, spec)
        inside = sorted(p for p in paths if any(p.startswith(c) for c in closure))
        if inside:
            hits.append((spec, inside))
    return hits


def golden_argv(tree, ctx, spec):
    """The generator run: the lane test of the candidate, as the gate would run
    it (`pipeline.py test`, the gate's holder and host), the ignored writer
    only; or `MECLAW_MERGE_GOLDEN_CMD` (words {tree} {holder} {host} {filter}
    {switch})."""
    custom = os.environ.get("MECLAW_MERGE_GOLDEN_CMD")
    if custom:
        return [w.format(tree=tree, holder=ctx.get("holder") or "", host=ctx.get("host") or "",
                         filter=spec["filter"], switch=spec["switch"])
                for w in shlex.split(custom)]
    # the kit's one Python (lane.PYTHON, `-I`): the narrow point refuses any other
    argv = python_argv(os.path.join(tree, "scripts", "pipeline.py"), "test")
    if ctx.get("holder"):
        argv += ["--strand", ctx["holder"]]
    if ctx.get("host"):
        argv += ["--host", ctx["host"]]
    return argv + [spec["filter"]] + list(spec.get("args") or [])


def golden_speaker(db, ctx):
    """The lease the generator runs under: the gate holder, for a batch
    `<wave>/S1+S2` the member lease it speaks for -- the one the merge gate's
    admission resolves too (schedule `_batch_speaker`, re-check RC-GK2 I2)."""
    holder = ctx.get("holder") or ""
    if db is None or not holder or not schedule._armed(db):
        return holder
    return schedule.lease_speaker(db, holder, ctx.get("host") or "")


def golden_lane(db, ctx):
    """The lane lease the generator runs under (#1199 V2-A17 follow-up, live
    merge G-a 12:15): `pipeline.py test` binds to a held lease of the gate
    holder, and the merge holds none -- its gate gets its lane from the
    admission. So the merge point leases one for the generator from the same
    armed pool (`--host`, else a lane the pool leaves it), never past the token
    (no MECLAW_STRAND_TOKEN_SKIP). At a full pool it waits for its place, as
    the merge gate behind it waits for its admission
    (`schedule.lease_take_waiting`, a place of class merge; W3 kit find
    OR-W3-150, d82 lease): `queue=False` refused the merge (golden_failed)
    there. A wait that ends without a lane still refuses it. Returns the holder to give back after the merge
    gate (`golden_give_back`); None when the holder -- or the member a batch
    speaks for (`golden_speaker`) -- already holds its lane (the strand's own
    lease stays its own) or the pool is not armed (the generator's own check
    speaks)."""
    holder = ctx.get("holder") or ""
    if db is None or not holder or not schedule._armed(db) \
            or schedule.lease_lane(db, golden_speaker(db, ctx)).lane:
        return None
    # pid: the merge process uses the lease from the generator through the
    # merge gate -- its life is the lease's; no `tree`: the candidate tree is
    # the merge's own and goes away, a lane tree it is not (re-check RC-GK2 M2).
    res = schedule.lease_take_waiting(db, holder, lane=ctx.get("host") or None,
                                      pid=os.getpid())
    if res.code != 0:
        raise Refused("golden_failed", "no lane for the generator (not judged): %s"
                      % (res.err or res.out).strip())
    return holder


def golden_give_back(db, ctx, err):
    """Give the generator's lease (`ctx["golden_lease"]`) back, once: after the
    merge gate, or in any exit before it."""
    taken = ctx.pop("golden_lease", None)
    if not taken:
        return
    res = schedule.lease_release(db, taken)
    if res.code != 0:
        err.write("merge: the generator's lease of %s stays: %s\n"
                  % (taken, (res.err or res.out).strip()))


def follow_goldens(cand, ctx, hits, err, db=None):
    """Run the generator of each hit golden in `cand` and amend the candidate
    commit with what it rewrote. Returns `(sha, [path, ...])`; a generator that
    fails refuses the merge (`golden_failed`) -- fail closed, never a guess.
    The generator runs on the lane `golden_lane` leases. The lease stays with
    the holder through the merge gate (`ctx["golden_lease"]`, given back by
    `golden_give_back` after it): given back here, a strand that queued while
    the generator ran got the lane offered and the merge gate, which takes no
    queue place, ended without one (re-check RC-GK2 I1). A failing step gives
    it back at once."""
    ctx["golden_lease"] = golden_lane(db, ctx)
    try:
        written = _run_generators(cand, dict(ctx, holder=golden_speaker(db, ctx)), hits, err)
        if written:
            git(cand, "add", "--", *written, check=True)
            body = out(cand, "log", "-1", "--format=%B").rstrip("\n")
            msg = "%s\nGoldens: %s rewritten after the cascade (%s)\n" % (
                body, ", ".join(written), ", ".join(spec["switch"] for spec, _ in hits))
            # The secret guard (pre-commit hook) runs on the amended commit too.
            git(cand, "commit", "-q", "--amend", "-m", msg, check=True)
            err.write("merge: goldens rewritten after the cascade: %s\n" % ", ".join(written))
            err.flush()
    except BaseException:
        golden_give_back(db, ctx, err)
        raise
    return out(cand, "rev-parse", "HEAD"), written


def _run_generators(cand, ctx, hits, err):
    """The generator of each hit golden, in `cand`, with its own switch only;
    returns the paths it changed under the golden directory."""
    written = []
    for spec, inside in hits:
        err.write("merge: the cascade moved %d file(s) in the closure of %s/ (%s) -- running "
                  "its generator (%s=1)\n" % (len(inside), spec["dir"], ", ".join(inside[:4])
                                              + (", ..." if len(inside) > 4 else ""),
                                              spec["switch"]))
        err.flush()
        env = {k: v for k, v in os.environ.items() if k not in GOLDEN_SWITCHES}
        env[spec["switch"]] = "1"
        proc = subprocess.run(golden_argv(cand, ctx, spec), cwd=cand, env=env,
                              capture_output=True, text=True)
        if proc.returncode != 0:
            raise Refused("golden_failed", "the generator of %s/ (%s=1) exit %d: %s" % (
                spec["dir"], spec["switch"], proc.returncode,
                (proc.stdout + proc.stderr).strip()[-400:]))
        changed = [l[3:] for l in git(cand, "status", "--porcelain", "--untracked-files=all",
                                      "--", spec["dir"]).stdout.splitlines() if len(l) > 3]
        written += sorted(changed)
    return written


def clean_roadmap(cand, issues):
    """`ROADMAP.md` § Now without the lines that name a closed issue (PREAMBLE § 5)."""
    path = os.path.join(cand, "ROADMAP.md")
    if not issues or not os.path.isfile(path):
        return False
    with open(path, encoding="utf-8") as fh:
        lines = fh.read().split("\n")
    keep, now, changed = [], False, False
    rx = re.compile(r"#(%s)\b" % "|".join(re.escape(i) for i in issues))
    for line in lines:
        if line.startswith("## "):
            now = line.strip() == "## Now"
        if now and line.lstrip().startswith(("- ", "* ")) and rx.search(line):
            changed = True
            continue
        keep.append(line)
    if changed:
        with open(path, "w", encoding="utf-8") as fh:
            fh.write("\n".join(keep))
    return changed


def message(strands, result, satellites=()):
    names = ", ".join(s.name for s in strands)
    issues = ", ".join("#%s" % i for s in strands for i in s.issues)
    title = strands[0].title if len(strands) == 1 else "batch"
    lines = ["Merge %s (%s): %s" % (names, issues, title), "",
             versions.version_line(result), versions.pins_line(result),
             versions.left_line(result)]
    if satellites:
        lines.append("Satellite pins needed: %s" % ", ".join(
            "%s %s@%s" % s for s in satellites))
    return "\n".join(lines) + "\n"


def candidate_versions(cand):
    """The `versions` module that numbers `cand`: the candidate's own.

    GH #1169 (queue RED of tb-s8, gate c58bcf1 9/11): the strand taught the
    cascade AND the pin-lock a new pin form (the escaped pin of an inlined
    script); the merge point numbered the candidate with the kit that runs the
    merge (master's cascade, blind to the form) and the merge gate judged it
    with the candidate's pin-lock -- `display@2.10.8 not provided -- raise to
    2.10.9`. The gate tests the candidate with the candidate's code, so the
    numbers come from the same code: when the candidate's
    `scripts/pipeline/versions.py` or `locks.py` differs from the running kit's,
    both load from the candidate under a private package name (stdlib-only,
    they import each other and nothing else). Otherwise the running module."""
    here = os.path.dirname(os.path.abspath(__file__))
    pkg = os.path.join(cand, "scripts", "pipeline")

    def same(fn):
        try:
            with open(os.path.join(pkg, fn), "rb") as a, open(os.path.join(here, fn), "rb") as b:
                return a.read() == b.read()
        except OSError:
            return None
    verdicts = [same(fn) for fn in ("versions.py", "locks.py")]
    if None in verdicts or all(verdicts):
        return versions
    name = "_merge_candidate_%s" % uuid.uuid4().hex
    spec = importlib.util.spec_from_file_location(
        name, os.path.join(pkg, "__init__.py"), submodule_search_locations=[pkg])
    package = importlib.util.module_from_spec(spec)
    sys.modules[name] = package
    try:
        spec.loader.exec_module(package)
        for sub in ("locks", "versions"):
            subspec = importlib.util.spec_from_file_location(
                "%s.%s" % (name, sub), os.path.join(pkg, sub + ".py"))
            mod = importlib.util.module_from_spec(subspec)
            sys.modules[subspec.name] = mod
            subspec.loader.exec_module(mod)
            setattr(package, sub, mod)
    except Exception as exc:  # noqa: BLE001 -- a broken kit refuses its own merge
        raise versions.VersionError("the candidate's versions module does not load: %s" % exc)
    return sys.modules["%s.versions" % name]


def build_candidate(root, base, strands, label, extra_kinds=None):
    """Merge, number, cascade and commit; returns `(path, sha, result, satellites)`."""
    cand = open_candidate(root, base, label)
    try:
        return (cand,) + _merge_point(root, cand, base, strands, extra_kinds)
    except BaseException:
        close_candidate(root, cand)
        raise


def build_train(root, base, strands, label):
    """D82 zug (#1684): the candidate of a train -- one merge commit per member,
    in queue order, each numbered on the one before (versions, pins, changelog
    line, roadmap of that member alone). Returns `(path, [(strand, sha, result,
    satellites)])`; a member that does not merge raises `Refused` with
    `.strand` naming it."""
    cand = open_candidate(root, base, label)
    try:
        chain, prev = [], base
        for s in strands:
            try:
                sha, result, sats = _merge_point(root, cand, prev, [s])
            except Refused as exc:
                exc.strand = s.name
                raise
            chain.append((s, sha, result, sats))
            prev = sha
        return cand, chain
    except BaseException:
        close_candidate(root, cand)
        raise


def _merge_point(root, cand, base, strands, extra_kinds=None):
    """Merge `strands` into `cand` (at `base`), number, cascade and commit;
    returns `(sha, result, satellites)`."""
    tips = [out(root, "rev-parse", s.branch) for s in strands]
    resolved = merge_into(cand, tips)
    changed = out(cand, "diff", "--name-only", "--cached", base).split()
    kinds = {}
    for s in strands:
        for name, kind in s.doc["kind"].items():
            rank = versions.KINDS.index
            if name not in kinds or rank(kind) > rank(kinds[name]):
                kinds[name] = kind
    kinds.update(extra_kinds or {})
    own = candidate_versions(cand)
    try:
        result = own.assign(cand, base, changed, kinds, repo=root,
                            before_round=regenerate_corpus,
                            history={"issues": [i for s in strands for i in s.issues]})
        repos = [p for p in os.environ.get("MECLAW_SATELLITE_REPOS", "").split(os.pathsep)
                 if p]
        moved = {n: (v["from"], v["to"]) for n, v in result["versions"].items()}
        satellites = own.satellite_pins(repos, moved)
        own.add_changelog(cand, own.changelog_line(
            result, [i for s in strands for i in s.issues]))
    except own.VersionError as exc:
        if own is versions:
            raise
        # the caller knows the running kit's class, not the candidate's
        raise versions.VersionError(str(exc)) from exc
    clean_roadmap(cand, [i for s in strands for i in s.issues])
    if resolved:
        result["resolved"] = resolved
    # V2-A17: what the merge point itself wrote (numbers, cascade, corpus,
    # changelog) -- the working tree against the merged index.
    result["merge_point"] = out(cand, "diff", "--name-only").split()
    git(cand, "add", "-u", check=True)
    # The secret guard (pre-commit hook) runs on the candidate commit too.
    git(cand, "commit", "-q", "-m", message(strands, result, satellites), check=True)
    return out(cand, "rev-parse", "HEAD"), result, satellites


# --- the gate ---------------------------------------------------------------------------

def _fake_gate(spec, ctx):
    log = os.environ.get("MECLAW_PIPELINE_FAKE_GATE_LOG")
    if log:
        with open(log, "a", encoding="utf-8") as fh:
            fh.write(json.dumps(ctx, sort_keys=True) + "\n")
    verdict = spec.upper()
    if spec.startswith("red-if:"):
        bad = set(spec[len("red-if:"):].split(","))
        verdict = "RED" if bad & set(ctx["strands"]) else "GREEN"
    if verdict not in ("GREEN", "RED", "ABORTED"):
        raise Refused("gate_unknown", "MECLAW_PIPELINE_FAKE_GATE=%s" % spec)
    return {"verdict": verdict, "line": "GATE-SUMMARY merge %s 1/1 0s %s" % (
        ctx["rev"][:7], verdict), "secs": 0.0}


# The host-file words a lane run reads from its environment (as `strand.sh
# lane_settings` exports them).
_LANE_KV = {"threads": "MECLAW_LANE_THREADS", "class": "MECLAW_LANE_CLASS",
            "slots": "MECLAW_LANE_SLOTS", "jobs": "MECLAW_LANE_JOBS",
            "watch": "MECLAW_LANE_WATCH", "sccache": "MECLAW_LANE_SCCACHE",
            "linker": "MECLAW_LANE_LINKER"}


def _lane(lane):
    """`(ssh-target, env)` of a lane in the host file, env as `strand.sh` sets it."""
    path = os.environ.get("MECLAW_LANES_FILE") or os.path.expanduser("~/.config/meclaw/lanes")
    try:
        with open(path, encoding="utf-8") as fh:
            for line in fh:
                words = line.split("#", 1)[0].split()
                if len(words) >= 2 and words[0] == lane:
                    env = {"MECLAW_LANE_NAME": lane, "MECLAW_LANE_CARGO": "1"}
                    env.update({v: "" for v in _LANE_KV.values()})
                    for w in words[2:]:
                        key, _, val = w.partition("=")
                        if key in _LANE_KV and val:
                            env[_LANE_KV[key]] = val
                        elif key == "root" and val and words[1] == "local":
                            env["MECLAW_LANE_ROOT"] = val
                    if words[1] == "local" and "MECLAW_LANE_ROOT" not in env:
                        if len(words) >= 3 and words[2].startswith("/"):
                            env["MECLAW_LANE_ROOT"] = words[2]
                    return words[1], env
    except OSError:
        pass
    raise Refused("no_lane", "lane %s is not in the host file" % lane)


def _lane_target(lane):
    return _lane(lane)[0]


# What the gate says about its lane (V2-A10): its queue line on stderr
# (`gate.py _run_lane`) and the `lock-wait` NOTE row (`executor._take_lock`).
LANE_QUEUED = re.compile(r"^gate: queued -- (.*)$")
LOCK_WAIT = re.compile(r"^GATE lock-wait \[[^\]]*\] (\d+(?:\.\d+)?)s NOTE\b")
# Re-check v2-r3-lease m2: under `merge --wait` the gate waits in the admission
# (`--wait-admission`) and says it on stderr when the wait ends (`gate.py _run_lane`).
ADMISSION_WAIT = re.compile(r"^gate: admission wait (\d+)s(?: \((.*)\))?$")


def _summary_rev(line):
    words = line.split()
    return words[2] if len(words) >= 3 else ""


MIN_REV = 12


def _full_rev(text):
    """The full rev the gate prints (`gate: rev = <sha>`), or ''."""
    revs = [l.split("=", 1)[1].strip() for l in text.splitlines()
            if l.startswith("gate: rev = ")]
    return revs[-1] if revs else ""


def _check_rev(ctx, rev, what):
    """Fail closed: a gate verdict counts only for the candidate's own commit,
    named by at least MIN_REV characters (a short prefix names many commits)."""
    if len(rev or "") < min(MIN_REV, len(ctx["rev"])) or not ctx["rev"].startswith(rev):
        raise Refused("gate_foreign_rev", "%s names rev %s, the candidate is %s" % (
            what, rev or "?", ctx["rev"][:9]))


def gate_holder(strands):
    """The lease holder the merge gate names (`--strand`): the strand's own lease
    `<wave>/<S>` -- for a batch `<wave>/S1+S2`, which speaks for its members
    (schedule `_batch_speaker`). Kit find (h), ledger 03:35: without it the gate
    in the detached merge tree had the holder "" -- refused on the strand's own
    lane, and its refusal left a waiter nobody takes. A single strand names its
    branch, the lease `strand.sh token take` takes without `--strand`; a lease
    taken with `--strand S1` from a branch `<wave>/S1-fix` is not found -- the
    gate then waits or takes its own lane (exit 3), it never takes a foreign
    lease (re-check fix5 H2: liveness only, fail-closed)."""
    first = strands[0].branch or ""
    if len(strands) == 1 and "/" in first:
        return first   # re-check fix4 H3: the lease `strand.sh token` takes is the branch
    if "/" in first:
        wave = first.split("/", 1)[0]
    else:
        wave = re.sub(r"-\d{4}-\d{2}-\d{2}$", "", os.path.basename(strands[0].wdir.rstrip("/")))
    return "%s/%s" % (wave, "+".join(s.name for s in strands))


def gate_argv(tree, ctx):
    # K13 (16.10.): `merge --wait` waits for the tree lease and so for the lane
    # of its candidate run too -- the gate queues (`--wait-admission`, a queue
    # place it comes back for); without `--wait` it takes none (kit find (h)).
    wait = ["--wait-admission"] if ctx.get("wait") else []
    custom = os.environ.get("MECLAW_MERGE_GATE_CMD")
    if custom:
        words = [w.format(tree=tree, base=ctx.get("gate_base") or ctx["base"],
                          strand=ctx["label"], holder=ctx.get("holder") or "",
                          wait=" ".join(wait))
                 for w in shlex.split(custom)]
        return [w for w in words if w]
    own = ["--strand", ctx["holder"]] if ctx.get("holder") else []
    # GH #1167 (b): the gate plans from `gate_base` -- the strand tip when the
    # strand receipt covers it, else master (the full strand diff).
    base = ctx.get("gate_base") or ctx["base"]
    if ctx.get("host"):
        _lane_target(ctx["host"])  # an unknown lane refuses here (`no_lane`)
        return [os.path.join(tree, "scripts", "gate.sh"), "strand", "--host", ctx["host"],
                "--base", base] + own + wait
    return [os.path.join(tree, "scripts", "gate.sh"), "strand", "--base", base] + own + wait


# A station that made the gate red: `GATE tests [<scope>] 2487s RED <reason>`.
RED_STATION = re.compile(r"GATE (\S+) \[.*\] \S+s ((?:RED|FLAKY|ABORTED)\b.*)$")


def run_gate(tree, ctx):
    """The merge gate on the committed candidate: `{verdict, line, secs}`."""
    fake = os.environ.get("MECLAW_PIPELINE_FAKE_GATE")
    if fake:
        return _fake_gate(fake, ctx)
    # The merge plans unnarrowed (review Z-I1 C2): MECLAW_GATE_NARROW=0 -- except
    # a merge of ONE strand that names its GREEN strand run: the gate's
    # `narrow.merge_decision` checks it, fail-closed (welle-tb S1 part B, #1159).
    env = dict(os.environ, MECLAW_GATE_MODE="merge",
               MECLAW_ALLOW_BUMP="merge point of %s" % ctx["label"],
               MECLAW_GATE_CACHE_FROM=",".join(ctx.get("cache_from") or []))
    env.pop("MECLAW_GATE_STRAND_RUN", None)
    env.pop("MECLAW_GATE_WAVE", None)
    # D82 close (#1712, lease review A M8): the admission wait ends while
    # tree:master still holds (TTL_S, renewed before the gate only) -- half of
    # it for the wait, the rest for the gate; a longer wait lost the tree to a
    # second merge and ended lease_lost after the whole gate.
    # Review Minor: a broken value is the default with a line (it raised here),
    # and below 1 s the wait is 1 (`int` made "0", which the gate refuses).
    try:
        wait = schedule.wait_secs(os.environ, "MECLAW_ADMISSION_WAIT_SECS", "14400")
    except schedule.ScheduleError as exc:
        print("merge: %s -- the default 14400 s holds" % exc, file=sys.stderr)
        wait = 14400.0
    env["MECLAW_ADMISSION_WAIT_SECS"] = str(max(1, int(min(wait, TTL_S // 2))))
    if ctx.get("wave"):  # the detached merge tree names its wave: full_pass (#1165)
        env["MECLAW_GATE_WAVE"] = ctx["wave"]
    # w1 stapelmerge (#1603): a batch whose stack receipt covers it speaks like ONE strand.
    if ctx.get("strand_run") and (len(ctx.get("strands") or []) == 1 or ctx.get("stack")):
        env["MECLAW_GATE_STRAND_RUN"] = ctx["strand_run"]
    elif ctx.get("train"):
        # D82 zug: the train plans from master like a strand gate of the union
        # of its members (the gate reads MECLAW_GATE_TRAIN; until it does, the
        # merge mode floors it -- more, never less).
        env["MECLAW_GATE_TRAIN"] = "1"
    else:
        env["MECLAW_GATE_NARROW"] = "0"
    t0 = datetime.datetime.now()
    proc = subprocess.run(gate_argv(tree, ctx), cwd=tree, env=env, capture_output=True, text=True)
    secs = (datetime.datetime.now() - t0).total_seconds()
    lines = [l for l in proc.stdout.splitlines() if l.startswith("GATE-SUMMARY ")]
    line = lines[-1] if lines else ""
    # No summary, no verdict: the engine's exit 3 (lane waits, lease lock), 5
    # (build path busy) and 6 (store error at the admission) gated nothing,
    # and exit 1 without a summary is a crash, never a red verdict (the engine
    # prints one with every RED, GH #1154) -- aborted, not judged, no bisection.
    verdict = line.split()[-1] if line else "ABORTED"
    if verdict not in ("GREEN", "RED", "ABORTED", "ASK"):
        verdict = "RED"
    log = os.path.join(state_dir(), "merge", "%s.gate.log" % ctx["label"])
    with open(log, "w", encoding="utf-8") as fh:
        fh.write(proc.stdout + proc.stderr)
    if line:
        _check_rev(ctx, _full_rev(proc.stdout) or _summary_rev(line), "the gate summary")
    # V2-A10: the candidate run's wait for its lane. Without `--wait` the merge
    # gate takes no queue place (kit find h): a lane it cannot have ends it at once (exit 3,
    # `gate: queued -- <reason>` went to the gate log only); a lane whose cargo
    # lock other runs hold makes it wait -- the gate's `lock-wait` row.
    lane = [m.group(1) for m in map(LANE_QUEUED.match, proc.stderr.splitlines()) if m]
    waits = [float(m.group(1)) for m in map(LOCK_WAIT.match, proc.stdout.splitlines()) if m]
    admitted = [m for m in map(ADMISSION_WAIT.match, proc.stderr.splitlines()) if m]
    adm_s = sum(int(m.group(1)) for m in admitted)
    if not line and lane:
        text = "gate exit %d without a summary (not judged): no lane free for the candidate " \
               "run: %s" % (proc.returncode, lane[-1])
    elif not line:
        text = "gate exit %d without a summary (not judged)" % proc.returncode
    else:
        text = line
    return {"verdict": verdict, "line": text, "secs": secs, "log": log,
            "red": ["%s %s" % m.groups() for m in map(RED_STATION.match, proc.stdout.splitlines())
                    if m],
            "lane_wait_s": int(sum(waits)) + adm_s, "admission_wait_s": adm_s,
            "admission_why": (admitted[-1].group(2) or "") if admitted else ""}


# --- the operation ----------------------------------------------------------------------

def fast_forward(root, base, sha):
    """`git merge --ff-only` in the main tree -- master and its working tree move."""
    if out(root, "symbolic-ref", "--short", "HEAD") != "master":
        raise Refused("main_not_master", "the main tree has no master checked out")
    if out(root, "rev-parse", "master") != base:
        raise Refused("master_moved", "master moved under the lease")
    aside = set_aside(root, base, sha)
    res = git(root, "merge", "--ff-only", "-q", sha)
    if res.returncode != 0:
        for src, dst in reversed(aside):
            shutil.move(dst, src)
        raise Refused("main_tree_dirty", res.stderr.strip()[:300])
    return aside


def set_aside(root, base, sha):
    """Move untracked main-tree files the merge adds BYTE FOR BYTE to the state
    dir, so `--ff-only` does not trip over a copy of a strand's own report.
    A differing file stays and the fast-forward refuses. Returns `[(src, dst)]`."""
    added = out(root, "diff", "--name-only", "--no-renames", "--diff-filter=A", base, sha)
    stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    moved = []
    # K2 (OR-D53-38): the close of take 1 hung three times on main_tree_dirty.
    # The close strand committed a gate archive `plans/<wave>/receipts/<S>/**`
    # with `latest` as a real directory (a copy); the main tree held the same
    # archive untracked, `latest` the gate's symlink (`gate.py` archive). The
    # run files went aside byte for byte, the symlink stayed where the merge
    # brings a directory. An untracked symlink on the way to an added path is
    # a pointer, not content: it goes aside as well (nothing deleted; the
    # merge receipt names it, `set_aside`). Only inside a gate archive
    # (`plans/<wave>/receipts/<S>/...`, review M1): elsewhere a symlink in
    # the way refuses as before.
    links = []
    for rel in (p for p in added.splitlines() if p):
        parts = rel.split("/")[:-1]
        for n in range(1, len(parts) + 1):
            pre = "/".join(parts[:n])
            if pre in links:
                break
            if os.path.islink(os.path.join(root, pre)):
                # Any symlink ends the walk (re-check M1-R): below it the
                # checks and the move would act in the link's target.
                if n >= 4 and parts[0] == "plans" and parts[2] == "receipts" and git(
                        root, "ls-files", "--error-unmatch", "--", pre).returncode != 0:
                    links.append(pre)
                break
    for pre in links:
        src = os.path.join(root, pre)
        dst = os.path.join(state_dir(), "aside", "%s-%s" % (stamp, sha[:8]), pre)
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        shutil.move(src, dst)
        moved.append((src, dst))
    for rel in (p for p in added.splitlines() if p):
        src = os.path.join(root, rel)
        if not os.path.isfile(src) or os.path.islink(src) or git(
                root, "ls-files", "--error-unmatch", "--", rel).returncode == 0:
            continue
        blob = subprocess.run(["git", "-C", root, "cat-file", "blob", "%s:%s" % (sha, rel)],
                              capture_output=True)
        with open(src, "rb") as fh:
            if blob.returncode != 0 or fh.read() != blob.stdout:
                continue
        dst = os.path.join(state_dir(), "aside", "%s-%s" % (stamp, sha[:8]), rel)
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        shutil.move(src, dst)
        moved.append((src, dst))
    return moved


def wait_s(ctx, name):
    """The receipt's `wait_s` (V2-A10): the strand's wait for the tree lease
    plus the candidate runs' waits for their lane; 0 without any."""
    return (ctx.get("wait_s") or {}).get(name, 0) + (ctx.get("lane_wait_s") or 0)


class Steps:
    """The steps of one merge (V2-A10 h, wave validation 2): the merge of
    v2-fix-b held tree:master 826 s (journal seq 116541 lease_taken
    00:03:20Z -> 116542 merge_gated 00:17:06Z) without a word -- which step
    ate the time stood nowhere. Each step says `merge: step <name> <start>
    <secs>s` when it ends (` RED` after a step that refused) and the merge
    receipt lists them as `steps`. Contiguous: a step starts where the one
    before ended, on the kit clock of the merge (`merge(clock=...)`)."""

    def __init__(self, clock, err):
        self.clock, self.err = clock, err
        self.rows, self.current, self.mark = [], None, clock()

    def at(self, name):
        self.current = name

    def done(self, verdict=None):
        if self.current is None:
            return
        end = self.clock()
        secs = int((store.parse_at(end) - store.parse_at(self.mark)).total_seconds())
        row = {"name": self.current, "start": self.mark, "secs": secs}
        if verdict:
            row["verdict"] = verdict
        self.rows.append(row)
        self.err.write("merge: step %s %s %ds%s\n" % (self.current, self.mark, secs,
                                                       " %s" % verdict if verdict else ""))
        self.err.flush()
        self.current, self.mark = None, end

    def fail(self):
        self.done("RED")


def receipt_steps(path, rows):
    """Set the receipt's `steps` once the merge ends (the close step runs after
    the receipt is written)."""
    with open(path, encoding="utf-8") as fh:
        doc = json.load(fh)
    doc["steps"] = list(rows)
    with open(path, "w", encoding="utf-8") as fh:
        json.dump(doc, fh, indent=1, sort_keys=True)
        fh.write("\n")


def merge_receipt(ctx, wdir, label, sha, doc):
    """`write_receipt` with the steps so far; remembers the file for `receipt_steps`."""
    doc["steps"] = list(ctx["steps"].rows) if ctx.get("steps") else []
    d = write_receipt(wdir, label, sha, doc)
    ctx.setdefault("receipt_files", []).append(
        os.path.join(d, "%s.json" % label.split("-", 1)[0]))
    return d


def steps_of(ctx):
    """The merge's `Steps`, or a silent stand-in for callers without one."""
    return ctx.get("steps") or Steps(lambda: "1970-01-01T00:00:00Z", io.StringIO())


def write_receipt(wdir, label, sha, doc):
    at = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    d = os.path.join(wdir, "receipts", label, "%s-%s" % (at, (sha or "none")[:8]))
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, "%s.json" % label.split("-", 1)[0]), "w", encoding="utf-8") as fh:
        json.dump(doc, fh, indent=1, sort_keys=True)
        fh.write("\n")
    with open(os.path.join(d, "summary.txt"), "w", encoding="utf-8") as fh:
        fh.write("%s\n" % doc.get("summary", ""))
    return d


def gate_base(root, base, strands, ctx, resolved=None):
    """GH #1167 (b): `(rev, why)` the merge gate plans from. One strand whose
    receipt covers its tip and whose base lies on master: the tip. A batch
    plans the same way from its stack tip when ONE receipt covers every member
    (`stack_gate_base`, w1 stapelmerge #1603). Any doubt: master -- the full
    gate. OR-TM-9: a strand whose gate planned no
    cargo station plans from master too -- the candidate's diff is the strand's
    (plus the merge point's edits), its plan the strand gate's; from the tip
    it was master's move since the strand base (K-APPID 4bb6d28c1: 132 files
    of code, 23/23 stations for AGENTS.md and plans/), or nothing, which the
    resolver floors to `build` + t0."""
    if len(strands) != 1:
        return stack_gate_base(root, base, strands, ctx, resolved)
    return _tip_base(root, base, strands[0], ctx)


def _tip_base(root, base, s, ctx):
    """`(rev, why)` of ONE strand `s` whose receipt is `ctx["receipts"][s.name]`."""
    rec = ctx["receipts"][s.name]
    tip = out(root, "rev-parse", "%s^{commit}" % s.branch)
    if not tip or rec.get("no_pre"):
        return base, "full: %s" % ("no branch tip" if not tip else "merged with --no-pre")
    if _cargo_free(rec):
        return base, "strand diff: the strand gate planned no cargo station (OR-TM-9)"
    return turnaround.merge_gate_base(root, base, tip, rec)


def stack_gate_base(root, base, strands, ctx, resolved=None):
    """`(rev, why)` of a batch (w1 stapelmerge, #1603): the stack tip when ONE
    GREEN full receipt on it covers every member -- the member whose branch
    head carries every other member's head (git merges the batch then as the
    tip alone: same tree), its receipt gated a tree code-equal to that head,
    no commit of `master..tip` is a revert and the candidate merge resolved
    no conflict. Then the batch plans like a one-strand merge
    (`_tip_base`): the diff tip..candidate is what the merge point writes
    plus master's move since the stack base (over-selection, never under).
    Every other case: master, the full batch diff. The reason of the
    reuse names the stage (`stage:merge stack <top> ...`)."""
    n = len(strands)
    full = "full: a batch of %d strands, %%s" % n
    tips = {s.name: out(root, "rev-parse", "--verify", "--quiet", "%s^{commit}" % s.branch)
            for s in strands}
    if not all(tips.values()):
        return base, full % "a member without a branch tip"
    top = [s for s in strands
           if all(o is s or git(root, "merge-base", "--is-ancestor", tips[o.name],
                                tips[s.name]).returncode == 0 for o in strands)]
    if not top:
        return base, full % "no member carries the others (no stack)"
    top = top[0]
    tip = tips[top.name]
    if resolved:
        return base, full % "the merge resolved a conflict (%s)" % resolved
    rec = ctx["receipts"][top.name]
    gated = rec.get("rev") or ""
    if gated != tip:
        same, off = turnaround.code_equal_revs(root, gated, tip, os.path.basename(top.wdir)) \
            if gated else (False, [])
        if not same:
            return base, full % "the receipt of %s gated another tree (%s, tip %s)" % (
                top.name, gated[:9] or "?", tip[:9])
    from . import narrow as narrow_mod   # the revert rule of `narrow.merge_decision`
    log = git(root, "log", "--format=%B%x00", "%s..%s" % (base, tip))
    if log.returncode != 0 or narrow_mod._REVERT.search(log.stdout):
        return base, full % ("a revert in %s..%s" % (base[:9], tip[:9]) if log.returncode == 0
                             else "cannot read the log of the stack")
    rev, why = _tip_base(root, base, top, ctx)
    if rev == base:
        return base, full % ("stack %s: %s" % (top.name, why))
    others = ", ".join(s.name for s in strands if s is not top)
    return rev, "stage:merge stack %s carries %s -- %s" % (top.name, others, why)


def _cargo_free(rec):
    """Did the strand gate of receipt `rec` plan stations, none of them a cargo
    station (`schedule._needs`, the gate's `cargo=` rule)? Its `plan.json`
    decides. Fail closed: none, one without stations, or a station without its
    `needs` (a plan that does not say what it books) is no answer (False)."""
    doc = _plan_doc(rec["path"]) if rec.get("path") else None
    stations = (doc or {}).get("stations")
    if not isinstance(stations, list) or not stations:
        return False
    return all(isinstance(st, dict) and isinstance(st.get("needs"), dict)
               and schedule._needs(st)["cargo"] < 1 for st in stations)


RELEASE_REFUSAL = "release_cut"


def release_precheck(root, strands, rel):
    """Refuse a `--release` that cannot be cut, before the lease (RT2): one
    strand only (a bisected batch would cut twice) and `x.y.z` in form. What
    the cut needs of the tree is judged on the candidate (`release_dry_run`)."""
    if not rel:
        return
    if len(strands) != 1:
        raise Refused(RELEASE_REFUSAL, "--release cuts after ONE strand, not a batch of %d"
                      % len(strands))
    try:
        versions.release_check(rel["version"])
    except versions.VersionError as exc:
        raise Refused(RELEASE_REFUSAL, str(exc))


def release_dry_run(cand, rel):
    """The cut on the merge candidate `cand` without writing, before the merge
    gate. Review I2 (RT2 fix round 1): the precheck read master, so a merge
    bump over `--release` (strand kind `feature`) or an `[Unreleased]` only the
    merge fills was judged on the wrong tree, and the cut refused after a GREEN
    gate -- or a fit cut was refused."""
    try:
        cargo = os.path.join(cand, "Cargo.toml")
        ws = None
        if os.path.isfile(cargo):
            with open(cargo, encoding="utf-8") as fh:
                ws = versions.workspace_version(fh.read())
        versions.release_check(rel["version"], ws)
        try:
            with open(os.path.join(cand, "CHANGELOG.md"), encoding="utf-8") as fh:
                log = fh.read()
        except OSError:
            raise versions.VersionError("the candidate has no CHANGELOG.md")
        versions.cut_changelog(log, rel["version"], rel.get("intro"), "0000-00-00")
    except versions.VersionError as exc:
        raise Refused(RELEASE_REFUSAL, str(exc))


def release_cut_commit(cand, merged, rel, err):
    """The cut commit on top of the merge commit `merged` in the candidate; returns
    `(sha, date)`. Stages only the paths the cut wrote (review I2: `git add -u`
    took every tracked change of the candidate, runner traces included).
    Refuses when its diff leaves the release allowlist -- then it would need a
    gate, and the cut never gets one (RT2 point 1)."""
    try:
        date, paths = versions.release_cut(cand, rel["version"], rel.get("intro"),
                                           rel.get("today"))
    except versions.VersionError as exc:
        raise Refused(RELEASE_REFUSAL, str(exc))
    git(cand, "add", "--", *paths, check=True)
    git(cand, "commit", "-q", "-m",
        "Release %s\n\nRelease cut at the merge point: workspace version %s, CHANGELOG "
        "[Unreleased] -> [%s] %s %s.\n" % (rel["version"], rel["version"], rel["version"],
                                             versions.CHANGELOG_DASH, date), check=True)
    sha = out(cand, "rev-parse", "HEAD")
    ok, bad = turnaround.release_record_equal(cand, merged, sha)
    if not ok:
        raise Refused(RELEASE_REFUSAL, "the cut leaves the release allowlist: %s"
                      % turnaround.describe(bad))
    return sha, date


def land_plan_only(db, ctx, s, base):
    """GH #1167 (d): a plan-only branch -- merge commit, no versions, no gate.
    The candidate's own diff is checked again: gate-neutral or refused."""
    root = ctx["root"]
    mid = ctx["mids"][s.name]
    steps = steps_of(ctx)
    steps.at("candidate")
    cand = open_candidate(root, base, s.name)
    try:
        tip = out(root, "rev-parse", s.branch)
        merge_into(cand, [tip])
        paths = out(cand, "diff", "--name-only", "--no-renames", "--cached", base).split()
        bad = turnaround.offending(paths, root, os.path.basename(s.wdir), **_neutral(s, base)[1])
        if not paths or bad:
            raise Refused("plan_only_not_neutral", "the merge of %s touches %s" % (
                s.name, turnaround.describe(bad) if bad else "nothing"))
        issues = ", ".join("#%s" % i for i in s.issues)
        git(cand, "commit", "-q", "-m", "Merge %s%s: plan-only, no gate (%d gate-neutral files)\n"
            % (s.name, " (%s)" % issues if issues else "", len(paths)), check=True)
        sha = out(cand, "rev-parse", "HEAD")
        head = sha
        if ctx.get("release"):
            head, cut_date = release_cut_commit(cand, sha, ctx["release"], ctx["err"])
        steps.done()
        steps.at("ref-update")
        hold_tree(db, ctx["repo"], ctx["holder"])
        aside = fast_forward(root, base, head)
        steps.done()
    except Refused as exc:
        steps.fail()
        return [(s.name, "refused", exc.reason, exc.text)]
    finally:
        close_candidate(root, cand)
    if head != sha:
        ctx["out"].write("release-cut: %s %s %s\n" % (ctx["release"]["version"], head, cut_date))
    # GH #1592 (d): what the close comment of a plan-only strand is made of --
    # it has no strand receipt, and `close_info` refused it (#1574, #1580).
    ctx.setdefault("landed", {})[s.name] = {
        "plan_only": True, "merge": sha, "files": len(paths),
        "cut": (ctx["release"]["version"], head, cut_date) if head != sha else None}
    line = "MERGE-PLAN-ONLY %s %s %d files GREEN" % (s.name, sha[:9], len(paths))
    _set_merge(db, mid, state="merged", merge_sha=sha)
    _event(db, "merge_done", mid, s.name, base, merge_sha=sha, plan_only=True)
    doc = {
        "strand": s.name, "base": base, "merge_sha": sha, "plan_only": True,
        "files": paths, "gate": {"verdict": "SKIPPED", "line": "plan-only: gate-neutral"},
        "wait_s": wait_s(ctx, s.name), "summary": line}
    # Review I3: a close strand of gate archives lands HERE (the take-1
    # incident's path) -- what the fast-forward set aside stands in its receipt.
    if aside:
        doc["set_aside"] = [list(pair) for pair in aside]
    merge_receipt(ctx, s.wdir, "merge-%s" % s.name, sha, doc)
    ctx["out"].write("%s\n" % line)
    return [(s.name, "merged", None, sha)]


# The stdout line and receipt `gate.line` of a cut merge whose candidate gate
# was skipped (`--release-gate-follows`, V8 #1405).
MERGE_GATE_SKIPPED = "merge_gate: skipped (release gate follows)"


def culprit_text(verdict):
    """The refusal text of a gate that was not GREEN: its line, the red
    stations and the log path (D82 zug, Auftrag 3: the culprit goes back to its
    requester with station and log)."""
    parts = [verdict["line"]]
    if verdict.get("red"):
        parts.append("red: %s" % "; ".join(verdict["red"]))
    if verdict.get("log"):
        parts.append("log %s" % verdict["log"])
    return " -- ".join(parts)


def land(db, ctx, strands, base, depth=0):
    """Candidate -> gate -> fast-forward for `strands`; bisects a red batch.

    Returns `[(strand, state, reason)]`."""
    root, repo = ctx["root"], ctx["repo"]
    label = "+".join(s.name for s in strands)
    mids = {s.name: ctx["mids"][s.name] for s in strands}
    steps = steps_of(ctx)
    steps.at("candidate")
    try:
        if ctx.get("train"):
            cand, chain = build_train(root, base, strands, label)
        else:
            cand, sha, result, sats = build_candidate(root, base, strands, label)
            chain = [(s, sha, result, sats) for s in strands]
    except Refused as exc:
        steps.fail()
        bad = getattr(exc, "strand", None)
        if bad and len(strands) > 1:
            # D82 zug: the member that does not merge into the train goes back
            # with its reason, the others ride on (the return is Auftrag 3).
            rest = [s for s in strands if s.name != bad]
            return [(bad, "refused", exc.reason, exc.text)] + land(db, ctx, rest, base, depth)
        if exc.reason == "batch_conflict" or len(strands) == 1:
            return [(s.name, "refused", exc.reason, exc.text) for s in strands]
        raise
    except versions.VersionError as exc:
        steps.fail()
        return [(s.name, "refused", "version_conflict", str(exc)) for s in strands]
    per = {s.name: (msha, mres, msats) for s, msha, mres, msats in chain}
    sha = chain[-1][1]
    resolved = "; ".join(dict.fromkeys(
        r["resolved"] for _, _, r, _ in chain if r.get("resolved"))) or None
    if resolved:
        ctx["err"].write("merge: resolved %s\n" % resolved)
    gctx = {"rev": sha, "base": base, "label": label, "strands": [s.name for s in strands],
            "cache_from": [ctx["receipts"][s.name]["run"] for s in strands],
            "strand_run": (ctx["receipts"][strands[0].name]["run"]
                           if len(strands) == 1 and not ctx.get("train") else None),
            "host": ctx.get("host"), "wave": os.path.basename(strands[0].wdir.rstrip("/")),
            "holder": gate_holder(strands), "wait": bool(ctx.get("wait"))}
    if ctx.get("train"):
        gctx["train"] = True
    hits = golden_hits(cand, list(dict.fromkeys(
        p for _, _, r, _ in chain for p in r.get("merge_point") or [])))
    goldens = None
    if hits:
        # V2-A17: the goldens follow the merge point's own writes, in the
        # merge commit, before the gate judges it byte for byte.
        steps.done()
        steps.at("golden")
        try:
            hold_tree(db, repo, ctx["holder"])
            sha, goldens = follow_goldens(cand, gctx, hits, ctx["err"], db=db)
            last = chain[-1][0].name   # the goldens amend the last merge commit
            per[last] = (sha,) + per[last][1:]
        except Refused as exc:
            steps.fail()
            close_candidate(root, cand)
            return [(s.name, "refused", exc.reason, exc.text) for s in strands]
        gctx["rev"] = sha
    try:
        if ctx.get("release"):
            release_dry_run(cand, ctx["release"])
        # V8 (#1405, D43 section 7 lever 3): the cut merge's candidate gate
        # (up to 1 189 s, 0.77.2) judged the very tip the release gate judges
        # in full right after it. With `--release-gate-follows` it is skipped;
        # the preconditions above (pre stamp, strand receipt GREEN on the
        # head, review verdict, outsourced findings, release dry run, the
        # cut's allowlist) all held. Master is never left unjudged:
        # `release.sh prepare` follows at once, and a red release gate is a
        # fix round on the same tip before any further merge
        # (docs/development-rules.md section 7).
        follows = bool((ctx.get("release") or {}).get("gate_follows"))
        if not follows and ctx.get("train"):
            # D82 zug (#1684): one plan from master over the union of the
            # members -- the plan a strand gate of that union gets. Master's
            # move up to `base` was gated by the train that landed it.
            gctx["gate_base"] = base
            gctx["gate_reuse"] = ("train: from master over %d members (%s) -- the union "
                                  "of the members, master's move is gated" % (
                                      len(strands), ", ".join(s.name for s in strands)))
            ctx["err"].write("merge: gate base %s -- %s\n" % (base[:9], gctx["gate_reuse"]))
        elif not follows:
            gctx["gate_base"], gctx["gate_reuse"] = gate_base(root, base, strands, ctx,
                                                              resolved=resolved)
            if len(strands) > 1 and gctx["gate_base"] != base:
                top = next(s for s in strands
                           if out(root, "rev-parse", s.branch) == gctx["gate_base"])
                gctx["stack"], gctx["strand_run"] = top.name, ctx["receipts"][top.name]["run"]
            ctx["err"].write("merge: gate base %s -- %s\n" % (
                (gctx["gate_base"] or "?")[:9], gctx["gate_reuse"]))
        for s in strands:
            msha, mres, _ = per[s.name]
            _set_merge(db, mids[s.name], state="gating", versions=mres["versions"],
                       pins=mres["pins"])
            _event(db, "merge_gated", mids[s.name], s.name, base, merge_sha=msha,
                   versions=mres["versions"], resolved=resolved,
                   gate="SKIPPED" if follows else None)
        steps.done()
        steps.at("gate")
        if follows:
            verdict = {"verdict": "SKIPPED", "line": MERGE_GATE_SKIPPED}
        else:
            # N3: every gate run starts on a renewed lease -- a bisection runs
            # several gates under one lease, each up to TTL_S long.
            hold_tree(db, repo, ctx["holder"])
            try:
                # RC-GK2 I1: the generator's lane lease spans the gate -- its
                # admission takes the held lane -- and goes back before a bisection.
                verdict = run_gate(cand, gctx)
            finally:
                golden_give_back(db, gctx, ctx["err"])
        ctx["out"].write("%s\n" % verdict["line"])
        lane_s = verdict.get("lane_wait_s") or 0
        adm_s = verdict.get("admission_wait_s") or 0
        if lane_s:
            ctx["lane_wait_s"] = ctx.get("lane_wait_s", 0) + lane_s
        if adm_s:
            why = verdict.get("admission_why") or ""
            ctx["err"].write("merge: waited %ds for the admission of the candidate run%s\n"
                             % (adm_s, " (%s)" % why if why else ""))
        if lane_s - adm_s:
            ctx["err"].write("merge: waited %ds for the lane of the candidate run (behind other "
                             "runs' cargo lock)\n" % (lane_s - adm_s))
        if verdict["verdict"] == "SKIPPED":
            steps.done("SKIPPED")
        elif verdict["verdict"] != "GREEN":
            steps.done(verdict["verdict"])
            reason = "gate_aborted" if verdict["verdict"] == "ABORTED" else "gate_red"
            if len(strands) > 1 and depth < MAX_BISECT and verdict["verdict"] == "RED":
                # w2 batchgolden (#1639): the merge names what was red -- it said
                # `24/25 RED` alone, and the timed-out test of tuerweg+candlease
                # went down as a missing golden (the line that came next).
                red = verdict.get("red") or []
                ctx["err"].write("merge: the gate of %s was RED (%s) -- the batch is split; log %s\n"
                                 % (label, "; ".join(red) or verdict["line"],
                                    verdict.get("log") or "-"))
                ctx.setdefault("split", []).append(
                    {"label": label, "line": verdict["line"], "red": red,
                     "log": verdict.get("log")})
                close_candidate(root, cand)
                cand = None
                half = len(strands) // 2
                done = land(db, ctx, strands[:half], base, depth + 1)
                now = out(root, "rev-parse", "master")
                return done + land(db, ctx, strands[half:], now, depth + 1)
            return [(s.name, "refused", reason, culprit_text(verdict)) for s in strands]
        else:
            steps.done()
        head, cut_date = sha, None
        if ctx.get("release"):
            # RT2: the cut commit after the GREEN gate, wholly in the release
            # allowlist -- the release gate of the wave judges it, no merge gate.
            steps.at("release-cut")
            head, cut_date = release_cut_commit(cand, sha, ctx["release"], ctx["err"])
            steps.done()
        steps.at("ref-update")
        hold_tree(db, repo, ctx["holder"])
        if ctx.get("train"):
            # D82 zug, Auftrag 4: a plans-only move of master keeps the verdict.
            head, base = follow_master(ctx, cand, base, head, per)
        aside = fast_forward(root, base, head)
        steps.done()
    except Refused as exc:
        steps.fail()
        return [(s.name, "refused", exc.reason, exc.text) for s in strands]
    finally:
        golden_give_back(db, gctx, ctx["err"])
        if cand:
            close_candidate(root, cand)
    if cut_date:
        ctx["out"].write("release-cut: %s %s %s\n" % (ctx["release"]["version"], head, cut_date))
    for s in strands:
        sha, result, sats = per[s.name]
        ctx.setdefault("landed", {})[s.name] = {
            "merge": sha, "cut": (ctx["release"]["version"], head, cut_date) if cut_date else None}
        _set_merge(db, mids[s.name], state="merged", merge_sha=sha)
        _event(db, "merge_done", mids[s.name], s.name, base, merge_sha=sha,
               versions=result["versions"], pins=result["pins"], resolved=resolved)
        for repo_name, template, version in sats:
            events.emit(db, "satellite_pin_needed", "finding", {
                "merge": mids[s.name], "repo": repo_name, "template": template,
                "version": version})
        doc = {
            "strand": s.name, "base": base, "merge_sha": sha, "versions": result["versions"],
            "workspace": result["workspace"], "pins": result["pins"], "gate": verdict,
            "wait_s": wait_s(ctx, s.name),
            # Review M2: a merge whose candidate gate was skipped is not GREEN.
            "summary": "MERGE %s %s %s %s" % (
                s.name, sha[:9], versions.version_line(result),
                "SKIPPED (release gate follows)" if verdict["verdict"] == "SKIPPED" else "GREEN")}
        if goldens is not None:
            doc["goldens"] = goldens
        split = [x for x in ctx.get("split", ()) if s.name in x["label"].split("+")]
        if split:
            doc["split"] = split
        if aside:
            doc["set_aside"] = [list(pair) for pair in aside]
        if cut_date:
            doc["release_cut"] = {"version": ctx["release"]["version"], "sha": head,
                                  "date": cut_date}
        if resolved:
            doc["resolved"] = resolved
        if ctx.get("train"):
            doc["train"] = [x.name for x in strands]
            if ctx.get("rebased"):
                doc["rebased"] = dict(ctx["rebased"])
        merge_receipt(ctx, s.wdir, "merge-%s" % s.name, sha, doc)
    for result in {id(r): r for _, _, r, _ in chain}.values():
        ctx["out"].write("%s\n" % versions.version_line(result))
        ctx["out"].write("%s\n" % versions.pins_line(result))
        ctx["out"].write("%s\n" % versions.left_line(result))
    return [(s.name, "merged", None, per[s.name][0]) for s in strands]


def waited(db, repo, mids, fresh):
    """`{strand: seconds}` between the queue row and the tree lease just taken
    (V2-A10, `wait_s` of the receipt): the store's own time stamps, the kit
    clock. A row this call made and took at once (`fresh`) never waited: 0."""
    taken = (store.lease_who(db, resource(repo)) or {}).get("taken_at")
    out_ = {}
    for name, mid in mids.items():
        row = _merge_row(db, mid)
        if name in fresh or not taken or not row:
            out_[name] = 0
        else:
            out_[name] = max(0, int((store.parse_at(taken)
                                     - store.parse_at(row["at"])).total_seconds()))
    return out_


def merge(names, repo="meclaw", start=None, wave=None, host=None, no_pre=None, close=True,
          db=None, out_=None, err=None, wait=False, clock=None, release=None, intro=None,
          today=None, release_gate_follows=False, train=False):
    """`pipeline.py merge`: returns the exit code (0 merged, 1 refused, 3 queued).

    `train` (D82 zug, `train()`): the members ride as a train -- one merge commit
    each in their order, the gate planned from master over all of them.

    `wait` (`--wait`) blocks in the queue instead of exit 3 (`take_tree_waiting`).
    `clock` is the kit clock (`store.now`) of the queue row and the lease take:
    the receipt's `wait_s` is the time between them (V2-A10).
    `release` (`--release x.y.z`, RT2): after the GREEN gate the merge point
    appends the release cut commit (`versions.release_cut`, `intro` the text of
    `--intro`, `today` the injected clock of the tests) and fast-forwards to it.
    `release_gate_follows` (`--release-gate-follows`, V8 #1405, only with
    `release`): the candidate gate is skipped, every precondition holds."""
    out_, err = out_ or sys.stdout, err or sys.stderr
    clock = clock or store.now
    root = main_root(start or os.getcwd())
    own_db = db is None
    db = db or store.open()
    names = [strand_name(n) for n in names]
    holder = "+".join(names)
    strands, mids, created = [], {}, set()
    base = out(root, "rev-parse", "master")
    term = trap_term()
    taken = False
    steps = None
    try:
        # a train passes each member's wave (fix round 1, I3)
        strands = [Strand(root, n, wave.get(n) if isinstance(wave, dict) else wave)
                   for n in names]
        for s in strands:
            mids[s.name], new = pick_row(db, repo, s.name, base, clock, wait)
            if new:
                created.add(s.name)
        if release_gate_follows and not release:
            raise Refused("release_gate_follows_needs_release",
                          "--release-gate-follows skips the candidate gate only of the "
                          "release cut merge (--release x.y.z)")
        rel = ({"version": release, "intro": intro, "today": today,
                "gate_follows": bool(release_gate_follows)} if release else None)
        release_precheck(root, strands, rel)
        # w1 antrag (#1602): every gap of every member before the lease --
        # a held tree no longer turns a form gap into a queue place (exit 3).
        gaps, notes = gaps_of(root, strands, base, no_pre, host)
        early = set()
        if gaps or notes:
            say_gaps(gaps, notes, err)
        if gaps:
            env_gap = any(g[0] == GAP_LANES for g in gaps)
            for s in strands:
                mine = [g for g in gaps if g[0] == s.name] or (
                    [g for g in gaps if g[0] == GAP_LANES] if env_gap else [])
                if mine:
                    early.add(s.name)
                    _refuse(db, mids[s.name], s.name, base, mine[0][1],
                            " | ".join(t for _, _, t in mine), err)
            strands = [s for s in strands if s.name not in early]
            if not strands:
                return REFUSE_EXIT
            holder = "+".join(s.name for s in strands)
            mids = {n: m for n, m in mids.items() if n not in early}

        def queued():
            for s in strands:
                _event(db, "merge_queued", mids[s.name], s.name, base)
            who = store.lease_who(db, resource(repo)) or {}
            err.write("merge: tree:master is held by %s -- queued, %s\n" % (
                who.get("holder") or who.get("offered_to"),
                "waiting for its release (--wait)" if wait
                else "the release offers it to the oldest queued merge"))

        said, lanes_said = [], []

        def waits(first):
            # V2-A10 (wave validation 2): the merge of v2-fix-b waited 14 min
            # without a word. One line when the wait starts, one per change of
            # holder or position -- a round follows a ring, never a clock.
            # A strand refused before any wait (PREAMBLE § 6 rule 5) keeps its
            # lane: `lease_resolves` only reads, so it goes first (re-check
            # stack fr I1). OR-TM-6: no lane while the merge waits -- before
            # its wait line and the first round's events (re-check stack m1):
            # `while_locked` repeats a round its write found locked, the
            # give-back is idempotent (after it the holder has no lane), and
            # the round's events are one transaction (`_events`) -- a member's
            # event that found the store locked leaves none of them (re-check
            # stack fr m2).
            if first:
                lease_resolves(strands, base, no_pre)
            give_back_lanes(db, repo, strands, err, lanes_said)
            mark_wait(db, repo, mids, True)
            if first:
                _events(db, "merge_queued", [(mids[s.name], s.name) for s in strands], base)
            state = wait_state(db, repo, holder)
            if not said or said[-1] != state:
                said.append(state)
                err.write("%s\n" % wait_line(repo, holder, state))
                err.flush()
        steps = Steps(clock, err)
        steps.at("lease")
        try:
            if wait:
                taken = take_tree_waiting(db, repo, holder, on_queued=waits, clock=clock)
            else:
                taken = take_tree(db, repo, holder, at=clock())
        except Refused as exc:
            steps.fail()
            if exc.reason != "already_merging":
                raise
            # N2: before 'gating' the running merge's row is still 'queued' and
            # was picked up above -- it belongs to the run that holds the
            # lease. Only the rows this call created are refused.
            mids = {n: m for n, m in mids.items() if n in created}
            raise
        steps.done(None if taken else "QUEUED")
        if not taken:
            if wait:
                unmark_wait(db, repo, mids, err)
                err.write("merge: no tree lease within %g s (MECLAW_ADMISSION_WAIT_SECS) -- "
                          "still queued\n" % schedule.wait_secs(
                              os.environ, "MECLAW_ADMISSION_WAIT_SECS", "14400"))
            else:
                queued()
            return QUEUED_EXIT
        # master as it stands under the lease -- the previous holder may have
        # fast-forwarded it between the first read and the take.
        base = out(root, "rev-parse", "master")
        ctx = {"root": root, "repo": repo, "host": host, "mids": mids, "out": out_,
               "receipts": {}, "holder": holder, "err": err, "steps": steps, "wait": wait,
               "wait_s": waited(db, repo, mids, created if not said else set()),
               "release": rel, "train": train}
        ready, plans_only, tips = [], [], {}
        steps.at("preconditions")
        for s in strands:
            _set_merge(db, mids[s.name], base=base)
            try:
                tip = out(root, "rev-parse", "--verify", "--quiet", "%s^{commit}" % s.branch)
                if not tip:
                    raise Refused("no_branch", "no branch %s" % s.branch)
                review_first(s, base, tip, no_pre)
                tips[s.name] = tip
            except Refused as exc:
                _refuse(db, mids[s.name], s.name, base, exc.reason, exc.text, err)
        migrating = open_migrations(root, base) if tips else {}
        for s in strands:
            if s.name not in tips:
                continue
            try:
                tip = tips[s.name]
                if plan_only(s, base, tip):
                    # GH #1167 (d): no report, no receipt, no gate -- the
                    # owner check (f) still holds, and a review that is
                    # there and not `Verdikt: ja` refuses (re-check H2 m6).
                    if s.head is not None and REVIEW_HEADING.search(s.body or "") \
                            and not review_approved(s.body):
                        raise Refused("no_review_verdict", "%s: a plan-only branch whose "
                                      "report carries a review without `Verdikt: ja`"
                                      % s.report)
                    verdict, why = turnaround.owner_check(s.root, "%s..%s" % (base, tip))
                    if verdict != "GREEN":
                        raise Refused("foreign_commits", why)
                    plans_only.append(s)
                    continue
                ctx["receipts"][s.name] = preconditions(s, tip, no_pre)
                earlier = {r.name for r in ready}
                migration_order(s.name, s.migrations, {
                    n: m for n, m in migrating.items() if n != s.name and n not in earlier})
                ready.append(s)
            except Refused as exc:
                _refuse(db, mids[s.name], s.name, base, exc.reason, exc.text, err)
        steps.done(None if len(ready) + len(plans_only) == len(strands) else "RED")
        # OR-D82-187: the members a stack carries close with its merge -- read
        # before the landing, after it their heads are on master.
        named = {s.name for s in strands}
        members = {s.name: [m for m in contained_strands(root, s.wdir, s.branch)
                            if m not in named] for s in ready + plans_only}
        results = []
        for s in plans_only:
            results += land_plan_only(db, ctx, s, base)
            base = out(root, "rev-parse", "master")
        results += land(db, ctx, ready, base) if ready else []
        done = len(ready) + len(plans_only)
        rc = 0 if done and done == len(strands) and not early else REFUSE_EXIT
        if close and any(r[1] == "merged" for r in results):
            steps.at("close")
        for name, state, reason, text in results:
            if state == "refused":
                _refuse(db, mids[name], name, base, reason, text, err)
                rc = REFUSE_EXIT
            else:
                out_.write("MERGED %s %s\n" % (name, text[:9]))
                if close:
                    # master has moved: a close that fails is a note for
                    # `strand.sh close`, never a refusal of a done merge.
                    s = next(x for x in strands if x.name == name)
                    wave_of = os.path.basename(s.wdir.rstrip("/"))
                    for one in [name] + members.get(name, []):
                        try:
                            c = s if one == name else Strand(root, one, wave_of)
                            if close_issues(c, do=True, out_=out_, err=err,
                                            landed=ctx.get("landed", {}).get(name)
                                            if one == name else None):
                                err.write("merge: %s merged, the issue close failed -- "
                                          "run strand.sh close\n" % one)
                        except Refused as exc:
                            err.write("merge: %s merged, close refused (%s): %s\n"
                                      % (one, exc.reason, exc.text))
        steps.done()
        for path in ctx.get("receipt_files", ()):
            receipt_steps(path, steps.rows)
        return rc
    except Refused as exc:
        if steps:
            steps.fail()
        err.write("merge: refused (%s): %s\n" % (exc.reason, exc.text))
        for s in strands:
            _refuse(db, mids.get(s.name), s.name, base, exc.reason, exc.text, err, quiet=True)
        return REFUSE_EXIT
    finally:
        if taken:
            release_tree_surely(db, repo, holder, err)
        untrap_term(term)
        if own_db:
            store.close(db)


def _refuse(db, mid, strand, base, reason, text, err, quiet=False):
    if mid:
        _set_merge(db, mid, state="refused")
        _event(db, "merge_refused", mid, strand, base, reason=reason, text=text)
    if not quiet:
        err.write("merge: %s refused (%s): %s\n" % (strand, reason, text))


# --- close (GH #1107) -------------------------------------------------------------------

def find_merge(root, branch, tip, name):
    """The merge commit on master that carries the strand, or ''. An empty
    `branch` matches no subject ("" is in every one, fix round 1 M2)."""
    for line in out(root, "log", "--merges", "--first-parent", "--format=%H %P%x09%s",
                    "master").splitlines():
        shas, _, subject = line.partition("\t")
        parts = shas.split()
        named = branch in subject if branch else False
        if (tip and tip in parts[2:]) or named \
                or re.match(r"Merge (\S+, )*%s[ ,]" % re.escape(name), subject):
            return parts[0]
    return ""


def strand_merge(root, branch, name):
    """`(tip, merge commit)` of the strand on `branch`; each '' when absent."""
    tip = out(root, "rev-parse", "--verify", "--quiet", "%s^{commit}" % branch) if branch else ""
    return tip, find_merge(root, branch, tip, name)


def merge_parents(root, report, name):
    """The parents of the merge commit that brought the strand of `report` to
    master, the first parent (master before the merge) first; [] before it."""
    head, _ = head_block(report)
    _, merged = strand_merge(root, (head or {}).get("branch", ""), name)
    return out(root, "rev-list", "--parents", "-n", "1", merged).split()[1:] if merged else []


class _NoAnswer(Exception):
    """A `git merge-base --is-ancestor` that said neither 0 nor 1."""


def came_with(root, parents, branch, err=None):
    """True when the head of `branch` came to master with the merge commit of
    `parents`: an ancestor of a later parent, not of the first one (OR-TM-13).
    A missing branch, or a head that moved on after the merge, did not --
    the fail-safe keeps such a strand a carrier of its issues. So does a
    check without an answer: `git merge-base --is-ancestor` says 0 (an
    ancestor) or 1 (not one); any other exit (128, a signal) keeps the
    strand a carrier, with one line naming it on `err` (fix round 1, I1)."""
    if len(parents) < 2:
        return False
    head = out(root, "rev-parse", "--verify", "--quiet", "refs/heads/%s^{commit}" % branch)
    if not head:
        return False

    def below(rev):
        rc = git(root, "merge-base", "--is-ancestor", head, rev).returncode
        if rc not in (0, 1):
            raise _NoAnswer("git merge-base --is-ancestor %s %s exited rc %d"
                            % (head[:9], rev[:9], rc))
        return rc == 0

    try:
        return not below(parents[0]) and any(below(p) for p in parents[1:])
    except _NoAnswer as exc:
        (err or sys.stderr).write("close: %s kept as a carrier -- %s\n" % (branch, exc))
        return False


# GH #1393: the export script, the one source of what the export ships.
MAKE_EXPORT = os.path.join("plans", "export-fixtures", "make_export.py")
# The rules `public_paths` reads from it; one missing is a broken script.
EXPORT_RULES = ("ROOT_FILES", "TREE_DIRS", "PUBLIC_TEMPLATE_PREFIXES", "BLOCKLIST",
                "DOCS_MAP", "is_forbidden")


class _NoRules(Exception):
    """An export script that is there but cannot be read (fix round 1, I1)."""


def _export_rules(root):
    """`make_export.py` of `root` as a module, or None when it is not there.
    Importing it has no side effects (its main hangs on `__name__`). One that
    does not import or lacks a rule raises `_NoRules`: the review measured a
    syntax error crash `strand.sh merge` after the merge had landed (fix
    round 1, I1), so the caller turns it into "no file list"."""
    path = os.path.join(root, MAKE_EXPORT)
    if not os.path.isfile(path):
        return None
    try:
        spec = importlib.util.spec_from_file_location("_merge_make_export", path)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
    except Exception as exc:  # noqa: BLE001 -- any failure of a foreign script
        raise _NoRules("%s does not import: %s: %s" % (MAKE_EXPORT, type(exc).__name__, exc))
    missing = [name for name in EXPORT_RULES if not hasattr(module, name)]
    if missing:
        raise _NoRules("%s lacks %s" % (MAKE_EXPORT, ", ".join(missing)))
    return module


def _never_travels():
    """The private trees where the export script is not there (the public
    tree, a test fixture): the export's FORBIDDEN_PREFIX as `precheck`
    already borrows it -- no second copy here (fix round 1, M2)."""
    from . import pre
    return pre.precheck.NEVER_TRAVELS


def public_paths(root, paths, err=None):
    """The paths of `paths` the public export ships (GH #1393: the close
    comment lands on a public issue). Never a private tree (`plans/**` and
    its siblings), never a path `.gitignore` names; where the export script
    is there, also only what it ships -- its root files, its tree
    directories and public templates minus the blocklist, the targets of
    the docs map (named by their target). Fail-closed: an export script
    that cannot be read, or a `git check-ignore` without an answer, names
    nothing (one line on `err`), never a crash after a landed merge."""
    err = err or sys.stderr
    if not paths:
        return []
    res = subprocess.run(["git", "-C", root, "check-ignore", "--no-index", "--stdin"],
                         input="\n".join(paths) + "\n", capture_output=True, text=True)
    # 0: some ignored, 1: none; anything else (128: no repository, a broken
    # index) is no answer -- fix round 1, M3.
    if res.returncode not in (0, 1):
        err.write("close: no file list -- git check-ignore exited rc %d: %s\n"
                  % (res.returncode, res.stderr.strip()))
        return []
    ignored = set(res.stdout.split())
    try:
        rules = _export_rules(root)
        private = rules.is_forbidden if rules is not None else _never_travels().match
        kept = []
        for path in paths:
            if path in ignored or private(path):
                continue
            if rules is not None:
                if path in rules.DOCS_MAP:
                    path = rules.DOCS_MAP[path]
                elif path in rules.BLOCKLIST or not (
                        path in rules.ROOT_FILES or path.split("/", 1)[0] in rules.TREE_DIRS
                        or path.startswith(rules.PUBLIC_TEMPLATE_PREFIXES)):
                    continue
            if path not in kept:
                kept.append(path)
        return kept
    except Exception as exc:  # noqa: BLE001 -- a rule of the script that misbehaves
        err.write("close: no file list -- %s\n" % exc)
        return []


def close_info(root, report, archive, name):
    """The English close comment and the issues; raises `Refused`. The
    comment names only public paths (`public_paths`, GH #1393); a merge of
    private paths alone comments without a file list."""
    head, _ = head_block(report)
    if head is None:
        raise Refused("no_report", "%s has no header block" % report)
    branch = head.get("branch", "")
    issues = list_field(head.get("issues"))
    path, doc, line = latest_strand_receipt(archive)
    stack = None
    if doc is None or not line:
        stack = stack_of(root, report, archive, branch)
        if stack is None:
            raise Refused("no_strand_receipt", "no strand receipt with a summary under %s" % archive)
        line = stack[2]
    if not line.endswith(" GREEN"):
        raise Refused("strand_gate_not_green", "the newest strand gate is %s" % line.split()[-1])
    tip, merged = strand_merge(root, branch, name)
    if stack and not merged:
        merged = stack[1]
    if not tip and merged:
        parents = out(root, "rev-list", "--parents", "-n", "1", merged).split()[2:]
        tip = parents[0] if parents else ""
    if not tip:
        raise Refused("no_branch", "neither the branch %s nor a merge of it is here" % branch)
    point = "%s^1" % merged if merged else out(root, "merge-base", "master", tip)
    point = out(root, "rev-parse", point)
    commits = out(root, "log", "--no-merges", "--reverse", "--abbrev=8", "--format=%h",
                  "%s..%s" % (point, tip)).split()
    foreign = [c for c in list_field(head.get("commits"))
               if git(root, "merge-base", "--is-ancestor", c, point).returncode == 0]
    if foreign:
        raise Refused("foreign_commits", "the head block lists %d commit(s) reachable from "
                      "master before the branch point (%s) -- run strand.sh report again"
                      % (len(foreign), ", ".join(foreign[:5])))
    changed = public_paths(root, [p for p in out(
        root, "diff", "--name-only", "%s...%s" % (point, tip)).split() if p])
    # GH #1393: the branch only under the kit's neutral name `<wave>/<strand>`
    wave = os.path.dirname(os.path.dirname(os.path.abspath(report)))
    built = ("Built on `%s` from %s." % (branch, point[:8])
             if branch == default_branch(wave, name) else "Built from %s." % point[:8])
    lines = [built, "",
             "Gate: `%s`" % line, "Commits: %s" % ", ".join(commits)]
    if changed:
        lines.append("Changed: %s" % ", ".join("`%s`" % c for c in changed))
    if stack:
        lines.append("Gated and merged in the stack `%s`." % stack[0])
    if merged:
        lines.append("Merged as %s." % merged[:9])
    return issues, "\n".join(lines), commits


def stack_of(root, report, archive, branch):
    """`(stack, merge commit, gate line)` of the merged stack whose branch carried
    `branch`, or None. A stack is gated and merged as ONE strand; its members
    have no strand receipt of their own, and `close` refused them `no strand
    receipt` (OR-54s-11: relkit and personaus inside `--batch lanekit`). The
    stack is another strand of the wave whose branch head contains this one's,
    which has a merge on master and a GREEN strand receipt (orga-hive
    `contained_heads`, the other direction)."""
    tip = out(root, "rev-parse", "--verify", "--quiet", "%s^{commit}" % branch) if branch else ""
    if not tip:
        return None
    folder = os.path.dirname(os.path.abspath(report))
    receipts = os.path.dirname(os.path.abspath(archive))
    for fn in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
        if not fn.endswith(".md") or os.path.join(folder, fn) == os.path.abspath(report):
            continue
        head, _ = head_block(os.path.join(folder, fn))
        other = (head or {}).get("branch", "")
        if not other or other == branch:
            continue
        top = out(root, "rev-parse", "--verify", "--quiet", "%s^{commit}" % other)
        if not top or top == tip \
                or git(root, "merge-base", "--is-ancestor", tip, top).returncode != 0:
            continue
        _, merged = strand_merge(root, other, fn[:-3])
        _, doc, line = latest_strand_receipt(os.path.join(receipts, fn[:-3]))
        if merged and doc is not None and line.endswith(" GREEN"):
            return fn[:-3], merged, line
    return None


def wave_issues(root, wdir, name, parents=(), mine=None, err=None):
    """`{issue: other strand}` of the issues another strand file of the wave
    carries too -- the wave's (acceptance) issue, which no strand closes
    (Z-I 2c (5)). Read from two places: the main tree's
    `plans/<wave>/straenge/`, and every branch `<wave>/<strand>` (one level)
    whose strand file the main tree does not hold and whose head is not in
    master -- that branch carries what its own strand file names (`git show`;
    with `plans/` tracked a strand file reaches the main tree only with its
    merge, d58-2 Z #1500). A branch without its own strand file carries
    nothing; a branch head already in master is read from the main tree or
    not at all.

    `parents` are those of the merge commit of `name` (`merge_parents`). A
    strand whose branch head came with that merge (`came_with`) -- a component
    of a batch, whose strand file lands on master with it -- carries nothing
    foreign: its issues close with this merge (OR-TM-13, T2B left six open).
    The branch is the one `strand.sh new` named (`default_branch`). `mine`
    limits the answer to these issues, and the `came_with` look-ups to the
    strands that carry one of them; an empty `mine` answers `{}` without a
    look-up. The branch scan (`for-each-ref`, `merge-base`, `git show`) runs
    for every branch of the wave otherwise. `err` gets the line of a git
    check without an answer (`came_with`).

    The limit: a component that landed in the batch as a copy (rebase,
    cherry-pick) instead of a merge of its head stays a foreign carrier and
    its issues stay open -- fail-safe; the standard batch form is merge
    commits of the heads (OR-V2.v2-r3-close.2)."""
    if mine is not None and not mine:
        return {}
    rel_dir = os.path.join("plans", os.path.basename(wdir.rstrip("/")), "straenge")
    sdir = os.path.join(root, rel_dir)
    found = {}
    try:
        files = sorted(f for f in os.listdir(sdir) if f.endswith(".json"))
    except OSError:
        files = []

    def carrier(other, doc):
        if isinstance(doc, dict):
            carried = [i for i in versions.issues_of(doc) if mine is None or i in mine]
            if carried and not came_with(root, parents, default_branch(wdir, other), err):
                for issue in carried:
                    found.setdefault(issue, other)
    for fn in files:
        other = fn[:-len(".json")]
        if other == name:
            continue
        try:
            with open(os.path.join(sdir, fn), encoding="utf-8") as fh:
                doc = json.load(fh)
        except (OSError, ValueError):
            continue
        carrier(other, doc)
    # d58-2 Z (#1500): with `plans/` tracked a strand commits its strand file on
    # its branch, and the main tree holds it only after the merge -- close-kit
    # closed #1494 while the open strand `close` carried it. An open branch of
    # the wave (`default_branch`, head not in master) carries what its own
    # strand file names.
    seen = {fn[:-len(".json")] for fn in files} | {name}
    prefix = default_branch(wdir, "")
    master = main_branch(root)
    for branch in out(root, "for-each-ref", "--format=%(refname:short)",
                      "refs/heads/%s" % prefix.rstrip("/")).split():
        other = branch[len(prefix):]
        if not branch.startswith(prefix) or not other or "/" in other or other in seen:
            continue
        if master and git(root, "merge-base", "--is-ancestor", "refs/heads/%s" % branch,
                          master).returncode == 0:
            continue
        res = git(root, "show", "refs/heads/%s:%s/%s.json" % (branch, rel_dir, other))
        if res.returncode != 0:
            continue
        try:
            doc = json.loads(res.stdout)
        except ValueError:
            continue
        carrier(other, doc)
    return found


def landed_comment(name, landed):
    """The close comment of a plan-only strand (GH #1592 d): no gate, no strand
    receipt -- the merge commit and, with `--release`, the cut name it."""
    lines = ["Plan-only strand %s, no gate: merged as %s." % (name, landed["merge"][:9]),
             "Files: %d, all gate-neutral." % landed.get("files", 0)]
    return "\n".join(lines + cut_lines(landed))


def cut_lines(landed):
    cut = (landed or {}).get("cut")
    return ["Release cut %s as %s (%s)." % (cut[0], cut[1][:9], cut[2])] if cut else []


def close_issues(s, do=False, out_=None, err=None, gh=None, landed=None):
    """Close the strand's issues on GitHub (`do`) or print the `gh` lines.

    An issue another strand of the wave carries too stays open ("left open --
    the wave issue"); a strand that came to master with this same merge is no
    such carrier (`wave_issues`). `landed` is what the merge just did
    (`merge` sha, `cut`, `plan_only`): a plan-only strand closes with
    `landed_comment` instead of `close_info`'s, a release cut adds its line
    (GH #1592 d)."""
    out_, err = out_ or sys.stdout, err or sys.stderr
    if landed and landed.get("plan_only"):
        issues, comment = list(s.issues), landed_comment(s.name, landed)
    else:
        issues, comment, _ = close_info(s.root, s.report, s.archive, s.name)
        comment = "\n".join([comment] + cut_lines(landed))
    gh = gh or os.environ.get("MECLAW_GH", "gh")
    shared = wave_issues(s.root, s.wdir, s.name, merge_parents(s.root, s.report, s.name),
                         issues, err)
    # `"close_issue": false` in the strand file: a carrier issue (V2-A1) --
    # the same English comment, the issue stays open.
    close = versions.close_issue_of(getattr(s, "doc", None) or {})
    for issue in issues:
        if issue in shared:
            out_.write("close: #%s left open -- the wave issue (strand %s carries it too)\n"
                       % (issue, shared[issue]))
            continue
        if close:
            argv = [gh, "issue", "close", issue, "--comment", comment]
        else:
            argv = [gh, "issue", "comment", issue, "--body", comment]
        if do:
            if subprocess.run(argv).returncode != 0:
                err.write("close: gh failed for #%s\n" % issue)
                return 1
            if not close:
                out_.write("close: #%s left open -- commented only (close_issue false)\n"
                           % issue)
        else:
            out_.write("%s\n" % " ".join(shlex.quote(a) if a == comment else a
                                         for a in ["gh"] + argv[1:]))
    return 0


# --- CLI --------------------------------------------------------------------------------

def _cmd_merge(args):
    db = (lambda: store.open(args.db)) if args.db else (lambda: None)
    if args.train:
        if args.queue or args.names or args.strand or args.batch or args.check \
                or args.dequeue or args.release or args.now:
            print("merge: --train stands alone -- it takes the queue", file=sys.stderr)
            return 2
        return train(repo=args.repo, wave=args.wave, host=args.host,
                     close=not args.no_close, db=db(), wait=args.wait)
    if args.now and (len(args.names) != 1 or args.queue or args.strand or args.batch):
        print("merge: --now merges one strand at once (merge <S> --now)", file=sys.stderr)
        return 2
    if args.queue or (args.names and not args.now):
        named = [o for o, v in (("--strand", args.strand), ("--batch", args.batch),
                                ("--check", args.check), ("--dequeue", args.dequeue),
                                ("--release", args.release)) if v]
        if named or (args.queue and args.names):
            print("merge: %s stands alone -- not beside %s" % (
                "--queue" if args.queue else "a request (merge <S> ...)",
                ", ".join(named or ["a strand name"])), file=sys.stderr)
            return 2
        if args.queue:
            return show_queue(repo=args.repo, wave=args.wave, db=db())
        return request(args.names, repo=args.repo, wave=args.wave, db=db(),
                       starter=self_start(), db_path=args.db)
    names = [strand_name(n) for n in (args.batch or args.strand or ",".join(args.names))
             .split(",") if n]
    if not names:
        print("merge: name the strand (--strand <S>) or the batch (--batch <S1,S2>)",
              file=sys.stderr)
        return 2
    if args.if_stack and not args.check:
        print("merge: --if-stack needs --check", file=sys.stderr)
        return 2
    if args.check:
        if args.no_pre and not args.reason:
            print("merge: --no-pre needs --reason", file=sys.stderr)
            return 2
        try:
            return check(names, wave=args.wave, host=args.host,
                         no_pre=args.reason if args.no_pre else None, if_stack=args.if_stack)
        except Refused as exc:
            print("merge: refused (%s): %s" % (exc.reason, exc.text), file=sys.stderr)
            return REFUSE_EXIT
    if args.dequeue:
        db = store.open(args.db) if args.db else store.open()
        try:
            for name in names:
                print("DEQUEUED %s %d" % (name, dequeue(db, args.repo, name)))
        finally:
            store.close(db)
        return 0
    no_pre = args.reason if args.no_pre else None
    if args.no_pre and not args.reason:
        print("merge: --no-pre needs --reason", file=sys.stderr)
        return 2
    try:
        intro = None
        if args.intro:
            if not args.release:
                print("merge: --intro needs --release", file=sys.stderr)
                return 2
            try:
                with open(args.intro, encoding="utf-8") as fh:
                    intro = fh.read()
            except OSError as exc:
                print("merge: --intro not readable: %s" % exc, file=sys.stderr)
                return 2
        return merge(names, repo=args.repo, wave=args.wave, host=args.host, no_pre=no_pre,
                     close=not args.no_close, db=store.open(args.db) if args.db else None,
                     wait=args.wait, release=args.release, intro=intro,
                     release_gate_follows=args.release_gate_follows)
    except Refused as exc:
        print("merge: refused (%s): %s" % (exc.reason, exc.text), file=sys.stderr)
        return REFUSE_EXIT
    except schedule.ScheduleError as exc:   # a broken MECLAW_*_WAIT_SECS
        print("merge: %s" % exc, file=sys.stderr)
        return exc.code


def _cmd_close(args):
    try:
        root = main_root(os.getcwd())
        if args.report:
            name = os.path.splitext(os.path.basename(args.report))[0]
            wdir = os.path.dirname(os.path.dirname(os.path.abspath(args.report)))
            s = Strand.__new__(Strand)
            s.root, s.name, s.wdir = root, name, wdir
            s.report = os.path.abspath(args.report)
            # Receipts from the main tree, also for a report in a strand tree
            # (review Z-A R3 M2), as `Strand` reads them.
            s.archive = os.path.join(root, "plans", os.path.basename(wdir), "receipts", name)
            try:
                s.doc = versions.read_strand(versions.strand_file(wdir, name))
            except versions.VersionError as exc:
                raise Refused("strand_file_invalid", str(exc))
        else:
            s = Strand(root, args.strand, args.wave)
        return close_issues(s, do=args.do)
    except Refused as exc:
        print("strand: %s" % exc.text, file=sys.stderr)
        return 1


def register(sub):
    p = sub.add_parser("merge", help="merge a strand (or a batch) into master over the tree lease")
    p.add_argument("names", nargs="*", metavar="S",
                   help="file a request per strand into the train's queue and return (D82 zug)")
    p.add_argument("--queue", action="store_true",
                   help="list the train's queue, the state of each request read anew")
    p.add_argument("--train", action="store_true",
                   help="run the train: every waiting request with a green form in one "
                        "candidate and one gate; the next train follows by itself")
    p.add_argument("--now", action="store_true",
                   help="merge <S> --now: this one strand alone and at once, before the next "
                        "train (a tool fix of a running wave)")
    p.add_argument("--strand")
    p.add_argument("--batch", help="S1,S2,... in one candidate; a red batch bisects")
    p.add_argument("--wave")
    p.add_argument("--repo", default="meclaw")
    p.add_argument("--host", help="the lane the merge gate runs on")
    p.add_argument("--no-pre", action="store_true")
    p.add_argument("--reason")
    p.add_argument("--no-close", action="store_true")
    p.add_argument("--dequeue", action="store_true",
                   help="drop the strand's queued rows; an offer to it passes on")
    p.add_argument("--wait", action="store_true",
                   help="queued: block until the tree lease is released (no exit 3); "
                        "MECLAW_ADMISSION_WAIT_SECS ends it")
    p.add_argument("--release", metavar="X.Y.Z",
                   help="the wave's last merge: append the release cut commit (RT2)")
    p.add_argument("--intro", metavar="FILE",
                   help="with --release: the intro paragraph of the released section")
    p.add_argument("--release-gate-follows", action="store_true",
                   help="with --release: skip the candidate gate, the release gate "
                        "(release.sh prepare) follows at once (V8)")
    p.add_argument("--check", action="store_true",
                   help="list every gap the merge would be refused at, read-only, no lease "
                        "(w1 antrag); exit 0 = ready")
    p.add_argument("--if-stack", action="store_true",
                   help="with --check: only for a branch that carries other strands")
    p.add_argument("--db")
    p.set_defaults(func=_cmd_merge)
    c = sub.add_parser("close", help="the issue's English close comment (GH #1107)")
    c.add_argument("--strand")
    c.add_argument("--wave")
    c.add_argument("--report")
    c.add_argument("--do", action="store_true")
    c.set_defaults(func=_cmd_close)
