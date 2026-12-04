"""Unit tests for the station cache (`scripts/pipeline/cache.py`, W3, OR-DT-10).

The key of a station (or of one test binary) is the hash of its SOURCE
closure -- tracked blobs plus the overlay of the working tree, the tool
fingerprint and the build environment that changes semantics -- never of a
built binary. These tests build a tiny git workspace from
`fixtures/pipeline_w3/tree.json` and read `cargo metadata` from a fixture
JSON: no cargo runs here.
"""

import ast
import contextlib
import datetime
import io
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
SCRIPTS = HERE.parent
FIX = HERE / "fixtures" / "pipeline_w3"
sys.path.insert(0, str(SCRIPTS))

from scripts.pipeline import cache, executor, gate, narrow, store  # noqa: E402
from scripts.tests import kit_time, private_tree, store_isolation  # noqa: E402

FINGERPRINT = {"rustc": "rustc 1.80.0", "cargo": "cargo 1.80.0", "nextest": "0.9.143",
               "node": "v20.0.0", "playwright": "1.40.0", "linker": "cc 13",
               "python": "3.12.0", "cargo_config": "e3b0c44298fc1c14"}



# The probes' toolchain of this module (`setUpModule`): the root of a HOME whose
# `.cargo/bin` answers for rustc and cargo.
_TOOLCHAIN = {}


def build_env(**extra):
    """A known stations' environment (PATH, HOME) plus `extra`
    (`test_lane_fingerprint.clean_env`), with a HOME whose `.cargo/bin` answers
    for rustc and cargo (`test_lane_fingerprint.toolchain_env`; the script puts it
    first on its PATH, HOME is out of `build_env`). The fixture tree pins 1.80.0:
    the host's rustup proxy answered from the host's store, which has it, and on
    the public runner (stable and the tree's 1.98.0) the probe said "toolchain
    not installed" and keyed nothing -- five cases red in ci 38987085222 (v0.65.0),
    green here. What these cases pin is the key, never the host's toolchains."""
    from scripts.tests.test_lane_fingerprint import toolchain_env
    return toolchain_env(_TOOLCHAIN["root"].name, **extra)


def _git(root, *args):
    subprocess.run(
        ["git", "-c", "user.name=fixture", "-c", "user.email=fixture@example.invalid",
         "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null",
         "-c", "init.defaultBranch=master", *args],
        cwd=root, check=True, capture_output=True, text=True)


def fixture_tree(case, name="tree", parent=None):
    """A committed copy of the fixture workspace; returns its absolute path."""
    if parent is None:
        tmp = tempfile.TemporaryDirectory()
        case.addCleanup(tmp.cleanup)
        parent = tmp.name
    root = pathlib.Path(parent) / name
    files = json.loads((FIX / "tree.json").read_text(encoding="utf-8"))
    for rel, text in files.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    _git(root, "init", "-q")
    _git(root, "add", "-A")
    _git(root, "commit", "-q", "-m", "fixture")
    return str(root)


def fixture_metadata(root, home="/nonexistent-home"):
    """The fixture `cargo metadata` document, rooted at `root`."""
    text = (FIX / "metadata.json").read_text(encoding="utf-8")
    return json.loads(text.replace("@ROOT@", root).replace("@HOME@", home))


def simple_plan(stations, mode="strand"):
    return {"mode": mode, "repo": "meclaw", "stations": stations}


def tests_station(parts, profile="default"):
    return {"name": "tests", "scope": "x", "cargo": True, "run": True,
            "cmds": [{"argv": ["scripts/test-tier.sh", "filter", "x"], "cwd": ""}],
            "inputs": list(cache.INPUTS["tests"]), "env": "none",
            "parts": list(parts), "nextest": {"profile": profile, "filter": "x"}}


def plain_station(name, argv, run=True):
    return {"name": name, "scope": "s", "cargo": False, "run": run,
            "cmds": [{"argv": list(argv), "cwd": ""}], "inputs": list(cache.INPUTS.get(name, [])),
            "env": "none"}


class CacheKeys(unittest.TestCase):

    def keys(self, root, plan, fingerprint=None, metadata=None):
        meta = fixture_metadata(root) if metadata is None else metadata
        return cache.keys_for_plan(plan, root, fingerprint or FINGERPRINT, "lane-a",
                                   metadata=meta)

    def test_the_cargo_configuration_outside_the_tree_changes_every_key(self):
        """Re-check bundle N kit-fp M2 (N-K2): `$CARGO_HOME/config.toml` with rustflags
        builds otherwise; CARGO_HOME stays out of `build_env` (where), its file is
        `cargo_config` -- a key tool (KEY_TOOLS), so every key moves with it."""
        from scripts.pipeline import executor
        self.assertIn("cargo_config", cache.KEY_TOOLS)
        root = fixture_tree(self)
        plan = simple_plan([tests_station(["meclaw-cells"]),
                            plain_station("gate-selftest", ["python3", "-m", "unittest"])])
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        home = os.path.join(tmp.name, "cargo-home")
        os.mkdir(home)

        def keys():
            fp = dict(FINGERPRINT, **executor.build_fingerprint(build_env(CARGO_HOME=home), root))
            return {k: v["key"] for k, v in self.keys(root, plan, fp).items()}

        plain = keys()
        self.assertEqual({("tests", "meclaw-cells"), ("gate-selftest", "")}, set(plain))
        with open(os.path.join(home, "config.toml"), "w") as fh:
            fh.write('[build]\nrustflags = ["-C", "target-cpu=native"]\n')
        configured = keys()
        for k in plain:
            self.assertNotEqual(plain[k], configured[k], k)

    def test_cache_key_is_source_closure_not_binary_hash(self):
        """Two trees at two paths, CARGO_INCREMENTAL 0 and 1, different bytes in
        target/: one key. RUSTFLAGS does change it -- it changes the build."""
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        a = fixture_tree(self, "a", tmp.name)
        b = fixture_tree(self, "deeper/b", tmp.name)
        for root, blob in ((a, b"\x7fELF one"), (b, b"\x7fELF two, other bytes")):
            out = pathlib.Path(root) / "target" / "debug"
            out.mkdir(parents=True)
            (out / "meclaw").write_bytes(blob)
            (out / "deps").mkdir()
            (out / "deps" / "gh3_llm-0123").write_bytes(blob * 3)
        plan = simple_plan([tests_station(["meclaw-cells::gh3_llm", "meclaw-cells"]),
                            plain_station("scenarios:memory",
                                          ["python3", "workshop/evals/scenarios/run_scenarios.py"])])
        # the build part from its one producer (re-check tv-bn M7r A-M2), never by hand
        fp0 = dict(FINGERPRINT, **executor.build_fingerprint(
            build_env(CARGO_INCREMENTAL="0", CARGO_BUILD_JOBS="4"), a))
        fp1 = dict(FINGERPRINT, **executor.build_fingerprint(
            build_env(CARGO_INCREMENTAL="1", CARGO_BUILD_JOBS="24"), b))
        ka = self.keys(a, plan, fp0)
        kb = self.keys(b, plan, fp1)
        self.assertEqual(set(ka), {("tests", "meclaw-cells::gh3_llm"), ("tests", "meclaw-cells"),
                                   ("scenarios:memory", "")})
        for k in ka:
            self.assertEqual(ka[k]["key"], kb[k]["key"], k)
            self.assertNotIn("target/debug/meclaw", json.dumps(ka[k]["inputs"]))
        kc = self.keys(a, plan, dict(FINGERPRINT, **executor.build_fingerprint(
            build_env(RUSTFLAGS="-C debuginfo=0"), a)))
        self.assertNotEqual(ka[("tests", "meclaw-cells")]["key"],
                            kc[("tests", "meclaw-cells")]["key"])

    def fake_rustc(self, version="9.9.9"):
        """A rustc that answers its own version (orchestrator OR-T12-18 A-M2: the key's
        rustc is the building one -- a missing one keys nothing)."""
        d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, d, True)
        path = os.path.join(d, "rustc")
        with open(path, "w") as fh:
            fh.write("#!/bin/sh\necho 'rustc %s (fake)'\n" % version)
        os.chmod(path, 0o755)
        return path

    def test_the_key_takes_the_rustc_that_builds(self):
        """Orchestrator OR-T12-18 A-M2: an update of the compiler behind the same RUSTC
        path is a change of the key; the key's rustc is RUSTC's, never PATH's."""
        root = fixture_tree(self)
        meta = fixture_metadata(root)
        plan = simple_plan([tests_station(["meclaw-cells"])])
        rustc = self.fake_rustc("9.9.9")
        from scripts.pipeline import executor

        def lookup():
            keys, _hits, fp = gate._lookup(None, plan, root, meta, FINGERPRINT, "lane-a", "strand", "off",
                                           executor.stations_build(None, build_env(RUSTC=rustc), root))
            return {k: v["key"] for k, v in keys.items()}, fp

        before, fp = lookup()
        self.assertEqual("rustc 9.9.9 (fake)", fp["rustc"])
        with open(rustc, "w") as fh:   # the same path, another compiler
            fh.write("#!/bin/sh\necho 'rustc 9.9.10 (fake)'\n")
        after, fp = lookup()
        self.assertEqual("rustc 9.9.10 (fake)", fp["rustc"])
        self.assertEqual(set(before), set(after))
        for k in before:
            self.assertNotEqual(before[k], after[k], k)

    def test_the_mode_keys_only_the_stations_whose_verdict_reads_it(self):
        """Orchestrator OR-T12-21: MECLAW_GATE_MODE (a verdict variable,
        `lane_sync.sh VERDICT_ENV`) never in the whole build environment -- there a
        strand's GREEN never answered the integration pass of the same tree, every
        Cargo station ran twice. It enters the key of a station that declares it
        (`env:<NAME>`) and of a part whose own code names it (`env:part`); a Cargo
        station keyed under strand is CACHED under integration, a mode-reading one
        is not. Through the real path (`gate._lookup`, `executor.stations_build`)."""
        root = fixture_tree(self)
        meta = fixture_metadata(root)
        reader = pathlib.Path(root) / "crates/meclaw-cells/tests/gh3_llm.rs"
        reader.write_text(reader.read_text() + '\n// std::env::var("MECLAW_GATE_MODE")\n')
        moded = plain_station("gate-selftest", ["python3", "-m", "unittest"])
        moded["inputs"] = moded["inputs"] + ["env:MECLAW_GATE_MODE"]
        plan = simple_plan([tests_station(["meclaw-cells::gh3_llm", "meclaw-cells"]),
                            plain_station("clippy", ["cargo", "clippy", "--workspace"]),
                            moded])
        from scripts.pipeline import executor

        def keys(mode):
            got, _hits, _fp = gate._lookup(None, plan, root, meta, FINGERPRINT, "lane-a", mode, "off",
                                           executor.stations_build(None, build_env(MECLAW_GATE_MODE=mode), root))
            return got

        strand, integration = keys("strand"), keys("integration")
        self.assertEqual(set(strand), {("tests", "meclaw-cells::gh3_llm"), ("tests", "meclaw-cells"),
                                       ("clippy", ""), ("gate-selftest", "")})
        for same in (("clippy", ""), ("tests", "meclaw-cells")):
            self.assertEqual(strand[same]["key"], integration[same]["key"], same)
        for other in (("tests", "meclaw-cells::gh3_llm"), ("gate-selftest", "")):
            self.assertNotEqual(strand[other]["key"], integration[other]["key"], other)
        # the strand's GREEN, looked up by the integration pass: CACHED only where
        # the verdict does not read the mode
        db = store.open(pathlib.Path(root).parent / "pipeline.db")
        self.addCleanup(db.close)
        cache.record(db, "run-000000000001", "lane-a", strand,
                     [{"station": s, "part": p, "verdict": "GREEN"} for s, p in strand])
        hits = cache.lookup(db, integration, "meclaw", "integration", "lane-a", gate._now_iso())
        self.assertEqual({("clippy", ""), ("tests", "meclaw-cells")},
                         {(h["station"], h.get("part") or "") for h in hits})
        # a name that is no verdict variable: no key (fail-closed)
        moded["inputs"] = moded["inputs"] + ["env:MECLAW_NOT_A_VERDICT"]
        self.assertNotIn(("gate-selftest", ""), keys("strand"))

    def test_the_kit_suite_reads_no_verdict_variable(self):
        """Orchestrator OR-T12-21: the kit suite (gate-selftest) keys without the
        verdict variables, so importing it drops them -- a case that needs one sets
        it itself (`scripts/tests/__init__.py`)."""
        from scripts.pipeline import lane
        names = lane.verdict_env()
        code = ("import os, sys; sys.path.insert(0, sys.argv[1]); import scripts.tests; "
                "print(sorted(n for n in sys.argv[2:] if n in os.environ))")
        env = dict(os.environ, **{n: "x" for n in names})
        res = subprocess.run([sys.executable, "-I", "-c", code, str(pathlib.Path(__file__).resolve().parents[2])]
                             + list(names), env=env, capture_output=True, text=True,
                             timeout=2 * kit_time.HANG)
        self.assertEqual(0, res.returncode, res.stderr)
        self.assertEqual("[]", res.stdout.strip())

    def test_a_change_of_the_build_environment_is_never_cached(self):
        """Re-check tv-bn M7r A-M2: `build_env` had no producer -- a RUSTFLAGS or a
        CARGO_PROFILE_* entered no key, and a register written before a change keyed
        the old environment. Through the real path (`gate._lookup`, the register's
        fingerprint under the stations' environment, no `build_env` by hand)."""
        root = fixture_tree(self)
        meta = fixture_metadata(root)
        plan = simple_plan([tests_station(["meclaw-cells"]),
                            plain_station("gate-selftest", ["python3", "-m", "unittest"])])

        def lookup(register, env):
            from scripts.pipeline import executor
            keys, hits, fp = gate._lookup(None, plan, root, meta, register, "lane-a", "strand",
                                          "off", executor.stations_build(None, env, root))
            self.assertEqual([], hits)
            return {k: v["key"] for k, v in keys.items()}, fp

        plain = build_env()
        mold = build_env(RUSTFLAGS="--cfg tokio_unstable -C link-arg=-fuse-ld=mold")
        lto = build_env(CARGO_PROFILE_TEST_LTO="fat")
        base, fp = lookup(FINGERPRINT, plain)
        self.assertEqual(2, len(base))
        self.assertEqual("rust-lld", fp["linker"])
        # re-check tv-bn M7t A-M1: each of the measured gaps is a change of the key
        gaps = [build_env(**{n: v}) for n, v in (
            ("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS", "-C link-arg=-fuse-ld=mold"),
            ("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER", "clang"), ("RUSTC", self.fake_rustc()),
            ("CARGO_BUILD_RUSTC", self.fake_rustc()), ("RUSTC_BOOTSTRAP", "1"), ("CC", "clang"),
            ("CFLAGS", "-O3"),
            # orchestrator OR-T12-18 A-M1 (re-check tv-bn M7w A-M1): the whole environment
            ("LIBSQLITE3_FLAGS", "-DX"), ("SQLITE_MAX_EXPR_DEPTH", "0"), ("ICU4X_DATA_DIR", "/opt/icu"),
            ("RING_PREGENERATE_ASM", "1"), ("CC_x86_64-unknown-linux-gnu", "clang"), ("CPATH", "/opt/inc"),
            ("C_INCLUDE_PATH", "/opt/inc"), ("LIBRARY_PATH", "/opt/lib"), ("ZQX_INVENTED_BY_THE_PIN", "1"))]
        for env in [mold, lto] + gaps:
            other, _fp = lookup(FINGERPRINT, env)
            self.assertEqual(set(base), set(other))
            for k in base:
                self.assertNotEqual(base[k], other[k], (k, env))
        # how fast is not what: the same keys
        self.assertEqual(base, lookup(FINGERPRINT, build_env(CARGO_INCREMENTAL="0",
                                                             CARGO_BUILD_JOBS="2"))[0])
        # a register from before the change keys the stations' environment of now
        _keys, stale = lookup(FINGERPRINT, mold)
        self.assertEqual("mold", stale["linker"])
        self.assertEqual(base, lookup(stale, plain)[0])
        # the doubt after the run: other build environment, no record -- also
        # where the linker stays the same (a CARGO_PROFILE_* alone)
        keys = {("gate-selftest", ""): {"inputs": []}}
        self.assertIsNotNone(gate._cache_doubt(keys, fp, stale))
        self.assertIsNotNone(gate._cache_doubt(keys, fp, lookup(FINGERPRINT, lto)[1]))
        self.assertIsNone(gate._cache_doubt(keys, fp, dict(fp)))

    def test_a_fingerprint_without_a_tool_version_keys_nothing(self):
        """Re-check tv-bn M7r A-M1: no tool version, no key; no answer, no key at all."""
        root = fixture_tree(self)
        plan = simple_plan([plain_station("gate-selftest", ["python3", "-m", "unittest"])])
        good = dict(FINGERPRINT, build_env={})
        self.assertIn(("gate-selftest", ""), self.keys(root, plan, good))
        for tool in cache.KEY_TOOLS:
            with self.subTest(tool=tool):
                self.assertEqual({}, self.keys(root, plan, dict(good, **{tool: None})))
        self.assertEqual({}, self.keys(root, plan, dict(good, unanswered="exit 3")))

    def test_cache_closure_covers_dep_info(self):
        """Every file a real dep-info names (outside ~/.cargo, ~/.rustup and the
        target dir) lies in the declared closure of its binary."""
        root = fixture_tree(self)
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        home = os.path.join(tmp.name, "home")
        meta = fixture_metadata(root, home)
        deps = pathlib.Path(root) / "target" / "debug" / "deps"
        deps.mkdir(parents=True)
        for d in (FIX / "deps").iterdir():
            text = d.read_text(encoding="utf-8").replace("@ROOT@", root).replace("@HOME@", home)
            (deps / d.name).write_text(text, encoding="utf-8")
        checked, gaps = cache.dep_info_gaps(os.path.join(root, "target"), root, meta,
                                            home=home)
        self.assertEqual(gaps, [])
        # The include_str! target and the module file are counted, the
        # generated OUT_DIR file and the registry are not.
        self.assertIn(("meclaw-core", "templates/display/csp.json"), checked)
        self.assertIn(("meclaw-cells::gh3_llm", "crates/meclaw-cells/tests/mock_openai.rs"),
                      checked)
        self.assertFalse(any("target/" in p for _part, p in checked))
        self.assertFalse(any(".cargo" in p for _part, p in checked))
        # Negative control: a file the closure does not declare is a gap.
        (deps / "gh3_llm-1a2b3c4d5e6f7081.d").write_text(
            "%s/target/debug/deps/gh3_llm-1a2b3c4d5e6f7081: %s/crates/meclaw-cells/tests/gh3_llm.rs"
            " %s/docs/other.md\n" % (root, root, root), encoding="utf-8")
        _checked, gaps = cache.dep_info_gaps(os.path.join(root, "target"), root, meta,
                                             home=home)
        self.assertEqual(gaps, [("meclaw-cells::gh3_llm", "docs/other.md")])

    def test_cache_key_changes_with_input_blob(self):
        root = fixture_tree(self)
        plan = simple_plan([tests_station(["meclaw-cells::gh5_reads_doc",
                                           "meclaw-other::other_t"]),
                            plain_station("scenarios:memory",
                                          ["python3", "workshop/evals/scenarios/run_scenarios.py"])])
        before = self.keys(root, plan)
        # A doc the test names as a literal (rule 8 inverse), dirty in the tree.
        pathlib.Path(root, "docs/guide.md").write_text("# Guide v2\n", encoding="utf-8")
        after = self.keys(root, plan)
        self.assertNotEqual(before[("tests", "meclaw-cells::gh5_reads_doc")]["key"],
                            after[("tests", "meclaw-cells::gh5_reads_doc")]["key"])
        self.assertEqual(before[("tests", "meclaw-other::other_t")]["key"],
                         after[("tests", "meclaw-other::other_t")]["key"])
        # A runtime start (`target/debug/meclaw` literal) pulls the binary's
        # closure: a change in its crate moves the key of the test that starts it.
        pathlib.Path(root, "crates/meclaw/src/main.rs").write_text(
            "fn main() { println!(); }\n", encoding="utf-8")
        third = self.keys(root, plan)
        self.assertNotEqual(after[("tests", "meclaw-cells::gh5_reads_doc")]["key"],
                            third[("tests", "meclaw-cells::gh5_reads_doc")]["key"])
        self.assertNotEqual(after[("scenarios:memory", "")]["key"],
                            third[("scenarios:memory", "")]["key"])
        self.assertEqual(after[("tests", "meclaw-other::other_t")]["key"],
                         third[("tests", "meclaw-other::other_t")]["key"])
        # An untracked file inside a crate is part of the overlay.
        pathlib.Path(root, "crates/meclaw-other/src/new.rs").write_text("\n", encoding="utf-8")
        fourth = self.keys(root, plan)
        self.assertNotEqual(third[("tests", "meclaw-other::other_t")]["key"],
                            fourth[("tests", "meclaw-other::other_t")]["key"])
        # A tool upgrade moves every key.
        fifth = self.keys(root, plan, dict(FINGERPRINT, rustc="rustc 1.81.0"))
        for k in fourth:
            self.assertNotEqual(fourth[k]["key"], fifth[k]["key"], k)

    def test_cache_key_stable_across_worktree_paths(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        a = fixture_tree(self, "wt-one", tmp.name)
        b = fixture_tree(self, "x/y/wt-two", tmp.name)
        plan = simple_plan([
            tests_station(["meclaw-cells::gh1_uses_hive", "meclaw-cells::gh3_llm",
                           "meclaw-core", "meclaw::bin/meclaw"]),
            plain_station("clippy", ["cargo", "clippy", "--workspace", "--all-targets"]),
            plain_station("export-audit", ["python3", "plans/export-fixtures/make_export.py",
                                           "--gate-receipt", "{receipt}"]),
            plain_station("precheck", ["python3", "scripts/precheck.py"]),
            plain_station("corpus-committed", ["python3", "x.py"]),
        ], mode="integration")
        ka, kb = self.keys(a, plan), self.keys(b, plan)
        self.assertEqual({k: v["key"] for k, v in ka.items()},
                         {k: v["key"] for k, v in kb.items()})
        for never in cache.NEVER:
            self.assertFalse([k for k in ka if k[0] == never], never)
        self.assertIn(("clippy", ""), ka)

    def test_fmt_key_covers_crate_examples(self):
        # B-M3: `cargo fmt --all --check` checks the examples of every crate too.
        root = fixture_tree(self)
        meta = fixture_metadata(root)
        core = next(p for p in meta["packages"] if p["name"] == "meclaw-core")
        example = dict(next(t for t in core["targets"] if "test" in t["kind"]),
                       kind=["example"], crate_types=["bin"], name="phase_demo",
                       src_path=root + "/crates/meclaw-core/examples/phase_demo.rs")
        core["targets"].append(example)
        demo = pathlib.Path(root, "crates/meclaw-core/examples/phase_demo.rs")
        demo.parent.mkdir(parents=True, exist_ok=True)
        demo.write_text("fn main() {}\n", encoding="utf-8")
        plan = simple_plan([plain_station("fmt", ["cargo", "fmt", "--all", "--", "--check"])])
        before = self.keys(root, plan, metadata=meta)
        demo.write_text("fn main()   {}\n", encoding="utf-8")
        after = self.keys(root, plan, metadata=meta)
        self.assertNotEqual(before[("fmt", "")]["key"], after[("fmt", "")]["key"])

    def test_cache_metadata_failure_caches_nothing(self):
        root = fixture_tree(self)
        plan = simple_plan([tests_station(["meclaw-core"])])

        def broken(_root):
            raise cache.MetadataError("offline resolution failed")

        self.assertEqual(cache.keys_for_plan(plan, root, FINGERPRINT, "lane-a",
                                             metadata_fn=broken), {})


class CacheTable(unittest.TestCase):
    """`INPUTS` is the floor of every key and decides what is cacheable; the
    plan's own `inputs` can only add to it."""

    def keys(self, root, plan):
        return cache.keys_for_plan(plan, root, FINGERPRINT, "lane-a",
                                   metadata=fixture_metadata(root))

    def test_cache_table_covers_resolver_triggers(self):
        """Every `<label>: <path>` trigger of a station planned by the resolver
        lies in `INPUTS` of that station (the nextest stations are held to the
        resolver by the closures of their parts, see the plan tests)."""
        import gate_plan as gp
        root = fixture_tree(self)
        meta = fixture_metadata(root)
        samples = ["crates/meclaw-cells/src/lib.rs", "crates/meclaw-cells/tests/gh3_llm.rs",
                   "Cargo.lock", "deny.toml", ".config/nextest.toml", "rust-toolchain.toml",
                   "templates/README.md", "templates/memory-hive/template.json",
                   "templates/display/compose/scenarios/s.json", "templates/builder/t.json",
                   "examples/organism/grow-1.json", "examples/meclaw-os/a.json",
                   "workshop/evals/scenarios/cases/a.json", "workshop/evals/engine.py",
                   "workshop/evals/p5-longmemeval/judge.py", "workshop/evals/builder-scenarios/a.py",
                   "workshop/evals/conversation-guide/a.py", "workshop/tools/display-lab/a.py",
                   "workshop/tools/display-layout-browser.mjs", "workshop/tools/llm-conformance/a.py",
                   "workshop/evals/persona/a.py", "scripts/strand.sh", "scripts/tests/test_x.py",
                   "plans/export-fixtures/a.py", ".github/gates/unwrap_budget.txt",
                   "crates/meclaw-cells/src/recall.rs", "docs/guide.md",
                   # rule 10 (welle-tb S1b): crate files outside src/ and tests/
                   "crates/meclaw-cells/schemas/body.json", "crates/meclaw-cells/examples/demo.rs",
                   "crates/meclaw-cells/benches/hot.rs", "crates/meclaw-cells/README.md",
                   "crates/meclaw-cells/migrations/0001.sql", "crates/meclaw-cells/config.toml"]
        checked = 0
        for path in samples:
            for mode in ("strand", "integration", "release"):
                doc = gp.to_json([path], mode, root, explain=True)
                stations = [{"name": st["name"], "reason": st.get("reason", []),
                             "cmds": [{"argv": a} for a in st.get("cmds", [])]}
                            for st in doc["stations"]
                            if st["name"] in cache.INPUTS and st["name"] not in
                            ("tests", "browser:display")]
                checked += sum(len(st["reason"]) for st in stations)
                gaps = cache.uncovered_triggers({"stations": stations}, root, meta)
                self.assertEqual(gaps, [], (path, mode))
        self.assertGreater(checked, 100)

    def test_cache_parts_key_ignores_per_diff_trigger_globs(self):
        """The plan adds `glob:<path>` for each trigger of a diff to `tests`;
        the closures of the parts already hold those paths, so the key of a
        part must not depend on which diff planned it."""
        root = fixture_tree(self)
        plain = tests_station(["meclaw-cells::gh5_reads_doc", "meclaw-other::other_t"])
        with_globs = dict(plain, inputs=plain["inputs"] + ["glob:docs/guide.md",
                                                           "glob:templates/memory-hive/template.json"])
        a = self.keys(root, simple_plan([plain]))
        b = self.keys(root, simple_plan([with_globs]))
        self.assertEqual({k: v["key"] for k, v in a.items()},
                         {k: v["key"] for k, v in b.items()})

    def test_cache_narrowed_part_never_serves_whole_part(self):
        """Review Z-I gap C-A, on the part's own filter (d82 huelle, GH #1685):
        a part run under a module cut (`binary_id(=X) & test(/^m::/)`) is
        GREEN only for module m. The cut is the part's own filter and is in
        its key, so a later whole request of the same part (merge gate,
        integration) misses the cache. The station filter and the narrowing
        state are not in the key: a part the narrowed station runs whole has
        the key of the same part in an unnarrowed station (was: any narrowing
        state or another map rev moved the key)."""
        root = fixture_tree(self)
        part = "meclaw-cells::gh5_reads_doc"
        whole = tests_station([part])
        whole["nextest"] = {"profile": "default", "filter": "rdeps(meclaw-cells)"}
        narrowed = dict(whole, nextest={"profile": "default",
                                        "filter": "(binary_id(=%s) & test(/^m::/))" % part},
                        select={"narrow": {"on": True, "map": "f004e6c36"}})
        same_filter_on = dict(whole, select={"narrow": {"on": True, "map": "f004e6c36"}})
        other_map = dict(narrowed, select={"narrow": {"on": True, "map": "aaaaaaaaa"}})
        k_whole = self.keys(root, simple_plan([whole]))[("tests", part)]["key"]
        k_narrow = self.keys(root, simple_plan([narrowed]))[("tests", part)]["key"]
        self.assertNotEqual(k_whole, k_narrow)
        self.assertEqual(k_whole, self.keys(root, simple_plan([same_filter_on]))[("tests", part)]["key"])
        self.assertEqual(k_narrow, self.keys(root, simple_plan([other_map]))[("tests", part)]["key"])
        self.assertEqual(k_whole, self.keys(root, simple_plan([dict(whole)]))[("tests", part)]["key"])
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        db = store.open(pathlib.Path(tmp.name) / "pipeline.db")
        self.addCleanup(db.close)
        cache.record(db, "run-000000000001", "lane-a", self.keys(root, simple_plan([narrowed])),
                     [{"station": "tests", "part": part, "verdict": "GREEN"}])
        now = datetime.datetime.now(datetime.timezone.utc)
        self.assertEqual(cache.lookup(db, self.keys(root, simple_plan([whole])), "meclaw",
                                      "merge", "lane-b", now), [])
        hit = cache.lookup(db, self.keys(root, simple_plan([narrowed])), "meclaw", "strand",
                           "lane-b", now)
        self.assertEqual([h["part"] for h in hit], [part])

    def test_a_parts_key_ignores_the_station_filter(self):
        """d82 huelle (GH #1685): the key of a part holds its own filter, not the
        filter of the station. A part the station runs whole has one key under
        every filter that runs it whole -- its own binary term, the rdeps of its
        crate, the floor `all()` minus other binaries, a union with other
        binaries or with another binary's module cut. A module cut of the part is
        its own filter, whatever the other terms are. A filter the key cannot
        read per part (a test predicate bound to no binary) keys the whole
        station filter: never a hit it cannot prove."""
        root = fixture_tree(self)
        part, other = "meclaw-cells::gh5_reads_doc", "meclaw-other::other_t"

        def key(filt):
            st = tests_station([part, other])
            st["nextest"] = {"profile": "default", "filter": filt}
            return self.keys(root, simple_plan([st]))[("tests", part)]["key"]

        whole = key("binary_id(=%s)" % part)
        for filt in ("rdeps(meclaw-cells)",
                     "all()",
                     "all() - (binary_id(=%s))" % other,
                     "binary_id(=%s) + binary_id(=%s)" % (other, part),
                     "(binary_id(=%s)) + (binary_id(=%s) & test(/^m::/))" % (part, other),
                     "rdeps(meclaw-cells) + (binary_id(=%s) & test(/^m::/))" % other):
            self.assertEqual(whole, key(filt), filt)
        cut = key("(binary_id(=%s) & test(/^m::/))" % part)
        self.assertNotEqual(whole, cut)
        self.assertEqual(cut, key("binary_id(=%s) + (binary_id(=%s) & test(/^m::/))" % (other, part)))
        self.assertEqual(cut, key("(binary_id(=%s) & test(/^m::/)) + (binary_id(=%s) & test(/^n::/))"
                                  % (part, other)))
        self.assertNotEqual(cut, key("(binary_id(=%s) & test(/^n::/))" % part))
        minus = key("all() - ((binary_id(=%s) & test(/^m::/)))" % part)
        self.assertNotEqual(whole, minus)
        self.assertNotEqual(cut, minus)
        loose = key("(binary_id(=%s)) - test(/webkit/)" % part)
        self.assertNotEqual(whole, loose)
        self.assertNotEqual(loose, key("(binary_id(=%s) + binary_id(=%s)) - test(/webkit/)"
                                       % (part, other)))

    def test_a_parts_key_ignores_the_map_stand(self):
        """d82 huelle (GH #1685): the narrowing state and the rev of the coverage
        map are no input of a part's key. A new night map or a narrowed plan
        that ran the part with the same own filter keeps its key; only the
        part's own filter tells a narrowed run from a whole one."""
        root = fixture_tree(self)
        part = "meclaw-cells::gh5_reads_doc"
        st = tests_station([part])
        st["nextest"] = {"profile": "default", "filter": "binary_id(=%s)" % part}
        term = "stage:merge narrowed parent=0123456789 strand-run=tr-000000000001"
        k_off = self.keys(root, simple_plan([st]))[("tests", part)]["key"]
        for state in (narrow.state(False, "", None),
                      narrow.state(True, "f004e6c36", term),
                      narrow.state(True, "aaaaaaaaa", term),
                      {"on": True, "map": "bbbbbbbbb"}):
            k = self.keys(root, simple_plan([dict(st, select={"narrow": state})]))[("tests", part)]["key"]
            self.assertEqual(k_off, k, state)

    def _manifests(self, root, ws="0.90.3", own="0.90.3", serde="1.0.210", serde_req="1.0"):
        """A workspace manifest, a lock and a crate manifest with an inter-crate
        pin: `ws` the workspace version, `own` the members' lock versions and
        pins, `serde` a registry crate's locked version."""
        files = {
            "Cargo.toml": ('[workspace]\nmembers = ["crates/*"]\nresolver = "2"\n\n'
                           '[workspace.package]\nversion = "%s"\nedition = "2021"\n\n'
                           '[workspace.dependencies]\nserde = "%s"\n'
                           'meclaw-core = { path = "crates/meclaw-core", version = "%s" }\n'
                           % (ws, serde_req, own)),
            "Cargo.lock": ('# generated\nversion = 3\n\n'
                           '[[package]]\nname = "meclaw-cells"\nversion = "%s"\n'
                           'dependencies = ["meclaw-core", "meclaw-testing"]\n\n'
                           '[[package]]\nname = "meclaw-core"\nversion = "%s"\n'
                           'dependencies = ["serde"]\n\n'
                           '[[package]]\nname = "serde"\nversion = "%s"\n'
                           'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
                           'checksum = "%s"\n' % (own, own, serde, "0" * 64)),
            "crates/meclaw-cells/Cargo.toml": (
                '[package]\nname = "meclaw-cells"\nversion.workspace = true\n'
                'edition = "2021"\n\n[dependencies]\n'
                'meclaw-core = { path = "../meclaw-core", version = "%s" }\n'
                'serde = { workspace = true }\n\n[dev-dependencies]\n'
                'meclaw-testing = { path = "../meclaw-testing", version = "%s" }\n' % (own, own)),
        }
        for rel, text in files.items():
            pathlib.Path(root, rel).write_text(text, encoding="utf-8")

    def _part_key(self, root, part):
        st = tests_station([part])
        st["nextest"] = {"profile": "default", "filter": "binary_id(=%s)" % part}
        return self.keys(root, simple_plan([st]))[("tests", part)]["key"]

    def test_a_version_line_moves_no_key(self):
        """d82 huelle (GH #1685): manifests enter a part's key version-line
        neutral, by the rule the narrowing has (`narrow._strip_versions`, V2-A3):
        the merge point's cut writes the workspace version, the members'
        versions in Cargo.lock and the inter-crate pins -- no part's key moves.
        A release run after a green merge gate takes its parts from the cache."""
        root = fixture_tree(self)
        part = "meclaw-cells::gh5_reads_doc"
        self._manifests(root)
        _git(root, "commit", "-qam", "manifests")
        before = self._part_key(root, part)
        self._manifests(root, ws="0.91.0", own="0.91.0")
        self.assertEqual(before, self._part_key(root, part))
        _git(root, "commit", "-qam", "cut 0.91.0")
        self.assertEqual(before, self._part_key(root, part))
        self._manifests(root, ws="0.91.0", own="0.90.3")
        self.assertEqual(before, self._part_key(root, part))

    def test_a_foreign_crate_bump_moves_the_key(self):
        """d82 huelle (GH #1685): only the bump's own values are neutral -- a
        registry crate locked at another version, or a requirement on it that
        moved, changes what the part builds against and moves its key."""
        root = fixture_tree(self)
        part = "meclaw-cells::gh5_reads_doc"
        self._manifests(root)
        _git(root, "commit", "-qam", "manifests")
        before = self._part_key(root, part)
        self._manifests(root, serde="1.0.211")
        locked = self._part_key(root, part)
        self.assertNotEqual(before, locked)
        self._manifests(root, serde_req="1.1")
        self.assertNotEqual(before, self._part_key(root, part))
        self._manifests(root, ws="0.91.0", own="0.91.0", serde="1.0.211")
        self.assertEqual(locked, self._part_key(root, part))

    def test_a_tree_station_reads_the_merge_points_writes_neutral(self):
        """d82 huelle mergeplan (GH #1685): a station keying the whole tree that
        checks no version reads the merge point's writes neutral
        (`cache.NEUTRAL_TREE`, `narrow.merge_point_neutral`) -- a raised
        template version, its pins and the CHANGELOG line move no key of it.
        The catalogue checks exactly those versions and keeps the raw tree; a
        hand line moves every key."""
        root = fixture_tree(self)
        plan = simple_plan([plain_station("claims", ["python3", "scripts/check_claims.py"]),
                            plain_station("catalogue", ["python3", "scripts/check_catalogue.py"])])

        def write(voice, line="the cell"):
            for rel, text in {
                    "templates/voice/template.json": json.dumps(
                        {"name": "voice", "version": voice}, indent=2) + "\n",
                    "docs/voice.md": "# `voice@%s`\n\n%s\n" % (voice, line)}.items():
                path = pathlib.Path(root) / rel
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text, encoding="utf-8")
            _git(root, "add", "-A")
            _git(root, "commit", "-qm", "voice %s" % voice)
            return {k[0]: v["key"] for k, v in self.keys(root, plan).items()}

        self.assertIn("claims", cache.NEUTRAL_TREE)
        self.assertNotIn("catalogue", cache.NEUTRAL_TREE)
        before = write("2.10.1")
        after = write("2.10.2")
        self.assertEqual(before["claims"], after["claims"])
        self.assertNotEqual(before["catalogue"], after["catalogue"])
        hand = write("2.10.2", line="another cell")
        self.assertNotEqual(after["claims"], hand["claims"])

    def test_a_narrowed_green_serves_an_equal_part(self):
        """d82 huelle (GH #1685), replaces V12 (welle-tb S1 part B, GH #1159,
        `test_narrowed_merge_cache_key_differs_from_unnarrowed`): V12 kept a
        narrowed and an unnarrowed merge apart by the narrowing state, because
        the key held the station filter and a narrowed result was GREEN only for
        what that filter ran. Now each part keys its own filter: a part is run
        either whole or under exactly its module cut, and only that is in the
        key. So a narrowed strand's GREEN of a part it ran whole serves the
        unnarrowed merge's request of that part, while its GREEN of a cut part
        never serves a whole request of it (C-A stays, per part)."""
        root = fixture_tree(self)
        part, other = "meclaw-cells::gh5_reads_doc", "meclaw-other::other_t"
        term = "stage:strand narrowed parent=0123456789 strand-run=tr-000000000001"
        strand = tests_station([part, other])
        strand["nextest"] = {"profile": "default",
                             "filter": "binary_id(=%s) + (binary_id(=%s) & test(/^m::/))" % (part, other)}
        strand["select"] = {"narrow": narrow.state(True, "f004e6c36", term)}
        merge = tests_station([part, other])
        merge["nextest"] = {"profile": "default", "filter": "all()"}
        merge["select"] = {"narrow": narrow.state(False, "", None)}
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        db = store.open(pathlib.Path(tmp.name) / "pipeline.db")
        self.addCleanup(db.close)
        cache.record(db, "run-000000000001", "lane-a", self.keys(root, simple_plan([strand])),
                     [{"station": "tests", "part": part, "verdict": "GREEN"},
                      {"station": "tests", "part": other, "verdict": "GREEN"}])
        now = datetime.datetime.now(datetime.timezone.utc)
        hit = cache.lookup(db, self.keys(root, simple_plan([merge], mode="merge")), "meclaw",
                           "merge", "lane-b", now)
        self.assertEqual([h["part"] for h in hit], [part])

    def _write(self, root, files):
        for rel, text in files.items():
            path = pathlib.Path(root, rel)
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")

    def _entry(self, root, part, parts=None):
        st = tests_station(parts or [part])
        st["nextest"] = {"profile": "default", "filter": "binary_id(=%s)" % part}
        return self.keys(root, simple_plan([st])).get(("tests", part))

    def test_a_path_word_in_a_comment_is_no_input(self):
        """d82 huelle (GH #1685): a path word in a comment of a crate source or a
        test file -- line, doc, block, nested block -- is no input of a part's
        hull; a path word in code stays one, also in a string that holds `//`.
        Before, a doc comment naming the template folder pulled it into 258 of
        262 parts (anker/leser-treffer.md, Breitmacher L)."""
        root = fixture_tree(self)
        part = "meclaw-cells::gh5_reads_doc"
        self._write(root, {
            "crates/meclaw-cells/src/recall.rs": (
                "//! Reads docs/other.md and templates/display/template.json.\n"
                "/// See templates/display/csp.json\n"
                "pub fn recall() -> &'static str {\n"
                "    /* outer /* nested docs/other.md */ still templates/README.md */\n"
                "    let _c = '\"'; // a char quote, then docs/other.md\n"
                "    \"http://host/templates/memory-hive/template.json\"\n"
                "}\n"),
            "crates/meclaw-cells/tests/gh5_reads_doc.rs": (
                "// docs/other.md is no input of this test\n"
                "#[test]\nfn doc() {\n    let _t = \"../../docs/guide.md\";\n"
                "    let _b = \"target/debug/meclaw\";\n}\n"),
        })
        _git(root, "add", "-A")
        _git(root, "commit", "-qm", "comments")
        entry = self._entry(root, part)
        inputs = set(entry["inputs"])
        for unit in ("file:docs/other.md", "file:templates/display/template.json",
                     "file:templates/README.md", "dir:templates", "dir:templates/display"):
            self.assertNotIn(unit, inputs)
        self.assertIn("file:templates/memory-hive/template.json", inputs)
        self.assertIn("file:docs/guide.md", inputs)
        before = entry["key"]
        self._write(root, {"docs/other.md": "# Other, changed\n",
                           "templates/display/template.json": '{"name": "display2"}\n',
                           "templates/README.md": "# Templates, changed\n"})
        self.assertEqual(before, self._entry(root, part)["key"])
        self._write(root, {"templates/memory-hive/template.json": '{"name": "mh2"}\n'})
        self.assertNotEqual(before, self._entry(root, part)["key"])

    def _git_reader(self, root):
        """A flat test and a harness member that start `git`; a third file
        names `git` only in a comment."""
        self._write(root, {
            "crates/meclaw-cells/tests/gh7_reads_git.rs": (
                "#[test]\nfn tree() {\n    let _o = std::process::Command::new(\"git\")\n"
                "        .args([\"ls-files\"]).output();\n}\n"),
            "crates/meclaw-cells/tests/road/main.rs": "mod gh8_walks;\n",
            "crates/meclaw-cells/tests/road/gh8_walks.rs": (
                "#[test]\nfn walk() {\n    let _o = Command::new(\n        \"git\").output();\n}\n"),
            "crates/meclaw-other/tests/quiet_t.rs": (
                "// Command::new(\"git\") would read the tree; this test does not\n"
                "#[test]\nfn t() {}\n"),
        })
        _git(root, "add", "-A")
        _git(root, "commit", "-qm", "git readers")

    def test_a_tree_reader_is_never_cached(self):
        """d82 huelle (GH #1685): a part one of whose test files is on the list
        of tree readers (`cache.READERS["tree"]`) gets no key -- never CACHED,
        never stored, like a NEVER station; a flat test and a whole harness
        binary alike. Every other part of the same station keeps its key."""
        root = fixture_tree(self)
        self._git_reader(root)
        flat, harness = "meclaw-cells::gh7_reads_git", "meclaw-cells::road"
        plain = "meclaw-cells::gh5_reads_doc"
        listed = frozenset({"crates/meclaw-cells/tests/gh7_reads_git.rs",
                            "crates/meclaw-cells/tests/road/gh8_walks.rs"})
        parts = [flat, harness, plain]
        self.assertIsNotNone(self._entry(root, flat, parts))     # off the list: keyed
        with mock.patch.dict(cache.READERS, {"tree": listed}):
            st = tests_station(parts)
            st["nextest"] = {"profile": "default", "filter": "all()"}
            keys = self.keys(root, simple_plan([st]))
            self.assertNotIn(("tests", flat), keys)
            self.assertNotIn(("tests", harness), keys)
            self.assertIn(("tests", plain), keys)
            tmp = tempfile.TemporaryDirectory()
            self.addCleanup(tmp.cleanup)
            db = store.open(pathlib.Path(tmp.name) / "pipeline.db")
            self.addCleanup(db.close)
            cache.record(db, "run-000000000001", "lane-a", keys,
                         [{"station": "tests", "part": p, "verdict": "GREEN"} for p in parts])
            now = datetime.datetime.now(datetime.timezone.utc)
            hit = cache.lookup(db, self.keys(root, simple_plan([st])), "meclaw", "strand",
                               "lane-a", now)
        self.assertEqual([h["part"] for h in hit], [plain])

    def test_a_git_reader_off_the_list_is_red(self):
        """d82 huelle (GH #1685): the check of the list (`cache.reader_gaps`,
        CLI `check-readers`): a test file under crates/*/tests/ that starts
        `git` and is not on the list is red, so is a listed file the tree no
        longer has or that starts no `git`; `git` in a comment starts
        nothing. The list of the real tree passes."""
        root = fixture_tree(self)
        self._git_reader(root)
        flat = "crates/meclaw-cells/tests/gh7_reads_git.rs"
        member = "crates/meclaw-cells/tests/road/gh8_walks.rs"
        with mock.patch.dict(cache.READERS, {"tree": frozenset(), "version": frozenset()}):
            self.assertEqual([(k, p) for k, p, _ in cache.reader_gaps(root)],
                             [("tree", flat), ("tree", member)])
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(cache.main(["check-readers", "--root", root]), 1)
            self.assertIn(flat, out.getvalue())
        with mock.patch.dict(cache.READERS, {"tree": frozenset({flat, member}),
                                             "version": frozenset()}):
            self.assertEqual(cache.reader_gaps(root), [])
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(cache.main(["check-readers", "--root", root]), 0)
        gone = "crates/meclaw-cells/tests/gone.rs"
        quiet = "crates/meclaw-other/tests/quiet_t.rs"
        with mock.patch.dict(cache.READERS, {"tree": frozenset({flat, member, gone, quiet}),
                                             "version": frozenset()}):
            self.assertEqual(sorted(p for _, p, _ in cache.reader_gaps(root)), [gone, quiet])
        self.assertEqual(cache.reader_gaps(str(SCRIPTS.parent)), [])

    def test_a_version_reader_runs_in_every_release(self):
        """d82 huelle (GH #1685): a part one of whose test files reads the
        version (`cache.READERS["version"]`: `CARGO_PKG_VERSION` or a Cargo
        manifest in its code) gets no key in a release -- the manifests enter a
        part's key version-line neutral, so a GREEN from before the cut would
        answer a test that checks the version. In every other mode it keeps its
        key; a fresh GREEN of the same lane is no hit for it in a release, while
        the other parts of the station are. `check-readers` holds the list to
        its sign; the real list names the CLI's version test."""
        root = fixture_tree(self)
        reader = "crates/meclaw-cells/tests/gh9_reads_version.rs"
        self._write(root, {
            reader: ("#[test]\nfn v() {\n"
                     "    assert!(!env!(\"CARGO_PKG_VERSION\").is_empty());\n}\n"),
            "crates/meclaw-other/tests/quiet_v.rs": (
                "// env!(\"CARGO_PKG_VERSION\") and Cargo.toml in a comment read nothing\n"
                "#[test]\nfn t() {}\n"),
        })
        _git(root, "add", "-A")
        _git(root, "commit", "-qm", "version reader")
        part, plain = "meclaw-cells::gh9_reads_version", "meclaw-cells::gh5_reads_doc"
        st = tests_station([part, plain])
        st["nextest"] = {"profile": "default", "filter": "all()"}
        with mock.patch.dict(cache.READERS, {"tree": frozenset(),
                                             "version": frozenset({reader})}):
            self.assertEqual(cache.reader_gaps(root), [])
            for mode in ("strand", "merge", "integration"):
                self.assertIn(("tests", part), self.keys(root, simple_plan([st], mode=mode)), mode)
            released = self.keys(root, simple_plan([st], mode="release"))
            self.assertNotIn(("tests", part), released)
            self.assertIn(("tests", plain), released)
            tmp = tempfile.TemporaryDirectory()
            self.addCleanup(tmp.cleanup)
            db = store.open(pathlib.Path(tmp.name) / "pipeline.db")
            self.addCleanup(db.close)
            cache.record(db, "run-000000000005", "lane-a", self.keys(root, simple_plan([st])),
                         [{"station": "tests", "part": p, "verdict": "GREEN"} for p in (part, plain)])
            now = datetime.datetime.now(datetime.timezone.utc)
            hit = cache.lookup(db, released, "meclaw", "release", "lane-a", now)
            self.assertEqual([h["part"] for h in hit], [plain])
        with mock.patch.dict(cache.READERS, {"tree": frozenset(), "version": frozenset()}):
            self.assertEqual([(k, p) for k, p, _ in cache.reader_gaps(root)],
                             [("version", reader)])
        self.assertIn("crates/meclaw/tests/misc/cli.rs", cache.READERS["version"])

    def test_export_tree_kit_is_cachable_on_the_whole_tree_apart_from_the_tree_tests(self):
        """RT1 (OR-RT.rt1.1): the kit half reads the export tree's kit, which the
        export index decides -- keyed like gate-selftest on the whole tree, never
        on a narrower set (`unkeyed_reads` holds every cargo-free station there).
        CACHED on an unchanged tree; its entry is its own, not the tree tests'."""
        self.assertEqual(["tree"], cache.INPUTS["export-tree-kit"])
        self.assertNotIn("export-tree-kit", cache.NEVER)
        root = fixture_tree(self)
        ett = "plans/export-fixtures/export_tree_tests.py"
        plan = simple_plan([plain_station("export-tree-kit", ["python3", ett, "--worktree", "--kit"]),
                            plain_station("export-tree-tests", ["python3", ett, "--worktree"])],
                           mode="release")
        before = self.keys(root, plan)
        kit, tt = before[("export-tree-kit", "")]["key"], before[("export-tree-tests", "")]["key"]
        self.assertNotEqual(kit, tt)
        self.assertEqual(kit, self.keys(root, plan)[("export-tree-kit", "")]["key"])
        pathlib.Path(root, "crates", "zz_probe.rs").parent.mkdir(parents=True, exist_ok=True)
        pathlib.Path(root, "crates", "zz_probe.rs").write_text("// x\n", encoding="utf-8")
        self.assertNotEqual(kit, self.keys(root, plan)[("export-tree-kit", "")]["key"])

    def test_cache_table_is_the_floor_and_decides_cacheability(self):
        root = fixture_tree(self)
        narrow = plain_station("gate-selftest", ["python3", "-m", "unittest"])
        narrow["inputs"] = ["gate_infra"]
        undeclared = plain_station("slow-tests", ["python3", "scripts/slow_tests.py"])
        undeclared["inputs"] = ["glob:**"]
        before = self.keys(root, simple_plan([narrow, undeclared]))
        self.assertNotIn(("slow-tests", ""), before)
        # A file outside `gate_infra` that the selftest reads (the table says
        # `tree`) moves the key although the plan declared less.
        pathlib.Path(root, "scripts/pipeline_helper.py").write_text("X = 1\n", encoding="utf-8")
        after = self.keys(root, simple_plan([narrow, undeclared]))
        self.assertNotEqual(before[("gate-selftest", "")]["key"],
                            after[("gate-selftest", "")]["key"])

    def test_cache_wildcard_label_input(self):
        root = fixture_tree(self)
        # `scenarios:memory`, a cached station: `scenarios:builder` is NEVER
        # cached since GH #1543 and so never judged here.
        st = plain_station("scenarios:memory", ["python3", "x.py"])
        st["inputs"] = ["template:*"]
        st["reason"] = ["template:builder: templates/builder/template.json"]
        self.assertEqual(cache.uncovered_triggers(simple_plan([st]), root,
                                                  fixture_metadata(root)), [])
        st["inputs"] = ["template:display"]
        self.assertEqual(cache.uncovered_triggers(simple_plan([st]), root,
                                                  fixture_metadata(root)),
                         [("scenarios:memory", "template:builder: templates/builder/template.json")])


class DepInfoCli(unittest.TestCase):

    def test_check_dep_info_cli_exit_codes(self):
        root = fixture_tree(self)
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        home = os.path.join(tmp.name, "home")
        meta_file = os.path.join(tmp.name, "metadata.json")
        with open(meta_file, "w", encoding="utf-8") as fh:
            json.dump(fixture_metadata(root, home), fh)
        deps = pathlib.Path(root) / "target" / "debug" / "deps"
        deps.mkdir(parents=True)
        for d in (FIX / "deps").iterdir():
            text = d.read_text(encoding="utf-8").replace("@ROOT@", root).replace("@HOME@", home)
            (deps / d.name).write_text(text, encoding="utf-8")
        argv = [sys.executable, "-m", "scripts.pipeline.cache", "check-dep-info",
                "--target", os.path.join(root, "target"), "--root", root,
                "--metadata", meta_file, "--home", home]
        cwd = str(SCRIPTS.parent)
        ok = subprocess.run(argv, cwd=cwd, capture_output=True, text=True)
        self.assertEqual(ok.returncode, 0, ok.stderr)
        self.assertEqual(ok.stdout, "")
        (deps / "gh3_llm-1a2b3c4d5e6f7081.d").write_text(
            "%s/target/debug/deps/gh3_llm-1a2b3c4d5e6f7081: %s/docs/other.md\n" % (root, root),
            encoding="utf-8")
        bad = subprocess.run(argv, cwd=cwd, capture_output=True, text=True)
        self.assertEqual(bad.returncode, 1, bad.stderr)
        self.assertEqual(bad.stdout, "meclaw-cells::gh3_llm\tdocs/other.md\n")


class CacheStore(unittest.TestCase):

    def setUp(self):
        # W0a's store.open takes a path (WAL file), never ":memory:".
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.db = store.open(pathlib.Path(tmp.name) / "pipeline.db")
        self.addCleanup(self.db.close)

    def keys(self):
        return {("tests", "a::x"): {"key": "k-tests-x", "inputs": ["artefact:binary:a::x"],
                                     "repo": "meclaw"},
                ("tests", "a::y"): {"key": "k-tests-y", "inputs": [], "repo": "meclaw"},
                ("clippy", ""): {"key": "k-clippy", "inputs": ["rust_src"], "repo": "meclaw"},
                ("fmt", ""): {"key": "k-fmt", "inputs": [], "repo": "meclaw"},
                ("deny", ""): {"key": "k-deny", "inputs": [], "repo": "meclaw"},
                ("export-audit", ""): {"key": "k-audit", "inputs": [], "repo": "meclaw"},
                ("precheck", ""): {"key": "k-pre", "inputs": [], "repo": "meclaw"}}

    def test_cache_never_stores_red(self):
        keys = self.keys()
        cache.record(self.db, "run-000000000001", "lane-a", keys, [
            {"station": "tests", "part": "a::x", "verdict": "GREEN"},
            {"station": "tests", "part": "a::y", "verdict": "RED"},
            {"station": "clippy", "part": "", "verdict": "FLAKY"},
            {"station": "fmt", "part": "", "verdict": "SKIP"},
            {"station": "deny", "part": "", "verdict": "ABORTED"},
            {"station": "export-audit", "part": "", "verdict": "GREEN"},
            {"station": "precheck", "part": "", "verdict": "GREEN"},
            {"station": "unknown", "part": "", "verdict": "GREEN"},
        ])
        rows = self.db.execute("SELECT station, part, verdict, run, runner FROM cache "
                               "ORDER BY station, part").fetchall()
        # FLAKY is a finding (VG TV-F1): only GREEN is ever cached.
        self.assertEqual([tuple(r) for r in rows], [
            ("tests", "a::x", "GREEN", "run-000000000001", "lane-a")])
        known = cache.lookup(self.db, keys, "meclaw", "strand", "lane-b",
                             store.now())
        self.assertEqual(sorted((k["station"], k["part"], k["key"], k["from_run"])
                                for k in known),
                         [("tests", "a::x", "k-tests-x", "run-000000000001")])

    def test_release_cache_only_same_lane_24h(self):
        keys = self.keys()
        now = datetime.datetime(2026, 10, 8, 12, 0, 0, tzinfo=datetime.timezone.utc)

        def put(key, runner, hours_ago, station="tests", part="a::x", repo="meclaw"):
            at = (now - datetime.timedelta(hours=hours_ago)).strftime("%Y-%m-%dT%H:%M:%SZ")
            self.db.execute(
                "INSERT OR REPLACE INTO cache VALUES (?, ?, ?, 'GREEN', ?, ?, ?, ?)",
                (key, station, part, "run-%s" % runner, runner, at,
                 json.dumps({"repo": repo, "inputs": []})))

        put("k-tests-x", "lane-b", 2)                       # other lane, fresh
        put("k-tests-y", "lane-a", 25, part="a::y")         # same lane, too old for R
        put("k-clippy", "lane-a", 1, station="clippy", part="")   # same lane, fresh
        put("k-fmt", "lane-a", 24 * 8, station="fmt", part="")   # older than 7 days
        put("k-deny", "lane-a", 1, station="deny", part="", repo="coding")  # other repo

        def found(mode, lane):
            return sorted(k["key"] for k in cache.lookup(self.db, keys, "meclaw", mode,
                                                          lane, now))

        self.assertEqual(found("release", "lane-a"), ["k-clippy"])
        self.assertEqual(found("release", "lane-b"), ["k-tests-x"])
        self.assertEqual(found("strand", "lane-a"), ["k-clippy", "k-tests-x", "k-tests-y"])
        self.assertEqual(found("integration", "lane-c"),
                         ["k-clippy", "k-tests-x", "k-tests-y"])

    def test_the_plan_line_counts_cached_seconds(self):
        """d82 huelle (GH #1685): a stored GREEN part keeps the seconds it ran,
        a hit hands them back, and the plan line names the hits in parts (of
        the parts the plan runs) and in test seconds. An entry stored without
        seconds counts as a part with none."""
        keys = self.keys()
        cache.record(self.db, "run-000000000004", "lane-a", keys, [
            {"station": "tests", "part": "a::x", "verdict": "GREEN", "secs": 41.6},
            {"station": "tests", "part": "a::y", "verdict": "GREEN", "secs": 7},
            {"station": "clippy", "part": "", "verdict": "GREEN", "secs": 90},
        ])
        known = cache.lookup(self.db, keys, "meclaw", "strand", "lane-b", store.now())
        self.assertEqual({k["part"]: k.get("secs") for k in known if k["part"]},
                         {"a::x": 41.6, "a::y": 7})
        doc = {"stations": [{"name": "tests", "parts": ["a::x", "a::y", "a::z"]},
                            {"name": "slow-tests", "parts": ["a::w"], "run": False},
                            {"name": "clippy"}]}
        self.assertEqual(cache.plan_hits(doc, known), "parts=2/3 cached_s=49")
        self.db.execute(
            "INSERT OR REPLACE INTO cache VALUES (?, 'tests', 'a::y', 'GREEN', ?, 'lane-a', ?, ?)",
            ("k-tests-y", "run-000000000003", store.now(),
             json.dumps({"repo": "meclaw", "inputs": []})))
        known = cache.lookup(self.db, keys, "meclaw", "strand", "lane-b", store.now())
        self.assertEqual(cache.plan_hits(doc, known), "parts=2/3 cached_s=42")
        self.assertEqual(cache.plan_hits(doc, []), "parts=0/3 cached_s=0")

    def test_gate_receipt_stations_are_never_cached(self):
        """GH #1543: the export audit proves R11/R12/R14/R17 only with a GREEN
        station of this release gate; a CACHED one is no proof. Every
        gate-receipt station is NEVER: no row is recorded, and a fresh GREEN
        row of the same lane is no hit in any mode."""
        stations = set(cache.GATE_RECEIPT_STATIONS)
        self.assertEqual(stations, {"corpus", "scenarios:builder", "recall-harness",
                                    "roadmap-anchors"})
        self.assertEqual(sorted(stations - cache.NEVER), [])
        keys = {(s, ""): {"key": "k-" + s, "inputs": [], "repo": "meclaw"} for s in stations}
        cache.record(self.db, "run-000000000002", "lane-a", keys,
                     [{"station": s, "part": "", "verdict": "GREEN"} for s in stations])
        self.assertEqual(self.db.execute("SELECT COUNT(*) FROM cache").fetchone()[0], 0)
        now = datetime.datetime(2026, 11, 15, 6, 0, 0, tzinfo=datetime.timezone.utc)
        for s in stations:
            self.db.execute(
                "INSERT OR REPLACE INTO cache VALUES (?, ?, '', 'GREEN', ?, 'lane-a', ?, ?)",
                ("k-" + s, s, "run-000000000003", "2026-11-15T05:00:00Z",
                 json.dumps({"repo": "meclaw", "inputs": []})))
        for mode in ("release", "integration", "strand"):
            self.assertEqual(cache.lookup(self.db, keys, "meclaw", mode, "lane-a", now), [], mode)

    @private_tree.private("plans/export-fixtures/make_export.py")   # plans/ never travels
    def test_gate_receipt_stations_are_the_export_audits(self):
        """GH #1543: `cache.GATE_RECEIPT_STATIONS` is exactly the station set
        `make_export.GATE_RECEIPT_STATIONS` reads as proof -- a new proof
        station there without a NEVER entry here is red."""
        src = (private_tree.REPO / "plans/export-fixtures/make_export.py").read_text(
            encoding="utf-8")
        node = next(n for n in ast.parse(src).body if isinstance(n, ast.Assign)
                    and any(getattr(t, "id", None) == "GATE_RECEIPT_STATIONS"
                            for t in n.targets))
        self.assertEqual(set(ast.literal_eval(node.value).values()),
                         set(cache.GATE_RECEIPT_STATIONS))


class CacheBrowserDuty(unittest.TestCase):
    """GH #1161/#1167: a station that books an engine runs its proofs with
    MECLAW_REQUIRE_BROWSERS=1 once the lane fingerprint carries the `browsers`
    probe -- an engine that does not start is RED, not SKIP. A green run from
    before (build02: WebKit SKIPped for a missing libGL.so.1) must never answer
    such a run as CACHED."""

    PROBED = dict(FINGERPRINT, browsers={"chromium": "ok", "webkit": "ok"})

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.db = store.open(pathlib.Path(tmp.name) / "pipeline.db")
        self.addCleanup(self.db.close)
        self.root = fixture_tree(self)

    def plan(self):
        st = plain_station("browser:display", ["node", "workshop/tools/display-browser-lab.mjs"])
        st["needs"] = {"browser_chromium": 1, "browser_webkit": 1, "colony": 2, "cpu": 4}
        memory = plain_station("scenarios:memory",
                               ["python3", "workshop/evals/scenarios/run_scenarios.py"])
        return simple_plan([st, memory])

    def keys(self, fingerprint):
        return cache.keys_for_plan(self.plan(), self.root, fingerprint, "lane-a",
                                   metadata=fixture_metadata(self.root))

    def hits(self, keys):
        return [(k["station"], k["part"]) for k in
                cache.lookup(self.db, keys, "meclaw", "strand", "lane-a", store.now())]

    def put_old(self, key, meta):
        self.db.execute("INSERT OR REPLACE INTO cache VALUES (?, ?, ?, 'GREEN', ?, ?, ?, ?)",
                        (key, "browser:display", "", "run-000000000009", "lane-b",
                         store.now(), json.dumps(meta)))

    def test_browser_duty_enters_the_key_of_a_booking_station_only(self):
        pre, duty = self.keys(FINGERPRINT), self.keys(self.PROBED)
        b = ("browser:display", "")
        # Re-check H2 M-N5: without the probe a booking station has no key at all
        self.assertNotIn(b, pre)
        self.assertEqual(duty[b]["browsers"]["required"], "1")
        self.assertEqual(duty[b]["browsers"]["probe"], {"chromium": "ok", "webkit": "ok"})
        # a station that books no engine keeps its key: no cache-wide drop
        m = ("scenarios:memory", "")
        self.assertNotIn("browsers", duty[m])
        self.assertEqual(pre[m]["key"], duty[m]["key"])
        # another probe answer is another key
        gl = self.keys(dict(FINGERPRINT, browsers={"chromium": "ok",
                                                   "webkit": "libraries not found: libGL.so.1"}))
        self.assertNotEqual(gl[b]["key"], duty[b]["key"])

    def test_old_entry_without_the_duty_never_hits(self):
        keys = self.keys(self.PROBED)
        b = ("browser:display", "")
        # an entry from before the duty field, stored under the very key (fail-closed)
        self.put_old(keys[b]["key"], {"repo": "meclaw", "inputs": []})
        self.assertEqual(self.hits(keys), [])

    def test_duty_0_entry_never_serves_duty_1(self):
        b = ("browser:display", "")
        pre = self.keys(FINGERPRINT)
        cache.record(self.db, "run-000000000001", "lane-b", pre,
                     [{"station": "browser:display", "part": "", "verdict": "GREEN"}])
        # Re-check H2 M-N5: an unprobed run stores nothing for a booking station
        self.assertEqual(self.hits(pre), [])
        self.assertEqual(self.db.execute(
            "SELECT COUNT(*) FROM cache WHERE station = 'browser:display'").fetchone()[0], 0)
        duty = self.keys(self.PROBED)
        self.assertEqual(self.hits(duty), [])
        # and a row under the duty-1 key that says duty 0 does not hit either
        self.put_old(duty[b]["key"], {"repo": "meclaw", "inputs": [],
                                      "browsers": dict(duty[b]["browsers"], required="0")})
        self.assertEqual(self.hits(duty), [])

    def test_same_duty_is_cached_as_before(self):
        duty = self.keys(self.PROBED)
        cache.record(self.db, "run-000000000002", "lane-b", duty,
                     [{"station": "browser:display", "part": "", "verdict": "GREEN"},
                      {"station": "scenarios:memory", "part": "", "verdict": "GREEN"}])
        self.assertEqual(sorted(self.hits(self.keys(dict(self.PROBED)))),
                         [("browser:display", ""), ("scenarios:memory", "")])

    def test_a_change_the_browser_proofs_read_is_no_cached_hit(self):
        # OR-TB.S7.11 (S1b re-check): the browser proofs serve `templates/web/**`
        # and source `workshop/tools/wkenv.sh` -- both are inputs of the key.
        for rel in ("templates/web/x.html", "workshop/tools/wkenv.sh"):
            with self.subTest(rel=rel):
                before = self.keys(self.PROBED)
                cache.record(self.db, "run-000000000004", "lane-b", before,
                             [{"station": "browser:display", "part": "", "verdict": "GREEN"}])
                self.assertIn(("browser:display", ""), self.hits(before))
                path = pathlib.Path(self.root) / rel
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("changed %s\n" % rel, encoding="utf-8")
                _git(self.root, "add", "-A")
                _git(self.root, "commit", "-q", "-m", rel)
                self.assertNotIn(("browser:display", ""), self.hits(self.keys(self.PROBED)))

    def test_probe_change_during_the_run_records_no_browser_entry(self):
        from scripts.pipeline import gate
        duty = self.keys(self.PROBED)
        evs = [{"event": "station_ended", "data": {"station": s, "verdict": "GREEN"}}
               for s in ("browser:display", "scenarios:memory")]
        after = dict(self.PROBED, browsers={"chromium": "ok", "webkit": "no bundle"})
        gate._record(self.db, "run-000000000003", "lane-a", duty, self.PROBED, after, evs)
        self.assertEqual(self.hits(duty), [("scenarios:memory", "")])


class CacheBrowserDutyParts(CacheBrowserDuty):
    """Re-check tb-s7 H2 M-N4 / M-N5 at the station the plan really builds:
    `browser:display` is a nextest station with parts (`plan.NEXTEST`), its
    argv from `gate_plan.browser_cmds`, so its keys are PART keys, one per
    test binary. The duty must be in every part key and every part entry."""

    PARTS = ("meclaw-cells::710_the_sheet_holds_in_both_engines_browser",
             "meclaw-cells::gh3_llm")

    def plan(self):
        from scripts.pipeline import plan as plan_mod
        sys.path.insert(0, str(HERE.parent))
        try:
            import gate_plan
        finally:
            sys.path.remove(str(HERE.parent))
        name = "browser:display"
        st = {"name": name, "scope": "sheet+colony", "cargo": False, "run": True,
              "cmds": [{"argv": a, "cwd": ""} for a in gate_plan.browser_cmds(True)],
              "inputs": list(cache.INPUTS[name]), "env": "none",
              "needs": dict(plan_mod.NEEDS[name]), "parts": list(self.PARTS),
              "nextest": {"profile": plan_mod.NEXTEST[name], "filter": "binary(/x/)"}}
        return simple_plan([st])

    def part_keys(self, fingerprint):
        return {k: v for k, v in self.keys(fingerprint).items() if k[0] == "browser:display"}

    def put_part(self, key, part, meta):
        self.db.execute("INSERT OR REPLACE INTO cache VALUES (?, ?, ?, 'GREEN', ?, ?, ?, ?)",
                        (key, "browser:display", part, "run-000000000009", "lane-b",
                         store.now(), json.dumps(meta)))

    def test_every_part_key_carries_the_duty(self):
        duty = self.part_keys(self.PROBED)
        self.assertEqual(set(duty), {("browser:display", p) for p in self.PARTS})
        gl = self.part_keys(dict(FINGERPRINT, browsers={
            "chromium": "ok", "webkit": "libraries not found: libGL.so.1"}))
        for k, v in duty.items():
            self.assertEqual(v["browsers"], {"required": "1",
                                             "probe": {"chromium": "ok", "webkit": "ok"}})
            # the duty is in the part's hash: another probe, another key
            self.assertNotEqual(v["key"], gl[k]["key"], k)

    def test_old_part_entry_without_the_duty_never_hits(self):
        duty = self.part_keys(self.PROBED)
        for (st, part), v in duty.items():
            self.put_part(v["key"], part, {"repo": "meclaw", "inputs": []})
        self.assertEqual(self.hits(duty), [])

    def test_same_duty_parts_are_cached(self):
        duty = self.part_keys(self.PROBED)
        cache.record(self.db, "run-000000000002", "lane-b", duty,
                     [{"station": "browser:display", "part": p, "verdict": "GREEN"}
                      for p in self.PARTS])
        self.assertEqual(sorted(self.hits(self.part_keys(dict(self.PROBED)))),
                         sorted(("browser:display", p) for p in self.PARTS))

    def test_without_the_probe_no_part_has_a_key(self):
        # M-N5: lane runs key with `fingerprint_expected`; one stored before the
        # probe existed has no `browsers` -- such a run neither serves nor stores.
        self.assertEqual(self.part_keys(FINGERPRINT), {})
        for bad in ("libGL", None, ["ok"]):
            with self.subTest(browsers=bad):
                self.assertEqual(self.part_keys(dict(FINGERPRINT, browsers=bad)), {})

    # The whole-station cases of the parent run against the part plan too.
    def test_a_change_the_browser_proofs_read_is_no_cached_hit(self):
        for rel in ("templates/web/x.html", "workshop/tools/wkenv.sh"):
            with self.subTest(rel=rel):
                before = self.part_keys(self.PROBED)
                cache.record(self.db, "run-000000000004", "lane-b", before,
                             [{"station": "browser:display", "part": p, "verdict": "GREEN"}
                              for p in self.PARTS])
                self.assertTrue(self.hits(before))
                path = pathlib.Path(self.root) / rel
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("changed %s\n" % rel, encoding="utf-8")
                _git(self.root, "add", "-A")
                _git(self.root, "commit", "-q", "-m", rel)
                self.assertEqual(self.hits(self.part_keys(self.PROBED)), [])

    def test_browser_duty_enters_the_key_of_a_booking_station_only(self):
        self.assertEqual(self.part_keys(FINGERPRINT), {})
        self.assertTrue(self.part_keys(self.PROBED))

    def test_old_entry_without_the_duty_never_hits(self):
        self.test_old_part_entry_without_the_duty_never_hits()

    def test_duty_0_entry_never_serves_duty_1(self):
        duty = self.part_keys(self.PROBED)
        for (st, part), v in duty.items():
            self.put_part(v["key"], part, {"repo": "meclaw", "inputs": [],
                                           "browsers": dict(v["browsers"], required="0")})
        self.assertEqual(self.hits(duty), [])

    def test_same_duty_is_cached_as_before(self):
        self.test_same_duty_parts_are_cached()

    def test_probe_change_during_the_run_records_no_browser_entry(self):
        from scripts.pipeline import gate
        duty = self.part_keys(self.PROBED)
        evs = [{"event": "test_result", "data": {"station": "browser:display", "part": p,
                                                  "verdict": "GREEN"}} for p in self.PARTS]
        after = dict(self.PROBED, browsers={"chromium": "ok", "webkit": "no bundle"})
        gate._record(self.db, "run-000000000003", "lane-a", duty, self.PROBED, after, evs)
        self.assertEqual(self.hits(duty), [])


class TreeIndex(unittest.TestCase):

    def test_tree_index_overlays_dirty_untracked_and_deleted(self):
        root = fixture_tree(self)
        clean = cache.tree_index(root)
        self.assertIn("docs/guide.md", clean)
        self.assertEqual(len(clean["docs/guide.md"]), 40)
        pathlib.Path(root, "docs/guide.md").write_text("changed\n", encoding="utf-8")
        pathlib.Path(root, "docs/new.md").write_text("new\n", encoding="utf-8")
        os.remove(os.path.join(root, "docs/other.md"))
        pathlib.Path(root, "target").mkdir()
        pathlib.Path(root, "target/ignored.bin").write_bytes(b"x")
        dirty = cache.tree_index(root)
        self.assertNotEqual(clean["docs/guide.md"], dirty["docs/guide.md"])
        self.assertIn("docs/new.md", dirty)
        self.assertNotIn("docs/other.md", dirty)
        self.assertNotIn("target/ignored.bin", dirty)


def setUpModule():
    store_isolation.isolate()
    _TOOLCHAIN["root"] = tempfile.TemporaryDirectory()


def tearDownModule():
    _TOOLCHAIN.pop("root").cleanup()
    store_isolation.restore()


if __name__ == "__main__":
    unittest.main()
