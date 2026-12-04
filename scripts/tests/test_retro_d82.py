"""Pins of `pipeline retro d82 --welle <w>` (d82 retro, R-82-3): the table of a wave.

Every test builds a throw-away store, a plan tree and a rollout folder in a temp
directory; nothing here reads the default store, ~/kb or a real plan folder.
"""

import json
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

from scripts.tests import kit_time, store_isolation

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))

from scripts.pipeline import events, retro, store  # noqa: E402
from scripts.pipeline import retro_d82 as d82  # noqa: E402

WAVE = "w9-2026-01-10"
RULING = ["Kern-Gate je Lauf", "Gate-Läufe je Strang", "Kern-Merge, Antrag bis master",
          "soul2me-Gate", "orga-Gate", "Release-Kette", "Rollout, Wanduhr",
          "Fix fertig bis Egon neu", "Welle in W3-Größe"]


def setUpModule():
    store_isolation.isolate()


def tearDownModule():
    store_isolation.restore()


class D82TableCase(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = pathlib.Path(tmp.name)
        self.root = self.tmp / "core"
        self.kb = self.tmp / "kb"
        (self.root / "plans" / WAVE).mkdir(parents=True)
        self.git("init", "-q", "-b", "master")
        self.kb.mkdir()
        self.db = store.open(self.tmp / "p.db")
        self.addCleanup(store.close, self.db)
        self._hooks = list(events.HOOKS)
        events.HOOKS[:] = [h for h in events.HOOKS if h is not retro.hook]
        self.addCleanup(self._restore)

    def _restore(self):
        events.HOOKS[:] = self._hooks

    def git(self, *args, at="2026-01-10T00:00:00Z"):
        env = {"PATH": store_isolation.trapped_path(), "HOME": str(self.tmp),
               "GIT_CONFIG_NOSYSTEM": "1", "GIT_AUTHOR_DATE": at, "GIT_COMMITTER_DATE": at,
               "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.org",
               "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@example.org"}
        subprocess.run(["git", "-C", str(self.root), *args], check=True, env=env,
                       capture_output=True, timeout=kit_time.HANG)

    def close_wave(self, at):
        """The close merge of the wave: its retro.md lands on master at `at`."""
        (self.root / "plans" / WAVE / "retro.md").write_text("# retro\n", encoding="utf-8")
        self.git("add", "plans")
        self.git("commit", "-q", "-m", "close", at=at)

    def runner(self, name, cpu):
        self.db.execute("INSERT INTO runners (name, party, capacity, class, state)"
                        " VALUES (?,?,?,?,?)",
                        (name, "lane:" + name, json.dumps({"cpu": cpu}), "lane", "idle"))
        self.db.commit()

    def gate(self, run, repo, strand, start, end, runner="small", verdict="GREEN",
             stations=(), stage=None, archive=None):
        archive = archive or f"/x/{repo}/plans/{WAVE}/receipts/{strand}"
        plan = {"run": run, "mode": "strand", "repo": repo, "archive": archive,
                "stations": list(stations), "reason": {}, "rev": "c1", "base": "c0",
                "cache_known": 0, "dirty": False}
        if stage:
            plan["narrowing"] = {"stage": stage}
        events.emit(self.db, "pass_planned", "status", plan, run=run, at=start)
        events.emit(self.db, "run_dispatched", "note",
                    {"run": run, "runner": runner, "tree": None, "attempt": 1, "round": 1,
                     "deadline_at": None, "ws": None}, run=run, at=start)
        secs = (store.parse_at(end) - store.parse_at(start)).total_seconds()
        events.emit(self.db, "pass_ended", "status",
                    {"run": run, "verdict": verdict, "secs": secs, "lane_seconds": secs,
                     "critical_path_s": secs, "rounds": 1, "cache_hits": 0,
                     "stations": {"green": 1}},
                    run=run, at=end)

    def merge(self, mid, strand, done, queued=None):
        self.db.execute("INSERT INTO merges (id, repo, strand, state, at) VALUES (?,?,?,?,?)",
                        (mid, "meclaw", strand, "merged", done))
        self.db.commit()
        if queued:
            events.emit(self.db, "merge_queued", "status",
                        {"merge": mid, "strand": strand, "base": "c0"},
                        at=queued)
        events.emit(self.db, "merge_done", "status",
                    {"merge": mid, "strand": strand, "base": "c0"}, at=done)

    def ledger(self, text, written="2026-01-11T01:00:00Z"):
        path = self.root / "plans" / WAVE / "ledger.md"
        path.write_text(text, encoding="utf-8")
        stamp = store.parse_at(written).timestamp()
        os.utime(path, (stamp, stamp))

    def steps(self, run, lines):
        d = self.kb / run
        d.mkdir()
        (d / "schritte.log").write_text("\n".join(lines) + "\n", encoding="utf-8")
        (d / f"receipt-{run}.md").write_text("# receipt\n", encoding="utf-8")

    def table(self):
        return d82.table(self.db, WAVE, self.root, rollout_dir=self.kb)


class D82TableTests(D82TableCase):
    def test_the_d82_table_names_every_row_of_the_ruling(self):
        self.runner("small", 12)
        self.runner("big", 24)
        events.emit(self.db, "wave_started", "status", {"wave": WAVE, "start": "c0"}, at="2026-01-10T07:00:00Z")
        # core strand gates: alpha twice on the small lane, once on the big one; beta big
        self.gate("a1", "meclaw", "alpha", "2026-01-10T08:00:00Z", "2026-01-10T08:30:00Z")
        self.gate("a2", "meclaw", "alpha", "2026-01-10T08:00:00Z", "2026-01-10T08:20:00Z")
        self.gate("a3", "meclaw", "alpha", "2026-01-10T08:00:00Z", "2026-01-10T08:15:00Z",
                  runner="big")
        self.gate("b1", "meclaw", "beta", "2026-01-10T08:00:00Z", "2026-01-10T08:15:00Z",
                  runner="big")
        # a merge gate is no strand gate
        self.gate("m1", "meclaw", "alpha", "2026-01-10T08:40:00Z", "2026-01-10T09:40:00Z",
                  stage="merge")
        # soul2me with and without lab (its folder is <date>-<name>), orga
        s2m = "/x/soul2me/docs/plans/2026-01-10-w9/receipts/s"
        self.gate("s1", "soul2me", "s", "2026-01-10T08:00:00Z", "2026-01-10T08:40:00Z",
                  stations=["set", "lab"], archive=s2m)
        self.gate("s2", "soul2me", "s", "2026-01-10T08:00:00Z", "2026-01-10T08:10:00Z",
                  stations=["unit"], archive=s2m)
        self.gate("o1", "orga", "o", "2026-01-10T08:00:00Z", "2026-01-10T08:18:00Z")
        # alpha came before the queue: its request is the ledger line (09:30 local = 08:30Z)
        self.merge("mg-a", "alpha", "2026-01-10T09:00:00Z")
        self.merge("mg-b", "beta", "2026-01-10T10:40:00Z", queued="2026-01-10T10:00:00Z")
        self.ledger("# Ledger w9\n\n"
                    "- **OR-W9-0 (08:00):** Start.\n"
                    "- **OR-W9-5 — Merge-Antrag alpha angenommen (09:30):** Gate grün.\n"
                    "- **OR-W9-9 (02:00):** Schnitt r101-schnitt, Rollout r101 und r101b.\n")
        self.steps("r101-schnitt", ["2026-01-10T20:00:00+01:00 lauf r101-schnitt von anfang",
                                    "2026-01-10T23:00:00+01:00 lauf-ende ende gruen"])
        self.steps("r101", ["2026-01-11T01:00:00+01:00 lauf r101 von anfang",
                            "2026-01-11T01:30:00+01:00 ende probe-alive rc 1 klasse S",
                            "2026-01-11T01:30:00+01:00 lauf-ende halt S"])
        self.steps("r101b", ["2026-01-11T01:40:00+01:00 lauf r101b von anfang",
                             "2026-01-11T01:55:00+01:00 lauf-ende ende gruen"])
        rows = self.table()
        self.assertEqual(list(dict.fromkeys(r["ruling"] for r in rows)), RULING)
        by = {r["row"]: r for r in rows}
        self.assertEqual((by["Kern-Gate je Lauf (kleine Lane)"]["value"],
                          by["Kern-Gate je Lauf (kleine Lane)"]["runs"]), (25.0, 2))
        self.assertEqual(by["Kern-Gate je Lauf (kleine Lane)"]["stage1"], "27 min (kleine Lane)")
        self.assertEqual((by["Kern-Gate je Lauf (große Lane)"]["value"],
                          by["Kern-Gate je Lauf (große Lane)"]["runs"]), (15.0, 2))
        self.assertRegex(by["Kern-Gate je Lauf (große Lane)"]["receipt"], r"\b(a3|b1)\b")
        # four strand gates over two strands: the runs are the gates
        self.assertEqual((by["Gate-Läufe je Strang"]["value"],
                          by["Gate-Läufe je Strang"]["runs"]), (2.0, 4))
        self.assertIn("über 2 Stränge", by["Gate-Läufe je Strang"]["source"])
        merge = by["Kern-Merge, Antrag bis master"]
        self.assertEqual((merge["value"], merge["runs"]), (35.0, 2))
        self.assertIn("Ledger", merge["source"])
        self.assertEqual(merge["stage1"], "≤ 30 min, alle wartenden Anträge in einem Gate")
        self.assertEqual(merge["stage2"], "≤ 20 min")
        self.assertEqual(by["soul2me-Gate (mit Lab)"]["value"], 40.0)
        self.assertEqual(by["soul2me-Gate (ohne Lab)"]["value"], 10.0)
        self.assertEqual(by["orga-Gate"]["value"], 18.0)
        self.assertEqual((by["Release-Kette"]["value"], by["Release-Kette"]["runs"]), (180.0, 1))
        roll = by["Rollout, Wanduhr"]
        self.assertEqual((roll["value"], roll["runs"]), (55.0, 2))
        self.assertIn("r101 probe-alive S", roll["source"])
        self.assertIn("ein Rollout aus 2 Läufen, erster Beginn bis letztes Ende", roll["source"])
        self.assertIn("eine Kette aus 1 Lauf, erster Beginn bis letztes Ende",
                      by["Release-Kette"]["source"])
        self.assertEqual(by["Fix fertig bis Egon neu"]["value"], 14.92)
        # wave_started 07:00Z .. last write of the ledger 01:00Z next day
        self.assertEqual(by["Welle in W3-Größe"]["value"], 18.0)
        self.assertIn("offen, bis letzte Schreibung", by["Welle in W3-Größe"]["source"])
        text = d82.markdown(WAVE, rows)
        for name in RULING:
            self.assertIn(name, text)

    def test_a_row_without_runs_says_so(self):
        rows = self.table()
        self.assertEqual(list(dict.fromkeys(r["ruling"] for r in rows)), RULING)
        for r in rows:
            self.assertIsNone(r["value"], r["row"])
            self.assertEqual(r["runs"], 0, r["row"])
            self.assertTrue(r["reason"].startswith("keine Läufe: "), r)
            self.assertGreater(len(r["reason"]), len("keine Läufe: "), r)
        text = d82.markdown(WAVE, rows)
        body = [line for line in text.splitlines() if line.startswith("| ") and "---" not in line][1:]
        self.assertEqual(len(body), len(rows))
        for line in body:
            ist = line.split("|")[2].strip()
            self.assertTrue(ist.startswith("keine Läufe"), line)


class D82CommandTests(D82TableCase):
    def test_the_command_writes_the_table_of_one_wave(self):
        import argparse  # noqa: PLC0415
        import io  # noqa: PLC0415
        from contextlib import redirect_stdout  # noqa: PLC0415
        store.close(self.db)
        self.db = store.open(self.tmp / "p.db")
        parser = argparse.ArgumentParser()
        retro.register(parser.add_subparsers())
        md = self.tmp / "t.md"
        args = parser.parse_args(["retro", "d82", "--welle", WAVE, "--db", str(self.tmp / "p.db"),
                                  "--root", str(self.root), "--rollout-dir", str(self.kb),
                                  "--md", str(md)])
        out = io.StringIO()
        with redirect_stdout(out):
            self.assertEqual(args.func(args), 0)
        self.assertEqual(out.getvalue(), md.read_text(encoding="utf-8"))
        for name in RULING:
            self.assertIn(name, out.getvalue())


class D82FixRoundTests(D82TableCase):
    """Fix round 1 of the mess stack: wave end, merge window, rollout source."""

    def started(self):
        events.emit(self.db, "wave_started", "status", {"wave": WAVE, "start": "c0"},
                    at="2026-01-10T07:00:00Z")

    def by(self):
        return {r["row"]: r for r in self.table()}

    def test_a_closed_wave_ends_with_the_commit_that_adds_its_retro(self):
        self.started()
        self.ledger("# Ledger w9\n- **OR-W9-0 (08:00):** Start.\n")
        self.close_wave("2026-01-11T03:00:00Z")
        # a checkout writes the ledger again much later: that is no end
        self.ledger("# Ledger w9\n- **OR-W9-0 (08:00):** Start.\n",
                    written="2026-01-20T00:00:00Z")
        row = self.by()["Welle in W3-Größe"]
        self.assertEqual(row["value"], 20.0)
        self.assertIn("geschlossen", row["source"])
        self.assertIn("plans/%s/retro.md" % WAVE, row["source"])

    def test_a_later_commit_in_the_wave_folder_does_not_move_the_end(self):
        self.started()
        self.ledger("# Ledger w9\n- **OR-W9-0 (08:00):** Start.\n")
        self.close_wave("2026-01-11T03:00:00Z")
        # housekeeping much later: a ledger addendum and a moved report
        (self.root / "plans" / WAVE / "nachtrag.md").write_text("# n\n", encoding="utf-8")
        self.git("add", "plans")
        self.git("commit", "-q", "-m", "hygiene", at="2026-01-20T00:00:00Z")
        row = self.by()["Welle in W3-Größe"]
        self.assertEqual(row["value"], 20.0)
        self.assertIn("retro.md", row["source"])

    def test_a_wave_whose_retro_was_never_added_is_open(self):
        self.started()
        self.ledger("# Ledger w9\n", written="2026-01-11T01:00:00Z")
        (self.root / "plans" / WAVE / "notiz.md").write_text("# n\n", encoding="utf-8")
        self.git("add", "plans")
        self.git("commit", "-q", "-m", "plans", at="2026-01-20T00:00:00Z")
        row = self.by()["Welle in W3-Größe"]
        self.assertEqual(row["value"], 18.0)
        self.assertIn("offen, bis letzte Schreibung", row["source"])

    def test_without_a_wave_end_the_merge_row_says_so(self):
        self.started()
        self.ledger("# Ledger w9\n")
        self.gate("c1", "meclaw", "close", "2026-01-10T10:00:00Z", "2026-01-10T10:20:00Z")
        self.merge("mg-c1", "close", "2026-01-10T12:00:00Z", queued="2026-01-10T11:30:00Z")
        (self.root / ".git").rename(self.tmp / "gitdir")
        (self.root / ".git").write_text("gitdir: %s\n" % (self.tmp / "gitdir"), encoding="utf-8")
        row = self.by()["Kern-Merge, Antrag bis master"]
        self.assertIsNone(row["value"])
        self.assertEqual(row["runs"], 0)
        self.assertTrue(row["reason"].startswith("keine Läufe: Wellen-Ende unbekannt"),
                        row["reason"])

    def test_a_worktree_copy_gives_no_wave_end(self):
        self.started()
        self.ledger("# Ledger w9\n")
        (self.root / ".git").rename(self.tmp / "gitdir")
        (self.root / ".git").write_text("gitdir: %s\n" % (self.tmp / "gitdir"), encoding="utf-8")
        row = self.by()["Welle in W3-Größe"]
        self.assertIsNone(row["value"])
        self.assertIn("Worktree", row["reason"])

    def test_a_merge_counts_only_in_the_window_of_its_wave(self):
        self.started()
        self.ledger("# Ledger w9\n")
        self.close_wave("2026-01-11T03:00:00Z")
        self.gate("c1", "meclaw", "close", "2026-01-10T10:00:00Z", "2026-01-10T10:20:00Z")
        self.merge("mg-c1", "close", "2026-01-10T12:00:00Z", queued="2026-01-10T11:30:00Z")
        # the strand `close` of the next wave: same name, after this wave's end
        self.merge("mg-c2", "close", "2026-01-12T10:00:00Z", queued="2026-01-12T09:00:00Z")
        row = self.by()["Kern-Merge, Antrag bis master"]
        self.assertEqual((row["value"], row["runs"]), (30.0, 1))
        self.assertIn("mg-c1", row["receipt"])

    def test_the_ledger_names_a_request_either_way(self):
        self.started()
        self.gate("g1", "meclaw", "gamma", "2026-01-10T08:00:00Z", "2026-01-10T08:20:00Z")
        self.merge("mg-g", "gamma", "2026-01-10T10:00:00Z")
        # "<strand> Antrag" (W2 ledger form); 10:30 local = 09:30Z
        self.ledger("- **OR-W9-3:** gamma Antrag angenommen (10:30), Gate grün.\n")
        row = self.by()["Kern-Merge, Antrag bis master"]
        self.assertEqual((row["value"], row["runs"]), (30.0, 1))

    def test_without_a_rollout_dir_the_rollout_rows_say_so(self):
        self.started()
        self.ledger("- Schnitt r101-schnitt, Rollout r101.\n")
        self.steps("r101", ["2026-01-11T01:00:00+01:00 lauf r101 von anfang",
                            "2026-01-11T01:30:00+01:00 lauf-ende ende gruen"])
        env = {k: v for k, v in os.environ.items() if k != "MECLAW_ROLLOUT_DIR"}
        with mock.patch.dict(os.environ, env, clear=True):
            by = {r["row"]: r for r in d82.table(self.db, WAVE, self.root)}
        for name in ("Release-Kette", "Rollout, Wanduhr", "Fix fertig bis Egon neu"):
            self.assertIsNone(by[name]["value"], name)
            self.assertIn("keine Quelle: --rollout-dir fehlt", by[name]["reason"])
        env["MECLAW_ROLLOUT_DIR"] = str(self.kb)
        with mock.patch.dict(os.environ, env, clear=True):
            by = {r["row"]: r for r in d82.table(self.db, WAVE, self.root)}
        self.assertEqual(by["Rollout, Wanduhr"]["value"], 30.0)

    def test_fix_done_needs_the_request_of_the_last_merge(self):
        self.started()
        self.gate("a1", "meclaw", "alpha", "2026-01-10T08:00:00Z", "2026-01-10T08:20:00Z")
        self.gate("b1", "meclaw", "beta", "2026-01-10T08:00:00Z", "2026-01-10T08:20:00Z")
        self.merge("mg-a", "alpha", "2026-01-10T09:00:00Z", queued="2026-01-10T08:30:00Z")
        # beta merged last and left no request time anywhere
        self.merge("mg-b", "beta", "2026-01-10T10:40:00Z")
        self.ledger("- Rollout r101.\n")
        self.steps("r101", ["2026-01-11T01:00:00+01:00 lauf r101 von anfang",
                            "2026-01-11T01:30:00+01:00 lauf-ende ende gruen"])
        row = self.by()["Fix fertig bis Egon neu"]
        self.assertIsNone(row["value"])
        self.assertIn("mg-b", row["reason"])

    def test_without_a_wave_end_the_fix_row_names_the_reason(self):
        self.started()
        self.gate("a1", "meclaw", "alpha", "2026-01-10T08:00:00Z", "2026-01-10T08:20:00Z")
        self.merge("mg-a", "alpha", "2026-01-10T09:00:00Z", queued="2026-01-10T08:30:00Z")
        self.ledger("- Rollout r101.\n")
        self.steps("r101", ["2026-01-11T01:00:00+01:00 lauf r101 von anfang",
                            "2026-01-11T01:30:00+01:00 lauf-ende ende gruen"])
        # a worktree copy: no wave end, so no core merge can be assigned to the wave
        (self.root / ".git").rename(self.tmp / "gitdir")
        (self.root / ".git").write_text("gitdir: %s\n" % (self.tmp / "gitdir"), encoding="utf-8")
        by = self.by()
        self.assertEqual(by["Rollout, Wanduhr"]["value"], 30.0)
        row = by["Fix fertig bis Egon neu"]
        self.assertIsNone(row["value"])
        self.assertEqual(row["runs"], 0)
        self.assertIn("Wellen-Ende unbekannt, keine Kern-Merges zuordenbar", row["reason"])

    def test_a_lane_of_another_width_stands_apart(self):
        self.runner("small", 12)
        self.runner("big", 24)
        self.runner("tiny", 4)
        self.started()
        self.gate("a1", "meclaw", "alpha", "2026-01-10T08:00:00Z", "2026-01-10T08:30:00Z")
        self.gate("a2", "meclaw", "alpha", "2026-01-10T08:00:00Z", "2026-01-10T09:00:00Z",
                  runner="tiny")
        by = self.by()
        self.assertEqual((by["Kern-Gate je Lauf (kleine Lane)"]["value"],
                          by["Kern-Gate je Lauf (kleine Lane)"]["runs"]), (30.0, 1))
        other = by["Kern-Gate je Lauf (Lane mit 4 vCPU)"]
        self.assertEqual((other["value"], other["runs"]), (60.0, 1))
        self.assertIn("kein Ziel", other["stage1"])

    def test_retro_d82_without_a_wave_is_refused(self):
        import argparse  # noqa: PLC0415
        import io  # noqa: PLC0415
        from contextlib import redirect_stderr  # noqa: PLC0415
        parser = argparse.ArgumentParser()
        retro.register(parser.add_subparsers())
        args = parser.parse_args(["retro", "d82", "--db", str(self.tmp / "p.db")])
        err = io.StringIO()
        with redirect_stderr(err):
            self.assertEqual(args.func(args), 2)
        self.assertIn("--welle", err.getvalue())


if __name__ == "__main__":
    unittest.main()
