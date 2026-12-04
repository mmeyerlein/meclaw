"""Unit tests for the cheap form station (`scripts/precheck.py`).

One fixture per check, and each one is written so that it is RED before the
check exists: a badly formatted source, a sheet over its ceiling, an ADR
without its anchor line, a script a test names but the export does not carry,
a documentation page changed without its twin -- plus the five findings that
are notes rather than judgements.

Every fixture is a throw-away tree. The real repository is never read: a
station that grades the tree it is tested against says nothing about the rule
it claims to carry.
"""

import io
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock
from scripts.tests import private_tree, store_isolation

HERE = pathlib.Path(__file__).resolve().parent
SCRIPTS = HERE.parent
REPO = SCRIPTS.parent
sys.path.insert(0, str(SCRIPTS))

import precheck as pc  # noqa: E402


def tree(case, files):
    """A throw-away root holding `files` ({relative path: text}).

    A value of `None` makes the parent directory and nothing else, which is how
    a fixture says "this path exists as a directory".
    """
    tmp = tempfile.TemporaryDirectory()
    case.addCleanup(tmp.cleanup)
    root = pathlib.Path(tmp.name)
    for rel, text in files.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        if text is not None:
            path.write_text(text, encoding="utf-8")
    return root


def export_fixture(root_files=(), name_patterns=None, allowed=()):
    """A stand-in for `plans/export-fixtures/make_export.py`.

    What precheck borrows from the export and nothing else: what travels,
    which roots are carried, the name patterns and the hits the export
    explains. A fixture that carried the real module would test the export.
    """
    # A STAND-IN pattern, not the export's own: the real list is imported at
    # run time, and spelling it here would put the names it looks for into a
    # file that travels -- which is the thing R5 reads for.
    patterns = name_patterns if name_patterns is not None else [
        (r"a-person|a-domain\.example", "name/domain pattern")]
    return (
        "ROOT_FILES = %r\n"
        "NAME_PATTERNS = %r\n"
        "TREE_DIRS = ['crates', 'tests', 'examples']\n"
        "DOCS_MAP = {'docs/x.en.md': 'docs/x.md', 'docs/clean.en.md': 'docs/clean.md'}\n"
        "_ALLOWED = %r\n"
        "def is_forbidden(path):\n"
        "    return path.split('/')[0] in ('plans', 'ideas', 'archive', 'workshop')\n"
        "def _is_allowed(path, line):\n"
        "    return next((why for p, why in _ALLOWED if p == path), None)\n"
        % (list(root_files), patterns, list(allowed)))


def levels(findings, check=None):
    return [f.level for f in findings if check is None or f.check == check]


def of(findings, check):
    return [f for f in findings if f.check == check]


class Fmt(unittest.TestCase):
    """`rustfmt --check` on the changed sources -- no cargo, no lock.

    Four red strand runs of waves H2/H3/G0 were pure form, and one of them was
    a forgotten `cargo fmt`: 971 s of cargo behind the queue for two `assert!`
    rustfmt wanted on several lines.
    """

    def setUp(self):
        if not shutil.which("rustfmt"):
            self.skipTest("rustfmt is not installed")

    def test_a_badly_formatted_source_is_red(self):
        root = tree(self, {"crates/c/src/lib.rs": "fn  a( ) ->u8{1}\n"})
        found = of(pc.run(["crates/c/src/lib.rs"], repo=root), "fmt")
        self.assertEqual(["RED"], [f.level for f in found], found)
        self.assertIn("crates/c/src/lib.rs", found[0].message)

    def test_a_formatted_source_is_silent(self):
        root = tree(self, {"crates/c/src/lib.rs": "fn a() -> u8 {\n    1\n}\n"})
        self.assertEqual([], of(pc.run(["crates/c/src/lib.rs"], repo=root), "fmt"))

    def test_only_rust_files_are_offered_to_rustfmt(self):
        root = tree(self, {"docs/x.md": "# not rust\n"})
        self.assertEqual([], of(pc.run(["docs/x.md"], repo=root), "fmt"))

    def test_a_kata_fixture_is_not_a_workspace_member(self):
        """`workshop/evals/**` holds Rust nobody formats -- it is measured, not built."""
        path = "workshop/evals/coder-selfopt/katas/k02/tests/hidden.rs"
        root = tree(self, {path: "fn  a( ) ->u8{1}\n"})
        self.assertEqual([], of(pc.run([path], repo=root), "fmt"))

    def test_a_deleted_source_is_not_read(self):
        root = tree(self, {"crates/c/src/lib.rs": "fn a() -> u8 {\n    1\n}\n"})
        self.assertEqual([], of(pc.run(["crates/c/src/gone.rs"], repo=root), "fmt"))

    def test_the_named_path_is_relative_and_carries_no_line_number(self):
        """rustfmt prints `Diff in <absolute path>:<line>:` -- both belong to it.

        The message used to carry the absolute path of the worktree plus a
        trailing `:1:`, so a finding named a path no reader of the repository
        can type.
        """
        root = tree(self, {"crates/c/src/lib.rs": "fn  a( ) ->u8{1}\n"})
        found = of(pc.run(["crates/c/src/lib.rs"], repo=root), "fmt")
        self.assertIn("rewrite crates/c/src/lib.rs --", found[0].message)
        self.assertNotIn(str(root), found[0].message)

    def test_a_source_rustfmt_cannot_read_is_not_a_formatting_finding(self):
        """rustfmt exits 1 when it cannot format at all, and says why on stderr.

        A `.rs` with a syntax error or an unresolvable `mod` is the commonest
        shape of this, and answering it with "run `cargo fmt`" sends the strand
        after a fix that changes nothing.
        """
        root = tree(self, {"crates/c/src/mid.rs": "mod leaf;\nfn b() {}\n"})
        found = of(pc.run(["crates/c/src/mid.rs"], repo=root), "fmt")
        self.assertEqual(["RED"], [f.level for f in found], found)
        self.assertIn("could not read", found[0].message)
        self.assertIn("failed to resolve mod", found[0].message)
        self.assertNotIn("run `cargo fmt`", found[0].message)

    def test_the_edition_comes_from_the_workspace_manifest(self):
        root = tree(self, {"Cargo.toml": '[workspace.package]\nedition = "2024"\n'})
        self.assertEqual("2024", pc.workspace_edition(root))
        self.assertEqual(pc.EDITION_FALLBACK, pc.workspace_edition(tree(self, {})))


class SheetCap(unittest.TestCase):
    """The byte ceiling of the screen's sheet, measured before the lock.

    Wave H2 paid a 1 924 s strand run for `98 274 > 98 000`. The rule is the
    one `display_sheet_strip.py` carries: what travels is the sheet without
    its comments.
    """

    def sheet(self, size):
        body = "/* head */\n" + ("a{color:red}\n" * (size // 13))
        return tree(self, {pc.SHEET: body})

    def test_a_sheet_over_the_ceiling_is_red(self):
        root = self.sheet(pc.SHEET_CEILING - pc.SHEET_AIR + 2_000)
        found = of(pc.run([pc.SHEET], repo=root), "sheet-cap")
        self.assertEqual(["RED"], [f.level for f in found], found)
        self.assertIn(str(pc.SHEET_CEILING - pc.SHEET_AIR), found[0].message)

    def test_a_sheet_under_the_ceiling_is_silent(self):
        root = self.sheet(1_000)
        self.assertEqual([], of(pc.run([pc.SHEET], repo=root), "sheet-cap"))

    def test_the_comments_do_not_count(self):
        """Only the first comment travels -- the rest is measured away."""
        filler = "/* %s */\n" % ("x" * pc.SHEET_CEILING)
        root = tree(self, {pc.SHEET: "/* head */\na{color:red}\n" + filler})
        self.assertEqual([], of(pc.run([pc.SHEET], repo=root), "sheet-cap"))

    def test_a_diff_without_the_sheet_does_not_measure_it(self):
        root = self.sheet(pc.SHEET_CEILING)
        self.assertEqual([], of(pc.run(["docs/x.md"], repo=root), "sheet-cap"))


class AdrAnchor(unittest.TestCase):
    """An ADR without `Pinned-by:` -- the g0-blatt finding, seconds early."""

    def test_an_adr_without_the_line_is_red(self):
        root = tree(self, {"plans/adr/0042-a-decision.md": "# 0042\n\nStatus: Accepted\n"})
        found = of(pc.run(["plans/adr/0042-a-decision.md"], repo=root), "adr-pinned-by")
        self.assertEqual(["RED"], [f.level for f in found], found)
        self.assertIn("0042", found[0].message)

    def test_an_adr_with_the_line_is_silent(self):
        root = tree(self, {"plans/adr/0042-a-decision.md":
                           "# 0042\n\n- **Pinned-by:** `test:a_lock`\n"})
        self.assertEqual(
            [], of(pc.run(["plans/adr/0042-a-decision.md"], repo=root), "adr-pinned-by"))

    def test_the_adr_readme_is_not_an_adr(self):
        root = tree(self, {"plans/adr/README.md": "# how ADRs work\n"})
        self.assertEqual([], of(pc.run(["plans/adr/README.md"], repo=root), "adr-pinned-by"))


class RootFiles(unittest.TestCase):
    """R2c, before the export instead of after it (review finding g0-blatt F1).

    `scripts/display_sheet_strip.py` was named by a drift lock and missing from
    `ROOT_FILES`; locally green, red in the published tree an hour later.
    """

    def repo(self, root_files, lock=None):
        return tree(self, {
            "scripts/display_sheet_strip.py": "# a rule\n",
            "crates/meclaw-cells/Cargo.toml": '[package]\nname = "meclaw-cells"\n',
            "crates/meclaw-cells/tests/a_lock.rs": lock or
                'const STRIP: &str = "scripts/display_sheet_strip.py";\n'
                'fn main() { let _ = repo(STRIP); }\n',
            "plans/export-fixtures/make_export.py": export_fixture(root_files),
        })

    def test_a_script_a_test_reads_needs_an_entry(self):
        root = self.repo(["scripts/gate.sh"])
        found = of(pc.run(["scripts/display_sheet_strip.py"], repo=root), "root-files")
        self.assertEqual(["RED"], [f.level for f in found], found)
        self.assertIn("display_sheet_strip.py", found[0].message)
        self.assertIn("a_lock", found[0].message)

    def test_an_entry_answers_it(self):
        root = self.repo(["scripts/display_sheet_strip.py"])
        self.assertEqual(
            [], of(pc.run(["scripts/display_sheet_strip.py"], repo=root), "root-files"))

    def test_a_mention_in_a_failure_message_is_not_a_read(self):
        """Four tests name a script inside an assert message; none executes it."""
        root = self.repo([], lock='assert!(ok, "run `scripts/display_sheet_strip.py`");\n')
        self.assertEqual(
            [], of(pc.run(["scripts/display_sheet_strip.py"], repo=root), "root-files"))

    def test_a_mention_in_a_comment_is_not_a_read(self):
        root = self.repo([], lock='//! See "scripts/display_sheet_strip.py" for the rule.\n')
        self.assertEqual(
            [], of(pc.run(["scripts/display_sheet_strip.py"], repo=root), "root-files"))

    def test_a_guarded_read_skips_in_the_published_tree(self):
        """The answer the export accepts elsewhere: `.exists()` on the path."""
        root = self.repo([], lock=(
            'let script = root.join("scripts/display_sheet_strip.py");\n'
            'if !script.exists() { return; }\n'))
        self.assertEqual(
            [], of(pc.run(["scripts/display_sheet_strip.py"], repo=root), "root-files"))

    def test_a_guard_on_another_path_does_not_count(self):
        """The g0-blatt shape exactly: a guard, but not on the file it reads."""
        root = self.repo([], lock=(
            'const STRIP: &str = "scripts/display_sheet_strip.py";\n'
            'if !repo("templates/display/template.json").is_file() { return; }\n'
            'let _ = read(STRIP);\n'))
        self.assertEqual(
            ["RED"], levels(pc.run(["scripts/display_sheet_strip.py"], repo=root),
                            "root-files"))

    def test_a_script_no_test_names_is_not_a_finding(self):
        root = tree(self, {
            "scripts/private_tool.py": "# nobody reads me\n",
            "crates/meclaw-cells/Cargo.toml": '[package]\nname = "meclaw-cells"\n',
            "crates/meclaw-cells/tests/a_lock.rs": "fn main() {}\n",
            "plans/export-fixtures/make_export.py": export_fixture([]),
        })
        self.assertEqual([], of(pc.run(["scripts/private_tool.py"], repo=root), "root-files"))

    def test_a_new_test_that_reads_an_old_script_is_the_same_finding(self):
        """The other direction of F1, and the shape wave P8 will walk into.

        The script is old and exported by nobody; the TEST is what the diff
        adds. Grading only the `scripts/` paths of the diff makes that half
        invisible until the export runs an hour later.
        """
        root = self.repo([], lock='const STRIP: &str = "scripts/display_sheet_strip.py";\n'
                                  'fn main() { let _ = repo(STRIP); }\n')
        found = of(pc.run(["crates/meclaw-cells/tests/a_lock.rs"], repo=root), "root-files")
        self.assertEqual(["RED"], [f.level for f in found], found)
        self.assertIn("display_sheet_strip.py", found[0].message)

    def test_a_new_test_that_reads_an_exported_script_is_silent(self):
        root = self.repo(["scripts/display_sheet_strip.py"])
        self.assertEqual([], of(pc.run(["crates/meclaw-cells/tests/a_lock.rs"], repo=root),
                                "root-files"))

    def test_a_python_test_names_scripts_the_same_way(self):
        root = tree(self, {
            "scripts/display_sheet_strip.py": "# a rule\n",
            "scripts/tests/test_strip.py": 'STRIP = "scripts/display_sheet_strip.py"\n',
            "plans/export-fixtures/make_export.py": export_fixture([]),
        })
        self.assertEqual(["RED"], levels(pc.run(["scripts/tests/test_strip.py"], repo=root),
                                         "root-files"))

    def test_without_the_export_the_check_stays_quiet(self):
        """The published tree has no `plans/`; a check with no input is no verdict."""
        root = tree(self, {"scripts/x.py": "# x\n"})
        self.assertEqual([], of(pc.run(["scripts/x.py"], repo=root), "root-files"))


class DocsTwin(unittest.TestCase):
    """Both language faces move together, or the export is a red gate."""

    def repo(self):
        return tree(self, {"docs/config.md": "# de\n", "docs/config.en.md": "# en\n",
                           "docs/development-rules.md": "# one face only\n"})

    def test_one_face_alone_is_red(self):
        found = of(pc.run(["docs/config.md"], repo=self.repo()), "docs-twin")
        self.assertEqual(["RED"], [f.level for f in found], found)
        self.assertIn("docs/config.en.md", found[0].message)

    def test_the_other_face_alone_is_red_too(self):
        found = of(pc.run(["docs/config.en.md"], repo=self.repo()), "docs-twin")
        self.assertEqual(["RED"], [f.level for f in found], found)
        self.assertIn("docs/config.md", found[0].message)

    def test_both_faces_are_silent(self):
        self.assertEqual([], of(pc.run(["docs/config.md", "docs/config.en.md"],
                                       repo=self.repo()), "docs-twin"))

    def test_a_page_with_no_twin_is_silent(self):
        self.assertEqual([], of(pc.run(["docs/development-rules.md"],
                                       repo=self.repo()), "docs-twin"))


class ChangelogMark(unittest.TestCase):
    """A note, not a judgement: a release block that names no issue."""

    def repo(self, block):
        return tree(self, {
            "CHANGELOG.md": "# Changelog\n\n## [Unreleased]\n\n" + block,
            "crates/c/src/lib.rs": "fn a() {}\n"})

    def test_a_block_without_an_issue_mark_is_a_note(self):
        root = self.repo("## [0.40.0]\n\nThe screen got wider.\n")
        found = of(pc.run(["crates/c/src/lib.rs", "CHANGELOG.md"], repo=root),
                   "changelog-mark")
        self.assertEqual(["NOTE"], [f.level for f in found], found)

    def test_an_issue_mark_answers_it(self):
        root = self.repo("## [0.40.0]\n\nThe screen got wider (GH #777).\n")
        self.assertEqual([], of(pc.run(["crates/c/src/lib.rs", "CHANGELOG.md"], repo=root),
                                "changelog-mark"))

    def test_a_diff_without_the_changelog_is_not_graded_here(self):
        root = self.repo("## [0.40.0]\n\nThe screen got wider.\n")
        self.assertEqual([], of(pc.run(["crates/c/src/lib.rs"], repo=root),
                                "changelog-mark"))


def git_tree(case, base, head):
    """A throw-away repository: `base` ({path: text}) committed on master, then
    `head` written and committed on a strand branch -- what a strand diff is."""
    root = tree(case, base)
    env = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@example.invalid",
               GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@example.invalid",
               GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_SYSTEM=os.devnull,
               # d82 closefix (#1712): one head per content, not one per second
               GIT_AUTHOR_DATE="2026-01-01T00:00:00Z", GIT_COMMITTER_DATE="2026-01-01T00:00:00Z")

    def git(*args):
        subprocess.run(["git", "-C", str(root)] + list(args), check=True, env=env,
                       capture_output=True, text=True)
    git("init", "-q", "-b", "master")
    git("add", "-A")
    git("commit", "-q", "--allow-empty", "-m", "base")
    git("checkout", "-q", "-b", "s")
    for rel, text in head.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    git("add", "-A")
    git("commit", "-q", "-m", "head")
    return root


WRAPPED = "# Page\n\nA paragraph that is wrapped\nover two lines.\n"
ONE_LINE = "# Page\n\nA paragraph written on one line.\n\nAnother one.\n"


class TextWidth(unittest.TestCase):
    """GH #1688 (Leser form K7: guide review lines of 128-160 characters, a doc
    comment broken mid-sentence): a public text the export carries keeps its
    width. Only ADDED lines are graded, and a page only where it is wrapped --
    a page written one paragraph per line has no width to keep."""

    def run_on(self, base, head):
        root = git_tree(self, base, head)
        return of(pc.run(sorted(head), repo=root), "text-width")

    def test_a_wide_line_in_a_public_text_is_red(self):
        wide = "word " * 30
        found = self.run_on({"docs/x.md": WRAPPED}, {"docs/x.md": WRAPPED + wide + "\n"})
        self.assertEqual(["RED"], levels(found), found)
        self.assertIn("docs/x.md:5", found[0].message)
        found = self.run_on({"crates/c/src/lib.rs": "fn a() {}\n"},
                            {"crates/c/src/lib.rs": "/// " + "doc " * 30 + "\nfn a() {}\n"})
        self.assertEqual(["RED"], levels(found), found)
        found = self.run_on({"templates/t/README.md": WRAPPED},
                            {"templates/t/README.md": WRAPPED + "wrapped\nagain\n"})
        self.assertEqual([], found)

    def test_a_line_wide_only_by_its_url_is_not_graded(self):
        # D82 close (#1712, vorlauf Teil 2 M11): a URL cannot be wrapped
        url = "https://github.com/mmeyerlein/meclaw/blob/master/docs/" + "x" * 90 + ".md"
        self.assertEqual([], self.run_on({"docs/x.md": WRAPPED},
                                         {"docs/x.md": WRAPPED + "See " + url + " for it.\n"}))
        found = self.run_on({"docs/x.md": WRAPPED},
                            {"docs/x.md": WRAPPED + "word " * 26 + url + "\n"})
        self.assertEqual(["RED"], levels(found), found)

    def test_a_page_written_one_paragraph_per_line_is_not_graded(self):
        wide = "word " * 60
        self.assertEqual([], self.run_on({"docs/x.md": ONE_LINE},
                                         {"docs/x.md": ONE_LINE + "\n" + wide + "\n"}))

    def test_a_wide_line_the_base_had_is_not_this_diffs(self):
        wide = "word " * 30 + "\n"
        self.assertEqual([], self.run_on({"docs/x.md": WRAPPED + wide},
                                         {"docs/x.md": "# Moved\n" + WRAPPED + wide}))

    def test_tables_code_and_texts_that_do_not_travel_are_not_graded(self):
        wide = "word " * 30
        page = WRAPPED + "| %s |\n\n```\n%s\n```\n" % (wide, wide)
        self.assertEqual([], self.run_on({"docs/x.md": WRAPPED}, {"docs/x.md": page}))
        self.assertEqual([], self.run_on({"plans/x.md": WRAPPED},
                                         {"plans/x.md": WRAPPED + wide + "\n"}))

    def test_the_plans_of_a_repository_without_an_export_are_not_graded(self):
        """D82 close (#1712): a satellite has no export and keeps its wave
        folders under `docs/plans/` -- internal reports, they never travel."""
        wide = "word " * 30
        path = "docs/plans/2026-01-01-w/berichte/x.md"
        self.assertEqual([], self.run_on({path: WRAPPED}, {path: WRAPPED + wide + "\n"}))
        found = self.run_on({"docs/x.md": WRAPPED}, {"docs/x.md": WRAPPED + wide + "\n"})
        self.assertEqual(["RED"], levels(found), found)


class VersionWithoutChangelog(unittest.TestCase):
    """GH #1688 (Leser form K1: fehlerwort M2, no entry under [Unreleased]): a
    moved crate or template version beside a diff without the CHANGELOG is a
    note -- the merge writes the numbers, the strand writes the line."""

    def test_a_moved_version_without_changelog_is_noted(self):
        base = {"templates/t/template.json": '{"name": "t", "version": "1.0.0"}\n',
                "crates/c/Cargo.toml": '[package]\nname = "c"\nversion = "0.1.0"\n',
                "CHANGELOG.md": "# Changelog\n"}
        head = {"templates/t/template.json": '{"name": "t", "version": "1.0.1"}\n',
                "crates/c/Cargo.toml": '[package]\nname = "c"\nversion = "0.2.0"\n'}
        root = git_tree(self, base, head)
        found = of(pc.run(sorted(head), repo=root), "changelog-missing")
        self.assertEqual(["NOTE", "NOTE"], levels(found), found)
        self.assertIn("templates/t/template.json", " ".join(f.message for f in found))
        with_log = of(pc.run(sorted(head) + ["CHANGELOG.md"], repo=root), "changelog-missing")
        self.assertEqual([], with_log)

    def test_an_unmoved_version_is_not_noted(self):
        base = {"templates/t/template.json": '{"name": "t", "version": "1.0.0"}\n'}
        head = {"templates/t/template.json": '{"name": "t", "version": "1.0.0", "x": 1}\n'}
        root = git_tree(self, base, head)
        self.assertEqual([], of(pc.run(sorted(head), repo=root), "changelog-missing"))


class CloseCheck(unittest.TestCase):
    """GH #1688 (Leser form K6: close-w2 M3 anchor files missing, M5 four
    review files byte-equal twice): the wave folder at its close."""

    def wave(self, files):
        root = tree(self, dict({"plans/w-2026-01-01/README.md": "# w\n",
                                "plans/w-2026-01-01/ledger.md": "# ledger\n"}, **files))
        return root / "plans" / "w-2026-01-01"

    def test_a_close_without_its_files_is_red(self):
        wdir = self.wave({"plans/w-2026-01-01/straenge/a.json": "{}\n",
                          "plans/w-2026-01-01/START-FENSTER.md": "Read `anker/leser-x.md` first.\n"})
        (wdir / "ledger.md").unlink()
        problems = pc.close_problems(str(wdir))
        text = "\n".join(problems)
        self.assertEqual(3, len(problems), text)
        self.assertIn("ledger.md", text)
        self.assertIn("berichte/a.md", text)
        self.assertIn("anker/leser-x.md", text)
        res = subprocess.run([sys.executable, str(SCRIPTS / "precheck.py"), "--close", str(wdir)],
                             capture_output=True, text=True)
        self.assertEqual(1, res.returncode, res.stdout + res.stderr)
        self.assertIn("RED close:", res.stdout)

    def test_a_sub_wave_takes_its_parent_wave_ledger(self):
        # D82 close (#1712, vorlauf Teil 2 M7): d51-3, d38-1, d58-1 keep no
        # ledger of their own; wave.py reads it as optional, the close did not
        root = tree(self, {"plans/w-2026-01-01/README.md": "# w\n",
                           "plans/w-2026-01-01/ledger.md": "# ledger\n",
                           "plans/w-3-2026-01-05/README.md": "# w-3\n",
                           "plans/x-2-2026-01-05/README.md": "# x-2\n"})
        self.assertEqual([], pc.close_problems(str(root / "plans" / "w-3-2026-01-05")))
        orphan = pc.close_problems(str(root / "plans" / "x-2-2026-01-05"))
        self.assertEqual(1, len(orphan), orphan)
        self.assertIn("ledger.md", orphan[0])

    def test_a_missing_wave_folder_is_one_red_line(self):
        # D82 close (#1712, vorlauf Teil 2 M9): it ended in a traceback
        missing = os.path.join(tempfile.mkdtemp(), "plans", "nope-2026-01-01")
        self.assertEqual(["%s is no wave folder" % missing], pc.close_problems(missing))
        res = subprocess.run([sys.executable, str(SCRIPTS / "precheck.py"), "--close", missing],
                             capture_output=True, text=True)
        self.assertEqual(1, res.returncode, res.stdout + res.stderr)
        self.assertIn("RED close:", res.stdout)
        self.assertNotIn("Traceback", res.stderr)

    def test_byte_equal_twins_in_the_wave_folder_are_red(self):
        wdir = self.wave({"plans/w-2026-01-01/review-a.md": "same\n",
                          "plans/w-2026-01-01/berichte/review-a.md": "same\n",
                          "plans/w-2026-01-01/receipts/a/r1/summary.txt": "GATE\n",
                          "plans/w-2026-01-01/receipts/a/r2/summary.txt": "GATE\n"})
        problems = pc.close_problems(str(wdir))
        self.assertEqual(1, len(problems), problems)
        self.assertIn("berichte/review-a.md", problems[0])

    def test_the_archives_are_skipped_for_a_path_too(self):
        # d82 closefix (#1712): `wave close` hands over a pathlib.Path; os.walk
        # yields str tops, the archive skip never matched and every gate log of
        # the receipts came back as a byte-equal twin
        wdir = self.wave({"plans/w-2026-01-01/receipts/a/r1/summary.txt": "GATE\n",
                          "plans/w-2026-01-01/receipts/a/r2/summary.txt": "GATE\n"})
        self.assertEqual([], pc.close_problems(pathlib.Path(wdir)))

    def test_a_complete_wave_is_green(self):
        wdir = self.wave({"plans/w-2026-01-01/straenge/a.json": "{}\n",
                          "plans/w-2026-01-01/berichte/a.md": "a\n",
                          "plans/w-2026-01-01/anker/leser-x.md": "x\n",
                          "plans/w-2026-01-01/START-FENSTER.md": "Read `anker/leser-x.md`.\n"})
        self.assertEqual([], pc.close_problems(str(wdir)))
        res = subprocess.run([sys.executable, str(SCRIPTS / "precheck.py"), "--close", str(wdir)],
                             capture_output=True, text=True)
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)


class ReportRefs(unittest.TestCase):
    """GH #1688 review A-2 I2: `report_refs` reads only what a machine knows.
    A hex token is a commit by its form -- the length git abbreviates to in this
    kit, a range `a..b`, the `commits:` key -- never a content hash cut with an
    ellipsis or bound by `=`; a path of a set repository is found there."""

    def repo(self, files=None):
        root = git_tree(self, dict({"scripts/kit.py": "x\n", "tests/t.py": "x\n"}, **(files or {})),
                        {"scripts/head.txt": "x\n"})
        sha = subprocess.run(["git", "-C", str(root), "rev-parse", "--short=10", "HEAD"],
                             capture_output=True, text=True, check=True).stdout.strip()
        return root, sha

    def refs(self, root, text, siblings=(), notes=None):
        return pc.report_refs(text, str(root), [str(root)], [], siblings=list(siblings), notes=notes)

    def test_a_content_hash_is_no_commit(self):
        root, sha = self.repo()
        text = ("- `talky.manifest`: `close/config.json` cbe5a7a0\u2026 -> 9a1b2146\u2026\n"
                "  `PYDEPS-SUMMARY OK lock=573de96654\u2026`, `lock=573de966546bc271f0`\n"
                "live dd72c6d7 (call 1), `PRE-SUMMARY 6b99ec0d 40/40 GREEN`, key t1~ab12cd34\n"
                "Head %s, the old ones 0badc0de12 and dead0bee5..%s.\n" % (sha, sha))
        problems = self.refs(root, text)
        self.assertEqual(["0badc0de12", "dead0bee5"],
                         sorted(p.split()[2].rstrip(",") for p in problems), problems)

    def test_a_range_names_both_sides_even_all_digits(self):
        # d82 closefix (#1712): a head of only digits ((10/16)^10, 0.9 % of the
        # fixture's random heads) lost the range `dead0bee5..<head>` -- the range
        # is a commit pair by its form, each side plain hex
        shas, _paths, _runs = pc.report_names("old ones dead0bee5..1234567890 here\n")
        self.assertEqual(["dead0bee5", "1234567890"], shas)

    def test_a_path_of_a_sibling_repo_is_not_red(self):
        root, _sha = self.repo()
        sib = git_tree(self, {"scripts/strand.py": "x\n"}, {"tests/kit/test_lab_inputs.py": "x\n"})
        text = ("soul2me calls `scripts/strand.py:640`; slowest `tests/kit/test_lab_inputs.py`;"
                " gone `scripts/no_such.py`; a ref `templates/collector@x.y.z`.\n")
        problems = self.refs(root, text, siblings=[str(sib)])
        self.assertEqual(1, len(problems), problems)
        self.assertIn("scripts/no_such.py", problems[0])
        # a sibling this machine lacks cannot say no: a note, never red
        notes = []
        problems = self.refs(root, text, siblings=[str(sib), str(sib) + "-absent"], notes=notes)
        self.assertEqual([], problems)
        self.assertTrue(any("scripts/no_such.py" in n for n in notes), notes)

    def test_a_run_of_another_wave_is_not_red(self):
        # OR-d82.rahmen.4 (review A-2 M8): a run counts as shown when it lies in
        # the gate archive of any wave of the repository (`plans/*/receipts/**`);
        # nowhere -> red. The plan asks for red traces of real runs of other waves.
        root, _sha = self.repo({"plans/wx-2026-01-01/receipts/s/20260101T000000Z-0abc1234/x.txt": "x\n",
                                "plans/wy-2026-01-02/receipts/r/test-20260102T000000Z-0abc5678/x.txt": "x\n"})
        own = str(root / "plans" / "wy-2026-01-02" / "receipts")
        text = ("Red trace 20260101T000000Z-0abc1234 of wave wx, own test-20260102T000000Z-0abc5678,"
                " a typo 20260101T000001Z-0abc1234.\n")
        problems = pc.report_refs(text, str(root), [str(root)], [own])
        self.assertEqual(1, len(problems), problems)
        self.assertIn("20260101T000001Z-0abc1234", problems[0])

    def test_a_path_the_history_removed_is_not_red(self):
        root, _sha = self.repo({"crates/c/tests/fixtures/stop.jsonl": "x\n", "crates/c/src/lib.rs": "x\n"})
        subprocess.run(["git", "-C", str(root), "checkout", "-q", "master"], check=True)
        env = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@example.invalid",
                   GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@example.invalid")
        subprocess.run(["git", "-C", str(root), "rm", "-q", "crates/c/tests/fixtures/stop.jsonl"],
                       check=True, env=env)
        subprocess.run(["git", "-C", str(root), "commit", "-q", "-m", "gone"], check=True, env=env)
        problems = self.refs(root, "`crates/c/tests/fixtures/stop.jsonl` removed.\n")
        self.assertEqual([], problems)
        # a host's tree this machine lacks is judged nowhere; a local one is
        problems = self.refs(root, "`/no-such-top/meclaw/x.json`, `%s/gone.json`.\n" % root)
        self.assertEqual(1, len(problems), problems)
        self.assertIn("gone.json", problems[0])

    def test_a_missing_file_right_under_a_top_folder_is_red(self):
        # D82 close (#1712, review b2374bcb26 finding 2): of a path of two parts
        # the host rule judged the file itself, so a missing `/tmp/x.log` was
        # never red although /tmp lies on this machine
        root, _sha = self.repo()
        gone = "/tmp/meclaw-close-kern-no-such-%s.log" % os.getpid()
        self.assertFalse(os.path.exists(gone))
        problems = self.refs(root, "log `%s`, host `/no-such-top/x.log`.\n" % gone)
        self.assertEqual(1, len(problems), problems)
        self.assertIn(gone, problems[0])


class SinceSentence(unittest.TestCase):
    """The voice-grace finding: a since-sentence pulled forward one version."""

    def repo(self, readme):
        return tree(self, {"templates/voice/template.json": '{"version": "2.0.3"}\n',
                           "templates/voice/README.md": readme,
                           "templates/memory-hive/template.json": '{"version": "2.2.0"}\n'})

    def test_a_sentence_ahead_of_the_template_is_a_note(self):
        root = self.repo("The grace period is a lane since `2.0.4`.\n")
        found = of(pc.run(["templates/voice/README.md"], repo=root), "since-sentence")
        self.assertEqual(["NOTE"], [f.level for f in found], found)
        self.assertIn("2.0.4", found[0].message)

    def test_the_template_version_itself_is_fine(self):
        root = self.repo("The grace period is a lane since `2.0.3`.\n")
        self.assertEqual([], of(pc.run(["templates/voice/README.md"], repo=root),
                                "since-sentence"))

    def test_an_older_version_is_history_and_stays(self):
        root = self.repo("There was a third, and it is gone since `1.0.1`.\n")
        self.assertEqual([], of(pc.run(["templates/voice/README.md"], repo=root),
                                "since-sentence"))

    def test_a_named_version_counts_too(self):
        root = self.repo("A turn of its own since `voice@2.1.0`.\n")
        self.assertEqual(["NOTE"], levels(pc.run(["templates/voice/README.md"], repo=root),
                                          "since-sentence"))

    def test_a_sentence_about_another_template_is_about_that_one(self):
        """``memory-hive` has had since 2.2.0` is its version, not this README's."""
        root = self.repo("What `memory-hive` has had since 2.2.0 arrives here.\n")
        self.assertEqual([], of(pc.run(["templates/voice/README.md"], repo=root),
                                "since-sentence"))

    def test_an_issue_reference_is_not_a_version(self):
        root = self.repo("It lives in the front door since GH #556.\n")
        self.assertEqual([], of(pc.run(["templates/voice/README.md"], repo=root),
                                "since-sentence"))

    def test_a_capitalised_sentence_counts_too(self):
        """In the tree the sentence is nearly always sentence-initial.

        `templates/assistant/README.md:176`, `:225`, `:228`,
        `templates/builder-librarian/README.md:94`,
        `templates/archive-bridge/README.md:72`, `templates/clock/README.md:71`
        all write `Since <version>`; a case-sensitive pattern sees none of them.
        """
        root = self.repo("Since `2.0.9` the cell pushes silence.\n")
        self.assertEqual(["NOTE"], levels(pc.run(["templates/voice/README.md"], repo=root),
                                          "since-sentence"))


class SinceInDocs(unittest.TestCase):
    """The voice-grace finding itself: a since-sentence that moved with the bump.

    `docs/cell-types.md:1176` said ``since `voice@2.0.4` `` for a behaviour that
    shipped in 2.0.3, and the same diff bumped the template to 2.0.4. The README
    check cannot see that one: it grades `templates/<name>/README.md` and asks
    whether the version is NEWER than the template's own -- here it was equal,
    and the sentence stood in `docs/`.
    """

    def repo(self, line):
        return tree(self, {"docs/cell-types.md": line,
                           "templates/voice/template.json": '{"version": "2.0.4"}\n'})

    def test_the_version_this_diff_bumps_to_is_a_note(self):
        root = self.repo("The cell pushes silence since `voice@2.0.4`.\n")
        found = of(pc.run(["docs/cell-types.md", "templates/voice/template.json"],
                          repo=root), "since-doc")
        self.assertEqual(["NOTE"], [f.level for f in found], found)
        self.assertIn("2.0.4", found[0].message)

    def test_without_the_bump_in_the_diff_the_sentence_is_history(self):
        root = self.repo("The cell pushes silence since `voice@2.0.4`.\n")
        self.assertEqual([], of(pc.run(["docs/cell-types.md"], repo=root), "since-doc"))

    def test_a_version_the_template_has_not_reached_is_a_note_on_its_own(self):
        root = self.repo("The cell pushes silence since `voice@2.1.0`.\n")
        self.assertEqual(["NOTE"], levels(pc.run(["docs/cell-types.md"], repo=root),
                                          "since-doc"))

    def test_an_older_version_stays(self):
        root = self.repo("The cell pushes silence since `voice@2.0.3`.\n")
        self.assertEqual([], of(pc.run(["docs/cell-types.md"], repo=root), "since-doc"))

    def test_a_bare_version_has_nothing_to_measure_against(self):
        root = self.repo("The cell pushes silence since `2.0.9`.\n")
        self.assertEqual([], of(pc.run(["docs/cell-types.md"], repo=root), "since-doc"))

    def test_an_unknown_template_is_not_graded(self):
        root = self.repo("Gone since `no-such-cell@9.9.9`.\n")
        self.assertEqual([], of(pc.run(["docs/cell-types.md"], repo=root), "since-doc"))

    def test_a_template_readme_is_the_other_checks_business(self):
        root = tree(self, {"templates/voice/README.md": "Since `voice@2.0.4` it is so.\n",
                           "templates/voice/template.json": '{"version": "2.0.4"}\n'})
        self.assertEqual([], of(pc.run(["templates/voice/README.md",
                                        "templates/voice/template.json"], repo=root),
                                "since-doc"))


class RecheckMode(unittest.TestCase):
    """GH #1199 (e): re-check scripts are committed 100644 (Koordinator-3
    ruling "100644 on both sides"); the merge refuses a 100755 one after the
    gate (`receipt_not_branch_head`). `pre` says so before the merge does."""

    SCRIPT = "plans/welle-x-2026-01-01/recheck/skripte/S1/run_all.sh"

    def git(self, root, *args):
        subprocess.run(["git", "-C", str(root), "-c", "user.name=t", "-c", "user.email=t@t"]
                       + list(args), check=True, capture_output=True)

    def repo(self, base_files=None):
        """A repository: `master` with `base_files` ({path: mode}), then branch `s`."""
        root = tree(self, {"README.md": "x\n"})
        self.git(root, "init", "-q", "-b", "master")
        for rel, mode in (base_files or {}).items():
            self.put(root, rel, mode)
        self.git(root, "add", "-A")
        self.git(root, "commit", "-q", "-m", "base")
        self.git(root, "checkout", "-q", "-b", "s")
        return root

    def put(self, root, rel, mode, text="#!/usr/bin/env bash\nexit 0\n"):
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        path.chmod(mode)

    def commit(self, root, rel, mode, text="#!/usr/bin/env bash\nexit 0\n"):
        self.put(root, rel, mode, text)
        self.git(root, "add", "-A")
        self.git(root, "commit", "-q", "-m", "strand")

    def test_a_recheck_script_committed_100755_is_red(self):
        root = self.repo()
        self.commit(root, self.SCRIPT, 0o755)
        found = of(pc.run([self.SCRIPT], repo=root), "recheck-mode")
        self.assertEqual(["RED"], levels(found))
        self.assertIn(self.SCRIPT, found[0].message)
        self.assertIn("committed 100644 and run with bash/python3 -- chmod -x %s"
                      % self.SCRIPT, found[0].message)

    def test_a_recheck_script_committed_100644_is_green(self):
        root = self.repo()
        self.commit(root, self.SCRIPT, 0o644)
        self.assertEqual([], of(pc.run([self.SCRIPT], repo=root), "recheck-mode"))

    def test_an_untracked_executable_recheck_script_is_red(self):
        root = self.repo()
        self.put(root, self.SCRIPT, 0o755)
        self.assertEqual(["RED"], levels(pc.run([self.SCRIPT], repo=root), "recheck-mode"))

    def test_a_script_the_base_already_carries_unchanged_is_silent(self):
        # Another strand's script on master: not this diff's to answer for.
        root = self.repo({self.SCRIPT: 0o755})
        self.commit(root, "plans/welle-x-2026-01-01/berichte/S1.md", 0o644, "x\n")
        self.assertEqual([], of(pc.run([self.SCRIPT], repo=root), "recheck-mode"))

    def test_a_base_script_this_diff_changes_is_red(self):
        root = self.repo({self.SCRIPT: 0o755})
        self.commit(root, self.SCRIPT, 0o755, "#!/usr/bin/env bash\nexit 1\n")
        self.assertEqual(["RED"], levels(pc.run([self.SCRIPT], repo=root), "recheck-mode"))

    def test_an_executable_outside_recheck_is_silent(self):
        root = self.repo()
        for rel in ("scripts/x.sh", "plans/welle-x-2026-01-01/berichte/run_all.sh"):
            self.commit(root, rel, 0o755)
            self.assertEqual([], of(pc.run([rel], repo=root), "recheck-mode"), rel)


class WaveName(unittest.TestCase):
    """Fund 4 (batch merge 17.10., class K-R2): an added line of code that names
    a file a commit after the gate may change -- a wave directory whole, a
    directory of it, a report's path or file name (`turnaround._needles`) --
    reads that file, so each such commit voids the receipt and the pre stamp
    (`receipt_not_branch_head`). `pre` says so with the file and the line, on
    the added lines only, by the needles of the merge's own reader rule
    (re-check fr d4d5b5375 I2)."""

    WAVE = "welle-x-2026-01-01"

    def git(self, root, *args):
        subprocess.run(["git", "-C", str(root), "-c", "user.name=t", "-c", "user.email=t@t"]
                       + list(args), check=True, capture_output=True)

    def repo(self, base_files=None):
        """`master` with a wave directory and `base_files`, then branch `s`."""
        root = tree(self, dict({"README.md": "x\n",
                                "plans/%s/berichte/S1.md" % self.WAVE: "report\n",
                                "plans/%s/straenge/S1.json" % self.WAVE: "{}\n",
                                "plans/%s/plan-parts/P1.md" % self.WAVE: "plan\n"},
                               **(base_files or {})))
        self.git(root, "init", "-q", "-b", "master")
        self.git(root, "add", "-A")
        self.git(root, "commit", "-q", "-m", "base")
        self.git(root, "checkout", "-q", "-b", "s")
        return root

    def commit(self, root, files):
        for rel, text in files.items():
            path = root / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        self.git(root, "add", "-A")
        self.git(root, "commit", "-q", "-m", "strand")
        return sorted(files)

    def found(self, root, paths):
        return of(pc.run(paths, repo=root), "wave-name")

    def test_a_test_comment_naming_the_wave_whole_is_red_with_file_and_line(self):
        root = self.repo()
        rel = "scripts/tests/test_pipeline_schedule.py"
        paths = self.commit(root, {rel: "import os\n\n# as in %s\n" % self.WAVE})
        found = self.found(root, paths)
        self.assertEqual(["RED"], levels(found))
        self.assertIn("%s:3 " % rel, found[0].message)
        self.assertIn(self.WAVE, found[0].message)
        self.assertIn("placeholder", found[0].message)
        self.assertNotIn("path with /", found[0].message)

    def test_each_code_class_counts_rust_shell_and_the_python_readers(self):
        root = self.repo()
        for rel, line in (("crates/a/src/writer.rs", "/// see %s\n"),
                          ("scripts/pipeline/lane_x.sh", "# %s\n"),
                          ("workshop/tools/x.py", "W = Path('plans') / '%s'\n"),
                          ("crates/a/tests/it.rs", "// %s\n")):
            paths = self.commit(root, {rel: line % self.WAVE})
            self.assertEqual(["RED"], levels(self.found(root, paths)), rel)

    def test_a_path_with_a_slash_to_a_file_no_commit_after_the_gate_changes_is_silent(self):
        root = self.repo()
        paths = self.commit(root, {"scripts/x.py": "R = 'plans/%s/plan-parts/P1.md'\n" % self.WAVE})
        self.assertEqual([], self.found(root, paths))

    # re-check fr d4d5b5375 I2: every form `turnaround._needles` reads, one case each
    def test_each_needle_form_of_the_reader_rule_is_red(self):
        for line, needle in (
                ("D = 'plans/%s/berichte'\n" % self.WAVE, "%s/berichte" % self.WAVE),
                ("G = 'plans/%s/berichte/*.md'\n" % self.WAVE, "%s/berichte" % self.WAVE),
                ("S = '%s/straenge/'\n" % self.WAVE, "%s/straenge" % self.WAVE),
                ("R = 'plans/%s/berichte/S1.md'\n" % self.WAVE,
                 "plans/%s/berichte/S1.md" % self.WAVE),
                # the file name counts beside its wave only (GH #1343)
                ("N = 'S1.md'\nB = '%s/S1'\n" % self.WAVE, "S1.md"),
                ("J = 'S1.json'\nB = '%s/S1'\n" % self.WAVE, "S1.json")):
            root = self.repo()
            paths = self.commit(root, {"scripts/x.py": line})
            found = self.found(root, paths)
            self.assertEqual(["RED"], levels(found), line)
            self.assertIn("scripts/x.py:1 ", found[0].message)
            self.assertIn("`%s`" % needle, found[0].message, line)

    def test_the_parity_case_is_red(self):
        # the batch merge 17.10.: a test constant naming the wave directory
        root = self.repo()
        paths = self.commit(root, {"scripts/tests/test_x.py": 'WAVE = "plans/%s"\n' % self.WAVE})
        self.assertEqual(["RED"], levels(self.found(root, paths)))

    def test_precheck_and_turnaround_judge_a_line_alike(self):
        # the same rule: a one-line code file is red here iff `turnaround`
        # reads a post-gate file of the wave through it
        ta = pc._turnaround()
        post_gate = ["plans/%s/berichte/S1.md" % self.WAVE, "plans/%s/straenge/S1.json" % self.WAVE]
        lines = ("# %s\n", "D = 'plans/%s/berichte'\n", "G = 'plans/%s/berichte/*.md'\n",
                 "S = '%s/straenge/'\n", "R = 'plans/%s/berichte/S1.md'\n",
                 "P = 'plans/%s/plan-parts/P1.md'\n", "N = 'S1.md'\n", "M = 'S1.mdx'\n",
                 "Q = 'recheck-S1'\n", "W = 'plans/<wave>/berichte'\n",
                 "U = 'welle-y-2026-01-01'\n", "X = 'plans/%s/berichte/S10.md'\n",
                 "Y = '%s-old'\n", "B = '%s/S1'; N = 'S1.md'\n")
        for line in lines:
            text = line.replace("%s", self.WAVE)
            root = self.repo()
            paths = self.commit(root, {"scripts/x.py": text})
            red = levels(self.found(root, paths)) == ["RED"]
            reads = bool(ta.python_readers(str(root), post_gate,
                                           specs=(":(literal)scripts/x.py",)))
            self.assertEqual(red, reads, text)

    # re-check fr4 d0f8f69e8 M1 (orchestrator ruling): the needles of open waves
    # only -- the merge judges the post-gate commits of its own wave, a closed one
    # gets none; closed is the Built row `wave close` writes into section Live,
    # a wave without a readable row counts as open (fail-closed)
    def test_a_file_name_only_a_closed_wave_carries_is_silent_and_red_while_it_is_open(self):
        from pipeline import wave
        closed = "welle-c-2026-01-01"
        table = "# Plans\n\n## Live\n\n| Path | What it is |\n|---|---|\n"
        running = wave.live_open(table, closed, "Wave C.", "2026-01-01")
        built = wave.live_close(running, closed, "2026-01-02")[0]
        for readme, want in ((built, []), (running, ["RED"]), (table, ["RED"]),
                             ("no table\n", ["RED"]), (None, ["RED"])):
            files = {"plans/%s/berichte/run.md" % closed: "report\n"}
            if readme is not None:
                files["plans/README.md"] = readme
            root = self.repo(files)
            paths = self.commit(root, {"scripts/x.py": "N = 'run.md'\nB = 'welle-c/run'\n"})
            self.assertEqual(want, levels(self.found(root, paths)), readme)

    def test_a_placeholder_and_an_unknown_wave_are_silent(self):
        root = self.repo()
        paths = self.commit(root, {"scripts/x.py": "# plans/<wave>/berichte\n"
                                                   "# welle-y-2026-01-01\n"})
        self.assertEqual([], self.found(root, paths))

    def test_a_name_on_an_unchanged_base_line_is_not_this_diffs(self):
        root = self.repo({"scripts/x.py": "# %s\n" % self.WAVE})
        paths = self.commit(root, {"scripts/x.py": "# %s\nX = 1\n" % self.WAVE})
        self.assertEqual([], self.found(root, paths))

    def test_docs_and_plans_naming_the_wave_are_silent(self):
        # no reader: a page, a report, a wave's own script under plans/
        root = self.repo()
        paths = self.commit(root, {"docs/x.md": "%s\n" % self.WAVE,
                                   "plans/%s/berichte/S2.md" % self.WAVE: "%s\n" % self.WAVE,
                                   "plans/%s/berichte/S2/x_wave_probe.sh" % self.WAVE: "# %s\n" % self.WAVE})
        self.assertEqual([], self.found(root, paths))

    def test_an_untracked_code_file_counts_every_line(self):
        root = self.repo()
        rel = root / "scripts" / "new.py"
        rel.parent.mkdir(parents=True, exist_ok=True)
        rel.write_text("X = 1\nW = '%s'\n" % self.WAVE, encoding="utf-8")
        found = self.found(root, ["scripts/new.py"])
        self.assertEqual(["RED"], levels(found))
        self.assertIn("scripts/new.py:2 ", found[0].message)


class WaveNameWithoutDate(WaveName):
    """GH #1294 (K2): the open waves were only the `plans/welle-*` of
    `turnaround.NEUTRAL`, and their post-gate files only the ones that glob
    matched -- the running wave of GH #1294 (no `welle-` prefix, no
    date) got no needle, a line naming its report was silent. A wave section
    Live names as running counts as well, its files by its own name."""

    WAVE = "folge-0101"

    def repo(self, base_files=None):
        from pipeline import wave
        table = "# Plans\n\n## Live\n\n| Path | What it is |\n|---|---|\n"
        files = {"plans/README.md": wave.live_open(table, self.WAVE, "Wave F.", "2026-01-01")}
        files.update(base_files or {})
        return super().repo(files)

    # the closed/open cases build their own README for a dated wave
    test_a_file_name_only_a_closed_wave_carries_is_silent_and_red_while_it_is_open = None


class RunArtefacts(unittest.TestCase):
    """`last_run.json` and stray symlinks: four incidents, no gate run lost."""

    def test_a_run_artefact_in_the_diff_is_a_note(self):
        path = "workshop/evals/scenarios/last_run.json"
        root = tree(self, {path: "{}\n"})
        self.assertEqual(["NOTE"], levels(pc.run([path], repo=root), "run-artefact"))

    def test_a_symlink_in_the_diff_is_a_note(self):
        root = tree(self, {"scripts/real.py": "# real\n"})
        (root / ".env").symlink_to(root / "scripts" / "real.py")
        self.assertEqual(["NOTE"], levels(pc.run([".env"], repo=root), "run-artefact"))

    def test_an_ordinary_file_is_silent(self):
        root = tree(self, {"scripts/real.py": "# real\n"})
        self.assertEqual([], of(pc.run(["scripts/real.py"], repo=root), "run-artefact"))


class KdfOffWorker(unittest.TestCase):
    """GH #1216: the vault's argon2id derivation stays off the runtime worker."""

    CELL = "crates/meclaw-cells/src/vault/cell.rs"
    CRYPTO = "crates/meclaw-cells/src/vault/crypto.rs"
    CHANNEL = "crates/meclaw-cells/src/vault/user_channel.rs"
    CLI = "crates/meclaw-cli/src/lib.rs"
    VAULT_CLI = "crates/meclaw-cli/src/vault_cli.rs"

    def findings(self, path, text):
        root = tree(self, {path: text})
        return of(pc.run([path], repo=root), "kdf-off-worker")

    def test_the_unlock_turned_back_to_an_inline_derive_is_red(self):
        found = self.findings(self.CELL, (
            "async fn unlock() {\n"
            "    let key = MasterKey::derive(&passphrase, &salt).map_err(|e| e.to_string())?;\n"
            "}\n"))
        self.assertEqual(["RED"], levels(found))
        self.assertIn(self.CELL + ":2", found[0].message)

    def test_the_unlock_off_the_worker_is_silent(self):
        self.assertEqual([], self.findings(self.CELL, (
            "async fn unlock() {\n"
            "    let key = MasterKey::derive_off_worker(passphrase, salt).await?;\n"
            "}\n")))

    def test_the_named_sync_sites_are_silent(self):
        self.assertEqual([], self.findings(self.CHANNEL, (
            "pub fn add(root: &Path, passphrase: &[u8]) -> Result<i64, String> {\n"
            "    let k = MasterKey::derive(passphrase, &s)?;\n"
            "}\n")))
        self.assertEqual([], self.findings(self.VAULT_CLI, (
            "pub fn run(root: &Path) -> anyhow::Result<()> {\n"
            "    let v = user_channel::add(root, c, &n, &s, &p)?;\n"
            "}\n")))

    def test_a_function_pointer_or_a_bare_naming_is_red(self):
        found = self.findings(self.CELL, (
            "async fn unlock() {\n"
            "    let f = MasterKey::derive;\n"
            "    f(&p, &s)?;\n"
            "}\n"))
        self.assertEqual(["RED"], levels(found))
        self.assertIn(self.CELL + ":2", found[0].message)

    def test_an_alias_of_the_key_type_is_red(self):
        for text in ("use crate::vault::crypto::MasterKey as Mk;\n"
                     "async fn unlock() { Mk::derive(&p, &s)?; }\n",
                     "type Mk = crate::vault::crypto::MasterKey;\n"
                     "async fn unlock() { Mk::derive(&p, &s)?; }\n"):
            found = self.findings(self.CELL, text)
            self.assertEqual(["RED"], levels(found), text)
            self.assertIn(self.CELL + ":1", found[0].message)

    def test_a_braced_import_of_the_sync_cli_is_red(self):
        for text in ("use crate::vault_cli::{run, VaultCommand};\n",
                     "use crate::vault_cli::{\n    VaultCommand,\n    run,\n};\n"):
            self.assertEqual(["RED"], levels(self.findings(self.CLI, text)), text)
        self.assertEqual([], self.findings(
            self.CLI, "use crate::vault_cli::{run_off_worker, VaultCommand};\n"))

    def test_the_crypto_module_is_graded_like_any_other(self):
        found = self.findings(self.CRYPTO, (
            "async fn rewrap() {\n"
            "    let k = MasterKey::derive(p, &s)?;\n"
            "}\n"))
        self.assertEqual(["RED"], levels(found))

    def test_only_add_may_derive_inline_in_the_user_channel(self):
        found = self.findings(self.CHANNEL, (
            "pub fn add(passphrase: &[u8]) -> Result<i64, String> {\n"
            "    let k = MasterKey::derive(passphrase, &s)?;\n"
            "}\n"
            "pub async fn put(passphrase: &[u8]) -> Result<i64, String> {\n"
            "    let k = MasterKey::derive(passphrase, &s)?;\n"
            "}\n"))
        self.assertEqual(["RED"], levels(found))
        self.assertIn(self.CHANNEL + ":5", found[0].message)

    def test_the_user_channel_add_outside_the_cli_blocking_half_is_red(self):
        for path, text in (
                (self.CLI, "async fn entry() { user_channel::add(r, c, &n, &s, &p)?; }\n"),
                (self.CLI, "use meclaw_cells::vault::user_channel::{add, status};\n"),
                (self.VAULT_CLI, "pub async fn put() {\n"
                                 "    user_channel::add(r, c, &n, &s, &p)?;\n}\n")):
            self.assertEqual(["RED"], levels(self.findings(path, text)), (path, text))

    def test_an_external_test_module_does_not_hide_the_rest(self):
        found = self.findings(self.CELL, (
            "#[cfg(test)]\n"
            "mod tests;\n"
            "\n"
            "async fn unlock() {\n"
            "    let key = MasterKey::derive(&passphrase, &salt)?;\n"
            "}\n"))
        self.assertEqual(["RED"], levels(found))
        self.assertIn(self.CELL + ":5", found[0].message)

    def test_a_new_async_fn_in_the_key_impl_is_red(self):
        # re-check fix2 H1: inside `impl MasterKey` the type is `Self`.
        found = self.findings(self.CRYPTO, (
            "impl MasterKey {\n"
            "    pub async fn derive_off_worker(p: Vec<u8>, s: Vec<u8>) -> R {\n"
            "        tokio::task::spawn_blocking(move || Self::derive(&p, &s)).await?\n"
            "    }\n"
            "    pub async fn rewrap(&self) { let k = Self::derive(p, &s)?; }\n"
            "}\n"))
        self.assertEqual(["RED"], levels(found))
        self.assertIn(self.CRYPTO + ":5", found[0].message)
        # Another type's own `derive` is not the key derivation.
        self.assertEqual([], self.findings(
            self.CELL, "impl Other { async fn f() { Self::derive(); } }\n"))

    def test_a_glob_import_of_the_sync_modules_is_red(self):
        for path, text in ((self.CLI, "use crate::vault_cli::*;\n"),
                           (self.CELL, "use crate::vault::user_channel::*;\n")):
            self.assertEqual(["RED"], levels(self.findings(path, text)), (path, text))

    def test_a_url_in_a_string_hides_no_call(self):
        found = self.findings(self.CELL, (
            "async fn unlock() {\n"
            "    let u = \"http://127.0.0.1/\"; let k = MasterKey::derive(&p, &s)?;\n"
            "}\n"))
        self.assertEqual(["RED"], levels(found))
        self.assertIn(self.CELL + ":2", found[0].message)

    def test_an_async_block_inside_a_sync_site_is_red(self):
        found = self.findings(self.CHANNEL, (
            "pub fn add(passphrase: &[u8]) -> Result<i64, String> {\n"
            "    tokio::spawn(async move {\n"
            "        let k = MasterKey::derive(passphrase, &s);\n"
            "    });\n"
            "}\n"))
        self.assertEqual(["RED"], levels(found))
        self.assertIn(self.CHANNEL + ":3", found[0].message)

    def test_a_comment_naming_the_derivation_is_silent(self):
        self.assertEqual([], self.findings(self.CELL, (
            "/// Unlike `MasterKey::derive(..)`, this stays off the worker.\n"
            "async fn unlock() {} // not vault_cli::run either\n")))

    def test_a_test_module_may_derive_inline(self):
        self.assertEqual([], self.findings("crates/meclaw-cells/src/vault/store.rs", (
            "fn salt() {}\n"
            "#[cfg(test)]\n"
            "mod tests {\n"
            "    fn t() { MasterKey::derive(b\"pw\", &s).unwrap(); }\n"
            "}\n")))

    def test_the_sync_vault_cli_from_the_async_entry_is_red(self):
        for call in ("return crate::vault_cli::run(&cli.root, p, c, s, f);\n",
                     "use crate::vault_cli::run;\n"):
            self.assertEqual(["RED"], levels(self.findings(self.CLI, call)), call)

    def test_the_vault_cli_off_the_worker_is_silent(self):
        self.assertEqual([], self.findings(
            self.CLI, "return crate::vault_cli::run_off_worker(r, p, c, s, f).await;\n"))

    def test_a_test_tree_is_not_graded(self):
        path = "crates/meclaw-cells/tests/misc/seed.rs"
        self.assertEqual([], self.findings(path, "MasterKey::derive(b\"pw\", &s).unwrap();\n"))


class PlanCap(unittest.TestCase):
    """The 600-line cap of development-rules § 1, as a note on the diff."""

    PART = "plans/welle-x-2026-01-01/plan-parts/X1-boden.md"

    def test_a_plan_part_over_the_cap_is_a_note(self):
        root = tree(self, {self.PART: "line\n" * 601})
        found = of(pc.run([self.PART], repo=root), "plan-cap")
        self.assertEqual(["NOTE"], [f.level for f in found])
        self.assertIn("601 lines", found[0].message)

    def test_a_plan_part_at_the_cap_is_silent(self):
        root = tree(self, {self.PART: "line\n" * 600})
        self.assertEqual([], of(pc.run([self.PART], repo=root), "plan-cap"))

    def test_the_record_copy_is_exempt(self):
        """`plan-parts/voll/` is where a wave keeps the un-shortened part.

        Wave G wrote the cap into its own tree that way: four parts under the
        cap beside four full copies kept as the record (OR-G0.1). Grading the
        record would make the exemption unusable.
        """
        path = "plans/welle-x-2026-01-01/plan-parts/voll/X1-boden.md"
        root = tree(self, {path: "line\n" * 4610})
        self.assertEqual([], of(pc.run([path], repo=root), "plan-cap"))

    def test_another_long_plan_file_is_silent(self):
        """The cap is about a strand's part, not about every file in plans/."""
        path = "plans/welle-x-2026-01-01/plan.md"
        root = tree(self, {path: "line\n" * 4610})
        self.assertEqual([], of(pc.run([path], repo=root), "plan-cap"))

    def test_a_part_that_is_gone_says_nothing(self):
        """A deleted path is in the diff and not on disk."""
        root = tree(self, {"plans/welle-x-2026-01-01/plan-parts": None})
        self.assertEqual([], of(pc.run([self.PART], repo=root), "plan-cap"))


class NamePatterns(unittest.TestCase):
    """R5, on the files that travel -- the rest of the tree is allowed to."""

    def repo(self, allowed=()):
        return tree(self, {
            "docs/x.en.md": "Written by a-person, on a-domain.example.\n",
            "plans/welle/report.md": "a-person said so.\n",
            "docs/clean.en.md": "Nothing to see.\n",
            "docs/link.en.md": "Filed at github.com/an-owner/meclaw/issues/1.\n",
            "plans/export-fixtures/make_export.py": export_fixture([], allowed=allowed),
        })

    def test_a_travelling_file_with_a_name_is_a_note(self):
        found = of(pc.run(["docs/x.en.md"], repo=self.repo()), "name-pattern")
        self.assertEqual(["NOTE"], [f.level for f in found], found)
        self.assertIn("docs/x.en.md", found[0].message)

    def test_a_file_that_never_travels_is_not_graded(self):
        self.assertEqual([], of(pc.run(["plans/welle/report.md"], repo=self.repo()),
                                "name-pattern"))

    def test_a_clean_file_is_silent(self):
        self.assertEqual([], of(pc.run(["docs/clean.en.md"], repo=self.repo()),
                                "name-pattern"))

    def test_the_projects_own_repository_url_is_not_a_leak(self):
        """The owner handle matches the pattern, and every issue link carries it."""
        self.assertEqual([], of(pc.run(["docs/link.en.md"], repo=self.repo()),
                                "name-pattern"))

    def test_every_burdened_file_is_named(self):
        """One finding per file, and the run does not stop at the first.

        A `return` in the generator ended the whole check after the first hit,
        so two of three burdened files stayed invisible until the next run
        uncovered them -- and the next run is a fix round later.
        """
        root = tree(self, {
            "examples/a.md": "By a-person.\n",
            "examples/b.md": "At a-domain.example.\n",
            "examples/c.md": "Also by a-person.\n",
            "plans/export-fixtures/make_export.py": export_fixture([]),
        })
        found = of(pc.run(["examples/a.md", "examples/b.md", "examples/c.md"], repo=root),
                   "name-pattern")
        self.assertEqual(3, len(found), found)
        for name in ("examples/a.md", "examples/b.md", "examples/c.md"):
            self.assertTrue(any(name in f.message for f in found), (name, found))

    def test_a_file_is_named_once_however_often_it_offends(self):
        root = tree(self, {
            "examples/a.md": "By a-person.\nStill a-person.\nAt a-domain.example.\n",
            "plans/export-fixtures/make_export.py": export_fixture([]),
        })
        self.assertEqual(1, len(of(pc.run(["examples/a.md"], repo=root), "name-pattern")))

    def test_a_hit_the_export_explains_is_silent(self):
        """The allowance is keyed on the PUBLISHED name (`DOCS_MAP`)."""
        root = self.repo(allowed=[("docs/x.md", "the project's own domain")])
        self.assertEqual([], of(pc.run(["docs/x.en.md"], repo=root), "name-pattern"))


class ReasoningEffort(unittest.TestCase):
    """An eval call to the local model lane names its thinking depth (GH #865).

    The rules live in a private module under `workshop/tools/`, which does not
    travel; precheck loads it when it is there and says nothing when it is not.
    Case (1) runs everywhere. The others copy the real module into the fixture
    tree, so they skip where the tree carries none.
    """

    MODULE = "workshop/tools/check_reasoning_effort.py"
    LOCAL_CALL = (
        "import json\n"
        "def ask(env, messages):\n"
        "    base = env['LOCAL_LLM_BASE_URL']\n"
        "    body = {'model': 'm', 'messages': messages%s}\n"
        "    return base, json.dumps(body)\n")

    def with_module(self, files):
        real = REPO / self.MODULE
        private_tree.require(self.MODULE)
        files = dict(files)
        files[self.MODULE] = real.read_text(encoding="utf-8")
        return tree(self, files)

    def graded(self, root, path):
        return of(pc.run([path], repo=root), "reasoning-effort")

    def test_without_the_module_it_says_nothing(self):
        path = "workshop/evals/x/run.py"
        root = tree(self, {path: self.LOCAL_CALL % ""})
        self.assertEqual([], self.graded(root, path))

    def test_a_local_call_names_medium_or_is_red(self):
        path = "workshop/evals/x/run.py"
        for extra, want in (("", ["RED"]),
                            (", 'reasoning_effort': 'medium'", []),
                            (", 'reasoning_effort': 'low'", []),
                            (", 'reasoning_effort': 'xhigh'", ["RED"])):
            root = self.with_module({path: self.LOCAL_CALL % extra})
            self.assertEqual(want, levels(self.graded(root, path)), extra)

    def test_a_local_call_through_a_module_level_url_is_graded(self):
        # The common shape reads the URL once at the top of the module; the
        # function holding the body never spells the variable name itself.
        path = "workshop/evals/x/run.py"
        text = ("import json, os\n"
                "BASE = os.environ.get('LOCAL_LLM_BASE_URL')\n"
                "def ask(messages):\n"
                "    body = {'model': 'm', 'messages': messages%s}\n"
                "    return BASE, json.dumps(body)\n")
        for extra, want in (("", ["RED"]),
                            (", 'reasoning_effort': 'medium'", [])):
            root = self.with_module({path: text % extra})
            self.assertEqual(want, levels(self.graded(root, path)), extra)

    def test_the_base_of_an_attribute_target_is_not_a_local_name(self):
        # `os.environ[...] = ...` binds no name: `os` is the base of the
        # target, and counting it made every function that reads `os` a
        # local-lane caller -- here one that asks a hosted router (review
        # M-5 of GH #865).
        path = "workshop/evals/x/run.py"
        text = ("import json, os\n"
                "os.environ['LOCAL_LLM_BASE_URL'] = 'http://127.0.0.1:8000'\n"
                "CFG = {}\n"
                "CFG['child'] = os.environ['LOCAL_LLM_BASE_URL']\n"
                "def ask(messages):\n"
                "    body = {'model': 'm', 'messages': messages}\n"
                "    return os.environ.get('ROUTER_URL'), CFG, json.dumps(body)\n")
        root = self.with_module({path: text})
        self.assertEqual([], self.graded(root, path))
        # A bare name among the targets still counts, unpacked or not.
        text = ("import json, os\n"
                "BASE, KEY = os.environ['LOCAL_LLM_BASE_URL'], 'k'\n"
                "def ask(messages):\n"
                "    body = {'model': 'm', 'messages': messages}\n"
                "    return BASE, json.dumps(body)\n")
        root = self.with_module({path: text})
        self.assertEqual(["RED"], levels(self.graded(root, path)))

    def test_a_router_call_is_not_graded(self):
        path = "workshop/evals/x/run.py"
        router = self.LOCAL_CALL.replace("LOCAL_LLM_BASE_URL", "OPENROUTER_BASE_URL") % ""
        root = self.with_module({path: router})
        self.assertEqual([], self.graded(root, path))

    def test_an_llm_config_on_the_local_lane_carries_the_effort(self):
        path = "workshop/evals/x/brain/config.json"
        cfg = {"cell": {"type": "llm"},
               "params": {"base_url": "${LOCAL_LLM_BASE_URL:-}", "model": "m"}}
        root = self.with_module({path: json.dumps(cfg)})
        self.assertEqual(["RED"], levels(self.graded(root, path)))
        cfg["params"]["provider_extra"] = {"reasoning_effort": "medium"}
        root = self.with_module({path: json.dumps(cfg)})
        self.assertEqual([], self.graded(root, path))

    def test_a_harness_pointing_a_template_at_the_local_lane_sets_the_effort(self):
        path = "workshop/evals/x/backend.py"
        text = ("def env(src):\n"
                "    return {'MODEL_BUILDER': 'm',\n"
                "            'LOCAL_LLM_BASE_URL': src.get('LOCAL_LLM_BASE_URL', '')}\n")
        root = self.with_module({path: text})
        self.assertEqual(["RED"], levels(self.graded(root, path)))
        root = self.with_module({path: text + "EFFORT_KEY = 'reasoning_effort'\n"})
        self.assertEqual([], self.graded(root, path))

    def test_an_allowed_path_is_not_red(self):
        path = "workshop/evals/builder-scenarios/run_builder_scenarios.py"
        probe = self.LOCAL_CALL.replace("def ask(", "def local_lane_up(") % ""
        root = self.with_module({path: probe})
        self.assertEqual([], self.graded(root, path))


class SheetNumbersMatchTheLock(unittest.TestCase):
    """The ceiling and the air are the Rust lock's numbers, read from it.

    Both were copies, and nothing held the two places together: a fourth raise
    of the ceiling in the lock would have let this station drift silently and
    keep waving through what the lock then stopped.
    """

    # under misc_5/ since the harness fold (GH #1119): the old path skipped quietly
    LOCK = (REPO / "crates" / "meclaw-cells" / "tests" / "misc_5"
            / "gh669_every_class_the_screen_writes_has_a_rule.rs")

    def test_the_two_numbers_are_the_ones_the_lock_asserts(self):
        private_tree.require(str(self.LOCK.relative_to(REPO)))
        text = self.LOCK.read_text(encoding="utf-8")
        ceiling = re.search(r"raw < (\d[\d_]*)", text)
        air = re.search(r"(\d[\d_]*) - raw >= (\d[\d_]*)", text)
        self.assertIsNotNone(ceiling, "the lock no longer asserts a raw ceiling")
        self.assertIsNotNone(air, "the lock no longer reserves air under it")
        self.assertEqual(int(ceiling.group(1).replace("_", "")), pc.SHEET_CEILING)
        self.assertEqual(int(air.group(1).replace("_", "")), pc.SHEET_CEILING)
        self.assertEqual(int(air.group(2).replace("_", "")), pc.SHEET_AIR)


class Cli(unittest.TestCase):
    """The interface the gate station uses, and the exit code it grades on."""

    def call(self, root, *args, stdin=""):
        return subprocess.run(
            [sys.executable, str(SCRIPTS / "precheck.py"), "--repo", str(root)] + list(args),
            input=stdin, capture_output=True, text=True)

    def test_files_from_stdin(self):
        root = tree(self, {"plans/adr/0042-x.md": "# 0042\n"})
        res = self.call(root, "--files-from", "-", stdin="plans/adr/0042-x.md\n")
        self.assertEqual(1, res.returncode, res.stdout + res.stderr)
        self.assertIn("RED adr-pinned-by", res.stdout)

    def test_files_on_the_argv(self):
        root = tree(self, {"plans/adr/0042-x.md": "# 0042\n"})
        res = self.call(root, "--files", "plans/adr/0042-x.md")
        self.assertEqual(1, res.returncode, res.stdout + res.stderr)

    def test_notes_alone_leave_the_station_green(self):
        path = "workshop/evals/scenarios/last_run.json"
        root = tree(self, {path: "{}\n"})
        res = self.call(root, "--files", path)
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertIn("NOTE run-artefact", res.stdout)

    def test_an_empty_diff_is_green_and_silent(self):
        res = self.call(tree(self, {}), "--files-from", "-", stdin="")
        self.assertEqual(0, res.returncode, res.stdout + res.stderr)
        self.assertEqual("", res.stdout.strip())

    def test_every_line_is_a_level_a_check_and_a_message(self):
        root = tree(self, {"plans/adr/0042-x.md": "# 0042\n",
                           "workshop/evals/scenarios/last_run.json": "{}\n"})
        res = self.call(root, "--files", "plans/adr/0042-x.md",
                        "workshop/evals/scenarios/last_run.json")
        for line in res.stdout.strip().splitlines():
            level, check, rest = line.split(" ", 2)
            self.assertIn(level, ("RED", "NOTE"), line)
            self.assertTrue(check.endswith(":"), line)
            self.assertTrue(rest, line)


@private_tree.private()   # GH #1199: the committed private tree (its harness plan)
class TheRealTreeIsGreen(unittest.TestCase):
    """The station must be green on the tree it is committed into.

    Not a fixture: this is the one place the real repository is read, and it
    answers the question a new station always raises -- does it start red? A
    station that does is a station the next strand learns to read past.
    """

    # The one finding the tree carries and keeps: ADR-0002 was written before
    # development-rules § 2b asked for the anchor line, and the anchor gate
    # tolerates it. The precheck grades the ADRs a DIFF touches, so this never
    # reaches a strand -- it only shows up when the whole tree is offered.
    ALLOWED = {("adr-pinned-by", "plans/adr/0002-")}

    # `fmt` is left out here, and only here. Over the whole tree it asks
    # rustfmt about every source there is, which would make `gate-selftest`
    # red over a file outside the diff -- the verdict of the `fmt` station,
    # reported by the wrong one. On a diff it grades what the diff carries,
    # which is the whole point. `testing-rules` likewise (tv-bn M7z): it grades
    # the change against the merge base under an owner ruling
    # (MECLAW_TESTING_RULES_RULING), a verdict name the kit suite drops
    # (OR-T12-21, scripts/tests/__init__.py) -- on a branch that touches the
    # bans it is red here whatever the ruling, the verdict of `pre`/`precheck`.
    NOT_HERE = ("fmt", "testing-rules")

    @classmethod
    def graded(cls, findings):
        """The RED findings this test holds the whole tree to: all but `NOT_HERE`
        and the one `ALLOWED` finding (pinned by TheWholeTreeExemptsExactlyTwoStations)."""
        return [f for f in findings
                if f.level == "RED" and f.check not in cls.NOT_HERE
                and not any(f.check == c and w in f.message for c, w in cls.ALLOWED)]

    def test_the_committed_tree_carries_no_red_finding(self):
        paths = subprocess.run(["git", "-C", str(REPO), "ls-files"],
                               capture_output=True, text=True,
                               check=True).stdout.splitlines()
        red = self.graded(pc.run(paths, repo=REPO))
        self.assertEqual([], red, "\n".join("%s: %s" % (f.check, f.message) for f in red))


def station_name(check):
    """The name a check function reports under: `check_testing_rules` -> `testing-rules`."""
    return check.__name__[len("check_"):].replace("_", "-")


class TheWholeTreeExemptsExactlyTwoStations(unittest.TestCase):
    """OR-T17-4 (welle-testing tv-bn S1): `TheRealTreeIsGreen` leaves out `fmt` and
    `testing-rules`, both gradable only on a diff (and `testing-rules` only with an
    owner ruling), and nothing else. The exemption lives in that one test: every
    other station stays graded over the whole tree, and `testing-rules` keeps
    grading the diff it is handed -- no loosening of the station itself."""

    def test_the_exemption_is_fmt_and_testing_rules_and_nothing_else(self):
        self.assertEqual(("fmt", "testing-rules"), TheRealTreeIsGreen.NOT_HERE)

    def test_both_exempt_stations_still_run_in_the_precheck(self):
        names = [station_name(c) for c in pc.CHECKS]
        for name in TheRealTreeIsGreen.NOT_HERE:
            self.assertIn(name, names, "the exemption names a station the precheck no longer runs")

    def test_a_red_finding_of_every_other_station_stays_red_over_the_whole_tree(self):
        names = sorted({station_name(c) for c in pc.CHECKS})
        red = [pc.Finding("RED", n, "a finding") for n in names]
        kept = {f.check for f in TheRealTreeIsGreen.graded(red)}
        self.assertEqual(set(names) - {"fmt", "testing-rules"}, kept)

    def test_the_testing_rules_station_still_grades_a_diff(self):
        class Bans:
            @staticmethod
            def scan(files, repo, base):
                return iter(())

            @staticmethod
            def rules(files, repo, base):
                yield pc.Finding("RED", "testing-rules", "%s added a ban" % files[0])

        root = tree(self, {"crates/x/tests/a.rs": "fn a() {}\n"})
        with mock.patch.object(pc, "_testing_bans", lambda: Bans), \
                mock.patch.object(pc, "_base", lambda repo: "base"):
            found = [f for f in pc.run(["crates/x/tests/a.rs"], repo=str(root))
                     if f.check == "testing-rules"]
        self.assertEqual([("RED", "crates/x/tests/a.rs added a ban")],
                         [(f.level, f.message) for f in found])


WORKFLOW =REPO / ".github" / "workflows" / "ci.yml"
EXACT = re.compile(r"\d+\.\d+\.\d+")


def workflow_job(name):
    """The text of one job of `.github/workflows/ci.yml` (two-space key under `jobs:`)."""
    text = WORKFLOW.read_text(encoding="utf-8")
    body = text.split("\njobs:\n", 1)[1]
    m = re.search(r"(?ms)^  %s:\n(.*?)(?=^  [A-Za-z][\w-]*:\n|\Z)" % re.escape(name), body)
    if m is None:
        raise AssertionError("ci.yml has no job %r" % name)
    return m.group(1)


def workflow_env(key):
    """The workflow-level `env:` value of `key` in ci.yml, unquoted, or None."""
    text = WORKFLOW.read_text(encoding="utf-8")
    head = text.split("\njobs:\n", 1)[0]
    m = re.search(r'(?m)^  %s:\s*"?([^"\n]+?)"?\s*$' % re.escape(key), head)
    return m.group(1) if m else None


class PublicCiRunsTheTestingChecks(unittest.TestCase):
    """tv-bn-ci (#1209, plan S11 § 3): the testing checks of the local gate have
    the same effect in the public CI. `precheck` never runs there (CI_EXCLUDED:
    the published tree has no `plans/` and no merge base of its own), so ci plans
    the two testing checks by themselves: `test-bans-inventory` over the whole
    tree, and `test-bans` -- `scripts/testing_bans.py`, i.e. the precheck checks
    `test-bans` and `testing-rules` -- over the diff against the base of a pull
    request (`origin/main`, which the gate job's full clone carries)."""

    def setUp(self):
        import gate_plan
        self.gp = gate_plan

    def names(self, paths, mode):
        return {s.name: s for s in self.gp.plan(paths, mode, repo=None)}

    def test_ci_counts_the_testing_bans_over_the_tree(self):
        st = self.names(["README.md"], "ci")
        self.assertIn("test-bans-inventory", st)
        self.assertEqual([["python3", "scripts/testing_bans.py", "--inventory", "--check"]],
                         st["test-bans-inventory"].cmds)
        self.assertNotIn("test-bans-inventory", self.gp.CI_EXCLUDED)
        self.assertIn("ci", self.gp.STATION_TRIGGERS["test-bans-inventory"][1])

    def test_ci_grades_the_added_test_lines_of_its_diff(self):
        paths = ["README.md", "crates/meclaw-core/tests/x.rs", "scripts/tests/test_x.py",
                 "templates/a/config.json", ".config/flaky-legacy.toml"]
        st = self.names(paths, "ci")
        self.assertIn("test-bans", st)
        self.assertEqual([["python3", "scripts/testing_bans.py", "--files",
                           ".config/flaky-legacy.toml", "crates/meclaw-core/tests/x.rs",
                           "scripts/tests/test_x.py"]], st["test-bans"].cmds)
        self.assertFalse(st["test-bans"].cargo)
        # everywhere else `precheck` carries both checks; ci never plans precheck
        for mode in ("strand", "integration", "release"):
            with self.subTest(mode=mode):
                self.assertNotIn("test-bans", self.names(paths, mode))
        self.assertIn("precheck", self.gp.CI_EXCLUDED)
        self.assertEqual(((), ("ci",)), self.gp.STATION_TRIGGERS["test-bans"])
        order = self.gp.STATION_ORDER
        self.assertLess(order.index("test-bans-inventory"), order.index("test-bans"))
        self.assertLess(order.index("test-bans"), order.index("fmt"))

    def test_the_ci_plan_holds_when_the_importer_took_scripts_off_the_path(self):
        # The export selftest (`ci_plan_scripts`) puts `scripts/` on sys.path
        # for its `import gate_plan` and pops it again before it calls
        # `plan(.., "ci")`; the C station must not import from there late.
        probe = ("import sys\n"
                 "sys.path.insert(0, %r)\n"
                 "try:\n"
                 "    import gate_plan\n"
                 "finally:\n"
                 "    sys.path.pop(0)\n"
                 "st = {s.name: s for s in gate_plan.plan(['scripts/tests/test_x.py'], 'ci')}\n"
                 "print(st['test-bans'].cmds[0][-1])\n") % str(SCRIPTS)
        res = subprocess.run([sys.executable, "-I", "-c", probe], cwd=str(SCRIPTS.parent),
                             capture_output=True, text=True, check=False)
        self.assertEqual(0, res.returncode, res.stderr)
        self.assertEqual("scripts/tests/test_x.py", res.stdout.strip())

    def test_every_file_the_change_reservation_reads_reaches_the_ci_station(self):
        import testing_bans as tb
        reserved = [tb.REGISTER_FILE] + [rel for rel, _judge in tb.RESERVED]
        st = self.names(reserved + ["Cargo.lock"], "ci")
        self.assertEqual(sorted(reserved), st["test-bans"].cmds[0][3:])

    def test_the_gate_job_installs_the_pinned_ruff_and_fetches_the_base(self):
        job = workflow_job("gate")
        # merge_base() finds `origin/main` only in a full clone; a shallow one
        # leaves the change reservation without a base (RED, see below)
        self.assertRegex(job, r"(?m)^\s+fetch-depth: 0\s*$")
        self.assertIn("ruff==${{ env.RUFF_VERSION }}", job)
        self.assertRegex(job, r"(?m)^\s+- run: scripts/gate\.sh ci\s*$")
        for key in ("RUFF_VERSION", "CARGO_MUTANTS_VERSION"):
            with self.subTest(key=key):
                self.assertRegex(workflow_env(key) or "", r"^%s$" % EXACT.pattern)

    def test_the_gate_job_fails_unless_ruff_on_path_is_the_pinned_one(self):
        # testing_bans looks ruff up by name only (shutil.which); the job
        # itself proves that the ruff on PATH is the pinned version
        job = workflow_job("gate")
        self.assertRegex(job, r'(?m)^\s+test "\$\(ruff --version\)" = "ruff \$\{\{ env\.RUFF_VERSION \}\}"\s*$')
        self.assertLess(job.index("ruff --version"), job.index("scripts/gate.sh ci"))

    def test_no_workflow_runs_the_mutation_station(self):
        # TV-Q5: no gate station runs cargo-mutants yet; the workflow only
        # declares the version, no job installs or runs it
        for wf in sorted((REPO / ".github" / "workflows").glob("*.yml")):
            with self.subTest(workflow=wf.name):
                self.assertNotRegex(wf.read_text(encoding="utf-8"),
                                    r"(?m)^\s*(?:- )?run:.*cargo[ -]mutants")


class TheCiStationOnAPullRequestCheckout(unittest.TestCase):
    """What `test-bans` sees in the three checkouts the public CI makes."""

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = pathlib.Path(os.path.realpath(tmp.name))
        origin = self.tmp / "origin"
        self.git(None, "init", "-q", "-b", "main", str(origin))
        for rel in (".config/testing-bans.toml", ".config/testing-rulings.toml",
                    ".config/flaky-legacy.toml", "ruff.toml"):
            dest = origin / rel
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(REPO / rel, dest)
        (origin / "README.md").write_text("x\n", encoding="utf-8")
        self.commit(origin, "base")
        self.clone = self.tmp / "clone"
        self.git(None, "clone", "-q", str(origin), str(self.clone))
        test = self.clone / "scripts" / "tests" / "test_x.py"
        test.parent.mkdir(parents=True)
        test.write_text("import time\n\n\ndef test_a():\n    time." + "sleep(1)\n",
                        encoding="utf-8")

    def git(self, tree, *args):
        cmd = ["git"] + (["-C", str(tree)] if tree else []) + list(args)
        res = subprocess.run(cmd, capture_output=True, text=True)
        if res.returncode:
            raise AssertionError("%s: %s" % (cmd, res.stderr))
        return res.stdout

    def commit(self, tree, msg):
        self.git(tree, "add", "-A")
        self.git(tree, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", msg)

    def station(self, *files):
        env = dict(os.environ, MECLAW_GATE_MODE="ci")
        env.pop("MECLAW_TESTING_RULES_RULING", None)
        res = subprocess.run([sys.executable, str(SCRIPTS / "testing_bans.py"),
                              "--repo", str(self.clone), "--files"] + list(files),
                             capture_output=True, text=True, env=env)
        return res.returncode, res.stdout

    def pull_request(self):
        # actions/checkout of a pull request: a detached merge commit, no local
        # `main`, the base as `origin/main` (full clone)
        self.git(self.clone, "checkout", "-q", "--detach")
        self.git(self.clone, "branch", "-q", "-D", "main")
        self.commit(self.clone, "merge of the pull request")

    def test_a_pull_request_is_graded_against_origin_main(self):
        self.pull_request()
        rc, out = self.station("scripts/tests/test_x.py")
        self.assertEqual(1, rc, out)
        self.assertRegex(out, r"RED test-bans: .*py-time")

    def test_a_pull_request_that_adds_a_legacy_flake_is_red(self):
        self.pull_request()
        legacy = self.clone / ".config" / "flaky-legacy.toml"
        legacy.write_text(legacy.read_text(encoding="utf-8")
                          + '\n[[flaky]]\ntest = "c::b::a"\nissue = 1\ncause = "time"\n',
                          encoding="utf-8")
        self.commit(self.clone, "legacy entry")
        rc, out = self.station(".config/flaky-legacy.toml")
        self.assertEqual(1, rc, out)
        self.assertRegex(out, r"RED testing-rules: \.config/flaky-legacy\.toml loosened")

    def test_a_shallow_checkout_fails_closed(self):
        self.pull_request()
        self.git(self.clone, "remote", "remove", "origin")
        rc, out = self.station("scripts/tests/test_x.py", ".config/flaky-legacy.toml")
        self.assertEqual(1, rc, out)
        self.assertIn("no merge base", out)

    def test_a_push_to_main_grades_nothing_the_release_gate_graded(self):
        # a push is an export: its strands were graded by their own precheck,
        # and a loosening it carries came with an owner ruling the CI cannot see
        self.commit(self.clone, "export")
        rc, out = self.station("scripts/tests/test_x.py", ".config/flaky-legacy.toml")
        self.assertEqual(0, rc, out)
        self.assertNotIn("RED", out)


def setUpModule():
    store_isolation.isolate()


def tearDownModule():
    store_isolation.restore()


if __name__ == "__main__":
    unittest.main()
