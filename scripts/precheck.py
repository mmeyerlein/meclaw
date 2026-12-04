#!/usr/bin/env python3
"""meclaw -- the cheap form checks of a diff, before anything takes the lock.

WHY THIS EXISTS
===============
A gate run that goes red on form costs the same as one that goes red on
behaviour: the queue in front of the shared cargo lock, then the build, then
the wait. Measured over the waves H2, H3 and G0: four of twenty-three red
strand runs (5 771 s of gate time) were pure form -- a forgotten `cargo fmt`,
the sheet two hundred bytes over its ceiling, an ADR without its anchor line.
Fifty of a hundred and eleven review findings were form as well, and each of
those costs a fix round on top.

None of it needs a build. `rustfmt` reads a file, the sheet is a byte count,
an anchor line is a `grep`. This module is the station that says so in
seconds, before the run joins the queue -- station `precheck`, scope `form`,
no cargo, and the FIRST station of a strand, an integration pass and a release.
Which modes plan it, and why ci does not, is in the docstring of
`gate_plan.py`: the stations live there and nowhere else.

WHAT IT GRADES
==============
RED -- the run stops for these, because the tree is wrong and every later
station would grade it anyway:

    fmt             `rustfmt --check` on the changed `.rs` files. Not
                    `cargo fmt`: that resolves the workspace and wants the
                    lock. The edition comes from the root manifest.
    sheet-cap       the shipped sheet, stripped by the rule of
                    `display_sheet_strip.py`, against the ceiling the lock
                    `gh669_every_class_the_screen_writes_has_a_rule` holds --
                    minus the air that lock reserves. A lower bound on the
                    shell (the shell adds its own markup around the sheet), so
                    this is the early warning and that lock is the verdict.
    adr-pinned-by   an ADR without the `Pinned-by:` line that names the test
                    or symbol carrying the decision (development-rules § 2b).
    root-files      a `scripts/` path a test READS that the export does not
                    carry (`ROOT_FILES`), whichever half of the pair the diff
                    carries. Green here, red in the published tree an hour
                    later -- the R2c class, found by a review in wave G0
                    instead of by a gate.
    docs-twin       `docs/X.md` changed without `docs/X.en.md`, or the other
                    way round, where both faces exist. The export compares
                    them for structural equality; half a change is a red gate.
    reasoning-effort
                    an eval call to the local model lane under `workshop/`
                    that names no thinking depth, or a forbidden one. The
                    server reads the effort only as a top-level
                    `reasoning_effort` and drops a nested one without a word,
                    so a caller that says nothing measures the server's
                    default (GH #865). The rules are private to the tree that
                    has the evals: `workshop/tools/check_reasoning_effort.py`.
    test-bans       the testing bans of `.config/testing-bans.toml` on the
                    ADDED statements of test code (`scripts/testing_bans.py`,
                    VORGABEN § 5.4, ADR-0050). An exception names an owner
                    ruling from `.config/testing-rulings.toml`; a used one is
                    a NOTE `test-ban-exception`. NOTE `no base` without a
                    merge base, NOTE `ruff missing, regex fallback` while the
                    Python bans run as regex.
    testing-rules   the change reservation of the bans (VG § 5.7): a diff
                    that loosens the ban data, adds to the legacy flaky list,
                    drops a ruff or clock ban, or changes § 11 of the
                    development rules, without `MECLAW_TESTING_RULES_RULING`
                    naming a register entry that covers the file; a strand
                    diff on the register; in integration or release a register
                    commit that changes other files.
    kdf-off-worker  a call in crate code (`crates/*/src/`, test modules
                    aside) that runs the vault's argon2id derivation on a
                    runtime worker (GH #1216): `MasterKey::derive` (call or
                    pointer) or `user_channel::add` outside the sync functions
                    of `KDF_SYNC_SITES`, an alias of `MasterKey`, or the sync
                    vault CLI (`vault_cli::run`, braced imports included)
                    called from the async entry. Inline, the
                    burst held the colony task in the worker's LIFO slot until
                    the watchdog ended the process; no behaviour test sees the
                    call site deterministically, so the form is the lock.
    recheck-mode    a re-check script under `plans/<wave>/recheck/` this diff
                    commits (or leaves untracked) with mode 100755. The merge
                    keeps the strand receipt only over 100644 files (ruling
                    "100644 on both sides", `turnaround.reuse_tree`), so an
                    executable script written after the gate refused the merge
                    with `receipt_not_branch_head` (GH #1199 e: 13 of 43
                    re-check files on master 15.10. were 100755). The wave
                    commits them 100644 and runs them with bash/python3
                    (PREAMBLE § 6.13). A script the merge base already carries
                    unchanged is not this diff's.
    wave-name       an added line of code (`turnaround.PY_READERS`, every
                    crate file of `REUSE_TESTS`) that names a file a commit
                    after the gate may change (`turnaround.allowlisted`, each
                    such file of every `plans/welle-*` on disk that section
                    Live of `plans/README.md` does not name as closed by
                    `wave close`, `wave.live_closed`) by a needle of
                    the merge's own reader rule (`turnaround._needles`, matched
                    by `_bounded`): the wave directory whole, a directory of
                    it (`plans/<wave>/berichte`, `.../berichte/*.md`,
                    `<wave>/straenge/`), the file's path or its file name.
                    That file reads it, so each such commit voided the receipt
                    and the pre stamp (`receipt_not_branch_head`; class K-R2,
                    a doc comment in `writer.rs`, then a test comment in the
                    batch merge 17.10.). A placeholder (`<wave>`, `<S>`) or a
                    file no commit after the gate changes names none. Added
                    lines only. The file name alone counts only in a file that
                    also names that wave (`turnaround._wave_token`, GH #1343:
                    a fixture of a test wave reads no live wave's report).
    wall-clock      an ADDED line of product code (`crates/*/src/**` without
                    meclaw-testing and test items, `templates/**` scripts and
                    every `script_inline`) that reads the wall clock directly
                    -- Rust: the path form `Type::method` of the `wall:`
                    rows of `.github/gates/clock-bans/clippy.toml`
                    (`SystemTime::now`, `SystemTime::elapsed(&t)`, chrono
                    `Utc::now`/`Local::now`; `.elapsed()` on a value is the
                    typed unwrap ratchet's, not this rule's); Python
                    `time.time`, `datetime.now`/`utcnow`; JS `Date.now`,
                    `new Date()` -- without a marker `wall-clock: <param|env>`
                    naming a test override the tree carries (a param or an
                    env, never a word of the read line; `scripts/wall_clock.py`). The
                    session keeper's night window read the clock, and ~24
                    tests were red only between 22:00 and 04:00 UTC
                    (K-UHREN); the testing bans see test code only. Stock
                    lines are not graded. NOTE `no merge base` without one.
    fixed-caps      a fixed window, budget or rate value in product code
                    (`templates/**` configs, scripts and every
                    `script_inline`, `crates/*/src/**`, `examples/**`) that
                    no rule of `scripts/fixed_caps_rules.json` justifies and
                    the baseline `scripts/fixed_caps_baseline.json` does not
                    hold (`scripts/fixed_caps.py`, GH #1532): the model's
                    catalog row sizes the window, a fixed number outlives
                    every model change. A rule is a structure condition with
                    its reason (a marked block, a function it calls, a key the
                    cell reads), never a list of paths. A diff that touches
                    the check, its rules or its baseline grades the whole
                    scope; a baseline entry the tree lost is then a NOTE.
    text-width      an ADDED line of a public text the export carries that is
                    wider than its form: a prose line of a `docs/**` or
                    `templates/**/README.md` page over 120 characters, where the
                    page is wrapped (a paragraph runs over two lines -- a page
                    written one paragraph per line has no width to keep); a
                    `///`/`//!` line of a crate source over 100 (GH #1688,
                    Leser form K7). Tables and code blocks are not prose.

NOTE -- read, do not stop. These are the review findings that repeat, and a
note before the review is a fix round saved:

    changelog-mark  a release block that names no issue, beside a diff that
                    changes a crate or a template version.
    changelog-missing
                    a crate (`Cargo.toml`) or template (`template.json`)
                    version this diff moves while CHANGELOG.md is not in the
                    diff (GH #1688, Leser form K1).
    since-sentence  a `since <version>` in a template README naming a version
                    NEWER than that template's own: a sentence written for a
                    release that has not happened (§ 4a).
    since-doc       a ``since `<template>@<version>` `` in `docs/` naming a
                    version that template has not reached, or the one THIS
                    diff bumps it to -- the shape of the finding that cost the
                    `voice-grace` strand its first review, where the sentence
                    moved onto the new number instead of naming the release
                    the behaviour arrived in.
    run-artefact    a run artefact (`last_run.json`) or a symlink in the diff.
                    Four incidents, each one a commit taken back or a review
                    round, none of them a lost gate run.
    name-pattern    the export's R5 patterns in a file that TRAVELS. The full
                    audit stays the verdict; this is the half that costs a
                    second.
    plan-cap        a strand's part of a plan over the 600 lines of
                    development-rules § 1 (ruling R-P1, 2026-09-19). The
                    parts themselves only, never a subdirectory under them:
                    `plan-parts/voll/` is where a wave keeps the un-shortened
                    copy as its record. A nudge, not a lock -- a planning
                    commit is often made without a gate, so the note speaks
                    only when the part is in a run's diff.

WHAT IT IS NOT
==============
It is not a second opinion on a station that already exists. `fmt` here reads
the changed files and cannot see a workspace-wide reformat; the `fmt` station
still runs. The point is WHEN: this one costs seconds and runs before the
queue, so a form finding is a fix and not a run.

A check whose input is missing says nothing. The published tree has no
`plans/`, so `root-files` and `name-pattern` -- both of which read the
export's own lists -- fall silent there rather than inventing a verdict. The
same holds for `reasoning-effort`: it has no `workshop/` there, neither the
rules nor anything they grade.

USAGE
=====
    precheck.py (--files-from FILE | --files PATH...) [--repo DIR]
    precheck.py --close WAVE_DIR      the close check of a wave folder

`--files-from -` reads paths from stdin, one per line. Output is one line per
finding:

    <RED|NOTE> <check>: <message>

Exit 1 when a RED finding was printed, 0 otherwise -- so notes alone leave the
station green, and the runner echoes them beside its GATE line.
"""

import argparse
import collections
import functools
import os
import re
import shutil
import subprocess
import sys

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

Finding = collections.namedtuple("Finding", "level check message")

# The sheet, its ceiling and the air the Rust lock reserves under it. Both
# numbers are that lock's
# (`crates/meclaw-cells/tests/misc_5/gh669_every_class_the_screen_writes_has_a_rule.rs`):
# the ceiling has been raised three times, each time once and with a reason,
# and the air is a floor of its own since wave G -- what is left under the
# ceiling belongs to the next wave, not to whoever gets there first.
SHEET = "templates/display/compose/display-dna.css"
SHEET_CEILING = 98_000
SHEET_AIR = 3_000

# A strand's part of a plan, and the ceiling development-rules § 1 puts on it.
# The measurement behind the number: the builders of one wave opened 12 % of
# its 16 712 plan lines, and over three waves they recorded 188 rulings of
# their own -- the lines past the cap were read by nobody and decided nothing.
# The pattern holds the parts themselves and no subdirectory under them:
# `voll/` is the un-shortened copy a wave keeps as its record (wave G kept
# four), and grading the record would make the exemption unusable.
_PLAN_PART = re.compile(r"^plans/[^/]+/plan-parts/[^/]+\.md$")
PLAN_PART_CAP = 600

# The edition rustfmt parses with when the root manifest does not say.
EDITION_FALLBACK = "2021"

# Where the export keeps the two lists this module borrows.
MAKE_EXPORT = os.path.join("plans", "export-fixtures", "make_export.py")

# The private rules of the `reasoning-effort` check. `workshop/` never travels,
# so the published tree has neither the module nor anything it would grade.
REASONING_EFFORT_RULES = os.path.join("workshop", "tools", "check_reasoning_effort.py")

# Roots that never travel (the export's FORBIDDEN_PREFIX). A file under one of
# them may carry anything: R5 is about the tree that is published.
NEVER_TRAVELS = re.compile(r"^(plans|ideas|archive|workshop)/")
# Where a repository without an export (soul2me, orga-hive) keeps its plans.
SATELLITE_PLANS = "docs/plans/"

_ADR = re.compile(r"^plans/adr/\d{4}-.*\.md$")
_ISSUE_MARK = re.compile(r"#\d+")
_VERSION = re.compile(r"^(\d+)\.(\d+)\.(\d+)$")
# `since 1.0.1`, ``since `3.4.0` ``, ``since `collector@2.1.1` `` -- and not
# `since GH #556`, which is an issue and not a version. Case-insensitive
# because the sentence is nearly always sentence-initial: `templates/assistant`
# alone writes `Since <version>` three times, and a case-sensitive pattern read
# none of them.
_SINCE = re.compile(r"\bsince\s+`?(?:([a-z0-9-]+)@)?(\d+\.\d+\.\d+)`?", re.IGNORECASE)


# --- the checks -------------------------------------------------------------

def check_fmt(files, repo):
    """`rustfmt --check` over the changed sources that still exist.

    Only under `crates/`: those are the workspace members, and they are what
    `cargo fmt --all` covers. The kata fixtures under `workshop/evals/` are
    Rust and are deliberately not formatted -- they are the input of a
    measurement, not a member of this workspace.
    """
    rust = [f for f in files
            if f.endswith(".rs") and f.startswith("crates/")
            and os.path.isfile(os.path.join(repo, f))]
    if not rust or not shutil.which("rustfmt"):
        return
    res = subprocess.run(
        ["rustfmt", "--check", "--edition", workspace_edition(repo)] + rust,
        cwd=repo, capture_output=True, text=True)
    if res.returncode == 0:
        return
    # rustfmt names what it would rewrite as `Diff in <absolute path>:<line>:`.
    # Both the absolute path and the line belong to rustfmt, not to a finding a
    # reader of this repository should be able to type.
    named = sorted({_relative(m.group(1), repo) for m in
                    re.finditer(r"^Diff in (.+?)(?::\d+:)?\s*$",
                                res.stdout, re.MULTILINE)})
    if named:
        yield Finding("RED", "fmt",
                      "rustfmt would rewrite %s -- run `cargo fmt`" % ", ".join(named))
        return
    # An exit of 1 is not by itself a formatting finding. rustfmt returns it
    # when it could not format at all -- a syntax error, an unresolvable `mod`
    # -- and then it names nothing and says why on stderr. Answering that with
    # "run `cargo fmt`" sends the strand after a fix that changes nothing, in
    # the FIRST station of the run.
    detail = " / ".join(res.stderr.strip().splitlines()[-3:])
    yield Finding("RED", "fmt",
                  "rustfmt could not read %s: %s"
                  % (", ".join(rust), detail or "exit %d, no output" % res.returncode))


def _relative(path, repo):
    """A path rustfmt printed, as this repository spells it."""
    try:
        rel = os.path.relpath(os.path.realpath(path), os.path.realpath(repo))
    except ValueError:           # pragma: no cover -- different drives, not here
        return path
    return path if rel.startswith("..") else rel.replace(os.sep, "/")


def workspace_edition(repo):
    """The edition of the root manifest, so rustfmt parses what cargo parses."""
    try:
        with open(os.path.join(repo, "Cargo.toml"), encoding="utf-8") as fh:
            m = re.search(r'^\s*edition\s*=\s*"([^"]+)"', fh.read(), re.MULTILINE)
    except OSError:
        return EDITION_FALLBACK
    return m.group(1) if m else EDITION_FALLBACK


def check_sheet_cap(files, repo):
    """The shipped sheet against the ceiling, with the wave's air kept free."""
    if SHEET not in files:
        return
    text = _read(os.path.join(repo, SHEET))
    if text is None:
        return
    shipped = len(_strip_sheet(text).encode("utf-8"))
    limit = SHEET_CEILING - SHEET_AIR
    if shipped > limit:
        yield Finding("RED", "sheet-cap",
                      "the stripped sheet weighs %d B, over the %d B a wave may use "
                      "(ceiling %d B minus %d B of air)"
                      % (shipped, limit, SHEET_CEILING, SHEET_AIR))


def _strip_sheet(text):
    """The rule of `display_sheet_strip.py` -- asked, never restated."""
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    try:
        import display_sheet_strip
    except ImportError:          # pragma: no cover -- the file travels with us
        return text
    return display_sheet_strip.strip(text)


def check_adr_pinned_by(files, repo):
    """Every ADR names the test or symbol that carries its decision."""
    for path in files:
        if not _ADR.match(path):
            continue
        text = _read(os.path.join(repo, path))
        if text is None or "Pinned-by:" in text:
            continue
        yield Finding("RED", "adr-pinned-by",
                      "%s has no `Pinned-by:` line -- name the test or symbol "
                      "that carries the decision" % path)


def check_root_files(files, repo):
    """A `scripts/` path a test READS must be in the export's `ROOT_FILES`.

    Three narrowings, and each one is a false positive the tree already
    carries. The path must appear as a WHOLE string literal (`"scripts/x.py"`)
    -- four tests name a script inside a longer failure message, which the
    published tree never executes. Comment lines do not count, for the same
    reason. And a test that GUARDS the path -- `.exists()` on the literal, or
    on the name it was bound to -- skips cleanly where the file is absent,
    which is the answer the export accepts elsewhere (its `PRESENCE_GUARD`).

    What is left is the shape that cost wave G0 a review finding: a constant
    holding the path, read unconditionally, with the file missing from
    `ROOT_FILES`. Green in this tree, red in the published one.

    BOTH DIRECTIONS. The diff may carry the script, and it may carry the test
    instead -- a new test reading a script that has been sitting there
    unexported for a year is the same defect seen from the other side, and
    grading only the `scripts/` paths of the diff makes that half invisible.
    """
    scripts = sorted(set(f for f in files if f.startswith("scripts/"))
                     | _scripts_named_by(files, repo))
    if not scripts:
        return
    export = _export(repo)
    root_files = getattr(export, "ROOT_FILES", None) if export else None
    if root_files is None:
        return
    for path in scripts:
        if path in root_files or not os.path.isfile(os.path.join(repo, path)):
            continue
        readers = _tests_reading(repo, path)
        if readers:
            yield Finding("RED", "root-files",
                          "%s is read by %s but missing from ROOT_FILES in %s -- "
                          "the published tree would not carry it (R2c)"
                          % (path, ", ".join(sorted(readers)), MAKE_EXPORT))


_IS_TEST = re.compile(r"^(scripts/tests/|crates/[^/]+/tests/)")
_SCRIPT_LITERAL = re.compile(r'"(scripts/[A-Za-z0-9_./-]+)"')


def _scripts_named_by(files, repo):
    """The `scripts/...` literals of the test sources this diff changes."""
    out = set()
    for path in files:
        if not _IS_TEST.match(path):
            continue
        text = _read(os.path.join(repo, path))
        if text is not None:
            out.update(_SCRIPT_LITERAL.findall(text))
    return out


def check_docs_twin(files, repo):
    """Both language faces of a page move in the same change.

    The realistic false alarm of the five red checks: a typo fixed in one face
    alone is structurally equal and would not tear the export gate, but it is
    red here. The house rule is that both faces move together (AGENTS.md rule
    7), so the check follows the rule rather than the gate -- and this is the
    line to remember when it fires on a one-word change.
    """
    seen = set(files)
    for path in files:
        twin = _twin(path)
        if twin is None or twin in seen:
            continue
        if not os.path.isfile(os.path.join(repo, twin)):
            continue
        if not os.path.isfile(os.path.join(repo, path)):
            continue
        yield Finding("RED", "docs-twin",
                      "%s changed without %s -- the export compares the two faces "
                      "for structural equality" % (path, twin))


def _twin(path):
    if not path.startswith("docs/") or not path.endswith(".md"):
        return None
    if path.endswith(".en.md"):
        return path[:-len(".en.md")] + ".md"
    return path[:-len(".md")] + ".en.md"


def check_reasoning_effort(files, repo):
    """An eval call to the local model lane names its thinking depth (GH #865).

    The rules and the reasons for its two exemptions live in the module this
    borrows, beside the evals they grade; this is only the door into the
    station, so a new caller without the field is red before the build queue
    instead of a measurement taken at the server's default. Silent where the
    module does not exist.
    """
    rules = _reasoning_effort_rules(repo)
    if rules is None:
        return
    for line in rules.scan(files, repo):
        yield Finding("RED", "reasoning-effort", line)


@functools.lru_cache(maxsize=4)
def _reasoning_effort_rules(repo):
    """The private rules module, or None where the tree has none."""
    path = os.path.join(repo, REASONING_EFFORT_RULES)
    if not os.path.isfile(path):
        return None
    import importlib.util
    spec = importlib.util.spec_from_file_location("meclaw_check_reasoning_effort", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def check_test_bans(files, repo):
    """The testing bans on the added lines of test code (`scripts/testing_bans.py`)."""
    yield from _testing_bans().scan(files, repo, base=_base(repo))


def check_testing_rules(files, repo):
    """The change reservation of the testing bans (VORGABEN § 5.7)."""
    yield from _testing_bans().rules(files, repo, base=_base(repo))


def _base(repo):
    """The merge base the locks grade against; the module's own reader without them."""
    if _locks is not None:
        return _locks.merge_base(repo)
    return _testing_bans().merge_base(repo)


def _testing_bans():
    import testing_bans
    return testing_bans


def check_changelog_mark(files, repo):
    """A release block beside a crate or template change names its issue."""
    if "CHANGELOG.md" not in files:
        return
    if not any(f.startswith("crates/") or
               (f.startswith("templates/") and f.endswith("/template.json"))
               for f in files):
        return
    text = _read(os.path.join(repo, "CHANGELOG.md"))
    if text is None:
        return
    block = _newest_block(text)
    if block and not _ISSUE_MARK.search(block):
        yield Finding("NOTE", "changelog-mark",
                      "the newest CHANGELOG block names no issue (`GH #<n>`), "
                      "beside a diff that changes a crate or a template version")


def _newest_block(text):
    """The first `## [...]` section that carries anything but its heading."""
    parts = re.split(r"^## ", text, flags=re.MULTILINE)[1:]
    for part in parts:
        body = part.split("\n", 1)[1] if "\n" in part else ""
        if body.strip():
            return part
    return ""


def check_since_sentence(files, repo):
    """A since-sentence in a template README, against that template's version.

    What this one catches is the FORWARD half: a sentence written for a version
    the template has not reached. The backward half -- a sentence pulled onto
    the version the diff bumps to -- is `check_since_doc`, because that is the
    shape the `voice-grace` finding had and it is a different comparison.
    """
    for path in files:
        parts = path.split("/")
        if len(parts) < 3 or parts[0] != "templates" or parts[-1] != "README.md":
            continue
        name = parts[1]
        own = _template_version(repo, name)
        if own is None:
            continue
        text = _read(os.path.join(repo, path))
        if text is None:
            continue
        others = _template_names(repo) - {name}
        for line in text.splitlines():
            for named, version in _SINCE.findall(line):
                if named and named != name:
                    continue                  # `since \`collector@2.1.1\``
                # A bare version belongs to whatever the sentence is about,
                # and a sentence that names another template is about that
                # one: "`memory-hive` has had since 2.2.0" is its version,
                # not this README's.
                if not named and any(re.search(r"\b%s\b" % re.escape(o), line)
                                     for o in others):
                    continue
                if _as_tuple(version) > own:
                    yield Finding(
                        "NOTE", "since-sentence",
                        "%s says `since %s` while %s/template.json is at %s -- "
                        "a since-sentence names what shipped (§ 4a)"
                        % (path, version, "templates/" + name, _dotted(own)))


def check_since_doc(files, repo):
    """A `<template>@<version>` since-sentence in `docs/`, against that template.

    The finding that cost `voice-grace` its first review stood in
    `docs/cell-types.md` (and its twin): ``since `voice@2.0.4` `` for a
    behaviour that shipped in 2.0.3, written in the diff that bumped the
    template to 2.0.4. Two ways to name a version that does not carry the
    behaviour, and both are read here: one the template has not reached, and
    one THIS diff is bumping to -- a sentence that moves with the bump names
    the release beside it rather than the one it describes (§ 4a).

    The second half is a NOTE and not a verdict on purpose: a page that
    documents genuinely new behaviour in the diff that ships it looks the same
    from here. Only the strand knows which release the behaviour arrived in,
    which is the question this line asks.
    """
    for path in files:
        if not path.startswith("docs/") or not path.endswith(".md"):
            continue
        text = _read(os.path.join(repo, path))
        if text is None:
            continue
        for line in text.splitlines():
            for named, version in _SINCE.findall(line):
                own = _template_version(repo, named) if named else None
                if own is None:
                    continue           # a bare version names no template
                bumped = "templates/%s/template.json" % named in files
                if _as_tuple(version) > own:
                    why = "templates/%s is at %s" % (named, _dotted(own))
                elif _as_tuple(version) == own and bumped:
                    why = ("this diff bumps templates/%s to %s -- a since-sentence "
                           "names the release the behaviour arrived in" % (named, version))
                else:
                    continue
                yield Finding("NOTE", "since-doc",
                              "%s says `since %s@%s` while %s"
                              % (path, named, version, why))


def _dotted(version):
    return ".".join(str(n) for n in version)


@functools.lru_cache(maxsize=4)
def _template_names(repo):
    """The catalogue's directory names -- who a bare version could belong to."""
    root = os.path.join(repo, "templates")
    if not os.path.isdir(root):
        return frozenset()
    return frozenset(n for n in os.listdir(root)
                     if os.path.isdir(os.path.join(root, n)))


def _template_version(repo, name):
    text = _read(os.path.join(repo, "templates", name, "template.json"))
    if text is None:
        return None
    m = re.search(r'"version"\s*:\s*"([^"]+)"', text)
    return _as_tuple(m.group(1)) if m else None


def _as_tuple(version):
    m = _VERSION.match(version)
    return tuple(int(n) for n in m.groups()) if m else (0, 0, 0)


def check_run_artefact(files, repo):
    """Run artefacts and symlinks belong to a run, not to a commit."""
    ignored = _ignored_paths()
    for path in files:
        full = os.path.join(repo, path)
        if path in ignored:
            yield Finding("NOTE", "run-artefact",
                          "%s is a run artefact -- `git checkout --` it before the "
                          "commit, or it travels with a verdict of its own" % path)
        elif os.path.islink(full):
            yield Finding("NOTE", "run-artefact",
                          "%s is a symlink -- the runner makes one per worktree and "
                          "it does not belong in the diff" % path)


@functools.lru_cache(maxsize=1)
def _ignored_paths():
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    try:
        import gate_plan
    except ImportError:          # pragma: no cover -- it travels with us
        return frozenset()
    return frozenset(gate_plan.IGNORED)


def check_plan_cap(files, repo):
    """A plan part past its cap: read it, do not stop for it."""
    for path in files:
        if not _PLAN_PART.match(path):
            continue
        text = _read(os.path.join(repo, path))
        if text is None:
            continue
        lines = len(text.splitlines())
        if lines > PLAN_PART_CAP:
            yield Finding("NOTE", "plan-cap",
                          "%s is a plan part over the cap (R-P1): %d lines, "
                          "cap %d -- contracts, the task list and the tests, "
                          "code only where the form is otherwise unclear"
                          % (path, lines, PLAN_PART_CAP))


# GH #1216: argon2id is a CPU burst of milliseconds idle and seconds under
# load. On a runtime worker it held the colony task in that worker's LIFO slot
# past the watchdog window at boot. The async paths reach it only off the
# worker; these are the call forms that would put it back, each with the files
# where the sync form is the right one and why.
_CRATE_SRC = re.compile(r"^crates/[^/]+/src/.+\.rs$")
# Only an inline test module ends the graded part: `mod tests;` declares a
# file elsewhere and the production code below it still counts (GH #1216, H4).
_TEST_MODULE = re.compile(
    r"^#\[cfg\(test\)\]\s*\n(?:[ \t]*#\[[^\n]*\]\s*\n)*[ \t]*mod\s+\w+\s*\{",
    re.MULTILINE)
# A string or char literal first, so a `//` inside one (a URL) is no comment
# and cannot hide a call later on its line (re-check fix2 H1).
_LITERAL_OR_COMMENT = re.compile(
    r'r(#*)"(?:.|\n)*?"\1|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\\n])\'|//[^\n]*')
_ENCLOSING_FN = re.compile(r"\bfn\s+(\w+)")
# An async block inside a sync site runs on a runtime worker (re-check fix2 H1).
_ASYNC_BLOCK = re.compile(r"\basync\s+(?:move\s+)?\{|\basync\s+(?:move\s+)?\|")
# (pattern, name, {path: {fn: why}}, instead, only these files or None). A
# sync site is one function in one file, never a whole file: a later
# `async fn` beside it stays graded, and so does an async block inside it.
KDF_SYNC_SITES = (
    # Without the paren: a function pointer (`let f = MasterKey::derive;`)
    # puts the same call back.
    (re.compile(r"\bMasterKey::derive\b(?!_)"),
     "MasterKey::derive",
     {"crates/meclaw-cells/src/vault/user_channel.rs": {
          "add": "sync by design; its production caller is the vault CLI's "
                 "blocking half, reached only through `vault_cli::run_off_worker`"}},
     "use `MasterKey::derive_off_worker(..).await`",
     None),
    # Inside `impl MasterKey` the type is `Self`: a new `async fn` there
    # calling `Self::derive` puts the burst back (re-check fix2 H1).
    (re.compile(r"\bSelf::derive\b(?!_)"),
     "Self::derive",
     {"crates/meclaw-cells/src/vault/crypto.rs": {
          "derive_off_worker": "the one road off the worker: `spawn_blocking`"}},
     "use `Self::derive_off_worker(..).await`",
     {"crates/meclaw-cells/src/vault/crypto.rs"}),
    # An alias hides every later call from the pattern above.
    (re.compile(r"\bMasterKey\s+as\b|\btype\s+\w+\s*=\s*(?:\w+::)*MasterKey\b"),
     "an alias of MasterKey",
     {},
     "name `MasterKey` and call `derive_off_worker(..).await`",
     None),
    # A glob import brings in the sync `run`/`add` under a bare name.
    (re.compile(r"\b(?:vault_cli|user_channel)::\*"),
     "a glob import of vault_cli or user_channel",
     {},
     "import the names one by one and reach the sync half through "
     "`vault_cli::run_off_worker(..).await`",
     None),
    (re.compile(r"\bvault_cli::run\b(?!_)|\bvault_cli::\{[^}]*\brun\b(?!_)"),
     "vault_cli::run",
     {},
     "call `vault_cli::run_off_worker(..).await` from async code",
     None),
    # `user_channel::add` derives inline: a second async caller would put the
    # burst back one hop away.
    (re.compile(r"\buser_channel::add\b|\buser_channel::\{[^}]*\badd\b"),
     "user_channel::add",
     {"crates/meclaw-cli/src/vault_cli.rs": {
          "run": "the CLI's blocking half, spawned by `run_off_worker`"}},
     "reach it through `vault_cli::run_off_worker(..).await`",
     None),
)


_RECHECK = re.compile(r"^plans/[^/]+/recheck/")


def check_recheck_mode(files, repo):
    """A re-check script this diff makes 100755 (see the module docstring)."""
    paths = [p for p in files if _RECHECK.match(p)]
    if not paths:
        return
    base = _locks.merge_base(repo) if _locks is not None else None
    for path in paths:
        entry = _tree_entry(repo, None, path)
        if entry is None:            # untracked (or no repository): the file decides
            full = os.path.join(repo, path)
            if (os.path.islink(full) or not os.path.isfile(full)
                    or not os.stat(full).st_mode & 0o111):
                continue
            entry = ("100755", None)
        if entry[0] != "100755":
            continue
        if base and _tree_entry(repo, base, path) == entry:
            continue
        yield Finding("RED", "recheck-mode",
                      "%s is mode 100755: recheck scripts are committed 100644 and "
                      "run with bash/python3 -- chmod -x %s (and git add it)"
                      % (path, path))


def _turnaround():
    from pipeline import turnaround
    return turnaround


def _wave_reader_scope(path):
    """Code `turnaround` reads as a reader of `plans/`: `PY_READERS` (Python and
    shell under `scripts/`, Python under `workshop/`) and `REUSE_TESTS` (every
    crate file, Rust tests and `src/` alike)."""
    ta = _turnaround()
    globs = [g.split(")", 1)[1] if g.startswith(":(") else g
             for g in ta.PY_READERS + ta.REUSE_TESTS]
    gp = ta._gate_plan()
    return any(gp._matches(path, g) for g in globs)


def _wave_dirs(repo):
    """The open wave directories under `plans/` -- the `plans/welle-*` of
    `turnaround.NEUTRAL` and every wave section Live names as running
    (`_running_waves`), but the closed ones (`_closed_waves`); none without
    `plans/` (the published tree). The merge judges the post-gate commits of
    its own wave, a closed one gets none (re-check fr4 d0f8f69e8 M1). GH #1294
    (K2): the glob alone missed every wave without the `welle-` prefix -- the
    running undated wave of GH #1294 got no needle."""
    import fnmatch
    globs = {g.split("/")[1] for g in _turnaround().NEUTRAL}
    try:
        names = os.listdir(os.path.join(repo, "plans"))
    except OSError:
        return []
    closed, running = _closed_waves(repo), _running_waves(repo)
    return sorted(n for n in names
                  if (n in running or any(fnmatch.fnmatchcase(n, g) for g in globs))
                  and os.path.isdir(os.path.join(repo, "plans", n)) and n not in closed)


def _running_waves(repo):
    """The waves section Live of `plans/README.md` names as running
    (`wave.live_running`, the reader `strand.sh wave_dir` asks); none when the
    file or its table is unreadable -- the `welle-*` glob still counts."""
    from pipeline import wave
    try:
        with open(os.path.join(repo, "plans", "README.md"), encoding="utf-8") as fh:
            return set(wave.live_running(fh.read()))
    except (OSError, UnicodeDecodeError, ValueError):
        return set()


def _closed_waves(repo):
    """The waves `wave close` closed: the Built rows of section Live in
    `plans/README.md` (`wave.live_closed`); none when the file or its table is
    unreadable -- a wave without such a row counts as open (fail-closed)."""
    from pipeline import wave
    try:
        with open(os.path.join(repo, "plans", "README.md"), encoding="utf-8") as fh:
            return set(wave.live_closed(fh.read()))
    except (OSError, UnicodeDecodeError, ValueError):
        return set()


def _post_gate_needles(repo, waves):
    """`[(needle, whole, file, regex, waves)]`: the needles `turnaround._needles`
    reads for each file of `waves` a commit after the gate may change
    (`turnaround.allowlisted`), on disk -- one entry per needle, with the first
    such file it reads, the longest needle first (a finding names the most
    specific one). `waves`: for a file-name needle that counts only beside its
    wave (`turnaround._wave_token`, GH #1343) the regex of every such wave's
    token, else None -- the needle counts anywhere."""
    ta = _turnaround()
    first, tokens, plain = {}, {}, set()
    for wave in waves:
        top = os.path.join(repo, "plans", wave)
        for d, dirs, names in os.walk(top):
            dirs.sort()
            for name in sorted(names):
                rel = os.path.relpath(os.path.join(d, name), repo).replace(os.sep, "/")
                # the wave's own globs: `NEUTRAL` alone is `welle-*` (GH #1294)
                if ta.allowlisted(rel, wave):
                    nt = ta._wave_token(rel)
                    for needle in ta._needles(rel):
                        first.setdefault(needle, rel)
                        if nt and needle == (nt[0], False):
                            tokens.setdefault(needle, set()).add(nt[1])
                        else:
                            plain.add(needle)

    def gate(needle):
        if needle in plain or needle not in tokens:
            return None
        return re.compile("|".join(ta._bounded(t) for t in sorted(tokens[needle])))
    return [(n, whole, rel, re.compile(ta._bounded(n, whole)), gate((n, whole)))
            for (n, whole), rel in sorted(first.items(), key=lambda x: (-len(x[0][0]), x[0]))]


def check_wave_name(files, repo):
    """Fund 4 (class K-R2), re-check fr d4d5b5375 I2: an added line of code that
    `turnaround` reads as a reader of a post-gate file of an open wave
    (`_wave_dirs`)."""
    paths = [p for p in files if _wave_reader_scope(p)
             and os.path.isfile(os.path.join(repo, p))]
    waves = _wave_dirs(repo) if paths else []
    if not waves:
        return
    needles = _post_gate_needles(repo, waves)
    added = _testing_bans().added_lines(repo, _base(repo), paths)
    for path in paths:
        if path not in added:
            continue
        text = _read(os.path.join(repo, path)) or ""
        for n, line in enumerate(text.splitlines(), 1):
            if added[path] is not None and n not in added[path]:
                continue
            hit = next(((needle, whole, rel) for needle, whole, rel, r, w in needles
                        if needle in line and r.search(line)
                        and (w is None or w.search(text))), None)
            if hit is None:
                continue
            needle, whole, rel = hit
            what = ("every file of plans/%s/" % needle) if whole else rel
            yield Finding(
                "RED", "wave-name",
                "%s:%d names `%s` as the merge's reader rule reads it (turnaround rule 8): "
                "a reader of %s, so each commit of it after the gate voids the receipt "
                "and the pre stamp -- write a placeholder (`<wave>`, `<S>`) or name a "
                "file no commit after the gate changes" % (path, n, needle, what))


def _tree_entry(repo, rev, path):
    """`(mode, blob)` of `path` in commit `rev`, or in the index for None."""
    args = (["ls-files", "-s"] if rev is None else ["ls-tree", rev]) + ["--", path]
    res = subprocess.run(["git", "-C", repo, "--literal-pathspecs"] + args,
                         capture_output=True, text=True)
    line = res.stdout.split("\n", 1)[0] if res.returncode == 0 else ""
    if "\t" not in line:
        return None
    meta = line.split("\t", 1)[0].split()
    return (meta[0], meta[1] if rev is None else meta[2])


def _blank_comments(text):
    """Line comments out, offsets and line numbers kept; string and char
    literals stay as they are."""
    return _LITERAL_OR_COMMENT.sub(
        lambda m: " " * len(m.group()) if m.group().startswith("//") else m.group(), text)


def check_wall_clock(files, repo):
    """A new wall-clock read in product code without its test override
    (`scripts/wall_clock.py`, K-UHREN)."""
    import wall_clock
    yield from wall_clock.scan(files, repo, base=_base(repo))


def check_fixed_caps(files, repo):
    """A new fixed window, budget or rate value without a rule that says why
    (`scripts/fixed_caps.py`, GH #1532)."""
    import fixed_caps
    for f in fixed_caps.scan(files, repo, base=_base(repo)):
        yield Finding(f.level, f.check, f.message)


def check_kdf_off_worker(files, repo):
    """A vault key derivation put back onto a runtime worker (GH #1216)."""
    for path in files:
        if not _CRATE_SRC.match(path):
            continue
        text = _read(os.path.join(repo, path))
        if text is None:
            continue
        head = _blank_comments(_TEST_MODULE.split(text, maxsplit=1)[0])
        for pattern, name, sync_sites, instead, only in KDF_SYNC_SITES:
            if only is not None and path not in only:
                continue
            allowed = sync_sites.get(path, {})
            for m in pattern.finditer(head):
                fns = list(_ENCLOSING_FN.finditer(head, 0, m.start()))
                if (fns and fns[-1].group(1) in allowed
                        and not _ASYNC_BLOCK.search(head, fns[-1].end(), m.start())):
                    continue
                line = head.count("\n", 0, m.start()) + 1
                yield Finding("RED", "kdf-off-worker",
                              "%s:%d calls %s on a runtime worker (GH #1216: the "
                              "argon2id burst starves the colony task); %s"
                              % (path, line, name, instead))

def check_name_pattern(files, repo):
    """R5 on the files that travel, with the export's own two exemptions.

    The audit is the verdict; this is the half that costs a second. Both
    exemptions are the audit's and are borrowed rather than restated: a line
    whose only hit is the project's own repository URL, and a line the export
    explains in `ALLOWED_HITS`. Without them the check reports 242 lines on a
    clean tree, which is another way of saying it reports nothing.
    """
    export = _export(repo)
    patterns = getattr(export, "NAME_PATTERNS", None) if export else None
    if not patterns:
        return
    compiled = [(re.compile(rx, re.IGNORECASE), why) for rx, why in patterns]
    docs_map = getattr(export, "DOCS_MAP", {})
    allowed = getattr(export, "_is_allowed", lambda path, line: None)
    for path in files:
        if not _travels(export, path):
            continue
        text = _read(os.path.join(repo, path))
        if text is None:
            continue
        # The export greps the EXPORTED tree, where a doc carries its public
        # name -- and its allowance is keyed on that name.
        as_published = docs_map.get(path, path)
        hit = _first_name_hit(text, compiled, allowed, as_published)
        if hit is not None:
            found, why = hit
            yield Finding("NOTE", "name-pattern",
                          "%s carries `%s` (%s) and travels -- the export's R5 "
                          "reads it too" % (path, found, why))


def _first_name_hit(text, compiled, allowed, as_published):
    """The first pattern this file trips on, or None.

    One finding per FILE, and every file is graded: the check used to `return`
    after the first hit of the whole run, so a diff with three burdened files
    named one of them and the other two waited for the next run.
    """
    for line in text.splitlines():
        bare = _OWN_REPO_URL.sub("", line)
        for rx, why in compiled:
            m = rx.search(bare)
            if m and not allowed(as_published, line):
                return m.group(0), why
    return None


# A link to this project's own repository is not a leak: the owner handle
# matches the name pattern, and every issue link in a README carries it. The
# export strips such a link before it grades a line, and so does this. The
# owner is a wildcard on purpose -- naming it here would put the handle into a
# file that travels, which is the very thing R5 reads for.
_OWN_REPO_URL = re.compile(r"github\.com/[^\s)\"'/]+/meclaw[^\s)\"']*")


def _travels(export, path):
    """Whether the export would carry `path` at all.

    `plans/` is the obvious half and the cheap fallback; the rest is the
    export's own answer -- its root list, its swept tree directories, the
    documentation map and the template subset.
    """
    if NEVER_TRAVELS.match(path):
        return False
    if export is None:
        # A satellite (no export) keeps its wave folders under `docs/plans/`
        # (D82 close #1712: text-width graded its reports at 120 columns).
        return not path.startswith(SATELLITE_PLANS)
    if getattr(export, "is_forbidden", lambda _p: False)(path):
        return False
    if path in getattr(export, "ROOT_FILES", ()):
        return True
    if path in getattr(export, "DOCS_MAP", {}):
        return True
    dirs = tuple(d + "/" for d in getattr(export, "TREE_DIRS", ()))
    return bool(dirs and path.startswith(dirs)) or path.startswith("templates/")


# --- the export's own lists -------------------------------------------------

@functools.lru_cache(maxsize=4)
def _export(repo):
    """The export module, or None where it does not exist.

    The export owns the lists this station borrows -- what travels, which
    roots are carried, which names are patterns and which hits are explained.
    They are IMPORTED and never restated: a second copy is a second place one
    of them can be wrong, and the copy is the one that goes stale. `plans/`
    does not travel, so in the published tree there is nothing to import and
    the checks that need it stay quiet rather than invent a verdict.
    """
    path = os.path.join(repo, MAKE_EXPORT)
    if not os.path.isfile(path):
        return None
    import importlib.util
    spec = importlib.util.spec_from_file_location("meclaw_make_export", path)
    module = importlib.util.module_from_spec(spec)
    try:
        spec.loader.exec_module(module)
    except Exception:            # pragma: no cover -- a broken export is audit work
        return None
    return module


# --- reading the tree -------------------------------------------------------

def _read(path):
    try:
        with open(path, encoding="utf-8") as fh:
            return fh.read()
    except (OSError, UnicodeDecodeError):
        return None


@functools.lru_cache(maxsize=4)
def _test_sources(repo):
    """Every test source of the tree, as (label, text).

    The label is what a finding names: `<crate>::<stem>` for a Rust test,
    the path for anything under `scripts/tests/`.
    """
    out = []
    crates = os.path.join(repo, "crates")
    if os.path.isdir(crates):
        for crate in sorted(os.listdir(crates)):
            tests = os.path.join(crates, crate, "tests")
            if not os.path.isdir(tests):
                continue
            for dirpath, _dirs, names in os.walk(tests):
                for fname in sorted(names):
                    if not fname.endswith(".rs"):
                        continue
                    text = _read(os.path.join(dirpath, fname))
                    if text is not None:
                        out.append(("%s::%s" % (crate, fname[:-3]), text))
    own = os.path.join(repo, "scripts", "tests")
    if os.path.isdir(own):
        for fname in sorted(os.listdir(own)):
            if fname.startswith("test_") and fname.endswith(".py"):
                text = _read(os.path.join(own, fname))
                if text is not None:
                    out.append(("scripts/tests/" + fname, text))
    return tuple(out)


_GUARD = re.compile(r"\.(?:exists|is_file|is_dir|try_exists)\(\)")
_BIND = re.compile(r"\b(?:let|const|static)\s+(?:mut\s+)?([A-Za-z_][A-Za-z0-9_]*)\b")


def _tests_reading(repo, path):
    """The tests that read `path` without a guard on it -- see `check_root_files`."""
    literal = '"%s"' % path
    out = set()
    for label, text in _test_sources(repo):
        lines = [("" if line.lstrip().startswith("//") else line)
                 for line in text.splitlines()]
        if not any(literal in line for line in lines):
            continue
        bound = {m.group(1) for m in
                 (_BIND.search(line) for line in lines if literal in line) if m}
        guarded = any(
            _GUARD.search(line)
            and (literal in line
                 or any(re.search(r"\b%s\b" % re.escape(n), line) for n in bound))
            for line in lines)
        if not guarded:
            out.add(label)
    return out


# --- width of the public texts (GH #1688) ------------------------------------
#
# Leser form K7: a guide review counted lines of 128-160 characters, a doc
# comment broke mid-sentence. What a machine knows for sure is the width of a
# line; whether a page keeps one is the page's own form -- a page written one
# paragraph per line has no width to keep, a wrapped one does.

MD_WIDTH = 120
DOC_COMMENT_WIDTH = 100     # rustfmt's max_width, which rustfmt leaves to comments
_DOC_COMMENT = re.compile(r"^\s*//[/!]")
_HUNK = re.compile(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@")
_LIST_OR_HEAD = re.compile(r"^\s*(?:[-*+>#]|\d+[.)])\s")


def _md_prose(text):
    """{line number: line} of the prose of a markdown page: no fence, no table row."""
    out, fence = {}, False
    for n, line in enumerate(text.splitlines(), 1):
        if line.lstrip().startswith(("```", "~~~")):
            fence = not fence
            continue
        if not fence and not line.lstrip().startswith("|"):
            out[n] = line
    return out


def _wide_by_url(line):
    """True when one unbreakable token (a URL, a link target) alone makes
    `line` wider than `MD_WIDTH` (D82 close #1712): the rest fits."""
    tokens = line.split()
    return any("://" in t and len(line) - len(t) <= MD_WIDTH for t in tokens)


def _wrapped(prose):
    """A page whose author wraps: one paragraph runs over two lines."""
    return any(prose.get(n) and prose.get(n + 1) and prose[n].strip() and prose[n + 1].strip()
               and not _LIST_OR_HEAD.match(prose[n + 1]) and not prose[n].lstrip().startswith("#")
               for n in prose)


def _added_lines(repo, base, paths):
    """{path: line numbers this diff adds against `base`} for `paths` -- every
    line of a file `base` does not have. One `git diff`, one `git ls-tree`."""
    res = subprocess.run(["git", "-C", repo, "diff", "-U0", "--no-color", "--no-renames", base, "--"]
                         + list(paths), capture_output=True, text=True)
    added, path = collections.defaultdict(set), None
    for line in (res.stdout if res.returncode == 0 else "").splitlines():
        if line.startswith("+++ "):
            path = line[6:] if line.startswith("+++ b/") else None
            continue
        m = _HUNK.match(line)
        if m and path:
            start, count = int(m.group(1)), int(m.group(2) if m.group(2) is not None else 1)
            added[path].update(range(start, start + count))
    res = subprocess.run(["git", "-C", repo, "ls-tree", "-r", "--name-only", base, "--"] + list(paths),
                         capture_output=True, text=True)
    known = set(res.stdout.splitlines()) if res.returncode == 0 else set(paths)
    for p in paths:
        if p not in known and p not in added:
            text = _read(os.path.join(repo, p)) or ""
            added[p] = set(range(1, len(text.splitlines()) + 1))
    return added


def check_text_width(files, repo):
    """An added line of a public text the export carries, wider than its form:
    `docs/**` and `templates/**/README.md` pages that are wrapped (MD_WIDTH),
    `///` and `//!` lines in crate sources (DOC_COMMENT_WIDTH)."""
    texts = [f for f in files
             if (f.endswith(".md") and (f.startswith("docs/") or
                                        (f.startswith("templates/") and f.endswith("/README.md"))))
             or (f.startswith("crates/") and f.endswith(".rs"))]
    export = _export(repo)
    texts = [f for f in texts if _travels(export, f)]
    if not texts:
        return
    base = _base(repo)
    if not base:
        return
    added_in = _added_lines(repo, base, texts)
    for path in texts:
        added = added_in.get(path)
        if not added:
            continue
        text = _read(os.path.join(repo, path))
        if text is None:
            continue
        if path.endswith(".rs"):
            lines = dict(enumerate(text.splitlines(), 1))
            wide = [(n, len(lines[n])) for n in sorted(added) if n in lines
                    and _DOC_COMMENT.match(lines[n]) and len(lines[n]) > DOC_COMMENT_WIDTH]
            width = DOC_COMMENT_WIDTH
        else:
            prose = _md_prose(text)
            if not _wrapped(prose):
                continue
            wide = [(n, len(prose[n])) for n in sorted(added)
                    if n in prose and len(prose[n]) > MD_WIDTH and not _wide_by_url(prose[n])]
            width = MD_WIDTH
        for n, size in wide:
            yield Finding("RED", "text-width",
                          "%s:%d is %d characters wide, the text keeps %d -- wrap it"
                          % (path, n, size, width))


# --- a moved version without its CHANGELOG line (GH #1688) -----------------------

_CARGO_VERSION = re.compile(r'^version\s*=\s*"([^"]+)"', re.MULTILINE)
_JSON_VERSION = re.compile(r'"version"\s*:\s*"([^"]+)"')


def _show(repo, rev, path):
    res = subprocess.run(["git", "-C", repo, "show", "%s:%s" % (rev, path)],
                         capture_output=True, text=True)
    return res.stdout if res.returncode == 0 else None


def check_changelog_missing(files, repo):
    """A crate or template version this diff moves, without CHANGELOG.md in it."""
    if "CHANGELOG.md" in files:
        return
    marked = [(f, _CARGO_VERSION) for f in files if re.match(r"^(crates/[^/]+/)?Cargo\.toml$", f)]
    marked += [(f, _JSON_VERSION) for f in files if re.match(r"^templates/[^/]+/template\.json$", f)]
    if not marked:
        return
    base = _base(repo)
    if not base:
        return
    for path, pattern in marked:
        now, old = _read(os.path.join(repo, path)), _show(repo, base, path)
        m_now = pattern.search(now or "")
        m_old = pattern.search(old or "")
        if m_now and m_old and m_now.group(1) != m_old.group(1):
            yield Finding("NOTE", "changelog-missing",
                          "%s moves its version %s -> %s and CHANGELOG.md is not in the diff"
                          % (path, m_old.group(1), m_now.group(1)))


NATIVE_CHECKS = (check_fmt, check_sheet_cap, check_adr_pinned_by, check_root_files,
                 check_docs_twin, check_reasoning_effort, check_test_bans,
                 check_testing_rules, check_changelog_mark,
                 check_since_sentence, check_since_doc, check_run_artefact,
                 check_plan_cap, check_name_pattern, check_kdf_off_worker,
                 check_recheck_mode, check_wave_name, check_wall_clock,
                 check_fixed_caps, check_text_width, check_changelog_missing)


def _lock_check(name, fn):
    """A lock of `scripts/pipeline/locks.py` as a precheck check.

    The lock exists once; `pre` and this station call the same function and
    print the same line (`locks.render`). The version lock grades a STRAND
    diff only: the runner exports `MECLAW_GATE_MODE`, and a release or an
    integration pass carries its bumps on purpose. `MECLAW_ALLOW_BUMP=<reason>`
    is the coordinator's way through (OR-DT-13). No environment variable
    grades an unchecked pin of `pin-drift-lock` down (OR-DT.ORCH.19).
    """
    def check(files, repo):
        if _locks is None:
            return
        ctx = {"mode": os.environ.get("MECLAW_GATE_MODE", ""),
               "base": _locks.merge_base(repo),
               "allow_bump": os.environ.get("MECLAW_ALLOW_BUMP") or None}
        for f in fn(files, repo, ctx):
            yield Finding(f.verdict, f.check, _locks.render(f))
    check.__name__ = "check_" + name.replace("-", "_")
    return check


if os.path.dirname(os.path.abspath(__file__)) not in sys.path:
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
try:
    from pipeline import locks as _locks
except ImportError:          # pragma: no cover -- a tree without the pipeline package
    _locks = None

LOCK_CHECKS = tuple(_lock_check(n, f) for n, f in (_locks.LOCKS if _locks else ()))

CHECKS = NATIVE_CHECKS + LOCK_CHECKS


def run(paths, repo=None):
    """Every finding this diff carries, RED first within each check."""
    repo = os.path.abspath(repo or REPO_ROOT)
    files = sorted({p.strip().replace(os.sep, "/") for p in paths if p.strip()})
    out = []
    for check in CHECKS:
        out.extend(check(files, repo))
    return out


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0],
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    src = ap.add_mutually_exclusive_group(required=True)
    src.add_argument("--files-from", metavar="FILE",
                     help="read paths from FILE, one per line ('-' = stdin)")
    src.add_argument("--files", nargs="*", metavar="PATH", help="paths on the argv")
    src.add_argument("--close", metavar="WAVE_DIR",
                     help="the close check of a wave folder (`close_problems`) instead of a diff")
    ap.add_argument("--repo", default=REPO_ROOT, help="the tree to read (default: this one)")
    args = ap.parse_args(argv)

    if args.close is not None:
        problems = close_problems(args.close)
        for p in problems:
            print("RED close: %s" % p)
        return 1 if problems else 0
    if args.files_from is not None:
        stream = sys.stdin if args.files_from == "-" else open(args.files_from, encoding="utf-8")
        with stream if args.files_from != "-" else _null_ctx(stream) as fh:
            paths = fh.read().splitlines()
    else:
        paths = args.files or []

    findings = run(paths, repo=args.repo)
    for f in findings:
        print("%s %s: %s" % (f.level, f.check, f.message))
    return 1 if any(f.level == "RED" for f in findings) else 0


class _null_ctx:
    """`with` over stdin without closing it."""

    def __init__(self, stream):
        self.stream = stream

    def __enter__(self):
        return self.stream

    def __exit__(self, *exc):
        return False



# --- report references (GH #1688) --------------------------------------------------------
#
# What a strand report names, against what a machine knows: a commit is in the
# object store, a path is on disk (or on master, for a path the strand removed),
# a gate run lies in the gate archive of the wave. No word of the report is
# judged -- only names of a fixed shape are read (owner, 23.10.: meaning is a
# model's call, never a word list's). W2 alone had three review findings of this
# class: a commit that did not exist, a file not in the folder, a run that was
# another one (Leser form § 2, K2).

REPORT_RUN = re.compile(r"(?<![\w-])(?:test-)?\d{8}T\d{6}Z-[0-9a-f]{8}(?![\w-])")
# A short (7 to 12) or full (40) hex name holding a letter and a digit, not
# part of a word, a path, a file name or an id with dashes (a uuid, a run);
# 16 hex digits are a content key, not a commit. Bound to a key (`lock=`,
# `t1~`, `sha256:`) or cut with an ellipsis (`cbe5a7a0…`) it is a content
# hash, never a commit (review A-2 I2).
_SHA_BODY = r"(?=[0-9a-f]*[a-f])(?=[0-9a-f]*\d)(?:[0-9a-f]{40}|[0-9a-f]{7,12})"
REPORT_SHA = re.compile(r"(?<![\w/.=~:#@-])" + _SHA_BODY + r"(?![\w/-])(?!\.\w)(?!\u2026|\.\.\.)")
# A range `a..b` (or `a...b`) names two commits by its form: each side plain hex,
# a head of digits only is a commit too (d82 closefix, #1712).
_RANGE_SIDE = r"(?:[0-9a-f]{40}|[0-9a-f]{7,12})"
REPORT_RANGE = re.compile(r"(?<![\w/.=~:#@-])(" + _RANGE_SIDE + r")\.{2,3}(" + _RANGE_SIDE + r")(?![\w/-])")
# Only the form says a hex name is a commit (owner 23.10.: no word list): the
# length git abbreviates a commit to in this kit (`--short=10`) or more, a
# range, or a line of the head-block keys the merge reads commits from. A
# shorter name in prose (a live id, a tree hash, a key) is not read.
REPORT_SHA_LEN = 10
_SHA_KEY_LINE = re.compile(r"^\s*(?:commits|basis)\s*:", re.M)
# A path is a backticked token with a slash whose last part has a file suffix
# -- `talky/errors` (a cell) or `w1/kit` (a branch) are not paths. A
# trailing `:<line>` or `:<from>-<to>` is the place in the file. A relative
# path counts only when its first part is an entry of a root: `voice/cell.rs`
# is short for a crate path no machine can complete, `scratchpad/x.py` lives
# in a session -- neither is read.
REPORT_PATH = re.compile(r"`([^`\s]+)`")
_PATH_SHAPE = re.compile(r"^[\w.~/+@-]*/[\w.+@-]*\.[A-Za-z0-9]{1,8}$")
_PATH_PLACE = re.compile(r"(?::\d+(?:[-\u2013,]\d+)*)+$")


def report_names(text):
    """`(shas, paths, runs)` a report text names, each in order of first use."""
    runs = list(dict.fromkeys(REPORT_RUN.findall(text)))
    rest = REPORT_RUN.sub(" ", text)
    shas = [s for pair in REPORT_RANGE.findall(rest) for s in pair]
    rest = REPORT_RANGE.sub(" ", rest)
    for line in rest.split("\n"):
        keyed = _SHA_KEY_LINE.match(line) is not None
        shas += [s for s in REPORT_SHA.findall(line) if keyed or len(s) >= REPORT_SHA_LEN]
    shas = list(dict.fromkeys(shas))
    paths = []
    for token in REPORT_PATH.findall(text):
        token = _PATH_PLACE.sub("", token).rstrip(".,;")
        # `collector@x.y.z`: a versioned ref (`<name>@<version>`), not a file
        if _PATH_SHAPE.match(token) and ".." not in token.split("/") and token not in paths \
                and "@" not in token.rsplit("/", 1)[-1]:
            paths.append(token)
    return shas, paths, runs


def _in_history(repo, base, paths):
    """Did a commit of `base` or of any other ref ever hold one of `paths`? A
    report names the file its strand removed (review A-2 I2: `entity_stop_de.jsonl`,
    `straenge/seiten-b.json` of a helper branch)."""
    res = subprocess.run(["git", "-C", repo, "log", "-1", "--format=%H", base, "--all", "--"] + list(paths),
                         capture_output=True, text=True)
    return res.returncode == 0 and bool(res.stdout.strip())


def _missing_objects(repo, names):
    """The names of `names` that `git cat-file --batch-check` does not find
    in `repo` (an ambiguous short name exists)."""
    if not names:
        return set()
    res = subprocess.run(["git", "-C", repo, "cat-file", "--batch-check"],
                         input="".join(n + "\n" for n in names),
                         capture_output=True, text=True)
    if res.returncode != 0:
        return set(names)
    return {ln.rsplit(" ", 1)[0] for ln in res.stdout.splitlines() if ln.endswith(" missing")}


def report_refs(text, repo, roots, archives, base="master", siblings=(), notes=None):
    """Problems of a report text: a named commit in neither `repo` nor one of
    `siblings` (the set repositories of the kit), a named path under none of
    `roots` (absolute and `~/` paths as they are) nor on `base`, a named run
    under none of `archives` (`<archive>/<strand>/<run>`, the gate archive of
    the wave) nor the archive of another wave of the repository. Empty when
    every name holds. A commit no present repository has while a sibling is
    missing on this machine cannot be judged: it goes to
    `notes` (a list, when given), not into the problems."""
    shas, paths, runs = report_names(text)
    unknown = [s for s in shas if s in _missing_objects(repo, shas)]
    present = [s for s in siblings if os.path.isdir(s)]
    for sib in present:
        unknown = [s for s in unknown if s in _missing_objects(sib, unknown)]
    absent = [s for s in siblings if s not in present]
    if absent:
        if notes is not None:
            notes += ["names commit %s, which is not in the repository nor in a sibling on this "
                      "machine (missing here: %s)" % (s, ", ".join(absent)) for s in unknown]
        unknown = []
    problems = ["names commit %s, which is not in the repository nor in a sibling (%s)"
                % (s, ", ".join(siblings) or "none") for s in unknown]
    # A crate writes its own paths from the crate root (`tests/voice/x.rs`):
    # those resolve under `crates/<crate>/` too.
    crates = sorted({os.path.join("crates", c) for r in roots if os.path.isdir(os.path.join(r, "crates"))
                     for c in os.listdir(os.path.join(r, "crates"))})
    # A wave folder among the roots is a folder of the repository: a path
    # relative to it is looked up on `base` and in the history under its prefix.
    prefixes = [""] + sorted({os.path.relpath(r, top) for r in roots for top in roots
                              if r != top and r.startswith(top.rstrip("/") + "/")})
    unfound = []
    for p in paths:
        if p.startswith(("/", "~")):
            full = os.path.expanduser(p)
            # `/opt/meclaw/...` of a host: a tree this machine does not hold is
            # judged nowhere (its first two FOLDERS are not here; of `/tmp/x.log`
            # only `/tmp` -- the file itself is never the judge, D82 close #1712)
            parts = full.strip("/").split("/")
            here = os.path.isdir(os.path.join("/", *parts[:min(2, len(parts) - 1)]))
            if here and not os.path.exists(full):
                problems.append("names path %s, which does not exist" % p)
            continue
        rel = p[2:] if p.startswith("./") else p
        if not any(os.path.exists(os.path.join(r, rel.split("/")[0])) for r in roots):
            continue
        forms = [os.path.join(x, f) for x in prefixes
                 for f in [rel] + [os.path.join(c, rel) for c in crates]]
        # a set repository's path (`scripts/strand.py` of soul2me) is found there
        if not any(os.path.exists(os.path.join(r, f)) for r in list(roots) + present for f in forms):
            unfound.append((rel, forms))
    gone = _missing_objects(repo, ["%s:%s" % (base, f) for _, forms in unfound for f in forms])
    unfound = [(p, forms) for p, forms in unfound
               if all("%s:%s" % (base, f) in gone for f in forms) and not _in_history(repo, base, forms)]
    if absent and notes is not None:
        notes += ["names path %s, which is not in the repository nor in a sibling on this machine "
                  "(missing here: %s)" % (p, ", ".join(absent)) for p, _ in unfound]
    problems += ["names path %s, which is neither in the tree nor on %s" % (p, base)
                 for p, _ in unfound if not absent]
    # A run counts when it lies in the gate archive of any wave of the
    # repository (OR-d82.rahmen.4): a report cites the red trace of a real run
    # of another wave; a run in no archive is red.
    import glob
    tops = list(roots) + [os.path.dirname(os.path.dirname(os.path.dirname(a))) for a in archives]
    every = list(dict.fromkeys(list(archives) + sorted(
        d for t in tops for d in glob.glob(os.path.join(t, "plans", "*", "receipts")))))
    for run in runs:
        if not any(os.path.isdir(os.path.join(a, s, run))
                   for a in every if os.path.isdir(a) for s in os.listdir(a)):
            problems.append("names gate run %s, which is in the gate archive of no wave (%s)"
                            % (run, ", ".join(archives) or "none"))
    return problems



# --- the close check of a wave folder (GH #1688) ----------------------------------
#
# Leser form K6: at the close of W2 the anchor files a plan named were not in
# the folder (close-w2 M3) and four review files lay there twice, byte-equal
# (M5). Both are facts of the folder, no word of a text is judged.

CLOSE_FILES = ("README.md", "ledger.md")
# Archives copy by design (a run's `last-strand.json` is its receipt again).
CLOSE_ARCHIVES = ("receipts", "orga-export")
_ANCHOR_NAME = re.compile(r"`(?:plans/[^/`]+/)?(anker/[^`\s]+?)(?::\d+(?:-\d+)?)?`")


_SUB_WAVE = re.compile(r"^(.+)-\d+-\d{4}-\d{2}-\d{2}$")


def _parent_ledger(wave_dir):
    """The ledger of a sub-wave's parent (`d51-3-<date>` → `d51-<date>/ledger.md`;
    D82 close #1712): a sub-wave keeps no ledger of its own, and wave.py reads
    it as optional. None for a wave that is no sub-wave or has no such parent."""
    m = _SUB_WAVE.match(os.path.basename(os.path.normpath(wave_dir)))
    plans = os.path.dirname(os.path.normpath(wave_dir))
    if not m or not os.path.isdir(plans):
        return None
    for name in sorted(os.listdir(plans)):
        if re.fullmatch(re.escape(m.group(1)) + r"-\d{4}-\d{2}-\d{2}", name) \
                and os.path.isfile(os.path.join(plans, name, "ledger.md")):
            return os.path.join(plans, name, "ledger.md")
    return None


def close_problems(wave_dir):
    """What the wave folder lacks at its close, or holds twice: its own files
    (`CLOSE_FILES`), the report of each strand file, every `anker/` file its
    plan texts name, and no two byte-equal files outside its archives."""
    import hashlib
    # `wave close` hands over a pathlib.Path; os.walk yields str tops, and the
    # archive skip below compares them (d82 closefix, #1712)
    wave_dir = os.fspath(wave_dir)
    if not os.path.isdir(wave_dir):
        return ["%s is no wave folder" % wave_dir]
    problems = ["%s is missing" % os.path.join(wave_dir, f)
                for f in CLOSE_FILES if not os.path.isfile(os.path.join(wave_dir, f))
                and not (f == "ledger.md" and _parent_ledger(wave_dir))]
    sdir = os.path.join(wave_dir, "straenge")
    for name in sorted(os.listdir(sdir)) if os.path.isdir(sdir) else ():
        if name.endswith(".json"):
            report = os.path.join("berichte", name[:-5] + ".md")
            if not os.path.isfile(os.path.join(wave_dir, report)):
                problems.append("strand %s has no report %s" % (name[:-5], report))
    texts = [os.path.join(wave_dir, f) for f in sorted(os.listdir(wave_dir)) if f.endswith(".md")]
    pdir = os.path.join(wave_dir, "plan-parts")
    texts += [os.path.join(pdir, f) for f in sorted(os.listdir(pdir)) if f.endswith(".md")] \
        if os.path.isdir(pdir) else []
    named = []
    for path in texts:
        for rel in _ANCHOR_NAME.findall(_read(path) or ""):
            if rel not in named and re.fullmatch(r"anker/[\w./+-]+", rel):
                named.append(rel)
    problems += ["names %s, which is not in the wave folder" % rel for rel in named
                 if not os.path.exists(os.path.join(wave_dir, rel))]
    seen = collections.defaultdict(list)
    for top, dirs, names in os.walk(wave_dir):
        if top == wave_dir:
            dirs[:] = [d for d in dirs if d not in CLOSE_ARCHIVES]
        dirs.sort()
        for name in sorted(names):
            path = os.path.join(top, name)
            if os.path.islink(path) or not os.path.getsize(path):
                continue
            with open(path, "rb") as fh:
                seen[hashlib.sha256(fh.read()).hexdigest()].append(os.path.relpath(path, wave_dir))
    problems += ["%s are byte-equal -- keep one" % " and ".join(paths)
                 for paths in seen.values() if len(paths) > 1]
    return problems


if __name__ == "__main__":
    sys.exit(main())
