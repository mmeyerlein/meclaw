"""Unit tests for the pipeline plan (`scripts/pipeline/plan.py`, W3).

The plan is `gate_plan.py --format json --explain`, enriched additively:
needs, inputs, stage, after, when, timeout_min, env, the `build` station and
the nextest parts. The resolver runs in-process here against the fixture
workspace (`fixtures/pipeline_w3/`); `cargo metadata` is the fixture JSON.
"""

import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import types
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
SCRIPTS = HERE.parent
sys.path.insert(0, str(SCRIPTS))

import gate_plan as gp  # noqa: E402
from scripts.pipeline import cache, plan as pl  # noqa: E402
from scripts.tests.test_pipeline_cache import fixture_metadata, fixture_tree, _git  # noqa: E402
from scripts.tests import store_isolation  # noqa: E402

NEW_KEYS = {"needs", "inputs", "stage", "after", "when", "timeout_min", "env", "reason",
            "cmds", "run", "keep_ws"}
NEEDS_KEYS = {"cpu", "colony", "browser_chromium", "browser_webkit", "export", "cargo",
              "cargo_aux"}

SAMPLES = [
    (["crates/meclaw-cells/src/lib.rs"], "strand"),
    (["crates/meclaw-cells/tests/mock_openai.rs"], "strand"),
    (["crates/meclaw-core/src/lib.rs", "docs/guide.md"], "strand"),
    (["templates/memory-hive/template.json", "workshop/evals/scenarios/cases/a.json"], "strand"),
    (["templates/display/csp.json"], "integration"),
    (["Cargo.lock"], "integration"),
    (["docs/guide.md", "README.md"], "release"),
    ([], "strand"),
    (["scripts/test-tier.sh"], "ci"),
]


def resolver(repo_root, mode, files):
    return gp.to_json(files, mode, repo_root, explain=True)


class PlanCase(unittest.TestCase):

    def setUp(self):
        self.root = fixture_tree(self)
        self.meta = fixture_metadata(self.root)

    def plan(self, files, mode="strand", **kw):
        return pl.build_plan(self.root, mode, "HEAD", files=files, resolver=resolver,
                             metadata=self.meta, **kw)

    def by_name(self, doc):
        return {s["name"]: s for s in doc["stations"]}


class PlanShape(PlanCase):

    def test_plan_adds_needs_inputs_after_additively(self):
        for files, mode in SAMPLES:
            old = gp.to_json(files, mode, self.root)
            # GH #1191: the one change the plan makes to the resolver's rows
            pl.split_alone(old["stations"])
            new = self.plan(files, mode)
            for key in ("mode", "classes", "crates"):
                self.assertEqual(old[key], new[key], (files, mode, key))
            self.assertEqual([r["name"] for r in old["stations"]],
                             [s["name"] for s in new["stations"] if s.get("build") is None])
            rows = self.by_name(new)
            for row in old["stations"]:
                st = rows[row["name"]]
                for key, value in row.items():
                    if key == "cmds":
                        # V0 § 2.1 names `cmds` as [{argv, cwd}]; the legacy list of
                        # argv lists is the `argv` column of it.
                        self.assertEqual([c["argv"] for c in st["cmds"]], value)
                    elif key == "env":
                        # V0 § 2.1: `env: lane|none`; legacy `env: true` is `lane`.
                        self.assertEqual(st["env"], "lane" if value else "none")
                    else:
                        self.assertEqual(st[key], value, (files, mode, row["name"], key))
                self.assertLessEqual(NEW_KEYS, set(st), row["name"])
                self.assertEqual(set(st["needs"]), NEEDS_KEYS)
                for v in st["needs"].values():
                    self.assertIsInstance(v, int)
                self.assertTrue(st["inputs"], row["name"])
                self.assertTrue(5 <= st["timeout_min"] <= 120)
                for cmd in st["cmds"]:
                    self.assertEqual(set(cmd), {"argv", "cwd"})
            self.assertIn("plan_reason", new)
            self.assertIsInstance(new["critical_path_s"], float)
            self.assertEqual(len(new["rev"]), 40)

    def test_needs_cargo_only_for_target_lock_stations(self):
        doc = self.plan(["Cargo.lock"], "release")
        rows = self.by_name(doc)
        for name in ("doctests", "deny", "deny-advisories", "build"):
            self.assertEqual(rows[name]["needs"]["cargo"], 1, name)
        # d82 vorlauf (#1689): `fmt` builds nothing; `unwrap-budget` lints in
        # clippy's aux target (PreludeBookings below)
        self.assertEqual(rows["fmt"]["needs"]["cargo"], 0)
        # GH #1419 L3: clippy and crate-isolation build in a target of their own
        # and book the `cargo_aux` slot instead (IsolationAndClippy below).
        for name in sorted(pl.AUX_TARGETS):
            self.assertEqual((0, 1), (rows[name]["needs"]["cargo"],
                                      rows[name]["needs"]["cargo_aux"]), name)
        for name in ("tests", "browser:display", "slow-tests", "scenarios:memory",
                     "roadmap-anchors"):
            self.assertEqual(rows[name]["needs"]["cargo"], 0, name)
        # GH #1162: the release export stations build in a target of their own
        # (MECLAW_EXPORT_WORKDIR / MECLAW_EXPORT_CHECK_TARGET), not in the
        # pass's: no share of its lock, a side width of cpu. RT1: the export
        # slot is the tree tests' alone -- the audit checks in a directory of
        # its own and runs beside them.
        self.assertEqual(pl.OWN_TARGET, {"export-tree-tests", "export-audit"})
        for name in sorted(pl.OWN_TARGET):
            self.assertEqual({k: rows[name]["needs"][k] for k in ("cargo", "export", "cpu")},
                             {"cargo": 0, "export": int(name == "export-tree-tests"),
                              "cpu": pl.EXPORT_CPU}, name)
        self.assertEqual(pl.EXPORT_CPU, 8)
        dry = self.by_name(self.plan(["Cargo.lock"], "integration"))
        self.assertEqual(dry["export-audit"]["needs"]["cargo"], 0)
        self.assertEqual(rows["tests"]["needs"]["cpu"], pl.CPU_LANE)
        # clippy books four threads in every mode (GH #1162), so it fits beside
        # `tests` once the build is done; the threads it books are the threads
        # it runs (`executor._book_threads`).
        self.assertEqual(pl.CLIPPY_CPU, 4)
        for mode_rows in (rows, dry, self.by_name(self.plan(["Cargo.lock"], "strand"))):
            self.assertEqual(mode_rows["clippy"]["needs"]["cpu"], pl.CLIPPY_CPU)
        self.assertEqual(pl.resolve_cpu(pl.CPU_LANE, 24), 24)
        self.assertFalse(hasattr(pl, "CPU_HALF"), "a half booking ran at full width")
        self.assertEqual(pl.resolve_cpu(4, 24), 4)

    def test_every_plan_books_a_valid_cpu(self):
        # Admission refuses a station without a thread count; no plan the
        # tree builds may carry one.
        from scripts.pipeline import schedule
        files = ["Cargo.lock", "scripts/pipeline/plan.py", "docs/config.md",
                 "crates/meclaw-colony/src/lib.rs"]
        for mode in ("strand", "integration", "release"):
            with self.subTest(mode=mode):
                doc = self.plan(files, mode)
                self.assertTrue(doc["stations"])
                schedule.check_cpu(doc["stations"])
        for name in list(pl.NEEDS) + ["export-audit", "fmt-unknown"]:
            for mode in ("strand", "integration", "release"):
                schedule.check_cpu([{"name": name, "needs": pl._needs(name, {}, mode)}])

    def test_plan_inputs_cover_resolver_triggers(self):
        """Every (class, path) the resolver names as a trigger lies in the
        station's declared inputs -- over-declaration is allowed, under-declaration
        is RED (the `test_filter` rule)."""
        samples = [([p], m) for p in (
            "crates/meclaw-cells/src/lib.rs", "crates/meclaw-cells/src/recall.rs",
            "crates/meclaw-cells/tests/gh3_llm.rs", "crates/meclaw-cells/tests/mock_openai.rs",
            "crates/meclaw-core/src/lib.rs", "crates/meclaw/src/main.rs",
            "crates/meclaw-testing/src/lib.rs", "Cargo.lock", "Cargo.toml", "deny.toml",
            ".config/nextest.toml", "rust-toolchain.toml", ".cargo/config.toml",
            "templates/README.md", "templates/memory-hive/template.json",
            "templates/display/csp.json", "templates/display/compose/scenarios/s.json",
            "templates/builder/template.json", "examples/organism/grow-1.json",
            "docs/guide.md", "README.md", "workshop/evals/scenarios/cases/a.json",
            "workshop/evals/engine.py", "workshop/evals/p5-longmemeval/judge.py",
            "workshop/evals/builder-scenarios/a.py", "workshop/evals/conversation-guide/a.py",
            "workshop/tools/display-lab/a.py", "workshop/tools/display-layout-browser.mjs",
            "workshop/tools/llm-conformance/a.py", "workshop/evals/persona/a.py",
            "scripts/strand.sh", "scripts/tests/test_x.py", "plans/export-fixtures/a.py",
            ".github/gates/unwrap_budget.txt", ".github/fixtures/a.txt",
            "crates/meclaw-cells/tests/710_the_sheet_holds_in_both_engines_browser.rs",
        ) for m in ("strand", "release")]
        checked = 0
        for files, mode in samples:
            doc = self.plan(files, mode)
            gaps = cache.uncovered_triggers(doc, self.root, self.meta)
            self.assertEqual(gaps, [], (files, mode))
            checked += sum(1 for s in doc["stations"] for r in s["reason"]
                           if r.endswith(": " + files[0]))
        self.assertGreater(checked, 60)
        # Under-declaration is caught: clippy without its rust classes.
        doc = self.plan(["crates/meclaw-cells/src/lib.rs"])
        rows = self.by_name(doc)
        rows["clippy"]["inputs"] = ["workspace"]
        rows["tests"]["inputs"] = ["glob:.config/nextest.toml"]
        rows["tests"]["parts"] = ["meclaw-other"]
        gaps = cache.uncovered_triggers(doc, self.root, self.meta)
        self.assertIn(("clippy", "rust_src: crates/meclaw-cells/src/lib.rs"), gaps)
        self.assertIn(("tests", "rust_src: crates/meclaw-cells/src/lib.rs"), gaps)

    def test_plan_build_station_precedes_tests(self):
        doc = self.plan(["crates/meclaw-cells/tests/gh3_llm.rs"])
        names = [s["name"] for s in doc["stations"]]
        rows = self.by_name(doc)
        self.assertLess(names.index("build"), names.index("tests"))
        self.assertIn("build", rows["tests"]["after"])
        self.assertIn("build", rows["slow-tests"]["after"])
        self.assertIn("tests", rows["slow-tests"]["after"])
        b = rows["build"]
        self.assertEqual(b["needs"]["cargo"], 1)
        self.assertEqual(rows["tests"]["needs"]["cargo"], 0)
        # test_targets: the crate's test target names, for the merged calls (#1166)
        self.assertIn("gh3_llm", b["build"]["test_targets"]["meclaw-cells"])
        self.assertEqual({k: v for k, v in b["build"].items() if k != "test_targets"},
                         {"meclaw_bin": False, "workspace": False, "packages": [],
                          "tests": [["meclaw-cells", "gh3_llm"]], "lib_bins": [],
                          "extra": []})
        self.assertEqual([c["argv"] for c in b["cmds"]], [
            ["cargo", "nextest", "run", "--no-run", "-p", "meclaw-cells", "--test", "gh3_llm"]])
        self.assertEqual(rows["tests"]["parts"], ["meclaw-cells::gh3_llm"])
        self.assertEqual(rows["tests"]["nextest"],
                         {"profile": "default", "filter": rows["tests"]["scope"]})
        # rdeps(X) builds the packages that depend on X, and the parts are their binaries.
        doc = self.plan(["crates/meclaw-core/src/lib.rs"])
        rows = self.by_name(doc)
        self.assertEqual(rows["build"]["build"]["packages"],
                         ["meclaw", "meclaw-cells", "meclaw-core"])
        self.assertIn("meclaw-core", rows["tests"]["parts"])
        self.assertIn("meclaw::bin/meclaw", rows["tests"]["parts"])
        self.assertIn("meclaw-cells::gh5_reads_doc", rows["tests"]["parts"])
        self.assertNotIn("meclaw-other", rows["tests"]["parts"])
        # A scenario station needs the binary: build builds it first.
        doc = self.plan(["workshop/evals/scenarios/cases/a.json"])
        rows = self.by_name(doc)
        self.assertTrue(rows["build"]["build"]["meclaw_bin"])
        self.assertIn(["cargo", "build", "--bin", "meclaw"],
                      [c["argv"] for c in rows["build"]["cmds"]])
        self.assertIn("build", rows["scenarios:memory"]["after"])
        self.assertIn("artefact:meclaw", rows["scenarios:memory"]["inputs"])
        # The empty diff: the t0 floor builds lib and bin targets only.
        rows = self.by_name(self.plan([]))
        self.assertEqual(rows["build"]["build"]["lib_bins"],
                         ["meclaw", "meclaw-cells", "meclaw-core", "meclaw-other",
                          "meclaw-testing"])
        # `meclaw` is a bin-only package: its one nextest binary is `meclaw::bin/meclaw`.
        self.assertEqual(rows["tests"]["parts"],
                         ["meclaw-cells", "meclaw-core", "meclaw-other",
                          "meclaw-testing", "meclaw::bin/meclaw"])
        # Browser locks are extra build targets, their station a nextest station.
        rows = self.by_name(self.plan(["templates/display/csp.json"], "integration"))
        self.assertEqual(rows["build"]["build"]["extra"],
                         [["meclaw-cells", "710_the_sheet_holds_in_both_engines_browser"]])
        self.assertEqual(rows["browser:display"]["parts"],
                         ["meclaw-cells::710_the_sheet_holds_in_both_engines_browser"])
        self.assertEqual(rows["browser:display"]["nextest"]["profile"], "browser")
        self.assertEqual(rows["browser:display"]["needs"]["cargo"], 0)

    def test_crate_isolation_waits_for_build_on_four_threads(self):
        # #1166 re-check M-1: the single-crate check holds the target lock, so it
        # starts after `build` (the tests wait for build, nobody waits for it) and
        # books 4 threads, which leaves the lane to the stations beside it.
        doc = self.plan(["crates/meclaw-core/src/lib.rs"], "release")
        rows = self.by_name(doc)
        iso = rows["crate-isolation"]
        self.assertIn("build", iso["after"])
        # GH #1419 L3: its own target, the `cargo_aux` slot, not the cargo chain
        self.assertEqual((0, 1, 4), (iso["needs"]["cargo"], iso["needs"]["cargo_aux"],
                                     iso["needs"]["cpu"]))
        self.assertEqual(30, iso["timeout_min"])
        self.assertEqual(["R"], iso["stage"])
        self.assertTrue(all(c["argv"][:2] == ["cargo", "check"] for c in iso["cmds"]))

    def test_the_kit_books_the_headroom_beside_a_lane_station(self):
        # GH #1419 review o53-r1 I1 (OR-d53-4.z2.11): the lane admits nproc x
        # CPU_OVERBOOK threads; `build`, `tests` and `doctests` book all nproc
        # (`CPU_LANE`), so a kit booked at 4 x 4 = 16 never ran beside them
        # (24: 24 + 16 = 40 > 36; 12: 12 + 12 = 24 > 18) and queued behind
        # `tests`. It books the headroom instead: min(16, capacity - nproc).
        from scripts.pipeline import executor as ex, schedule
        kit = pl.NEEDS["export-tree-kit"]["cpu"]
        self.assertIn(kit, pl.CPU_SYMBOLS)
        self.assertEqual(12, pl.resolve_cpu(kit, 24))
        self.assertEqual(6, pl.resolve_cpu(kit, 12))
        self.assertEqual(16, pl.resolve_cpu(kit, 64))
        self.assertEqual(1, pl.resolve_cpu(kit, 1))
        for nproc in (24, 12):
            run = ex._Run.__new__(ex._Run)
            run.cap = {k: float(ex.RUN_SLOTS.get(k, 0)) for k in ex.DIMS}
            # d82 buchung (#1682): the booking is the cap, a light station overbooks it
            run.cap.update(cpu=float(nproc), cargo=1.0, export=1.0)
            run.overbook, run.used_light = schedule.CPU_OVERBOOK, 0.0
            run.used = {k: 0.0 for k in ex.DIMS}
            tests = dict(pl.NEEDS["tests"], cpu=pl.resolve_cpu(pl.NEEDS["tests"]["cpu"], nproc))
            run.used.update({k: float(v) for k, v in tests.items()})
            st = {"name": "export-tree-kit",
                  "needs": dict(pl.NEEDS["export-tree-kit"], cpu=pl.resolve_cpu(kit, nproc))}
            self.assertTrue(run._fits(ex._needs(st), light=True), (nproc, st["needs"]))
            # the old booking of 16 queued behind `tests` on both lanes
            old = {"name": "export-tree-kit", "needs": dict(st["needs"], cpu=min(16, nproc))}
            self.assertFalse(run._fits(ex._needs(old), light=True), nproc)

    def test_the_light_stations_are_marked_light(self):
        # d82 buchung (#1682): the executor overbooks cpu only for a station the
        # plan declares `light`; every other station stays within the run's
        # booking. Light: clippy, browser:display, export-tree-kit, gate-selftest
        # and the stations that build no cargo and run Python or scripts only.
        light = {"clippy", "browser:display", "export-tree-kit", "gate-selftest",
                 "precheck", "roadmap-anchors", "adr-anchors", "claims", "tree-rules",
                 "test-bans-inventory", "test-bans", "corpus-committed", "corpus",
                 "catalogue", "shellcheck", "display-lab", "llm-conformance",
                 "guide-selftest", "corridor", "recall-harness", "persona-cases",
                 "export-selftest"}
        self.assertEqual(light, {n for n, v in pl.NEEDS.items() if v.get("light")})
        for name in light:
            # what NEEDS names light is a station of the table, never a stray key
            self.assertIn(name, gp.STATION_ORDER)
        doc = self.plan(["Cargo.lock", "docs/guide.md", "templates/display/csp.json"],
                        "release")
        rows = self.by_name(doc)
        self.assertTrue(light & set(rows), sorted(rows))
        for name, st in rows.items():
            self.assertIs(name in light, st.get("light", False), name)
            self.assertEqual(set(st["needs"]), NEEDS_KEYS, name)
        # a heavy station keeps its booking: no cargo build, no colony is light
        for name in ("build", "tests", "doctests", "unwrap-budget", "scenarios:memory",
                     "export-tree-tests", pl.ALONE):
            self.assertNotIn(name, light)

    def test_isolation_and_clippy_leave_the_cargo_slot(self):
        # GH #1419 L3 (relgate-0800, build04): the cargo slot (capacity 1, one
        # target/) ran build:browser 230 -> build 296 -> tests 882 -> crate-isolation
        # 484 -> clippy 257 -> ... serially, 2 250 s. The two checks build in targets
        # of their own (`aux_target`, the executor sets CARGO_TARGET_DIR), book
        # `cargo_aux` (capacity 1: they serialize only with each other) and run
        # beside `tests`; their edges stay as they were.
        self.assertEqual({"crate-isolation": "iso", "clippy": "clippy",
                          "unwrap-budget": "clippy"}, pl.AUX_TARGETS)
        from scripts.pipeline import schedule
        for mode in ("strand", "release"):
            doc = self.plan(["crates/meclaw-core/src/lib.rs"], mode)
            rows = self.by_name(doc)
            for name in sorted(pl.AUX_TARGETS):
                if name not in rows:
                    continue
                st = rows[name]
                self.assertEqual(0, st["needs"]["cargo"], (mode, name))
                self.assertEqual(1, st["needs"]["cargo_aux"], (mode, name))
                self.assertEqual(pl.AUX_TARGETS[name], st["aux_target"], (mode, name))
                self.assertIn("precheck", st["after"], (mode, name))
                # still a cargo run for the admission: a cargo tree, the lock,
                # the 60 G entry floor (`schedule._needs` folds the aux slot)
                self.assertEqual(1, schedule._needs(st)["cargo"], (mode, name))
            self.assertIn("clippy", rows, mode)
        rows = self.by_name(self.plan(["crates/meclaw-core/src/lib.rs"], "release"))
        self.assertIn("build", rows["crate-isolation"]["after"])
        self.assertNotIn("crate-isolation", rows["clippy"]["after"])
        # d82 vorlauf (#1689): unwrap-budget lints in clippy's target, not the shared one
        self.assertEqual("clippy", rows["unwrap-budget"]["aux_target"])
        self.assertEqual(0, rows["unwrap-budget"]["needs"]["cargo"])

    def test_release_plans_the_full_suite_whatever_narrows_its_row(self):
        # KR-TB-1 (d), GH #1162 OR-TB.S4.39: a one-file release plans all() from the
        # resolver, and the plan keeps it all() even when a row arrives narrowed
        # (a narrowing of the map, `narrow.apply`, a future stage) -- the release
        # runs the full suite by rule, the narrowing switch on or off.
        def narrowed(repo_root, mode, files):
            doc = resolver(repo_root, mode, files)
            row = next(r for r in doc["stations"] if r["name"] == "tests")
            old = row["select"]["filter"]
            row["select"] = dict(row["select"], all=False, rdeps=["meclaw-core"],
                                 filter="rdeps(meclaw-core)")
            row["cmd"] = [("rdeps(meclaw-core)" if a == old else a) for a in row["cmd"]]
            return doc
        for res, env in ((resolver, "1"), (narrowed, "1"), (narrowed, "0")):
            with mock.patch.dict(os.environ, {"MECLAW_GATE_NARROW": env}):
                doc = pl.build_plan(self.root, "release", "HEAD",
                                    files=["crates/meclaw-core/src/lib.rs"], resolver=res,
                                    metadata=self.meta, narrow=True)
            tests = self.by_name(doc)["tests"]
            filt = tests["nextest"]["filter"]
            self.assertTrue(filt.startswith("all()"), (res.__name__, env, filt))
            self.assertIn(filt, [a for c in tests["cmds"] for a in c["argv"]], res.__name__)

    def test_only_a_station_with_a_declared_prior_carries_one(self):
        # GH #1162 OR-TB.S4.38: without a measurement `crate-isolation` ranked by its
        # 30 min timeout as the first station of the first release (V6 sim +32.8 s warm,
        # +103.4 s A2). It carries the cold S6-ISO duration as `prior_s`; every other
        # station has none and keeps its timeout as the fallback. GH #1191: so does
        # `browser:alone` -- by its 15 min timeout it ranked like the path to
        # `slow-tests` and held an empty lane up to RESERVE_AGE_S before `tests`.
        doc = self.plan(["crates/meclaw-core/src/lib.rs"], "release")
        priors = {s["name"]: s["prior_s"] for s in doc["stations"] if "prior_s" in s}
        self.assertEqual({"crate-isolation": 273.3, "browser:alone": 60}, priors)
        self.assertEqual(30, self.by_name(doc)["crate-isolation"]["timeout_min"])

    def test_plan_export_audit_runs_after_the_stations_it_reads(self):
        # GH #1162: the audit waits for the four stations whose verdicts it
        # reads from the gate receipt (make_export.GATE_RECEIPT_STATIONS, the
        # equality is locked in plans/export-fixtures/test_drift_gate.py), no
        # longer for every station -- last in the pass it put 88 s (dry) and
        # 424.7 s (release) on the critical path. The pass still sums every
        # verdict; a red station after the audit leaves the pass red.
        for mode in ("integration", "release"):
            doc = self.plan(["docs/guide.md", "crates/meclaw-core/src/lib.rs"], mode)
            names = [s["name"] for s in doc["stations"]]
            rows = self.by_name(doc)
            audit = rows["export-audit"]
            reads = set(pl.AUDIT_READS) & set(names)
            # recall-harness plans in integration only for its own diffs (R-P2).
            self.assertLessEqual(set(pl.AUDIT_READS) - reads,
                                 set() if mode == "release" else {"recall-harness"}, mode)
            self.assertEqual(set(audit["after"]), reads, mode)
            self.assertNotIn("tests", audit["after"], mode)
            pos = {n: i for i, n in enumerate(names)}
            for name in audit["after"]:
                self.assertLess(pos[name], pos["export-audit"], name)
            self.assertEqual(audit["when"], {"outcome": "any"})
            # Weg d (GH #1162): phase 2 `build` runs whatever phase 1 says -- a
            # break there breaks phase 2 too and stays RED in it; a consumer never
            # starts without a build (OR-TB.S4.20). Every other station: success.
            regardless = {"export-audit"} | ({"build"} if "build:browser" in names else set())
            for name in names:
                if name not in regardless:
                    self.assertEqual(rows[name]["when"], {"outcome": "success"}, name)
            if "build:browser" in names:
                self.assertEqual(rows["build"]["when"], {"outcome": "any"}, mode)
                self.assertEqual(rows["build:browser"]["when"], {"outcome": "success"}, mode)
            # d82 vorlauf (#1689): the audit reads no verdict of its selftest
            self.assertNotIn("export-selftest", audit["after"])
            if mode == "release":
                self.assertIn("export-selftest", rows["export-tree-tests"]["after"])
                self.assertEqual(rows["export-tree-tests"]["needs"]["export"], 1)
                # RT1: the audit no longer waits for the export tree tests
                # (233 s serial behind them in the release gate of 0.76.6), and the kit half
                # runs beside the cargo half: no edge either way, no export slot
                self.assertNotIn("export-tree-tests", audit["after"])
                self.assertNotIn("export-tree-kit", audit["after"])
                kit = rows["export-tree-kit"]
                self.assertIn("export-selftest", kit["after"])
                self.assertNotIn("export-tree-tests", kit["after"])
                self.assertNotIn("export-tree-kit", rows["export-tree-tests"]["after"])
                # GH #1419 L1 / OR-d53-4.z2.11: the headroom beside a lane station
                self.assertEqual({k: kit["needs"][k] for k in ("export", "cargo", "cpu")},
                                 {"export": 0, "cargo": 0, "cpu": pl.CPU_HEADROOM})
                self.assertEqual(audit["needs"]["export"], 0)
            self.assertIn("corpus-committed", rows["corpus"]["after"])
            self.assertIn("precheck", rows["clippy"]["after"])
            self.assertEqual(rows["precheck"]["after"], [])

    def test_plan_corpus_feeds_recall_harness(self):
        rows = self.by_name(self.plan(["docs/guide.md"], "release"))
        self.assertIn("corpus", rows["recall-harness"]["after"])
        self.assertIn("build", rows["recall-harness"]["after"])

    def test_only_cuts_the_run_not_the_plan(self):
        full = self.plan(["crates/meclaw-cells/tests/gh3_llm.rs"])
        cut = self.plan(["crates/meclaw-cells/tests/gh3_llm.rs"], only=["tests"])
        self.assertEqual([s["name"] for s in full["stations"]],
                         [s["name"] for s in cut["stations"]])
        rows = self.by_name(cut)
        self.assertTrue(rows["tests"]["run"])
        self.assertTrue(rows["build"]["run"])
        self.assertFalse(rows["clippy"]["run"])
        self.assertEqual(cut["only"], ["tests"])

    def test_only_tests_names_the_browser_units_it_runs_nowhere(self):
        # OR-TB.S10.B.2 (tb-s3 L-2): `tests` subtracts every browser unit (rule
        # 11) and `browser:display` runs them -- `--only tests` cuts that station,
        # so its units run in no station. Fail-closed visible: a NOTE names them.
        files = ["templates/display/csp.json", "crates/meclaw-cells/src/lib.rs"]
        unit = "meclaw-cells::710_the_sheet_holds_in_both_engines_browser"
        cut = self.plan(files, "integration", only=["tests"])
        rows = self.by_name(cut)
        self.assertTrue(rows["tests"]["run"])
        self.assertFalse(rows["browser:display"]["run"])
        mine = [n for n in cut.get("notes") or [] if "OR-TB.S10.B.2" in n]
        self.assertEqual(["--only cuts browser:display: browser units %s run in no station "
                          "-- `tests` subtracts them (OR-TB.S10.B.2)" % unit], mine)
        both = self.plan(files, "integration", only=["tests", "browser:display"])
        self.assertEqual([], [n for n in both.get("notes") or [] if "OR-TB.S10.B.2" in n])
        alone = self.plan(files, "integration", only=["clippy"])
        self.assertEqual([], [n for n in alone.get("notes") or [] if "OR-TB.S10.B.2" in n])

    def test_station_cap_is_three_times_p95(self):
        """TV-K5 (b), ADR-0050: a cap is a hang marker of at least 3x the P95 of
        the station's duration, clamped to [5, 120] min; a calibration without a
        P95 takes its P90 (the old rule was P90 x 2)."""
        doc = self.plan(["crates/meclaw-cells/src/lib.rs"],
                        calibration={"clippy": {"p95_s": 600.0, "p90_s": 500.0, "p50_s": 300.0},
                                     "fmt": {"p95_s": 3.0, "p50_s": 2.0},
                                     "doctests": {"p90_s": 400.0},
                                     "tests@meclaw": {"p95_s": 7200.0, "p50_s": 100.0}})
        rows = self.by_name(doc)
        self.assertEqual(rows["clippy"]["timeout_min"], 30)
        self.assertEqual(rows["fmt"]["timeout_min"], 5)
        self.assertEqual(rows["tests"]["timeout_min"], 120)
        self.assertEqual(pl.hang_cap_min(601.0), 31)
        self.assertEqual(pl.hang_cap_min(None), None)
        # Re-check tv-p0 B2: the strand plan holds no `doctests`, so the P90
        # fallback is pinned on `_timeout` itself (400 s x 3 = 20 min).
        self.assertEqual(20, pl._timeout("doctests", {"doctests": {"p90_s": 400.0}}))
        self.assertEqual(20, pl._timeout("doctests", {"doctests": {"p95_s": 400.0,
                                                                   "p90_s": 100.0}}))

    def test_critical_path_follows_after(self):
        stations = [{"name": "a", "after": []}, {"name": "b", "after": ["a"]},
                    {"name": "c", "after": ["a"]}, {"name": "d", "after": ["b", "c"]}]
        secs, names = pl.critical_path(stations, {"a": 1.0, "b": 5.0, "c": 2.0, "d": 1.0})
        self.assertEqual(secs, 7.0)
        self.assertEqual(names, ["a", "b", "d"])
        with self.assertRaises(ValueError):
            pl.critical_path([{"name": "x", "after": ["y"]}, {"name": "y", "after": ["x"]}], {})


class ChangedFiles(unittest.TestCase):

    def test_changed_files_is_the_gate_sh_diff(self):
        root = fixture_tree(self)
        _git(root, "checkout", "-q", "-b", "strand")
        pathlib.Path(root, "docs/guide.md").write_text("v2\n", encoding="utf-8")
        _git(root, "commit", "-q", "-am", "edit")
        pathlib.Path(root, "docs/other.md").write_text("dirty\n", encoding="utf-8")
        pathlib.Path(root, "docs/new.md").write_text("new\n", encoding="utf-8")
        _git(root, "mv", "README.md", "README2.md")
        self.assertEqual(pl.changed_files(root, "strand", None),
                         ["README.md", "README2.md", "docs/guide.md", "docs/new.md",
                          "docs/other.md"])
        base = subprocess.run(["git", "rev-parse", "master"], cwd=root, capture_output=True,
                              text=True, check=True).stdout.strip()
        self.assertEqual(pl.changed_files(root, "strand", base),
                         pl.changed_files(root, "strand", None))
        self.assertIn("crates/meclaw/src/main.rs", pl.changed_files(root, "ci", None))

    def test_a_committed_rename_lists_both_sides(self):
        # Re-check tb-s2 h1 m1: `git diff --name-only` without --no-renames named
        # only the target -- a Rust file moved under plans/ read as "no Rust source".
        root = fixture_tree(self)
        _git(root, "checkout", "-q", "-b", "strand")
        pathlib.Path(root, "plans/archive").mkdir(parents=True, exist_ok=True)
        _git(root, "mv", "crates/meclaw/src/main.rs", "plans/archive/main.rs")
        _git(root, "commit", "-q", "-m", "move")
        self.assertEqual(["crates/meclaw/src/main.rs", "plans/archive/main.rs"],
                         pl.changed_files(root, "strand", None))


class CommandLine(unittest.TestCase):

    def run_cli(self, root, *args):
        return subprocess.run(
            [sys.executable, "-m", "scripts.pipeline.plan", "--repo", root, *args],
            cwd=str(SCRIPTS.parent), capture_output=True, text=True)

    def test_cli_prints_the_plan_of_the_diff(self):
        """`python3 -m scripts.pipeline.plan` runs the real resolver as a
        subprocess and plans the gate.sh diff when no files are given."""
        root = fixture_tree(self)
        _git(root, "checkout", "-q", "-b", "strand")
        pathlib.Path(root, "crates/meclaw-cells/tests/gh3_llm.rs").write_text(
            "// v2\n", encoding="utf-8")
        _git(root, "commit", "-q", "-am", "edit")
        proc = self.run_cli(root, "--mode", "strand", "--only", "tests")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        doc = json.loads(proc.stdout)
        master = subprocess.run(["git", "rev-parse", "master"], cwd=root, capture_output=True,
                                text=True, check=True).stdout.strip()
        self.assertEqual(doc["base"], master)
        self.assertEqual(doc["only"], ["tests"])
        rows = {s["name"]: s for s in doc["stations"]}
        self.assertEqual(rows["tests"]["scope"], "binary_id(=meclaw-cells::gh3_llm)")
        self.assertTrue(rows["tests"]["run"] and rows["build"]["run"])
        self.assertFalse(rows["clippy"]["run"])
        # Without `--metadata` the explicit binaries are the parts.
        self.assertEqual(rows["tests"]["parts"], ["meclaw-cells::gh3_llm"])
        bad = self.run_cli(root, "--mode", "strand", "--only", "no-such-station")
        self.assertEqual(bad.returncode, 2)
        self.assertIn("no-such-station", bad.stderr)


class CommandLineGraphError(unittest.TestCase):
    """Re-check v2-kit c23 M-3: a graph the narrowing could not build ends the
    CLI with `plan: <reason>` and exit 2, as `gate: no plan` does -- no traceback."""

    def test_a_failed_graph_build_is_one_line_and_exit_2(self):
        import contextlib  # noqa: PLC0415
        import io  # noqa: PLC0415
        from scripts.pipeline import graph as graph_mod  # noqa: PLC0415
        err = io.StringIO()
        boom = graph_mod.GraphBuildError("auto build of the graph of abc failed: OSError: x")
        with mock.patch.object(pl, "build_plan", side_effect=boom), \
                contextlib.redirect_stderr(err):
            rc = pl.main(["--mode", "strand", "--repo", "/nonexistent-repo"], out=io.StringIO())
        self.assertEqual(2, rc)
        self.assertEqual("plan: auto build of the graph of abc failed: OSError: x\n",
                         err.getvalue())


class Gh1002Alone(PlanCase):
    """GH #1191 (welle-tb S1e, K4): gh1002 measures a 6 s bound on Fast 3G with the
    CPU slowed 4x; beside `tests` it measured the lane's load (6/10 isolated on
    build04, gate bd490c7ec). It leaves the shared parts of `browser:display` and
    runs in a station of its own that books the lane exclusively."""

    def display_row(self, cmds):
        return {"name": "browser:display", "scope": "sheet+colony", "cargo": True,
                "cmds": cmds, "env": True, "reason": ["display_browser: x"],
                "parallel": {"by": "cmd", "profiles": list(gp.BROWSER_PROFILES)}}

    def test_gh1002_leaves_the_shared_parts_for_a_station_of_its_own(self):
        rows = [self.display_row(gp.browser_cmds(True))]
        notes = pl.split_alone(rows)
        self.assertEqual(["browser:display", pl.ALONE], [r["name"] for r in rows], notes)
        shared, alone = rows
        for argv in shared["cmds"]:
            self.assertNotIn("gh1002", argv[2], "gh1002 is back in a shared part")
            self.assertIn(gp.CSP_LOCK, argv[2])
        self.assertEqual(2, len(shared["cmds"]))
        self.assertNotIn("meclaw-cells::gh1002_slow_3g_connects_browser",
                         shared["select"]["extra"])
        self.assertEqual(["scripts/test-tier.sh", "filter", gp.SLOW3G_LOCK, "--run-ignored", "all"],
                         alone["cmd"])
        self.assertEqual(["meclaw-cells::gh1002_slow_3g_connects_browser"],
                         alone["select"]["extra"])
        self.assertIn(gp.SLOW3G_LOCK, gp.ALONE_LOCKS)

    def test_a_narrowed_row_of_gh1002_alone_leaves_the_plan_to_its_station(self):
        rows = [self.display_row(gp.browser_cmds(
            True, keep=["crates/meclaw-cells/tests/gh1002_slow_3g_connects_browser.rs"]))]
        pl.split_alone(rows)
        self.assertEqual([pl.ALONE], [r["name"] for r in rows])
        # a narrowed row without gh1002 stays as it is
        csp = "crates/meclaw-cells/tests/gh867_a_display_runs_under_a_strict_csp_browser.rs"
        rows = [self.display_row(gp.browser_cmds(True, keep=[csp]))]
        before = [list(c) for c in rows[0]["cmds"]]
        self.assertEqual([], pl.split_alone(rows))
        self.assertEqual(["browser:display"], [r["name"] for r in rows])
        self.assertEqual(before, rows[0]["cmds"])

    def test_the_station_of_gh1002_books_the_lane_alone(self):
        rows = self.by_name(self.plan(["templates/display/csp.json"], "integration"))
        alone = rows[pl.ALONE]
        self.assertIs(True, alone["alone"])
        self.assertEqual(60, alone["prior_s"])
        self.assertEqual(pl.CPU_LANE, alone["needs"]["cpu"])
        self.assertEqual(1, alone["needs"]["browser_chromium"])
        self.assertEqual(0, alone["needs"]["browser_webkit"])
        self.assertEqual(0, alone["needs"]["cargo"])
        self.assertEqual("browser", alone["nextest"]["profile"])
        self.assertIn("build", alone["after"])
        self.assertEqual(rows["browser:display"]["stage"], alone["stage"])
        self.assertNotIn("alone", rows["browser:display"])
        for c in rows["browser:display"]["cmds"]:
            self.assertNotIn("gh1002", " ".join(c["argv"]))
        # `only` naming the station it came from takes it along
        rows = self.by_name(self.plan(["templates/display/csp.json"], "integration",
                                      only=["browser:display"]))
        self.assertTrue(rows[pl.ALONE]["run"])


def setUpModule():
    store_isolation.isolate()


def tearDownModule():
    store_isolation.restore()


class PlanLine(PlanCase):
    """d82 vorlauf (#1689): the plan line names the graph's seconds and the
    prelude's seconds apart (`graph_build` from the narrowing, `prelude_s`
    the plan's own time without the graph)."""

    def test_the_plan_line_splits_graph_and_prelude(self):
        doc = self.plan(["crates/meclaw-cells/src/lib.rs"])
        self.assertIsInstance(doc["prelude_s"], float)
        self.assertEqual(" graph=0s prelude=%ds" % round(doc["prelude_s"]),
                         pl.plan_line_tail(doc))
        built = {"graph_build": {"rev": "abc", "secs": 45.4, "stored": True}, "prelude_s": 3.2}
        self.assertEqual(" graph=45s prelude=3s", pl.plan_line_tail(built))
        # the real GATE-PLAN line carries both, before a trailing `cache=off`
        from scripts.pipeline import gate
        line = gate._plan_line(dict(built, mode="strand", rev="a" * 40, stations=[]),
                               [], {}, False, "local", None, "off")
        self.assertRegex(line, r"^GATE-PLAN strand aaaaaaa .* graph=45s prelude=3s cache=off$")


class PreludeBookings(PlanCase):
    """d82 vorlauf (#1689): a station books what it really uses. `fmt` builds
    nothing (`cargo fmt --check`) and booked the target lock: median start
    268 s, behind build and unwrap-budget. `unwrap-budget` runs clippy over the
    default targets and held the shared target beside `build`. `export-audit`
    waited for `export-selftest` without reading its verdict."""

    def test_fmt_books_no_cargo_slot(self):
        for mode in ("strand", "integration", "release"):
            rows = self.by_name(self.plan(["crates/meclaw-core/src/lib.rs"], mode))
            fmt = rows["fmt"]
            self.assertEqual((0, 0), (fmt["needs"]["cargo"], fmt["needs"]["cargo_aux"]), mode)
            # no edge at all: it starts with the first stations, not behind precheck
            self.assertEqual([], fmt["after"], mode)
            from scripts.pipeline import schedule
            self.assertEqual(0, schedule._needs(fmt)["cargo"], mode)

    def test_unwrap_budget_does_not_block_the_build(self):
        from scripts.pipeline import schedule
        for mode in ("strand", "release"):
            rows = self.by_name(self.plan(["crates/meclaw-core/src/lib.rs"], mode))
            ub = rows["unwrap-budget"]
            # out of the shared target lock: `build` never waits for it
            self.assertEqual(0, ub["needs"]["cargo"], mode)
            self.assertEqual(1, ub["needs"]["cargo_aux"], mode)
            # clippy's warm target: the same lints over the same crates
            self.assertEqual(pl.AUX_TARGETS["clippy"], ub["aux_target"], mode)
            self.assertNotIn("build", ub["after"], mode)
            self.assertNotIn("unwrap-budget", rows["build"]["after"], mode)
            # still a cargo run for the admission (tree, lock, disk floor)
            self.assertEqual(1, schedule._needs(ub)["cargo"], mode)

    def test_the_audit_does_not_wait_for_the_selftest(self):
        for mode in ("integration", "release"):
            doc = self.plan(["docs/guide.md", "crates/meclaw-core/src/lib.rs"], mode)
            rows = self.by_name(doc)
            self.assertIn("export-selftest", rows, mode)
            audit = rows["export-audit"]
            self.assertNotIn("export-selftest", audit["after"], mode)
            self.assertEqual(set(audit["after"]), set(pl.AUDIT_READS) & set(rows), mode)


class SelftestReach(PlanCase):
    """d82 selftest (#1689): a strand's gate-selftest runs the test modules its
    diff reaches, and the meta tests always; a train, a release, an
    integration and a full pass run every script test. Every diff under
    `scripts/**` ran all ~2 000 script tests in four shards (998-1 460 s)."""

    MODS = ["scripts.tests.test_%s" % n for n in ("a", "b", "c", "sh", "odd")]

    def kit(self):
        """A kit tree: b imports a, test_c reaches c through a helper, test_sh
        starts run_me.sh as a process, test_odd imports nothing resolvable."""
        root = pathlib.Path(tempfile.mkdtemp(prefix="selftest-reach-"))
        self.addCleanup(shutil.rmtree, root, True)
        files = {
            "scripts/pipeline/__init__.py": "",
            "scripts/pipeline/a.py": "import json\n",
            "scripts/pipeline/b.py": "from . import a\n",
            "scripts/pipeline/c.py": "import os\n",
            "scripts/pipeline/run_me.sh": "echo run\n",
            "scripts/tests/__init__.py": "",
            "scripts/tests/helper.py": "from scripts.pipeline import c\n",
            "scripts/tests/test_a.py": "import unittest\nfrom scripts.pipeline import a\n",
            "scripts/tests/test_b.py": "import unittest\nfrom pipeline import b  # noqa\n",
            "scripts/tests/test_c.py": "from scripts.tests import helper\n",
            "scripts/tests/test_sh.py": ("import os\n"
                                         "RUN = os.path.join('scripts', 'pipeline', 'run_me.sh')\n"),
            "scripts/tests/test_odd.py": "import no_such_module_anywhere\n",
        }
        for rel, text in files.items():
            (root / rel).parent.mkdir(parents=True, exist_ok=True)
            (root / rel).write_text(text, encoding="utf-8")
        return str(root)

    def reach(self, root, *files):
        return pl._gp().selftest_reach(self.MODS, list(files), root)

    def test_a_kit_diff_runs_the_modules_it_reaches(self):
        root = self.kit()
        meta = list(pl._gp().SELFTEST_META)
        t = {n: "scripts.tests.test_%s" % n for n in ("a", "b", "c", "sh", "odd")}
        # the changed module's tests and those of its importer (b imports a);
        # a module without resolvable imports runs always
        self.assertEqual([t["a"], t["b"], t["odd"]] + meta, self.reach(root, "scripts/pipeline/a.py"))
        # an importer's change reaches the tests that import it, not those of a
        self.assertEqual([t["b"], t["odd"]] + meta, self.reach(root, "scripts/pipeline/b.py"))
        # through a helper of the test modules
        self.assertEqual([t["c"], t["odd"]] + meta, self.reach(root, "scripts/pipeline/c.py"))
        self.assertEqual([t["c"], t["odd"]] + meta, self.reach(root, "scripts/tests/helper.py"))
        # a test that starts a script as a process counts by the path in its source
        self.assertEqual([t["sh"], t["odd"]] + meta, self.reach(root, "scripts/pipeline/run_me.sh"))
        # a changed test module runs itself
        self.assertEqual([t["b"], t["odd"]] + meta, self.reach(root, "scripts/tests/test_b.py"))
        # a file outside the kit no test reads does not count
        self.assertEqual([t["a"], t["b"], t["odd"]] + meta,
                         self.reach(root, "scripts/pipeline/a.py", "docs/guide.md"))
        # a kit file no test reaches: in doubt, everything
        self.assertIsNone(self.reach(root, "scripts/pipeline/nobody.json"))
        self.assertIsNone(self.reach(root, "scripts/pipeline/a.py", "scripts/pipeline/nobody.json"))

    def test_the_note_counts_a_module_wide_meta_test_as_meta(self):
        # D82 close (#1712, vorlauf Teil 1 Minor 4): a module-wide meta test
        # stands in the module list too and was counted as "reach"
        meta = list(pl._gp().SELFTEST_META)
        mods = ["scripts.tests.test_a", "scripts.tests.test_b", "scripts.tests.test_unittest_shape"]
        row = {"name": "gate-selftest",
               "cmd": ["python3", "-I", "scripts/pipeline/selftest_shard.py", "unittest"] + mods}
        fake = types.SimpleNamespace(SELFTEST_META=tuple(meta),
                                     selftest_reach=lambda m, f, r: ["scripts.tests.test_a"] + meta)
        with mock.patch.object(pl, "_gp", return_value=fake):
            notes = pl.selftest_reach([row], ["scripts/pipeline/a.py"], "/r")
        self.assertEqual(["gate-selftest: reach 1/3 modules + %d meta -- the strand's diff"
                          % len(meta)], notes)
        self.assertEqual("unittest reach 1/3 modules", row["scope"])

    def test_the_merge_point_scaffolding_is_gone(self):
        # D82 close (#1712, vorlauf Teil 1 Minor 2): the bridge to an older
        # gate_plan.py (a substring look for `--neutral-from`) and to resolvers
        # without `neutral` (`inspect.signature`) served no caller after the train
        self.assertFalse(hasattr(pl, "_reads_neutral"))
        self.assertNotIn("inspect.signature", pathlib.Path(pl.__file__).read_text(encoding="utf-8"))

    def test_the_meta_tests_run_in_every_selftest(self):
        gp_ = pl._gp()
        meta = list(gp_.SELFTEST_META)
        # the two that went red after 1 340 and 1 609 s (leser-gatezeit section 2)
        for name in ("test_an_unknown_module_gets_a_weight_and_a_note",
                     "test_gate_selftest_runs_every_script_test"):
            self.assertTrue(any(m.endswith("." + name) for m in meta), name)
        repo = pathlib.Path(gp_.REPO_ROOT)
        for unit in meta:   # every id names a test of the real tree
            parts = unit.split(".")
            mod, rest = ".".join(parts[:3]), parts[3:]
            text = (repo / (mod.replace(".", "/") + ".py")).read_text(encoding="utf-8")
            if rest:
                self.assertRegex(text, r"(?m)^class %s\b" % rest[0], unit)
            if rest[1:]:   # a class-wide id names no method
                self.assertRegex(text, r"(?m)^    def %s\(" % rest[1], unit)
        # in the real tree: a narrow kit diff runs fewer modules, and every meta test
        cmd = by_name_rows(gp.plan(["scripts/pydeps.py"], "strand", repo=None))["gate-selftest"]
        mods = cmd[4:]
        picked = gp_.selftest_reach(mods, ["scripts/pydeps.py"], str(repo))
        self.assertIsNotNone(picked)
        self.assertLess(len([u for u in picked if u in mods]), len(mods))
        for unit in meta:
            self.assertTrue(unit in picked or ".".join(unit.split(".")[:3]) in picked, unit)
        # and in the fixture kit, for every diff that reaches something
        root = self.kit()
        for f in ("scripts/pipeline/a.py", "scripts/pipeline/run_me.sh", "scripts/tests/test_b.py"):
            self.assertEqual(meta, self.reach(root, f)[-len(meta):], f)

    def test_the_meta_tests_name_the_kit_imports(self):
        # d82 vorlauf (#1689, Fund K): a strand gate went red after 12 min at
        # test_pipeline_register.KitImports (the lane kit lacked a new file under
        # scripts/retro/) -- a whole-tree test the imports of the diff do not
        # reach; as a meta test it runs in every selftest and in pre.
        gp_ = pl._gp()
        kit = "scripts.tests.test_pipeline_register.KitImports"
        self.assertIn(kit, gp_.SELFTEST_META)
        repo = str(pathlib.Path(gp_.REPO_ROOT))
        cmd = by_name_rows(gp.plan(["scripts/pydeps.py"], "strand", repo=None))["gate-selftest"]
        mods = cmd[4:]
        picked = gp_.selftest_reach(mods, ["scripts/pydeps.py"], repo)
        self.assertIsNotNone(picked)
        # the diff does not reach the module, the meta list still plans the class
        self.assertNotIn("scripts.tests.test_pipeline_register", picked)
        self.assertIn(kit, picked)

    def gate(self, mode, picked, switch="1", **kw):
        files = ["scripts/pipeline/plan.py"]
        from scripts.pipeline import narrow
        # the kit's tests run with the narrowing switch off (store_isolation); a
        # gate has it on unless MECLAW_GATE_NARROW=0
        with mock.patch.object(pl._gp(), "selftest_reach", return_value=picked) as reach, \
                mock.patch.object(narrow, "apply", return_value=[]), \
                mock.patch.dict(os.environ, {narrow.ENV: switch}):
            doc = self.plan(files, mode, **kw)
        row = self.by_name(doc)["gate-selftest"]
        return row, reach, doc

    def test_a_train_runs_every_script_test(self):
        whole = by_name_rows(gp.plan(["scripts/pipeline/plan.py"], "strand", repo=None))["gate-selftest"]
        one = ["scripts.tests.test_pipeline_plan"]
        # the strand gate: what the diff reaches
        row, reach, doc = self.gate("strand", one, narrow=True)
        self.assertTrue(reach.called)
        self.assertEqual([whole[:4] + one], [c["argv"] for c in row["cmds"]])
        self.assertEqual("unittest reach 1/%d modules" % len(whole[4:]), row["scope"])
        self.assertTrue(any(n.startswith("gate-selftest: reach 1/") for n in doc.get("notes") or []))
        # in doubt the strand runs everything, and says so
        row, _reach, doc = self.gate("strand", None, narrow=True)
        self.assertEqual([whole], [c["argv"] for c in row["cmds"]])
        self.assertTrue(any(n.startswith("gate-selftest: every module") for n in doc.get("notes") or []))
        # a train (the merge gate, with or without a strand run), a full pass,
        # an integration, a release: every script test, the reach never asked
        for mode, kw in (("strand", {"stage": "merge"}), ("strand", {}),
                         ("merge", {}),
                         ("strand", {"narrow": True, "full": {"why": "--full"}}),
                         ("integration", {"narrow": True})):
            row, reach, _doc = self.gate(mode, one, **kw)
            self.assertFalse(reach.called, (mode, kw))
            self.assertEqual([whole], [c["argv"] for c in row["cmds"]], (mode, kw))
            self.assertEqual("unittest", row["scope"], (mode, kw))
        # the narrowing switch off: no reach either
        row, reach, _doc = self.gate("strand", one, switch="0", narrow=True)
        self.assertFalse(reach.called)
        self.assertEqual([whole], [c["argv"] for c in row["cmds"]])


class MergeNeutral(PlanCase):
    """d82 vorlauf (#1689, OR-D82-68): the merge gate hands the merge point's own
    writes (`narrow.merge_point_writes`) to the resolver as `neutral`; without
    a strand head it hands none -- more stations, never fewer."""

    def gate(self, writes, **kw):
        seen = []

        def res(repo_root, mode, files, neutral=()):
            seen.append(list(neutral))
            return resolver(repo_root, mode, files)
        from scripts.pipeline import narrow
        with mock.patch.object(narrow, "merge_point_writes", create=True,
                               side_effect=lambda repo, a, b, files, tip=None: list(writes)), \
                mock.patch.object(pl, "strand_heads", return_value=["abc123"]):
            pl.build_plan(self.root, "strand", "HEAD", files=["Cargo.toml", "docs/guide.md"],
                          resolver=res, metadata=self.meta, **kw)
        return seen

    def test_the_merge_gate_hands_the_merge_point_writes_to_the_resolver(self):
        self.assertEqual([["Cargo.toml"]], self.gate(["Cargo.toml"], stage="merge"))
        # a strand gate never reads neutral
        self.assertEqual([[]], self.gate(["Cargo.toml"]))

    def test_the_merge_gate_hands_the_strand_heads_as_tip(self):
        # d82 vorlauf (#1689): the reader gets the strand heads as `tip`
        # of the merge point -- in a train every member's head, one merge
        # [HEAD^2] -- so the strands' own pin/version edits stay raw; without
        # a strand head it is not asked at all: no neutral path (fail-closed).
        from scripts.pipeline import narrow
        calls, seen = [], []

        def mpw(repo, a, b, files, tip=None):
            calls.append((a, b, tip))
            return ["Cargo.toml"]

        def res(repo_root, mode, files, neutral=()):
            seen.append(list(neutral))
            return resolver(repo_root, mode, files)
        for heads, want in ((["aaa111", "bbb222"], [["Cargo.toml"]]),
                            (["abc123"], [["Cargo.toml"]]), ([], [[]])):
            calls.clear()
            seen.clear()
            with mock.patch.object(narrow, "merge_point_writes", mpw, create=True), \
                    mock.patch.object(pl, "strand_heads", create=True, return_value=heads):
                pl.build_plan(self.root, "strand", "HEAD", files=["Cargo.toml"],
                              resolver=res, metadata=self.meta, stage="merge")
            self.assertEqual(want, seen, heads)
            self.assertEqual([("HEAD", "HEAD", heads)] if heads else [], calls, heads)

    def test_strand_heads_reads_every_merge_of_the_first_parent_line(self):
        # a real repo: two strands merged after base (a train), the heads of
        # both oldest first; a merge before base is no member; no merge -> []
        tmp = pathlib.Path(tempfile.mkdtemp(prefix="tip-heads-"))
        self.addCleanup(shutil.rmtree, tmp, True)

        def rev(ref):
            return subprocess.run(["git", "-C", str(tmp), "rev-parse", ref], check=True,
                                  capture_output=True, text=True).stdout.strip()

        def strand(name):
            _git(tmp, "checkout", "-q", "-b", name, "master")
            (tmp / name).write_text(name)
            _git(tmp, "add", name)
            _git(tmp, "commit", "-q", "-m", name)
            head = rev("HEAD")
            _git(tmp, "checkout", "-q", "master")
            _git(tmp, "merge", "-q", "--no-ff", "-m", "merge " + name, name)
            return head
        _git(tmp, "init", "-q")
        (tmp / "root").write_text("root")
        _git(tmp, "add", "root")
        _git(tmp, "commit", "-q", "-m", "root")
        strand("old")
        base = rev("HEAD")
        self.assertEqual([], pl.strand_heads(str(tmp), base))
        a = strand("a")
        self.assertEqual([a], pl.strand_heads(str(tmp), base))
        b = strand("b")
        self.assertEqual([a, b], pl.strand_heads(str(tmp), base))
        self.assertEqual([], pl.strand_heads(str(tmp), "no-such-rev"))

    def test_the_merge_gate_reads_the_merge_point_writes_with_the_real_narrow(self):
        # d82 vorlauf (#1689, OR-D82-114): no stand-in -- `merge_neutral` asks
        # the real `narrow.merge_point_writes` (huelle) with the strand heads
        # as `tip`: on a real repo the merge point's version bump in
        # Cargo.toml reads neutral, the strand's own file stays raw.
        tmp = pathlib.Path(tempfile.mkdtemp(prefix="tip-real-"))
        self.addCleanup(shutil.rmtree, tmp, True)

        def manifest(version):
            (tmp / "Cargo.toml").write_text(
                '[package]\nname = "probe"\nversion = "%s"\nedition = "2021"\n' % version)
        _git(tmp, "init", "-q", "-b", "master")
        manifest("0.1.0")
        (tmp / "s.txt").write_text("base")
        _git(tmp, "add", "-A")
        _git(tmp, "commit", "-q", "-m", "base")
        base = subprocess.run(["git", "-C", str(tmp), "rev-parse", "HEAD"], check=True,
                              capture_output=True, text=True).stdout.strip()
        _git(tmp, "checkout", "-q", "-b", "s")
        (tmp / "s.txt").write_text("strand")
        _git(tmp, "commit", "-q", "-am", "strand")
        _git(tmp, "checkout", "-q", "master")
        _git(tmp, "merge", "-q", "--no-ff", "-m", "merge s", "s")
        manifest("0.1.1")
        _git(tmp, "commit", "-q", "-am", "bump")
        self.assertEqual(["Cargo.toml"], pl.merge_neutral(str(tmp), base, ["Cargo.toml", "s.txt"]))
        # no base: nothing neutral
        self.assertEqual([], pl.merge_neutral(str(tmp), "", ["Cargo.toml", "s.txt"]))

    def test_a_resolver_without_neutral_gets_the_old_call(self):
        from scripts.pipeline import narrow
        with mock.patch.object(narrow, "merge_point_writes", create=True,
                               return_value=["Cargo.toml"]):
            doc = pl.build_plan(self.root, "strand", "HEAD", files=["Cargo.toml"],
                                resolver=resolver, metadata=self.meta, stage="merge")
        self.assertEqual("merge", doc["stage"])

    def test_the_default_resolver_passes_neutral_when_there_is_any(self):
        # D82 close (#1712): was "..._only_to_a_gate_plan_that_reads_it" (a
        # substring look into gate_plan.py); only a merge gate has a neutral
        # list, and it plans over master, whose gate_plan.py reads the flag
        calls = []

        def run(argv, **kw):
            calls.append(argv)
            return subprocess.CompletedProcess(argv, 0, stdout='{"stations": []}', stderr="")
        with mock.patch.object(pl, "_rule8_index_file"), \
                mock.patch.object(pl.subprocess, "run", side_effect=run):
            pl.default_resolver(self.root, "strand", ["Cargo.toml"], neutral=["Cargo.toml"])
            pl.default_resolver(self.root, "strand", ["Cargo.toml"])
        self.assertIn("--neutral-from", calls[0])
        self.assertNotIn("--neutral-from", calls[1])


class SelftestWidth(PlanCase):
    """d82 selftest (#1689): the shards of gate-selftest follow the run's booking,
    not a fixed four; a run without a cargo station gives it the lane's width."""

    @staticmethod
    def cargo(doc):
        return [s["name"] for s in doc["stations"] if s["run"] and s["name"] != "gate-selftest"
                and (s["needs"].get("cargo") or s["needs"].get("cargo_aux")
                     or s["name"] in pl.BUILD_CONSUMERS or s.get("build") is not None)]

    def test_the_shard_count_follows_the_booking(self):
        from scripts.pipeline import executor
        # a kit diff: no cargo station, the lane's width
        doc = self.plan(["scripts/pipeline/plan.py"])
        self.assertEqual([], self.cargo(doc))
        st = self.by_name(doc)["gate-selftest"]
        self.assertEqual(pl.CPU_LANE, st["needs"]["cpu"])
        self.assertIn("gate-selftest: the lane's width -- the run has no cargo station",
                      doc.get("notes") or [])
        for nproc in (12, 24):
            self.assertEqual(nproc, pl.resolve_cpu(st["needs"]["cpu"], nproc))
        # beside cargo stations: the share it books today (a quarter, at least 4)
        doc = self.plan(["scripts/pipeline/plan.py", "crates/meclaw-core/src/lib.rs"])
        self.assertNotEqual([], self.cargo(doc))
        st = self.by_name(doc)["gate-selftest"]
        self.assertEqual(pl.CPU_SHARDS, st["needs"]["cpu"])
        self.assertFalse(any("lane's width" in n for n in doc.get("notes") or []))
        self.assertEqual(6, pl.resolve_cpu(st["needs"]["cpu"], 24))
        # a run cut to the selftest alone has no cargo station either
        doc = self.plan(["scripts/pipeline/plan.py", "crates/meclaw-core/src/lib.rs"],
                        only=["gate-selftest"])
        self.assertEqual(pl.CPU_LANE, self.by_name(doc)["gate-selftest"]["needs"]["cpu"])
        # the runner starts what the lane booked
        env = {"MECLAW_SELFTEST_SHARDS": "4"}
        executor._book_selftest_shards(env, {"needs": {"cpu": pl.resolve_cpu(pl.CPU_LANE, 24)}})
        self.assertEqual("24", env["MECLAW_SELFTEST_SHARDS"])


def by_name_rows(stations):
    """`{name: first argv}` of `gate_plan.plan` stations."""
    return {s.name: s.cmds[0] for s in stations}


if __name__ == "__main__":
    unittest.main()
