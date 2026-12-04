"""Unit tests for the wave retro (`scripts/wave_retro.py`, ruling R-P3).

The retro reads three kinds of evidence -- strand reports, gate receipts and
session transcripts -- and turns them into ten numbers. Every test here builds
a throw-away wave that carries all three, so the expectations stay stable and
no test ever touches a real wave, a real transcript or the machine's home.

The fixture wave is deliberately small and deliberately BAD: one strand needs
two gate runs, one of them red for a reason it did not cause, and the
orchestrator reads more than its share. A retro that reports everything green
over this wave is not measuring.
"""

import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import unittest
from scripts.tests import kit_time, private_tree, store_isolation

HERE = pathlib.Path(__file__).resolve().parent
SCRIPTS = HERE.parent
REPO = SCRIPTS.parent
sys.path.insert(0, str(SCRIPTS))

import wave_retro as wr  # noqa: E402
from retro import gates, metrics, render, reports  # noqa: E402

WAVE = "welle-t-2026-01-01"
SESSION = "11111111-2222-3333-4444-555555555555"


def _turn(ts, request_id, inp, cc, cr, out, blocks=None, model=None, cc1h=0):
    """One assistant line of a transcript, in the shape Claude Code writes.

    `cache_creation` splits the write into its two lifetimes, as the API
    reports it; `cc1h` of the `cc` tokens went into the one-hour cache.
    """
    message = {
        "usage": {
            "input_tokens": inp,
            "cache_creation_input_tokens": cc,
            "cache_read_input_tokens": cr,
            "output_tokens": out,
            "cache_creation": {"ephemeral_5m_input_tokens": cc - cc1h,
                               "ephemeral_1h_input_tokens": cc1h},
        },
        "content": blocks or [],
    }
    if model:
        message["model"] = model
    return json.dumps({
        "type": "assistant",
        "timestamp": ts,
        "requestId": request_id,
        "message": message,
    })


def _user(ts, text):
    return json.dumps({
        "type": "user",
        "timestamp": ts,
        "message": {"content": [{"type": "text", "text": text}]},
    })


def fixture_wave(case):
    """A throw-away repo + transcript root holding one measurable wave."""
    tmp = tempfile.TemporaryDirectory()
    case.addCleanup(tmp.cleanup)
    root = pathlib.Path(tmp.name)
    wave = root / "plans" / WAVE
    (wave / "berichte").mkdir(parents=True)
    # The archive in the shape `scripts/strand.sh gate` writes since
    # 2026-09-21: one directory per run, `latest` pointing at the newest
    # (GH #802). The flat shape of before is covered by `_quoting_wave`.
    run_dir = wave / "receipts" / "alpha" / "20260101T101000Z-abc1234"
    run_dir.mkdir(parents=True)
    (wave / "receipts" / "alpha" / "latest").symlink_to(run_dir.name)

    (wave / "berichte" / "alpha.md").write_text(
        "---\n"
        "strang: alpha\n"
        "branch: welle-t/alpha\n"
        "issues: [#1]\n"
        "basis: abc1234\n"
        'gate: "GATE-SUMMARY strand abc1234 12/12 600s GREEN"\n'
        "commits: [abc1234, deadbee]\n"
        "---\n\n"
        "## Auftrag\nEine Kachel.\n\n"
        "## Gate\n"
        "GATE-SUMMARY strand abc1234 11/12 900s RED\n"
        "Rot war `710_the_scenarios_run_against_the_curator::the_copy_is_the_document`\n"
        "-- Basis-Drift aus einer fremden Session.\n"
        "GATE lock-wait [60s behind other runs] 60s NOTE\n"
        "GATE-SUMMARY strand abc1234 12/12 600s GREEN\n\n"
        "## Review\n"
        "- C1 Der Lock prueft die falsche Zeile (alpha.rs:10).\n"
        "- N2 Wortlaut im CHANGELOG stimmt nicht (CHANGELOG.md:3).\n",
        encoding="utf-8")
    (wave / "berichte" / "alpha-review.md").write_text(
        "# Review alpha\nVerdikt: Fix needed\n\n"
        "| Fund | Schwere |\n|---|---|\n| C1 | Critical |\n| N2 | Nit |\n\n"
        "## Critical\n\n"
        "### C1 — Der Lock prueft die falsche Zeile [Inhalt]\n\n"
        "`alpha.rs:10` vergleicht die zweite statt der ersten Kachel.\n\n"
        "## Nit\n\n"
        "### N2 — Die Zeile im Verzeichnis passt nicht\n\n"
        "Der Wortlaut im CHANGELOG nennt die alte Fassung. [Form]\n",
        encoding="utf-8")
    (wave / "berichte" / "beta-report.md").write_text(
        "# beta\nGATE-SUMMARY strand abc1234 12/12 300s GREEN\n",
        encoding="utf-8")
    (wave / "berichte" / "beta-review.md").write_text(
        "# Review beta\nVerdikt: Approved\n\n## Minor\n\n"
        "### N1 — Die Abweisung wird nicht geprueft [Inhalt]\n",
        encoding="utf-8")

    # An analysis document inside the wave that QUOTES a run of another
    # wave. It must not become a run of this one.
    (wave / "befund").mkdir()
    (wave / "befund" / "01-zeit.md").write_text(
        "# Befund\nDie Welle davor fuhr\n"
        "GATE-SUMMARY strand ffff999 9/12 4444s RED\n"
        "und das war ein Fremdbefund.\n", encoding="utf-8")

    with open(run_dir / "last-strand.json", "w") as fh:
        json.dump({
        "mode": "strand",
        "rev": "abc1234",
        "verdict": "GREEN",
        "lock_wait_secs": 60,
        "started": "2026-01-01T10:00:00",
        "finished": "2026-01-01T10:10:00",
        "stations": [{"name": "tests", "scope": "alpha", "secs": 540,
                      "verdict": "GREEN", "log": "tests.log"}],
        }, fh)

    # --- transcripts -----------------------------------------------------
    troot = root / "transcripts"
    subs = troot / SESSION / "subagents"
    subs.mkdir(parents=True)
    (troot / (SESSION + ".jsonl")).write_text("\n".join([
        _user("2026-01-01T09:00:00Z", "Du faehrst die Welle T."),
        _turn("2026-01-01T09:00:10Z", "req_o1", 10, 20_000, 0, 500),
        _turn("2026-01-01T09:30:00Z", "req_o2", 10, 5_000, 25_000, 500),
    ]) + "\n", encoding="utf-8")

    # alpha: two API turns per request id (the duplicate-usage trap), one
    # long gap (Liegezeit), one repeated log read (a poll), one fix round.
    (subs / "agent-aaa1.jsonl").write_text("\n".join([
        _user("2026-01-01T10:00:00Z",
              "Du bist der Bauer des Strangs alpha. Nie `pkill` auf meclaw. "
              "Nie `.env` lesen. Bericht nach plans/" + WAVE + "/berichte/alpha.md."),
        _turn("2026-01-01T10:00:30Z", "req_a1", 5, 120_000, 0, 1,
              [{"type": "tool_use", "id": "t1", "name": "Bash",
                "input": {"command": "tail -40 target/gate/wt/logs/strand-tests.log"}}]),
        _turn("2026-01-01T10:00:31Z", "req_a1", 5, 120_000, 0, 900),
        _turn("2026-01-01T10:05:00Z", "req_a2", 5, 1_000, 120_000, 100,
              [{"type": "tool_use", "id": "t2", "name": "Bash",
                "input": {"command": "sleep 60"}}]),
        _turn("2026-01-01T10:06:00Z", "req_a3", 5, 1_000, 121_000, 100,
              [{"type": "tool_use", "id": "t3", "name": "Bash",
                "input": {"command": "tail -40 target/gate/wt/logs/strand-tests.log"}}]),
        _user("2026-01-01T11:30:00Z",
              "The coordinator sent a message: Fix-Runde 1, bitte C1 beheben."),
        _turn("2026-01-01T13:30:00Z", "req_a4", 5, 1_000, 122_000, 100),
    ]) + "\n", encoding="utf-8")
    (subs / "agent-aaa1.meta.json").write_text(
        json.dumps({"description": "Strang alpha", "agentType": "claude",
                    "model": "opus"}), encoding="utf-8")
    (subs / "agent-bbb1.jsonl").write_text("\n".join([
        _user("2026-01-01T10:00:00Z",
              "Du bist der Bauer des Strangs beta. Nie `pkill` auf meclaw. "
              "Nie `.env` lesen."),
        _turn("2026-01-01T10:10:00Z", "req_b1", 5, 30_000, 0, 400),
    ]) + "\n", encoding="utf-8")
    (subs / "agent-bbb1.meta.json").write_text(
        json.dumps({"description": "Strang beta", "agentType": "claude",
                    "model": "opus"}), encoding="utf-8")
    return root, troot


def run_retro(case, root, troot, *extra):
    argv = [WAVE, "--root", str(root), "--transcripts", str(troot),
            "--sessions", SESSION] + list(extra)
    return wr.main(argv)


class ThresholdTests(unittest.TestCase):
    def test_every_metric_has_a_threshold_from_the_one_file(self):
        """Thirteen metrics, one file, and the file is what the code reads."""
        spec = wr.load_thresholds()
        ids = [m["id"] for m in spec["metrics"]]
        self.assertEqual(ids, [f"Q{n}" for n in range(1, 14)])
        for m in spec["metrics"]:
            self.assertIn("threshold", m)
            self.assertIn("title", m)
            self.assertIn("unit", m)
        self.assertEqual(spec["ruling"], "R-P3")

    def test_thresholds_file_lives_next_to_the_library(self):
        self.assertTrue((SCRIPTS / "retro" / "thresholds.json").is_file())


def wave_with(case, **files):
    """A throw-away wave directory holding the given `berichte/` files."""
    tmp = tempfile.TemporaryDirectory()
    case.addCleanup(tmp.cleanup)
    wave = pathlib.Path(tmp.name) / "plans" / WAVE
    (wave / "berichte").mkdir(parents=True)
    for name, text in files.items():
        (wave / "berichte" / name).write_text(text, encoding="utf-8")
    return wave


class ForeignClassificationTests(unittest.TestCase):
    """Q2: whose fault a red run was (finding 01 section 3.2).

    The reason of a run stands UNDER that run, and the reason of its
    neighbour stands under the neighbour. A window of fixed size around the
    summary line reads both and calls every red run in a busy report
    foreign."""

    def _by_secs(self, wave):
        return {r["secs"]: r for r in gates.runs_of(wave, "strand")}

    def test_a_red_run_is_not_foreign_because_the_next_run_names_a_flake(self):
        wave = wave_with(self, **{"alpha-report.md":
            "# alpha\n\n## Gate\n\n"
            "```\nGATE-SUMMARY strand aaa1111 10/12 500s RED\n```\n\n"
            "Zwei Rote, beide meine: `fmt` und drei goldene Manifeste.\n"
            "Fix-Commits `abc1234` und `def5678`, danach der Gate noch einmal.\n\n"
            "```\nGATE-SUMMARY strand bbb2222 11/12 400s RED\n```\n\n"
            "Die eine rote Station ist `scenarios:builder`,\n"
            "`registry lacks '/os/builder/eyes'` — die Flake #721.\n"})
        runs = self._by_secs(wave)
        self.assertEqual(runs[500]["foreign"], [])
        self.assertTrue(runs[400]["foreign"])

    def test_a_run_that_also_failed_for_its_own_reason_is_the_strands_fault(self):
        """A red run with a genuine station of its own is the strand's, even
        when a second station was somebody else's -- that is how the hand
        count in section 3.2 classifies every mixed run."""
        wave = wave_with(self, **{"alpha-report.md":
            "# alpha\n\n```\nGATE-SUMMARY strand aaa1111 10/12 500s RED\n```\n\n"
            "Zwei Rote:\n\n"
            "1. **Echt.** `gh703_the_chat_shows_its_newest_line` — elf Zeilen "
            "umgestellt.\n"
            "2. **Kontention, kein Befund.** `scenarios:builder`, "
            "`registry lacks '/os/builder/eyes'`.\n"})
        self.assertEqual(self._by_secs(wave)[500]["foreign"], [])

    def test_a_run_that_only_failed_for_a_foreign_reason_is_foreign(self):
        wave = wave_with(self, **{"alpha-report.md":
            "# alpha\n\n```\nGATE-SUMMARY strand aaa1111 11/12 900s RED\n```\n\n"
            "Rot ist genau eine Station, und sie gehoert nicht diesem Diff:\n"
            "`710_the_scenarios_run_against_the_curator::the_copy_is_the_document`\n"
            "— der Baum zog waehrend des Laufs weiter.\n"})
        self.assertEqual(self._by_secs(wave)[900]["foreign"], ["Basis-Drift"])

    def test_a_station_rerun_and_its_green_repeat_are_two_runs(self):
        """`0/1 63s RED` and `1/1 63s GREEN` are the rerun of one station and
        its repeat: same commit, same second, different outcome. A key of
        (mode, rev, secs) alone merges them, red wins, and Q1 loses a run
        while Q2 gains a red one (review M5, turn-id-report.md:379/380)."""
        wave = wave_with(self, **{"alpha-report.md":
            "# alpha\n\n```\n"
            "GATE-SUMMARY strand aaa1111 0/1 63s RED\n"
            "GATE-SUMMARY strand aaa1111 1/1 63s GREEN\n```\n"})
        runs = gates.runs_of(wave, "strand")
        self.assertEqual(len(runs), 2)
        self.assertEqual(sorted(r["verdict"] for r in runs), ["GREEN", "RED"])

    def test_one_run_quoted_in_two_documents_is_still_one_run(self):
        """The dedup over documents stays: the report and the review of a
        strand carry the same line, stations and all."""
        wave = wave_with(self, **{
            "alpha-report.md": "# alpha\nGATE-SUMMARY strand aaa1111 12/13 600s GREEN\n",
            "alpha-review.md": "# review\nGATE-SUMMARY strand aaa1111 12/13 600s GREEN\n"})
        self.assertEqual(len(gates.runs_of(wave, "strand")), 1)


class AskVerdictTests(unittest.TestCase):
    """The runner's third summary word: ASK, a question for the owner.

    A reader of the summary line that knows only GREEN and RED drops an ASK
    run without a trace -- and the run did happen."""

    def test_an_ask_run_is_a_run_with_verdict_ask(self):
        wave = wave_with(self, **{"alpha-report.md":
            "# alpha\n\n```\nGATE-SUMMARY integration abc1234 0/0 5s ASK\n```\n"})
        runs = gates.from_markdown(wave)
        self.assertEqual(len(runs), 1)
        self.assertEqual(runs[0]["verdict"], "ASK")
        self.assertEqual(runs[0]["mode"], "integration")
        self.assertEqual(runs[0]["foreign"], [])


class ForeignCorpusTests(unittest.TestCase):
    """Q2 against the three waves finding 01 section 3.2 counted by hand.

    The share is what the hand count says for H3 (8 of 11) and what its
    per-run classes say for H2 (the two `scenarios:builder` runs of turn-id
    and the one of one-frame). Two runs of H3 are classified the other way
    round than by hand -- `taps` 860 s (a genuine failure next to a drift and
    a flake) and `verdict` 503 s (whose reason stands outside its section) --
    and they cancel out. The test pins the mechanism, not a coincidence.
    """

    def _share(self, wave):
        runs = gates.runs_of(REPO / "plans" / wave, "strand")
        red = [r for r in runs if r["verdict"] == "RED"]
        return len([r for r in red if r["foreign"]]), len(red)

    def setUp(self):
        private_tree.require("plans/welle-h2-2026-09-18")

    def test_h2_counts_the_three_builder_runs_and_no_mixed_one(self):
        self.assertEqual(self._share("welle-h2-2026-09-18"), (3, 6))

    def test_h3_counts_eight_of_eleven_as_the_hand_count_does(self):
        self.assertEqual(self._share("welle-h3-2026-09-18"), (8, 11))

    # There was a third arm here, over `welle-g-2026-09-15`, pinned at (0, 3).
    # H2 and H3 are CLOSED waves: their receipts and reports stand still, so a
    # hand count over them pins a mechanism. Wave G was live when the arm was
    # written, and `runs_of` reads the untracked gate archive and the strand
    # reports as well -- so every further strand of the wave moved the number,
    # and the arm was red for whoever ran a gate next (measured at (1, 9) on
    # 2026-09-19, before this strand's own run was archived). A count over a
    # directory that is still being written to is not a measurement.


class GateDirectoryTests(unittest.TestCase):
    """The second receipt source of the contract: `target/gate/**`.

    A wave measures itself as its last step, BEFORE its receipts are copied
    into `plans/<wave>/receipts/`. Until then the only receipt of the run
    that just finished lies under `target/gate/<tree>/` (review M2)."""

    def _receipt(self, path, rev, secs):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps({
            "mode": "strand", "rev": rev, "verdict": "GREEN",
            "lock_wait_secs": 30,
            "started": "2026-01-01T10:00:00",
            "finished": f"2026-01-01T10:0{secs // 60}:{secs % 60:02d}",
            "stations": [{"name": "tests", "verdict": "GREEN"}],
        }), encoding="utf-8")

    def test_the_gate_directory_is_read_while_the_wave_kept_no_receipts(self):
        wave = wave_with(self, **{"alpha-report.md": "# alpha\nKein Gate zitiert.\n"})
        gate_dir = wave.parent.parent / "target" / "gate"
        self._receipt(gate_dir / "wt-alpha" / "last-strand.json", "ccc3333", 120)
        self.assertEqual(gates.runs_of(wave, "strand"), [])
        runs = gates.runs_of(wave, "strand", gate_dir=gate_dir)
        self.assertEqual([(r["rev"], r["secs"]) for r in runs], [("ccc3333", 120)])

    def test_an_archived_wave_ignores_the_gate_directory_of_this_tree(self):
        """A wave that kept its receipts is measured from them alone --
        otherwise every old wave inherits the runs of the tree measuring it."""
        wave = wave_with(self, **{"alpha-report.md": "# alpha\n"})
        (wave / "receipts" / "alpha").mkdir(parents=True)
        self._receipt(wave / "receipts" / "alpha" / "last-strand.json", "aaa1111", 60)
        gate_dir = wave.parent.parent / "target" / "gate"
        self._receipt(gate_dir / "wt-fremd" / "last-strand.json", "ccc3333", 120)
        runs = gates.runs_of(wave, "strand", gate_dir=gate_dir)
        self.assertEqual([r["rev"] for r in runs], ["aaa1111"])



class ArchiveLayoutTests(unittest.TestCase):
    """Both shapes of `receipts/<strand>/` are the strand's archive (GH #802).

    Until 2026-09-21 a gate run wrote its receipt, its run log and its station
    logs FLAT into `plans/<wave>/receipts/<strand>/`, so the second run of a
    strand wrote over the first. Since then `scripts/strand.sh gate` gives
    every run a directory of its own, `<timestamp>-<sha>/`, with a `latest`
    pointer beside it. The retro globbed `*.json` flat and saw nothing of a
    run archived the new way.

    What that costs is the red run. A report head quotes the LAST gate line,
    the green one; the red first run of a strand often exists in the archive
    alone -- so a retro that reads the flat layout only reports every wave as
    green at the first try, which is the one number R-P3 exists to measure.
    A wave in the middle of the change carries both layouts at once (the
    strand that made it does), so both are read and each run counted once.
    """

    def _receipt(self, path, rev, secs, verdict="GREEN"):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps({
            "mode": "strand", "rev": rev, "verdict": verdict,
            "lock_wait_secs": 0,
            "started": "2026-01-01T10:00:00",
            "finished": f"2026-01-01T10:{secs // 60:02d}:{secs % 60:02d}",
            "stations": [{"name": "tests", "verdict": verdict}],
        }), encoding="utf-8")

    def _wave(self):
        """One strand whose report quotes its GREEN run and nothing else."""
        return wave_with(self, **{"alpha.md":
            "---\n"
            "strang: alpha\n"
            "branch: welle-t/alpha\n"
            "issues: [#1]\n"
            "basis: 9999999\n"
            'gate: "GATE-SUMMARY strand bbb2222 12/12 720s GREEN"\n'
            "commits: [aaa1111, bbb2222]\n"
            "---\n\n"
            "## Gate\nDer rote erste Lauf steht nur im Archiv.\n"})

    def _seen(self, wave):
        return sorted((r["rev"][:7], r["secs"])
                      for r in gates.runs_of(wave, "strand"))

    def test_a_run_in_its_own_directory_is_a_run_of_the_strand(self):
        """The red first run lies in `<timestamp>-<sha>/` and nowhere else."""
        wave = self._wave()
        self._receipt(wave / "receipts" / "alpha" / "20260101T100000Z-aaa1111"
                      / "last-strand.json", "aaa1111", 480, verdict="RED")
        self.assertEqual(self._seen(wave),
                         [("aaa1111", 480), ("bbb2222", 720)])

    def test_the_old_flat_run_and_the_new_archived_one_are_two_runs(self):
        """What an archive looks like on the day the layout changed: the
        first run flat, the second in its folder. Both are the strand's."""
        wave = self._wave()
        self._receipt(wave / "receipts" / "alpha" / "last-strand.json",
                      "aaa1111", 480, verdict="RED")
        self._receipt(wave / "receipts" / "alpha" / "20260101T100000Z-bbb2222"
                      / "last-strand.json", "bbb2222", 720)
        self.assertEqual(self._seen(wave),
                         [("aaa1111", 480), ("bbb2222", 720)])

    def test_the_latest_pointer_is_not_a_second_run(self):
        """`latest` is a symlink onto one of the folders, so the glob walks
        the same receipt a second time under a second name."""
        wave = self._wave()
        folder = wave / "receipts" / "alpha"
        self._receipt(folder / "20260101T100000Z-aaa1111" / "last-strand.json",
                      "aaa1111", 480, verdict="RED")
        (folder / "latest").symlink_to("20260101T100000Z-aaa1111")
        runs = gates.runs_of(wave, "strand")
        self.assertEqual(self._seen(wave),
                         [("aaa1111", 480), ("bbb2222", 720)])
        self.assertEqual([r for r in runs if "latest" in r["source"]], [])

    def test_the_two_receipts_of_one_run_are_one_run(self):
        """A run folder holds `last-strand.json` AND `strand-<sha>.json`,
        the same document under two names -- as the flat layout did."""
        wave = self._wave()
        run = wave / "receipts" / "alpha" / "20260101T100000Z-aaa1111"
        self._receipt(run / "last-strand.json", "aaa1111", 480, verdict="RED")
        self._receipt(run / "strand-aaa1111.json", "aaa1111", 480,
                      verdict="RED")
        self.assertEqual(self._seen(wave),
                         [("aaa1111", 480), ("bbb2222", 720)])


class LowerBoundTests(unittest.TestCase):
    """Q1 and Q3 count what is documented, and say so when that is less.

    Finding 01 section 3.2 says it in one sentence -- "die Berichts-Zählung
    ist die Untergrenze" -- and names three runs of H2 that carry no seconds
    and several queue waits written as prose. The numbers cannot catch them;
    the report can say that they exist (review M4)."""

    def _retro(self, root, troot):
        run_retro(self, root, troot)
        return (root / "plans" / WAVE / "retro.md").read_text(encoding="utf-8")

    def test_a_run_without_seconds_makes_q1_a_lower_bound(self):
        root, troot = fixture_wave(self)
        bericht = root / "plans" / WAVE / "berichte" / "alpha.md"
        bericht.write_text(bericht.read_text(encoding="utf-8") +
                           "\nEin dritter Lauf, im Bericht ohne Sekunden:\n"
                           "GATE-SUMMARY strand abc1234 11/12 RED\n",
                           encoding="utf-8")
        self.assertTrue(wr.metric_row(self._retro(root, troot), "Q1")["wert"]
                        .startswith("≥"))

    def test_a_queue_wait_written_as_prose_makes_q3_a_lower_bound(self):
        root, troot = fixture_wave(self)
        bericht = root / "plans" / WAVE / "berichte" / "beta-report.md"
        bericht.write_text(bericht.read_text(encoding="utf-8") +
                           "\nDie Schlange davor: lock_wait 1352s.\n",
                           encoding="utf-8")
        self.assertTrue(wr.metric_row(self._retro(root, troot), "Q3")["wert"]
                        .startswith("≥"))

    def test_a_wave_that_documented_everything_keeps_the_plain_number(self):
        root, troot = fixture_wave(self)
        retro = self._retro(root, troot)
        for metric in ("Q1", "Q3"):
            self.assertFalse(wr.metric_row(retro, metric)["wert"].startswith("≥"))


class ProvisionalTests(unittest.TestCase):
    """A wave measured while it still runs says so.

    The retro of the wave it belongs to is measured in ONE worktree, and the
    other strands are not merged yet: Q1, Q3 and Q9 are then the numbers of
    the strands that ARE there, standing in a table next to finished waves
    (review M1). The run says how many strands it saw, and the wave's own
    orchestrator makes the line again at the end."""

    def _line(self, root):
        text = (root / "plans" / "retro" / "RETRO.md").read_text(encoding="utf-8")
        rows = [l for l in text.splitlines() if WAVE in l]
        self.assertEqual(len(rows), 1, text)
        return rows[0]

    def test_the_history_line_names_the_strands_it_was_measured_over(self):
        root, troot = fixture_wave(self)
        run_retro(self, root, troot, "--provisional")
        self.assertIn("vorläufig (2 Stränge)", self._line(root))
        retro = (root / "plans" / WAVE / "retro.md").read_text(encoding="utf-8")
        self.assertIn("vorläufig (2 Stränge)", retro)
        self.assertLessEqual(len(retro.splitlines()), 40)

    def test_the_final_run_replaces_the_provisional_line(self):
        root, troot = fixture_wave(self)
        run_retro(self, root, troot, "--provisional")
        run_retro(self, root, troot)
        self.assertNotIn("vorläufig", self._line(root))


class MetricTests(unittest.TestCase):
    def setUp(self):
        self.root, self.troot = fixture_wave(self)
        self.assertEqual(run_retro(self, self.root, self.troot), 0)
        self.retro = (self.root / "plans" / WAVE / "retro.md").read_text(encoding="utf-8")
        self.verlauf = (self.root / "plans" / "retro" / "RETRO.md").read_text(encoding="utf-8")

    def test_every_metric_is_in_the_report(self):
        for n in range(1, len(wr.load_thresholds()["metrics"]) + 1):
            self.assertRegex(self.retro, rf"\|\s*Q{n}\s*\|")

    def test_report_stays_under_forty_lines(self):
        self.assertLessEqual(len(self.retro.splitlines()), 40)

    def test_table_carries_value_threshold_verdict_and_suggestion(self):
        head = [l for l in self.retro.splitlines() if l.startswith("| Q |")]
        self.assertEqual(len(head), 1)
        for col in ("Wert", "Schwelle", "Verdikt", "Vorschlag"):
            self.assertIn(col, head[0])

    def test_q1_counts_three_strand_runs_over_two_strands(self):
        """alpha ran twice, beta once: 3/2 = 1.5 -- exactly at the threshold."""
        q = wr.metric_row(self.retro, "Q1")
        self.assertEqual(q["wert"], "1,5")
        self.assertEqual(q["verdikt"], "OK")

    def test_a_run_quoted_in_an_analysis_document_is_not_a_run_of_this_wave(self):
        """A wave that measures other waves carries their GATE-SUMMARY lines
        in its findings. Runs count only where a wave RAN them: the strand
        reports, the wave receipt and the receipt files."""
        self.assertEqual(wr.metric_row(self.retro, "Q1")["wert"], "1,5")
        self.assertIn("3 Strang-Gate-Läufe", self.retro)

    def test_q2_names_the_foreign_red_run(self):
        """One red run, and its cause was a foreign session -- 100 %."""
        q = wr.metric_row(self.retro, "Q2")
        self.assertEqual(q["wert"], "100 %")
        self.assertEqual(q["verdikt"], "VERSTOSS")

    def test_q5_counts_a_finding_once_although_the_review_lists_it_twice(self):
        """alpha's review names C1 and N2 in its summary table AND as a
        heading each. Counting both shapes doubles every review that has a
        table, and the form share then measures the table, not the review."""
        self.assertEqual(self.retro.count("| Q5 |"), 1)
        q = wr.metric_row(self.retro, "Q5")
        self.assertEqual(q["wert"], "33 %")

    def test_q5_reads_the_body_of_a_finding_not_only_its_heading(self):
        """N2's mark stands in the sentence under its heading, not in the
        heading. A reader that stops at the heading misses the mark."""
        root, troot = fixture_wave(self)
        run_retro(self, root, troot)
        text = (root / "plans" / WAVE / "retro.md").read_text(encoding="utf-8")
        self.assertEqual(wr.metric_row(text, "Q5")["wert"], "33 %")

    def test_q5_splits_form_findings_from_real_ones(self):
        """Three findings, one of them marked form -- 33 %. The third is written
        as a heading (`### N1 — ...`), the shape every H2/H3 review uses; a
        finder that only reads bullets would count two and report 50 %."""
        q = wr.metric_row(self.retro, "Q5")
        self.assertEqual(q["wert"], "33 %")

    def test_q6_counts_a_cache_creation_once_per_request_id(self):
        """Two assistant lines share req_a1 and carry the same usage; counting
        both would report two cache creations over 100k where there was one."""
        q = wr.metric_row(self.retro, "Q6")
        self.assertEqual(q["wert"], "123k / 1")

    def test_q4_measures_the_fix_round_against_the_build_not_the_wait(self):
        """alpha built for 6 min and fixed for 2 h; the 84 min it lay idle
        waiting for the review belong to neither section (finding 01 § 3.1)."""
        q = wr.metric_row(self.retro, "Q4")
        self.assertEqual(q["wert"], "10,0")
        self.assertEqual(q["verdikt"], "VERSTOSS")

    def test_q7_counts_every_poll_not_only_the_repeated_one(self):
        """Two reads of the same gate log and one `sleep` are three polls.

        The first look at a log is a poll like the second: the run is in the
        background, and every look costs a full turn over the agent's whole
        context (finding 02 section 3.4). Counting only the repeats reported
        46 for wave P where the transcripts hold over 2 000."""
        q = wr.metric_row(self.retro, "Q7")
        self.assertEqual(q["wert"], "3")
        self.assertEqual(q["verdikt"], "VERSTOSS")

    def test_q9_reports_the_two_hour_idle_gap(self):
        q = wr.metric_row(self.retro, "Q9")
        self.assertEqual(q["verdikt"], "VERSTOSS")

    def test_q10_measures_the_orchestrator_share(self):
        q = wr.metric_row(self.retro, "Q10")
        self.assertTrue(q["wert"].endswith("%"))

    def test_verlauf_line_carries_the_wave_and_every_column(self):
        row = [l for l in self.verlauf.splitlines() if WAVE in l]
        self.assertEqual(len(row), 1)
        # Date, wave, one cell per metric, breaches: that many cells + 1.
        spec = wr.load_thresholds()
        self.assertEqual(row[0].count("|"),
                         len(spec["metrics"]) + len(spec["store_metrics"]) + 4)

    def test_verlauf_line_is_idempotent(self):
        run_retro(self, self.root, self.troot)
        run_retro(self, self.root, self.troot)
        text = (self.root / "plans" / "retro" / "RETRO.md").read_text(encoding="utf-8")
        self.assertEqual(sum(1 for l in text.splitlines() if WAVE in l), 1)


class MessartefaktTests(unittest.TestCase):
    """The four numbers wave P measured as artefacts of its own bookkeeping.

    The first real run over wave P reported 8,3 gate runs per strand, a gate
    share of 141 percent, a fix round of 0,0 and 46 polls -- none of them a
    property of the wave. Every test here is one of those four, written over
    a fixture that carries the shape that produced it.
    """

    # --- Q1: whose run a quoted GATE-SUMMARY line is -------------------
    def _quoting_wave(self, commits="[aaa1111]"):
        """A report that QUOTES a foreign run next to its own, and keeps the
        receipt of its own. Wave P's strands reviewed other waves, so their
        reports carry dozens of GATE-SUMMARY lines that were never theirs."""
        wave = wave_with(self, **{"alpha.md":
            "---\n"
            "strang: alpha\n"
            "branch: welle-t/alpha\n"
            "issues: [#1]\n"
            "basis: 9999999\n"
            'gate: "GATE-SUMMARY strand aaa1111 12/12 600s GREEN"\n'
            f"commits: {commits}\n"
            "---\n\n"
            "## Gate\n"
            "GATE-SUMMARY strand aaa1111 12/12 600s GREEN\n\n"
            "## Befund zur Welle davor\n"
            "Ihr Bauer zitierte\n"
            "GATE-SUMMARY strand ffff999 9/12 4444s RED\n"
            "und einmal mehr\n"
            "GATE-SUMMARY strand eeee888 11/12 2222s RED\n"})
        # Deliberately the FLAT archive of before 2026-09-21 (GH #802): every
        # wave up to welle-live carries it, and the reader has to keep it.
        (wave / "receipts" / "alpha").mkdir(parents=True)
        (wave / "receipts" / "alpha" / "last-strand.json").write_text(json.dumps({
            "mode": "strand",
            "rev": "aaa1111222233334444555566667777888899990",
            "verdict": "GREEN", "lock_wait_secs": 0,
            "started": "2026-01-01T10:00:00",
            "finished": "2026-01-01T10:10:00",
            "stations": [{"name": "tests", "verdict": "GREEN"}],
        }), encoding="utf-8")
        return wave

    def test_a_quoted_foreign_run_is_not_a_run_of_this_strand(self):
        """Only a run whose rev is a commit of the strand, or a receipt in
        the strand's own archive, is the strand's."""
        runs = gates.runs_of(self._quoting_wave(), "strand")
        self.assertEqual([r["rev"][:7] for r in runs], ["aaa1111"])

    def test_the_archive_receipt_and_its_quoted_line_are_one_run(self):
        """The receipt carries the full sha, the report the short one. Keyed
        by the full string they are two runs of the same commit."""
        runs = gates.runs_of(self._quoting_wave(), "strand")
        self.assertEqual(len(runs), 1)
        self.assertEqual(runs[0]["secs"], 600)

    def test_a_strand_without_commits_in_its_head_keeps_every_quoted_line(self):
        """H2, H3 and G predate the head block. Without a commit list there
        is nothing to filter against, so their reports count as before."""
        wave = wave_with(self, **{"alpha-report.md":
            "# alpha\n"
            "GATE-SUMMARY strand aaa1111 12/12 600s GREEN\n"
            "GATE-SUMMARY strand bbb2222 11/12 400s RED\n"})
        self.assertEqual(len(gates.runs_of(wave, "strand")), 2)

    def test_a_receipt_of_a_throwaway_repo_is_not_a_run_of_the_strand(self):
        """`receipts/<strand>/` of a strand that worked in the main tree
        collected 33 one-second receipts of throw-away repos -- a test that
        pointed its archive at the real one. Their revs are commits of no
        strand, so the commit list drops them."""
        wave = self._quoting_wave()
        (wave / "receipts" / "alpha" / "strand-dead.json").write_text(json.dumps({
            "mode": "strand", "rev": "dead0000beef", "verdict": "GREEN",
            "started": "2026-01-01T11:45:03", "finished": "2026-01-01T11:45:03",
            "stations": [{"name": "ok", "verdict": "GREEN"}],
        }), encoding="utf-8")
        self.assertEqual([r["rev"][:7] for r in gates.runs_of(wave, "strand")],
                         ["aaa1111"])

    # --- Q3: gate seconds against the wall clock of a strand -----------
    def test_q3_is_na_when_the_gate_seconds_pass_the_wall_clock(self):
        """A share above 100 percent is not a measurement, it is a run that
        belongs to no strand -- wave P reported 141 percent."""
        root, troot = fixture_wave(self)
        bericht = root / "plans" / WAVE / "berichte" / "beta-report.md"
        bericht.write_text(
            "# beta\nGATE-SUMMARY strand abc1234 12/12 99000s GREEN\n",
            encoding="utf-8")
        run_retro(self, root, troot)
        text = (root / "plans" / WAVE / "retro.md").read_text(encoding="utf-8")
        q = wr.metric_row(text, "Q3")
        self.assertEqual(q["wert"], "n/a")
        self.assertIn("Wanduhr", q["vorschlag"])

    def test_q3_counts_the_wall_clock_up_to_the_review_of_the_same_strand(self):
        """The strand's wall clock ends with the last turn of its review or
        its fix round, not with the last turn of its builder."""
        root, troot = fixture_wave(self)
        subs = troot / SESSION / "subagents"
        (subs / "agent-ccc1.jsonl").write_text("\n".join([
            _user("2026-01-01T14:00:00Z", "Du bist der Reviewer von alpha."),
            _turn("2026-01-01T20:00:00Z", "req_c1", 5, 1_000, 2_000, 100),
        ]) + "\n", encoding="utf-8")
        (subs / "agent-ccc1.meta.json").write_text(
            json.dumps({"description": "Review Strang alpha"}), encoding="utf-8")
        run_retro(self, root, troot)
        text = (root / "plans" / WAVE / "retro.md").read_text(encoding="utf-8")
        self.assertEqual(wr.metric_row(text, "Q3")["wert"], "5 %")

    # --- Q4: a fix round is an agent of its own ------------------------
    def test_q4_measures_a_separate_fix_round_agent_against_its_builder(self):
        """Wave P gave every fix round a fresh agent (`Fix-Runde <strand>`),
        so no builder had a second section and Q4 read 0,0."""
        root, troot = fixture_wave(self)
        subs = troot / SESSION / "subagents"
        (subs / "agent-ddd1.jsonl").write_text("\n".join([
            _user("2026-01-01T12:00:00Z", "Du bist der Bauer des Strangs gamma."),
            _turn("2026-01-01T12:10:00Z", "req_d1", 5, 2_000, 0, 100),
        ]) + "\n", encoding="utf-8")
        (subs / "agent-ddd1.meta.json").write_text(
            json.dumps({"description": "P9 gamma bauen"}), encoding="utf-8")
        (subs / "agent-ddd2.jsonl").write_text("\n".join([
            _user("2026-01-01T13:00:00Z", "Du bist der Bauer des Strangs gamma."),
            _turn("2026-01-01T13:05:00Z", "req_d2", 5, 2_000, 0, 100),
        ]) + "\n", encoding="utf-8")
        (subs / "agent-ddd2.meta.json").write_text(
            json.dumps({"description": "Fix-Runde P9 gamma"}), encoding="utf-8")
        run_retro(self, root, troot)
        text = (root / "plans" / WAVE / "retro.md").read_text(encoding="utf-8")
        # gamma: 600 s built, 300 s fixed -> 0,5; alpha 20,0; beta 0,0.
        self.assertEqual(wr.metric_row(text, "Q4")["wert"], "0,5")

    def test_a_fix_round_agent_is_not_counted_as_a_builder(self):
        root, troot = fixture_wave(self)
        subs = troot / SESSION / "subagents"
        (subs / "agent-ddd2.jsonl").write_text("\n".join([
            _user("2026-01-01T13:00:00Z", "Du bist der Bauer des Strangs alpha."),
            _turn("2026-01-01T13:05:00Z", "req_d2", 5, 900_000, 0, 100),
        ]) + "\n", encoding="utf-8")
        (subs / "agent-ddd2.meta.json").write_text(
            json.dumps({"description": "Fix-Runde alpha"}), encoding="utf-8")
        run_retro(self, root, troot)
        text = (root / "plans" / WAVE / "retro.md").read_text(encoding="utf-8")
        self.assertEqual(wr.metric_row(text, "Q6")["wert"], "123k / 1")
        self.assertIn("(2 Bauer)", text)

    # --- Q7: every poll, whatever shape it takes -----------------------
    def test_q7_counts_a_task_output_a_gate_log_and_an_idle_echo(self):
        """Three shapes the guard of 19.09. names, and none of them is a
        repeated read of a `.log` file: a background task's output, a gate
        station log under `target/gate/**/logs`, and `echo idle`."""
        root, troot = fixture_wave(self)
        subs = troot / SESSION / "subagents"
        (subs / "agent-eee1.jsonl").write_text("\n".join([
            _user("2026-01-01T15:00:00Z", "Du bist der Bauer des Strangs delta."),
            _turn("2026-01-01T15:01:00Z", "req_e1", 5, 1_000, 0, 10,
                  [{"type": "tool_use", "id": "p1", "name": "Bash",
                    "input": {"command": "tail -2 /tmp/x/tasks/b3l3m4gqm.output"}}]),
            _turn("2026-01-01T15:02:00Z", "req_e2", 5, 1_000, 0, 10,
                  [{"type": "tool_use", "id": "p2", "name": "Read",
                    "input": {"file_path": "/tmp/x/tasks/bpdeeck41.output"}}]),
            _turn("2026-01-01T15:03:00Z", "req_e3", 5, 1_000, 0, 10,
                  [{"type": "tool_use", "id": "p3", "name": "Bash",
                    "input": {"command": "echo idle"}}]),
            _turn("2026-01-01T15:04:00Z", "req_e4", 5, 1_000, 0, 10,
                  [{"type": "tool_use", "id": "p4", "name": "Bash",
                    "input": {"command": "cat /home/x/target/gate/wt/logs/"
                                         "strand-tests.log"}}]),
            _turn("2026-01-01T15:05:00Z", "req_e5", 5, 1_000, 0, 10,
                  [{"type": "tool_use", "id": "p5", "name": "Bash",
                    "input": {"command": "git diff --stat"}}]),
        ]) + "\n", encoding="utf-8")
        (subs / "agent-eee1.meta.json").write_text(
            json.dumps({"description": "P9 delta bauen"}), encoding="utf-8")
        run_retro(self, root, troot)
        text = (root / "plans" / WAVE / "retro.md").read_text(encoding="utf-8")
        self.assertEqual(wr.metric_row(text, "Q7")["wert"], "7")


def _agent(calls):
    """An agent as `transcripts.scan` returns it, reduced to its calls."""
    from datetime import datetime
    return {"calls": [
        {"t0": datetime.fromisoformat(ts.replace("Z", "+00:00")),
         "model": model, "inp": 1, "cc": cc, "cc5": cc - cc1h, "cc1h": cc1h,
         "cr": 0, "out": 1}
        for ts, model, cc, cc1h in calls]}


class CacheTests(unittest.TestCase):
    """Q11: calls that came back after the 5-minute cache expired (GH #861).

    Measured over the 87 agents of wave Substrat: 2,2 % of the calls came
    after a 5-60 minute pause and wrote 57,7 % of all cache tokens, and not
    one token went into the one-hour cache. A finding without a threshold
    until a wave has measured the other lifetime.
    """

    OPUS = "claude-opus-x"

    def _one_agent(self):
        return _agent([
            ("2026-01-01T10:00:00Z", self.OPUS, 40_000, 0),
            ("2026-01-01T10:01:00Z", self.OPUS, 10_000, 0),
            ("2026-01-01T10:11:00Z", self.OPUS, 100_000, 0),
            ("2026-01-01T12:11:00Z", self.OPUS, 50_000, 0),
        ])

    def test_q11_counts_the_calls_after_a_five_to_sixty_minute_pause_and_their_writes(self):
        from retro import cache
        got = cache.pauses([self._one_agent()])
        self.assertEqual(got, {"calls": 4, "late": 1, "writes": 200_000,
                               "late_writes": 100_000, "long_writes": 0})
        rows = wr.metrics.rows({"agents": [self._one_agent()]},
                               {"metrics": [m for m in wr.load_thresholds()["metrics"]
                                            if m["id"] == "Q11"]})
        self.assertEqual(rows[0]["value"], "25,0 % / 50 % (1 h: 0 %)")

    def test_q11_keeps_one_chain_per_model(self):
        """Each model keeps its own cache. A small model called every two
        minutes does not keep the big one's cache warm."""
        from retro import cache
        agent = _agent([
            ("2026-01-01T10:00:00Z", self.OPUS, 50_000, 0),
            ("2026-01-01T10:02:00Z", "claude-haiku-x", 1_000, 0),
            ("2026-01-01T10:04:00Z", "claude-haiku-x", 1_000, 0),
            ("2026-01-01T10:06:00Z", "claude-haiku-x", 1_000, 0),
            ("2026-01-01T10:08:00Z", "claude-haiku-x", 1_000, 0),
            ("2026-01-01T10:10:00Z", self.OPUS, 50_000, 0),
        ])
        got = cache.pauses([agent])
        self.assertEqual(got["late"], 1)
        self.assertEqual(got["late_writes"], 50_000)

    def test_q11_reports_the_one_hour_share(self):
        from retro import cache
        agent = _agent([
            ("2026-01-01T10:00:00Z", self.OPUS, 40_000, 40_000),
            ("2026-01-01T10:20:00Z", self.OPUS, 60_000, 0),
        ])
        got = cache.pauses([agent])
        self.assertEqual(got["long_writes"], 40_000)
        rows = wr.metrics.rows({"agents": [agent]},
                               {"metrics": [m for m in wr.load_thresholds()["metrics"]
                                            if m["id"] == "Q11"]})
        self.assertEqual(rows[0]["value"], "50,0 % / 60 % (1 h: 40 %)")

    def test_q11_is_a_finding_without_threshold(self):
        root, troot = fixture_wave(self)
        subs = troot / SESSION / "subagents"
        (subs / "agent-fff1.jsonl").write_text("\n".join([
            _user("2026-01-01T10:00:00Z", "Du bist der Bauer des Strangs zeta."),
            _turn("2026-01-01T10:00:00Z", "req_f1", 1, 40_000, 0, 1, model=self.OPUS),
            _turn("2026-01-01T10:20:00Z", "req_f2", 1, 400_000, 0, 1, model=self.OPUS),
        ]) + "\n", encoding="utf-8")
        run_retro(self, root, troot)
        text = (root / "plans" / WAVE / "retro.md").read_text(encoding="utf-8")
        q = wr.metric_row(text, "Q11")
        self.assertEqual(q["verdikt"], "BEFUND")
        self.assertEqual(q["schwelle"], "—")
        self.assertEqual(q["vorschlag"], "—")
        verstoss = [l for l in text.splitlines() if l.startswith("Verstöße")][0]
        self.assertNotIn("Q11", verstoss)
        self.assertLessEqual(len(text.splitlines()), 40)

    def test_scan_lists_every_call_once_with_its_start_and_model(self):
        """The duplicate-usage trap of Q6 holds for Q11 as well: one request,
        one call, at the time its first line was written."""
        from retro import transcripts
        root, troot = fixture_wave(self)
        agent = transcripts.scan(troot / SESSION / "subagents" / "agent-aaa1.jsonl")
        self.assertEqual(len(agent["calls"]), 4)
        first = agent["calls"][0]
        self.assertEqual(first["t0"].isoformat(), "2026-01-01T10:00:30+00:00")
        self.assertEqual(first["cc"], 120_000)
        self.assertEqual(sorted(first), sorted(
            ["t0", "model", "inp", "cc", "cc5", "cc1h", "cr", "out"]))

    def test_an_old_history_line_is_padded_for_q11(self):
        """A line written before Q11 has one cell fewer; without padding its
        breaches would stand under Q11."""
        from retro import render
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        path = pathlib.Path(tmp.name) / "RETRO.md"
        old = ("| 2025-12-01 | welle-alt-2025-12-01 | 1,0 | 0 % | 5 % | 0,5 | 10 % "
               "| 100k / 0 | 0 | 2 % | 10 min | 5 % | Q7 |")
        path.write_text("\n".join(render.HISTORY_HEAD[:-2] + [
            "| Datum | Welle | Q1 | Q2 | Q3 | Q4 | Q5 | Q6 | Q7 | Q8 | Q9 | Q10 | Verstoesse |",
            "|---|---|---|---|---|---|---|---|---|---|---|---|---|", old]) + "\n",
            encoding="utf-8")
        root, troot = fixture_wave(self)
        rows = wr.metrics.rows(wr.metrics.collect(
            root / "plans" / WAVE, troot, [SESSION]), wr.load_thresholds())
        render.update_history(path, WAVE, rows)
        lines = path.read_text(encoding="utf-8").splitlines()
        self.assertIn("| Q10 | Q11 |", "\n".join(lines))
        padded = [l for l in lines if "welle-alt" in l][0]
        self.assertEqual(padded.count("|"),
                         len(wr.load_thresholds()["metrics"]) + 4)
        self.assertTrue(padded.endswith("| n/a | Q7 |"), padded)


PLAN_SESSION = "99999999-0000-0000-0000-000000000001"
BUILD_SESSION = "99999999-0000-0000-0000-000000000002"
OPUS, HAIKU = "claude-opus-x", "claude-haiku-x"


def _session(troot, sid, prompt, lines, agents=None):
    """A session transcript in `troot`, with its subagents beside it.

    `agents` maps an agent id to the lines of its transcript; the first line
    of every transcript is the prompt that started it.
    """
    troot.mkdir(parents=True, exist_ok=True)
    (troot / (sid + ".jsonl")).write_text(
        "\n".join([_user(lines[0][0], prompt)] + [l[1] for l in lines]) + "\n",
        encoding="utf-8")
    subs = troot / sid / "subagents"
    for aid, agent_lines in (agents or {}).items():
        subs.mkdir(parents=True, exist_ok=True)
        (subs / f"agent-{aid}.jsonl").write_text(
            "\n".join([_user(agent_lines[0][0], "Du liest den Code fuer den Planer.")]
                      + [l[1] for l in agent_lines]) + "\n", encoding="utf-8")


def _planning_wave(case, units_scale=1):
    """The fixture wave plus a planning session and a build session.

    Known numbers (the formula of `cache_ttl_calc.py` `units`):

    * planning session, Opus: 100k input + 2M 5-minute writes x 1,25 + 20M
      reads x 0,05 + 80k output x 5 = 4,0M; its reader, Haiku: 200k input +
      1M one-hour writes x 2 + 6M reads x 0,1 + 40k output x 5 = 3,0M.
      Together 7,0M, from 22:30 to 01:30 over midnight: 3,0 h.
    * build session, Opus: 1M input + 8M writes x 1,25 + 400M reads x 0,05
      + 800k output x 5 = 35M -- the planning is 20 % of it. Counted
      together with the planning it would read 17 %.
    """
    root, troot = fixture_wave(case)
    s = units_scale
    _session(troot, PLAN_SESSION,
             f"Du planst die Welle T: plans/{WAVE}/HANDOVER-PLANUNG.md zuerst lesen.",
             [("2025-12-31T22:30:00Z",
               _turn("2025-12-31T22:30:10Z", "req_p1", 100_000 * s, 2_000_000 * s,
                     20_000_000 * s, 1, model=OPUS)),
              # The same call streamed a second block: one call, not two.
              ("2025-12-31T22:30:11Z",
               _turn("2025-12-31T22:30:11Z", "req_p1", 100_000 * s, 2_000_000 * s,
                     20_000_000 * s, 80_000 * s, model=OPUS)),
              ("2026-01-01T01:30:00Z",
               _turn("2026-01-01T01:30:00Z", "req_p2", 0, 0, 0, 0, model=OPUS))],
             agents={"ppp1": [
                 ("2025-12-31T23:00:00Z",
                  _turn("2025-12-31T23:00:05Z", "req_r1", 200_000 * s, 1_000_000 * s,
                        6_000_000 * s, 40_000 * s, model=HAIKU,
                        cc1h=1_000_000 * s))]})
    _session(troot, BUILD_SESSION,
             f"Du faehrst plans/{WAVE}/DISPATCH-BAU.md.",
             [("2026-01-01T09:00:00Z",
               _turn("2026-01-01T09:00:05Z", "req_x1", 1_000_000, 8_000_000,
                     400_000_000, 800_000, model=OPUS))])
    return root, troot


def _retro_text(root):
    return (root / "plans" / WAVE / "retro.md").read_text(encoding="utf-8")


class PlanningTests(unittest.TestCase):
    """Q12: what the planning of a wave cost (GH #891, PLANUNG.md rule 8).

    The planning of wave Gate ran 22 agents for about 69 million input
    equivalents; since 28.09. one planner plans in one session under a
    ceiling of 15 million. The number says whether the rule holds.
    """

    def test_q12_counts_the_planning_session_and_its_agents(self):
        root, troot = _planning_wave(self)
        self.assertEqual(wr.main([WAVE, "--root", str(root),
                                  "--transcripts", str(troot)]), 0)
        q = wr.metric_row(_retro_text(root), "Q12")
        self.assertEqual(q["wert"], "7,0 Mio / 3,0 h")
        self.assertEqual(q["schwelle"], "≤ 15 Mio")
        self.assertEqual(q["verdikt"], "OK")
        # The planning session and its reader are no build tokens.
        self.assertIn("20 % der Bau-Token (Ziel ≤ 20 %)", q["vorschlag"])

    def test_q12_uses_the_one_call_count_of_scan(self):
        """Exact, below the rounding of the table: 7 000 000 units."""
        root, troot = _planning_wave(self)
        evidence = wr.metrics.collect(root / "plans" / WAVE, troot)
        spec = [m for m in wr.load_thresholds()["metrics"] if m["id"] == "Q12"][0]
        units = sum(wr.metrics.input_equivalents(s["calls"], spec["weights"])
                    for session in evidence["planning"] for s in session)
        self.assertEqual(units, 7_000_000)

    def test_q12_named_with_planning_option(self):
        """The second half of a split wave: its planning session names the
        first half's folder only, so the marker cannot find it."""
        root, troot = _planning_wave(self)
        other = "99999999-0000-0000-0000-000000000003"
        _session(troot, other, "Du planst die Welle T2 gleich mit.",
                 [("2026-01-02T08:00:00Z",
                   _turn("2026-01-02T08:00:00Z", "req_o", 1_000_000, 0, 0, 0,
                         model=OPUS)),
                  ("2026-01-02T08:30:00Z",
                   _turn("2026-01-02T08:30:00Z", "req_o2", 1_000_000, 0, 0, 0,
                         model=OPUS))])
        wr.main([WAVE, "--root", str(root), "--transcripts", str(troot),
                 "--planning", other])
        q = wr.metric_row(_retro_text(root), "Q12")
        self.assertEqual(q["wert"], "2,0 Mio / 0,5 h")
        wr.main([WAVE, "--root", str(root), "--transcripts", str(troot),
                 "--planning", f"{other},{PLAN_SESSION}"])
        q = wr.metric_row(_retro_text(root), "Q12")
        # Two sessions are two wall clocks, not the day and a half between.
        self.assertEqual(q["wert"], "9,0 Mio / 3,5 h")

    def test_q12_na_without_a_planning_session(self):
        root, troot = fixture_wave(self)
        run_retro(self, root, troot)
        q = wr.metric_row(_retro_text(root), "Q12")
        self.assertEqual(q["wert"], "n/a")
        self.assertEqual(q["verdikt"], "n/a")
        self.assertEqual(q["vorschlag"], "keine Planungssitzung am Marker")

    def test_q12_breach_above_15m(self):
        root, troot = _planning_wave(self, units_scale=3)
        wr.main([WAVE, "--root", str(root), "--transcripts", str(troot)])
        text = _retro_text(root)
        q = wr.metric_row(text, "Q12")
        self.assertEqual(q["wert"], "21,0 Mio / 3,0 h")
        self.assertEqual(q["verdikt"], "VERSTOSS")
        self.assertIn("60 % der Bau-Token (Ziel ≤ 20 %)", q["vorschlag"])
        self.assertIn("PLANUNG.md", q["vorschlag"])
        verstoss = [l for l in text.splitlines() if l.startswith("Verstöße")][0]
        self.assertIn("Q12", verstoss)


def _head(strand):
    return (f"---\nstrang: {strand}\nbranch: welle-t/{strand}\nissues: [#1]\n"
            f"basis: abc1234\ngate: \"\"\ncommits: []\n---\n\n# Strang {strand}\n")


def _supplement_wave(case, parts, reports, extra=None):
    """A wave with plan parts `<S>-...md` and reports `berichte/<S>.md`;
    returns the Q13 row of its retro."""
    tmp = tempfile.TemporaryDirectory()
    case.addCleanup(tmp.cleanup)
    root = pathlib.Path(tmp.name)
    wave = root / "plans" / WAVE
    (wave / "berichte").mkdir(parents=True)
    if parts is not None:
        (wave / "plan-parts").mkdir()
        for name in parts:
            (wave / "plan-parts" / name).write_text("# Strang\n", encoding="utf-8")
    for strand in reports:
        (wave / "berichte" / f"{strand}.md").write_text(_head(strand), encoding="utf-8")
    for name, text in (extra or {}).items():
        (wave / "berichte" / name).write_text(text, encoding="utf-8")
    wr.main([WAVE, "--root", str(root), "--transcripts", str(root / "nowhere")])
    return wr.metric_row(_retro_text(root), "Q13"), _retro_text(root)


class SupplementTests(unittest.TestCase):
    """Q13: strands that ran without a plan part of their own (GH #891).

    Wave Gate planned eleven parts and built two strands more (C2, M4) --
    a planning that has to be patched during the build did not plan.
    """

    PARTS = ["A-abstention-878.md", "L-lokaler-pfad-879.md", "R-pipeline-880.md"]

    def test_q13_counts_reports_without_a_plan_part(self):
        q, _ = _supplement_wave(
            self, self.PARTS, ["A", "L", "R", "C2"],
            # A report without a head block is no strand (review focus 3).
            extra={"minors.md": "# Minors\n\n- N1 ein Satz.\n"})
        self.assertEqual(q["wert"], "0,33 (1/3: C2)")

    def test_q13_a_struck_strand_is_no_supplement(self):
        """A plan part without a report (the strand was struck) still counts
        as planned, and nothing was added (review focus 2)."""
        q, _ = _supplement_wave(self, self.PARTS, ["A", "R"])
        self.assertEqual(q["wert"], "0,00 (0/3)")

    def test_q13_names_every_supplement_in_order(self):
        parts = [f"{s}-x.md" for s in "ACHJLMNPRSZ"]
        q, _ = _supplement_wave(self, parts, list("ACHJLMNPRS") + ["M4", "C2"])
        self.assertEqual(q["wert"], "0,18 (2/11: C2, M4)")

    def test_q13_na_without_plan_parts(self):
        q, _ = _supplement_wave(self, None, ["A", "C2"])
        self.assertEqual(q["wert"], "n/a")
        self.assertEqual(q["vorschlag"], "kein plan-parts/ in der Welle")

    def test_q13_has_no_threshold(self):
        spec = [m for m in wr.load_thresholds()["metrics"] if m["id"] == "Q13"][0]
        self.assertIsNone(spec["threshold"])
        q, text = _supplement_wave(self, self.PARTS, ["A", "L", "R", "C2", "D9"])
        self.assertEqual(q["verdikt"], "BEFUND")
        self.assertEqual(q["schwelle"], "—")
        self.assertEqual(q["vorschlag"], "—")
        verstoss = [l for l in text.splitlines() if l.startswith("Verstöße")][0]
        self.assertNotIn("Q13", verstoss)


def _cells(line):
    return [c.strip() for c in line.strip().strip("|").split("|")]


class HistoryColumnTests(unittest.TestCase):
    """The history carries Q12 and Q13 right of Q11 (GH #891)."""

    def test_retro_table_has_q12_and_q13_columns(self):
        from retro import render
        self.assertIn("| Q11 | Q12 | Q13 | Verstoesse |", render.HISTORY_HEAD[-2])
        root, troot = _planning_wave(self)
        wr.main([WAVE, "--root", str(root), "--transcripts", str(troot)])
        lines = (root / "plans" / "retro" / "RETRO.md").read_text(
            encoding="utf-8").splitlines()
        head = _cells(wr.history_head()[-2])
        row = dict(zip(head, _cells([l for l in lines if WAVE in l][0])))
        self.assertEqual(row["Q12"], "7,0 Mio / 3,0 h")
        self.assertEqual(row["Q13"], "n/a")
        # The breaches stay the last column, not under Q13.
        self.assertRegex(row["Verstoesse"], r"^Q\d+( Q\d+)*$")

    def test_the_committed_history_has_the_same_columns(self):
        """Every line of `plans/retro/RETRO.md` stands under the head it is
        written for -- the lines older than Q12 and Q13 carry `–` there."""
        from retro import render
        committed = REPO / "plans" / "retro" / "RETRO.md"
        private_tree.require("plans/retro/RETRO.md")
        table = [l for l in committed.read_text(encoding="utf-8").splitlines()
                 if l.startswith("|")]
        self.assertEqual(table[0], wr.history_head()[-2])
        width = len(_cells(table[0]))
        for line in table[2:]:
            self.assertEqual(len(_cells(line)), width, line)


class MissingSourceTests(unittest.TestCase):
    def test_a_wave_without_transcripts_still_produces_a_report(self):
        """No transcript is a `n/a` with a reason, never a crash."""
        root, _troot = fixture_wave(self)
        rc = wr.main([WAVE, "--root", str(root), "--transcripts",
                      str(root / "nowhere")])
        self.assertEqual(rc, 0)
        text = (root / "plans" / WAVE / "retro.md").read_text(encoding="utf-8")
        self.assertIn("n/a", text)
        for n in (6, 7, 9, 10, 11, 12, 13):
            self.assertEqual(wr.metric_row(text, f"Q{n}")["wert"], "n/a")

    def test_an_empty_wave_directory_is_not_an_error(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = pathlib.Path(tmp.name)
        (root / "plans" / "welle-leer-2026-01-01").mkdir(parents=True)
        self.assertEqual(
            wr.main(["welle-leer-2026-01-01", "--root", str(root)]), 0)

    def test_wave_retro_names_both_paths_when_missing(self):
        """A wave found under neither `plans/` nor `docs/plans/` is an error
        that names both paths -- a silent `n/a` read as "nothing to measure"
        for a repo whose plans live in `docs/plans/` (GH #970)."""
        import contextlib
        import io
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        err = io.StringIO()
        with contextlib.redirect_stderr(err), \
                contextlib.redirect_stdout(io.StringIO()):
            rc = wr.main(["welle-gibtsnicht", "--root", tmp.name])
        self.assertNotEqual(rc, 0)
        text = err.getvalue()
        root = pathlib.Path(tmp.name)
        self.assertIn(str(root / "plans" / "welle-gibtsnicht"), text)
        self.assertIn(str(root / "docs" / "plans" / "welle-gibtsnicht"), text)
        self.assertNotIn("n/a", text)

    def test_wave_retro_finds_docs_plans(self):
        """A repo that keeps its plans under `docs/plans/` gets a
        retro instead of `n/a` (GH #970); the history line goes next to the
        wave, `docs/plans/retro/RETRO.md`."""
        root, troot = fixture_wave(self)
        (root / "docs").mkdir()
        (root / "plans").rename(root / "docs" / "plans")
        import contextlib
        import io
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            rc = run_retro(self, root, troot)
        self.assertEqual(rc, 0)
        wave_dir = root / "docs" / "plans" / WAVE
        self.assertTrue((wave_dir / "retro.md").is_file())
        self.assertTrue(
            (root / "docs" / "plans" / "retro" / "RETRO.md").is_file())
        self.assertFalse((root / "plans").exists())
        self.assertIn(str(wave_dir), out.getvalue())

    def test_plans_wins_over_docs_plans(self):
        """First hit wins: `plans/<wave>/` before `docs/plans/<wave>/`."""
        root, troot = fixture_wave(self)
        (root / "docs" / "plans" / WAVE).mkdir(parents=True)
        self.assertEqual(run_retro(self, root, troot), 0)
        self.assertTrue((root / "plans" / WAVE / "retro.md").is_file())
        self.assertFalse((root / "docs" / "plans" / WAVE / "retro.md").exists())

    def test_check_looks_in_docs_plans_too(self):
        root, troot = fixture_wave(self)
        (root / "docs").mkdir()
        (root / "plans").rename(root / "docs" / "plans")
        self.assertEqual(wr.main(["--check", WAVE, "--root", str(root)]), 1)
        run_retro(self, root, troot)
        self.assertEqual(wr.main(["--check", WAVE, "--root", str(root)]), 0)


class CheckAndReadmeTests(unittest.TestCase):
    def test_check_is_red_while_the_retro_is_missing_and_green_after(self):
        root, troot = fixture_wave(self)
        self.assertEqual(wr.main(["--check", WAVE, "--root", str(root)]), 1)
        run_retro(self, root, troot)
        self.assertEqual(wr.main(["--check", WAVE, "--root", str(root)]), 0)

    def test_readme_is_generated_from_the_thresholds_file(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = pathlib.Path(tmp.name)
        self.assertEqual(wr.main(["--readme", "--root", str(root)]), 0)
        text = (root / "plans" / "retro" / "README.md").read_text(encoding="utf-8")
        spec = wr.load_thresholds()
        for m in spec["metrics"]:
            self.assertIn(m["id"], text)
            self.assertIn(m["title"], text)
        self.assertIn(spec["decided"], text)

    def test_readme_writes_the_planning_ceiling_in_full(self):
        """`15000000` formatted with `:g` reads `1.5e+07` -- a rule nobody
        should have to decode (Q12)."""
        from retro import render
        text = render.readme(wr.load_thresholds())
        self.assertIn("| <= 15000000 |", text)
        self.assertNotIn("e+0", text)

    def test_the_committed_readme_matches_the_thresholds_file(self):
        """The README is generated, so a hand edit to either half is drift."""
        committed = REPO / "plans" / "retro" / "README.md"
        private_tree.require("plans/retro/README.md")
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        wr.main(["--readme", "--root", tmp.name])
        fresh = pathlib.Path(tmp.name) / "plans" / "retro" / "README.md"
        self.assertEqual(committed.read_text(encoding="utf-8"),
                         fresh.read_text(encoding="utf-8"))


_STORE_ENV = {}


def setUpModule():
    """No test of this module reads the machine's pipeline store: the default
    store path points into an empty temporary directory."""
    store_isolation.isolate()
    tmp = tempfile.mkdtemp()
    _STORE_ENV["old"] = os.environ.get("MECLAW_PIPELINE_DB")
    _STORE_ENV["tmp"] = tmp
    os.environ["MECLAW_PIPELINE_DB"] = str(pathlib.Path(tmp) / "absent.db")


def tearDownModule():
    if _STORE_ENV.get("old") is None:
        os.environ.pop("MECLAW_PIPELINE_DB", None)
    else:
        os.environ["MECLAW_PIPELINE_DB"] = _STORE_ENV["old"]
    shutil.rmtree(_STORE_ENV.get("tmp", ""), ignore_errors=True)
    store_isolation.restore()


def _store_fixture(case, root):
    """A throw-away pipeline store with three passes on the fixture wave's day."""
    from pipeline import events as pevents, store as pstore
    path = root / "pipeline.db"
    db = pstore.open(path)
    case.addCleanup(pstore.close, db)

    def one(run, mode, start, end, lane, crit, stations):
        pevents.emit(db, "pass_planned", "status",
                     {"run": run, "mode": mode, "repo": "meclaw", "rev": "c1", "base": "c0",
                      "stations": [], "reason": {}, "cache_known": 0, "dirty": False},
                     run=run, at=start)
        pevents.emit(db, "pass_ended", "status",
                     {"run": run, "verdict": "GREEN", "secs": lane, "lane_seconds": lane,
                      "critical_path_s": crit, "rounds": 1, "cache_hits": 0,
                      "stations": stations}, run=run, at=end)

    one("s1", "strand", "2026-01-01T08:00:00Z", "2026-01-01T09:00:00Z", 5400.0, 2700.0,
        {"green": 4})
    one("i1", "release", "2026-01-01T10:00:00Z", "2026-01-01T11:00:00Z", 1800.0, 900.0,
        {"green": 1, "cached": 1})
    # d82 R-82-2: Q16 weighs seconds -- 75 s from the cache (s1's claims) next to
    # 25 s that ran; Q14 is occupancy -- 1 h on s1 plus 1 h on i1
    def station(run, name, secs, verdict="GREEN"):
        pevents.emit(db, "station_ended", "status",
                     {"run": run, "station": name, "verdict": verdict, "secs": secs,
                      "exit": 0, "scope": "x"}, run=run, at="2026-01-01T08:30:00Z")
    station("s1", "claims", 75)
    station("i1", "fmt", 25)
    station("i1", "claims", 0, "CACHED")
    pevents.emit(db, "cache_hit", "note", {"run": "i1", "station": "claims", "part": "",
                                           "key": "k", "from_run": "s1"},
                 run="i1", at="2026-01-01T10:01:00Z")
    return path


class StoreColumnTests(unittest.TestCase):
    """Q14..Q17 come from the pipeline store (W11) and stand right of Q13."""

    def test_wave_retro_has_q14_to_q17(self):
        spec = wr.load_thresholds()
        self.assertEqual([m["id"] for m in spec["metrics"]], [f"Q{n}" for n in range(1, 14)])
        limits = {m["id"]: (m["cmp"], m["threshold"]) for m in spec["store_metrics"]}
        self.assertEqual(limits, {"Q14": ("<=", 8), "Q15": ("<", 10), "Q16": (">=", 50),
                                  "Q17": ("<=", 0.6)})
        root, troot = fixture_wave(self)
        db = _store_fixture(self, root)
        self.assertEqual(run_retro(self, root, troot, "--store", str(db)), 0)
        retro = (root / "plans" / WAVE / "retro.md").read_text(encoding="utf-8")
        self.assertLessEqual(len(retro.splitlines()), 40)
        self.assertEqual(wr.metric_row(retro, "Q14")["wert"], "2,0 h")
        self.assertEqual(wr.metric_row(retro, "Q15")["wert"], "n/a")
        self.assertEqual(wr.metric_row(retro, "Q16")["wert"], "75 %")
        self.assertEqual(wr.metric_row(retro, "Q17")["wert"], "0,50")
        self.assertEqual(wr.metric_row(retro, "Q17")["verdikt"], "OK")
        history = (root / "plans" / "retro" / "RETRO.md").read_text(encoding="utf-8")
        self.assertIn("| Q13 | Q14 | Q15 | Q16 | Q17 |", history)
        head = _cells(wr.history_head()[-2])
        row = dict(zip(head, _cells([l for l in history.splitlines() if WAVE in l][0])))
        self.assertEqual((row["Q14"], row["Q16"]), ("2,0 h", "75 %"))
        self.assertRegex(row[head[-1]], r"^(—|Q\d+( Q\d+)*)$")
        # an old line gets n/a in the new columns, the breaches stay last
        old = [l for l in history.splitlines() if l.startswith("| 20")]
        self.assertTrue(all(len(_cells(l)) == len(head) for l in old))
        # without a store the four columns are n/a, never a crash
        root2, troot2 = fixture_wave(self)
        self.assertEqual(run_retro(self, root2, troot2, "--store",
                                   str(root2 / "absent.db")), 0)
        retro2 = (root2 / "plans" / WAVE / "retro.md").read_text(encoding="utf-8")
        for q in ("Q14", "Q15", "Q16", "Q17"):
            self.assertEqual(wr.metric_row(retro2, q)["wert"], "n/a")
        # the README lists them, generated from the same file
        wr.main(["--readme", "--root", str(root2)])
        readme = (root2 / "plans" / "retro" / "README.md").read_text(encoding="utf-8")
        for m in spec["store_metrics"]:
            self.assertIn(f"| {m['id']} | {m['title']} |", readme)
        # the committed history carries the columns (private tree only)
        committed = REPO / "plans" / "retro" / "RETRO.md"
        private_tree.require("plans/retro/RETRO.md")
        self.assertIn("| Q13 | Q14 | Q15 | Q16 | Q17 |", committed.read_text(encoding="utf-8"))


class CliTests(unittest.TestCase):
    def test_the_script_runs_as_a_file_and_exits_zero(self):
        root, troot = fixture_wave(self)
        r = subprocess.run(
            [sys.executable, str(SCRIPTS / "wave_retro.py"), WAVE,
             "--root", str(root), "--transcripts", str(troot),
             "--sessions", SESSION],
            capture_output=True, text=True, timeout=4 * kit_time.HANG)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("retro.md", r.stdout)

class Q5MarkTests(unittest.TestCase):
    """d82 R-82-2: Q5 counts the reviewer's mark per finding, `[Form]` or
    `[Inhalt]`, in the first review section only; a finding without a mark is
    a number of its own, never guessed from its words."""

    def _wave(self, files):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        wave = pathlib.Path(tmp.name) / WAVE
        (wave / "berichte").mkdir(parents=True)
        for name, text in files.items():
            (wave / "berichte" / name).write_text(text, encoding="utf-8")
        return wave

    def _q5_row(self, wave):
        spec = {"metrics": [m for m in wr.load_thresholds()["metrics"] if m["id"] == "Q5"]}
        (row,) = metrics.rows({"findings": reports.findings(wave), "undocumented": {}}, spec)
        return row

    def test_q5_counts_the_reviewers_mark_only(self):
        wave = self._wave({
            "gamma.md": "---\nstrang: gamma\n---\n\n## Auftrag\nx\n",
            "gamma-review.md": (
                "# Review gamma\nVerdikt: Fix needed\n\n## Important\n\n"
                # every word of the old vocabulary, and the reviewer says substance
                "### I1 — Wortlaut im CHANGELOG, Kommentar, README-Link [Inhalt]\n\n"
                "Der Lock zaehlt die Zeile doppelt.\n\n"
                # no word of the vocabulary, and the reviewer says form
                "### M2 — Die Zahl im Bericht stimmt nicht [Form]\n\n"
                "Der Bericht nennt 178 s, das Log 184,8 s.\n\n"
                # the fix round is not the first review section
                "# Fix-Runde\n\n"
                "### M3 — Nachtrag [Form]\n\nGeprueft und ok: README, CHANGELOG.\n"),
        })
        self.assertEqual(reports.findings(wave), {"form": 1, "content": 1, "unmarked": 0})
        self.assertEqual(self._q5_row(wave)["value"], "50 %")
        self.assertFalse(hasattr(reports, "FORM_WORDS"))
        # the spelling of the mark is part of the rule set rahmen/regeln copy
        readme = render.readme(wr.load_thresholds())
        self.assertIn("`[Form]`", readme)
        self.assertIn("`[Inhalt]`", readme)

    def test_a_finding_without_a_mark_is_counted_apart(self):
        wave = self._wave({
            "delta.md": (
                "---\nstrang: delta\n---\n\n## Review\n"
                "- C1 Der Lock prueft die falsche Zeile. [Inhalt]\n"
                "- M2 Wortlaut im CHANGELOG stimmt nicht.\n"
                "- N3 Zeile zu lang. [Form]\n"
                "- N4 Zwei Marken [Form] [Inhalt]: die Kopfzeile traegt beide, ohne Marke.\n"),
        })
        self.assertEqual(reports.findings(wave), {"form": 1, "content": 1, "unmarked": 2})
        row = self._q5_row(wave)
        self.assertEqual(row["value"], "50 %")
        self.assertIn("2 Funde ohne Marke", row["advice"])
        # no mark at all: no number, and the row says why
        bare = self._wave({"eps.md": "---\nstrang: eps\n---\n\n## Review\n- M1 Wortlaut.\n"})
        self.assertEqual(reports.findings(bare), {"form": 0, "content": 0, "unmarked": 1})
        row = self._q5_row(bare)
        self.assertEqual(row["value"], "n/a")
        self.assertIn("1 Funde ohne Marke", row["advice"])

    # The review form of the d82 wave: `[Mark] File:Line — finding — proposal`
    # as bullets, numbered items or table rows under Critical/Important/Minor;
    # no finding carries an id. "Checked and ok", the verdict and the
    # outsourced line are no findings.
    REVIEW_PART_A = """## Review (Teil A)
Verdikt: nein

Checked: diff base...head for the reader and the table; the kit tests are green.

### Critical

- [Inhalt] scripts/reader.py:41-45 — The reader sees only findings that carry an id. — Proposal: count every line under a severity heading.

### Important

- [Inhalt] scripts/reader.py:143-169 — Only the first heading that names a review counts. — Proposal: read every part before the fix round.
- [Form] scripts/table.py:44 — A person's name in a comment. — Proposal: name the ruling instead.

### Minor

| Mark | Place | Finding |
|---|---|---|
| [Form] | scripts/cli.py:12 | The help text names the old default. |
|  | scripts/cli.py:30 | A row the reviewer left without a mark. |

- scripts/table.py:163 — The column counts strands, not runs. — Proposal: count the runs.

### Geprüft und ok

- C1 Pin checked, green.
- [Inhalt] The union of the intervals holds.

Outsourced findings: none
"""
    REVIEW_PART_B = """
## Review (Teil B)
Verdikt: nein

### Critical
(keine)

### Important
1. [Inhalt] scripts/longfirst.py:58 — The width was raised beyond the plan. — Proposal: measure it on the next lane run.

### Minor
1. [Form] .config/x.toml:429 — The comment says the width is kept.
   It is not: the code writes it new.

### Geprüft und ok
- [Form] The block is byte-equal.

Outsourced findings: none

## Fix-Runde 1

### Important
- [Form] scripts/x.py:1 — A finding of the fix round is no first review.
"""

    def _report(self, review):
        return ("---\nstrang: zeta\n---\n\n## Auftrag\nx\n\n## Review\n\n"
                "(the reviewer adds the verdict line with the review file)\n\n" + review)

    def test_q5_counts_findings_without_an_id(self):
        wave = self._wave({"zeta.md": self._report(self.REVIEW_PART_A)})
        self.assertEqual(reports.findings(wave), {"form": 2, "content": 2, "unmarked": 2})
        self.assertEqual(self._q5_row(wave)["value"], "50 %")

    def test_the_opening_line_decides_the_mark(self):
        """The mark of a finding comes from the line that opens it: one kind
        of mark there counts, both kinds there make it unmarked, a mark quoted
        below changes nothing. Only an opening line without a mark lets the
        first mark below count."""
        review = ("## Review (Teil A)\nVerdikt: nein\n\n### Critical\n\n"
                  "- [Inhalt] scripts/reader.py:41 — A probe with one [Inhalt]-, one [Form]-"
                  " and one unmarked finding gives zero. — Proposal: count them.\n"
                  "- [Form] scripts/table.py:44 — A name in a comment.\n"
                  "  The reviewer of part B called it [Inhalt]; it stays form.\n"
                  "- scripts/cli.py:12 — The help text names the old default.\n"
                  "  Below: [Form], then a quoted [Inhalt].\n\n"
                  "Outsourced findings: none\n")
        wave = self._wave({"zeta.md": self._report(review)})
        self.assertEqual(reports.findings(wave), {"form": 2, "content": 0, "unmarked": 1})

    def test_every_review_part_before_the_fix_round_counts(self):
        wave = self._wave({"zeta.md": self._report(self.REVIEW_PART_A + self.REVIEW_PART_B)})
        # part B adds one [Inhalt] and one [Form]; its checked list and the
        # fix round after it add nothing
        self.assertEqual(reports.findings(wave), {"form": 3, "content": 3, "unmarked": 2})


if __name__ == "__main__":
    unittest.main()
