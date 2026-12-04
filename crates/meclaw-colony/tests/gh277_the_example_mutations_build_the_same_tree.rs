//! GH #277 — the five shipped example mutations build one tree, and the same
//! one twice.
//!
//! WHAT THIS FILE IS
//! =================
//! Acceptance 7 of the composition-reference spec asks for a
//! fixture that instantiates the shipped composites and measures the result.
//! No such fixture existed: the "six mutations, 13 templates, 39 edges" of the
//! spec is a design sketch, not a file — no test, no script in the tree carried
//! those numbers. What DOES exist is the five shipped example declarations,
//! whose `"template":` references sum to exactly twelve (`access` joined
//! with GH #1061; they summed to
//! thirteen until GH #298, ruling Q11, took the `memory-drain` node out of two
//! of them):
//!
//! | file                              | `add_nodes` templates |
//! |-----------------------------------|-----------------------|
//! | `examples/hard-shell/grow.json`   | 2                     |
//! | `examples/never-forgets/grow.json`| 3                     |
//! | `examples/meclaw-os/grow.json`    | 5                     |
//! | `examples/meclaw-os/grow-cogny.json`   | 1                |
//! | `examples/meclaw-os/grow-argus.json` | 1                |
//!
//! This file applies those five, verbatim, to ONE colony — each into a scope of
//! its own so the names do not collide — and writes down what the run really
//! produces. Every number below is a MEASURED constant: it was read off the
//! first green run and pinned, never guessed from the spec. A number that moves
//! is a change in the shipped templates or in the substrate, and it has to be
//! looked at.
//!
//! WHY THE CELLS ARE INERT
//! =======================
//! The claim under test is structural — which rows the registry gains, which
//! provenance chain each carries, how many edges the graph holds — not what any
//! cell does with a message. The real cell types (`code`, `store`, `llm`,
//! `timer`, `proxy`, …) live in `meclaw-cells`, which depends on THIS crate, so
//! a test here cannot have them. It registers one lazy no-op factory per
//! cell type the tree names instead: every cell is born `Dormant`, no task ever
//! runs, and nothing in the run depends on cell behaviour. The behavioural half
//! of the same examples is pinned where the real factories live —
//! `crates/meclaw-cells/tests/meclaw_os_example.rs` and
//! `never_forgets_example.rs`.
//!
//! `ref` is deliberately NOT given a factory: it is a template-time type,
//! resolved during staging, and a `ref` cell must never reach the registry.
//! Neither is `hive` — a hive is a scope marker, not an actor.

use meclaw_colony::{
    CellFactory, CellFactoryRegistry, ColonyMsg, MutationOutcome, RespawnFn, SpawnedCellKind,
    WakeFn, bootstrap_from_filesystem,
};
use meclaw_core::serde_json::{Value, json};
use meclaw_core::{JsonValue, Message, Path, Uuid};
use meclaw_testing::ColonyHandle;
use std::collections::BTreeSet;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};

// ──────────────────────────────────────────────────────────────────────────────
// the inert factory
// ──────────────────────────────────────────────────────────────────────────────

/// A lazy factory that accepts every params block and never runs anything.
///
/// `is_lazy() == true` makes both the bootstrap path and the mutation path
/// register the cell as `Dormant`: a mailbox pair and no task. The `WakeFn` and
/// the `RespawnFn` below are reachable only through a delivery or a restart,
/// neither of which this fixture performs; they are written correctly anyway
/// rather than left as `unimplemented!()`, because a panic on either path would
/// take the whole colony task with it (the panic-free hot-path invariant).
struct InertCellFactory;

impl CellFactory for InertCellFactory {
    fn validate_params(&self, _params: &JsonValue) -> Result<(), String> {
        Ok(())
    }

    fn is_lazy(&self) -> bool {
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_cell(
        self: Arc<Self>,
        _path: Path,
        _params: JsonValue,
        _outputs_tx: mpsc::Sender<meclaw_core::CellEmission>,
        _cell_dir: std::path::PathBuf,
        _contract: meclaw_colony::ContractView,
        _colony_inbox_tx: mpsc::Sender<ColonyMsg>,
        _idle_timeout: Option<std::time::Duration>,
        _cell_timeout: i64,
        _message_timeout: Option<std::time::Duration>,
        _blob_store: Option<Arc<meclaw_colony::DiskBlobStore>>,
        mailbox_capacity: usize,
    ) -> Result<SpawnedCellKind, String> {
        let capacity = mailbox_capacity.max(1);
        let (sender, receiver) = mpsc::channel::<Message>(capacity);

        let wake: WakeFn = Box::new(|mut rx: mpsc::Receiver<Message>| {
            tokio::spawn(async move { while rx.recv().await.is_some() {} });
            let (stop_tx, _stop_rx) = oneshot::channel::<()>();
            let (_death_ack_tx, death_ack_rx) = oneshot::channel::<()>();
            (stop_tx, death_ack_rx)
        });

        let respawn: RespawnFn = Box::new(move || {
            let (tx, mut rx) = mpsc::channel::<Message>(capacity);
            let (peace_tx, peace_rx) = oneshot::channel::<()>();
            let (_backstop_tx, backstop_rx) = oneshot::channel::<()>();
            let join = tokio::spawn(async move {
                // Held for the task's lifetime: dropping it at task end is what
                // tells the watcher the cell died, exactly like a real factory.
                let _peace_keep = peace_tx;
                while rx.recv().await.is_some() {}
            });
            (tx, join, peace_rx, backstop_rx)
        });

        // Pre-wake placeholder stop wiring, same as every lazy factory: the
        // counterparts are dropped here and the colony overwrites the pair with
        // the live one the `WakeFn` returns.
        let (stop_tx, _stop_rx) = oneshot::channel::<()>();
        let (_death_ack_tx, death_ack_rx) = oneshot::channel::<()>();
        Ok(SpawnedCellKind::Dormant {
            sender,
            receiver,
            wake,
            stop_tx,
            death_ack_rx,
            respawn,
        })
    }
}

// ──────────────────────────────────────────────────────────────────────────────
// the shipped material
// ──────────────────────────────────────────────────────────────────────────────

fn repo(rel: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

/// The five shipped declarations, in the order this fixture applies them, each
/// with the scope it goes into. The three examples get a scope each so their
/// `surface`/`sink`/`talky` names do not collide; the two follow-up
/// declarations of `meclaw-os` extend the scope their base built, which is what
/// they do for a reader too.
const DECLARATIONS: [(&str, &str); 5] = [
    ("examples/hard-shell/grow.json", "/hard-shell"),
    ("examples/never-forgets/grow.json", "/never-forgets"),
    ("examples/meclaw-os/grow.json", "/meclaw-os"),
    ("examples/meclaw-os/grow-cogny.json", "/meclaw-os"),
    ("examples/meclaw-os/grow-argus.json", "/meclaw-os"),
];

/// The three seeds, each copied under the scope its declarations address. A
/// seed carries the cells the declaration wires to but does not create
/// (`hard-shell`'s `probe`, `never-forgets`'s `replay` and `memory/keep`).
const SEEDS: [(&str, &str); 3] = [
    ("examples/hard-shell/seed/main", "hard-shell"),
    ("examples/never-forgets/seed/main", "never-forgets"),
    ("examples/meclaw-os/seed/main", "meclaw-os"),
];

fn read_json(p: &std::path::Path) -> Value {
    let raw = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    meclaw_core::serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn copy_tree(src: &std::path::Path, dst: &std::path::Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_tree(&from, &to);
        } else {
            std::fs::copy(&from, &to).unwrap();
        }
    }
}

/// Every `cell.type` the copied tree names, minus the two that have no factory
/// by design: `hive` (a scope marker, not an actor) and `ref` (a template-time
/// type, resolved during staging — it must never become a runtime cell type).
fn cell_types_in(root: &std::path::Path) -> BTreeSet<String> {
    fn walk(dir: &std::path::Path, out: &mut BTreeSet<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.file_name().and_then(|n| n.to_str()) == Some("config.json")
                && let Ok(raw) = std::fs::read_to_string(&p)
                && let Ok(v) = meclaw_core::serde_json::from_str::<Value>(&raw)
                && let Some(t) = v["cell"]["type"].as_str()
            {
                out.insert(t.to_string());
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(root, &mut out);
    out.remove("hive");
    out.remove("ref");
    out
}

/// The colony root this fixture runs on: the real `templates/` library, the
/// three shipped seeds side by side under one root hive, and the `.env` the
/// READMEs ask for.
fn build_root(root: &std::path::Path) {
    std::fs::copy(
        repo("examples/meclaw-os/seed/colony.json"),
        root.join("colony.json"),
    )
    .expect("colony.json");
    // The root hive draws no edge of its own: every edge of this colony comes
    // out of one of the five declarations.
    std::fs::create_dir_all(root.join("main")).unwrap();
    std::fs::write(
        root.join("main/config.json"),
        r#"{"cell":{"type":"hive"},"params":{"graph":{"edges":[]}}}"#,
    )
    .unwrap();
    for (seed, scope) in SEEDS {
        copy_tree(&repo(seed), &root.join("main").join(scope));
    }
    copy_tree(&repo("templates"), &root.join("templates"));
    std::fs::write(
        root.join(".env"),
        "OPENROUTER_API_KEY=test-key\n\
         MODEL_BRAIN=gpt-4o-mock\n\
         MODEL_CORE=gpt-4o-mock\n\
         MODEL_CORE_FAST=gpt-4o-mock-fast\n\
         MODEL_SURFACE=gpt-4o-mock-surface\n",
    )
    .unwrap();
}

fn factories(root: &std::path::Path) -> Vec<(String, Arc<dyn CellFactory>)> {
    let types = cell_types_in(root);
    assert!(
        types.contains("code") && types.contains("store") && types.contains("llm"),
        "the copied tree named no real cell types — the seed/library copy failed: {types:?}"
    );
    types
        .into_iter()
        .map(|t| (t, Arc::new(InertCellFactory) as Arc<dyn CellFactory>))
        .collect()
}

async fn boot(td: &tempfile::TempDir) -> ColonyHandle {
    let fs = factories(td.path());
    let h = ColonyHandle::new_with_factories_at(td, fs.clone());
    let mut registry = CellFactoryRegistry::new();
    for (name, f) in fs {
        registry.insert(name, f);
    }
    bootstrap_from_filesystem(td.path(), &registry, &h.runtime())
        .await
        .expect("the three seeds must boot");
    let (ack_tx, ack_rx) = oneshot::channel();
    h.inbox_tx
        .send(ColonyMsg::RescanTemplates {
            templates_root: td.path().join("templates"),
            ack: ack_tx,
        })
        .await
        .expect("rescan");
    ack_rx
        .await
        .expect("rescan ack")
        .expect("GH #440: the rescan must not have aborted");
    h
}

/// One shipped declaration, applied verbatim except for its `scope`: the file
/// says `/`, and this colony holds three examples side by side, so it is
/// redirected into the scope that carries its seed. Nothing else is touched.
async fn grow(h: &ColonyHandle, file: &str, scope: &str) -> MutationOutcome {
    let mut payload = read_json(&repo(file));
    payload["scope"] = json!(scope);
    let (ack_tx, ack_rx) = oneshot::channel();
    h.inbox_tx
        .send(ColonyMsg::Mutation {
            payload,
            reply_to: None,
            trace_id: Uuid::now_v7(),
            parent_message_id: Uuid::now_v7(),
            ack: ack_tx,
        })
        .await
        .expect("send mutation");
    ack_rx.await.expect("mutation ack")
}

// ──────────────────────────────────────────────────────────────────────────────
// what one run produces
// ──────────────────────────────────────────────────────────────────────────────

/// One registry row, as the persisted `colony.db` holds it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Row {
    path: String,
    template: Option<String>,
    template_version: Option<String>,
    /// The raw JSON of `registry.template_chain`, or `None` for a cell that was
    /// not born from a template.
    template_chain: Option<String>,
}

/// Everything one application of the five declarations leaves behind.
struct Run {
    rows: Vec<Row>,
    edges: usize,
}

impl Run {
    fn template_born(&self) -> Vec<&Row> {
        self.rows.iter().filter(|r| r.template.is_some()).collect()
    }

    fn distinct_templates(&self) -> BTreeSet<&str> {
        self.rows
            .iter()
            .filter_map(|r| r.template.as_deref())
            .collect()
    }

    fn paths_of(&self, template: &str) -> Vec<&Row> {
        self.rows
            .iter()
            .filter(|r| r.template.as_deref() == Some(template))
            .collect()
    }
}

/// Boot a fresh colony over a fresh temp root, apply all five declarations,
/// shut down cleanly (which flushes the write buffer) and read the persisted
/// result back.
///
/// The `TempDir` is returned alongside so the caller keeps the tree alive.
///
/// NOTE on the direct SQL: this is test-side reading of `colony.db`, not cell
/// code. The database-isolation rule binds cells; a fixture that measures what
/// the substrate persisted has to read what the substrate persisted.
async fn run_the_five() -> (tempfile::TempDir, Run) {
    let td = tempfile::TempDir::new().unwrap();
    build_root(td.path());
    let h = boot(&td).await;

    for (file, scope) in DECLARATIONS {
        let outcome = grow(&h, file, scope).await;
        assert!(
            matches!(outcome, MutationOutcome::Committed { .. }),
            "{file} into {scope} was not committed: {outcome:?}"
        );
    }
    h.shutdown().await;

    let conn = rusqlite::Connection::open_with_flags(
        td.path().join("colony.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .expect("open colony.db read-only");
    let mut stmt = conn
        .prepare(
            "SELECT path, template, template_version, template_chain \
             FROM registry ORDER BY path",
        )
        .unwrap();
    let rows: Vec<Row> = stmt
        .query_map([], |r| {
            Ok(Row {
                path: r.get(0)?,
                template: r.get(1)?,
                template_version: r.get(2)?,
                template_chain: r.get(3)?,
            })
        })
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    let edges: i64 = conn
        .query_row("SELECT count(*) FROM edges", [], |r| r.get(0))
        .unwrap();
    drop(stmt);
    drop(conn);
    (
        td,
        Run {
            rows,
            edges: edges as usize,
        },
    )
}

// ──────────────────────────────────────────────────────────────────────────────
// the measured constants
// ──────────────────────────────────────────────────────────────────────────────
//
// Every number in this block was READ OFF THE RUN, not taken from the spec.
// Acceptance 7 of the composition-reference spec sketched "13 templates and
// 39 edges"; the thirteen WAS a real property of the shipped files until GH #298
// (ruling Q11) removed the `memory-drain` node from two of the five, and it is
// checked against the files themselves below. The rest is what the substrate
// really builds.

/// `"template":` references across the five declarations — the only number here
/// that is a property of the FILES rather than of a run. Asserted against the
/// files in [`the_five_declarations_name_twelve_templates`].
///
/// Moved 13 -> 11 with GH #298 (ruling Q11): `memory-drain` left the live stack
/// and with it `examples/never-forgets/grow.json` and
/// `examples/meclaw-os/grow.json`, one node each.
///
/// Moved 11 -> 12 with GH #1061 (#801): `examples/meclaw-os/grow.json` grows
/// `access`, the broker its two `talky` consumers take their grant from.
const TEMPLATE_REFERENCES_IN_THE_FIVE: usize = 12;

/// Registry rows the five declarations add that carry a provenance stamp.
/// MEASURED, not assumed: read off the first green run (see
/// [`print_the_measurement`]). Ten templates instantiated across three
/// scopes; a hive root is a scope marker and holds no registry row, so this
/// counts the ACTORS the five declarations brought into being.
///
/// Moved 46 -> 42 with GH #298 (ruling Q11): two `memory-drain` instances, two
/// cells each (`drain`, `ledger`). Moved 42 -> 44 with GH #379: `talky@4.1.0`
/// grew the sidecar `splitter`, and two of the five declarations instantiate a
/// `talky`.
///
/// Moved 44 -> 40 with GH #447 (ruling R1): `talky@4.3.0` dropped its
/// `summarizer` ref, and the summarizer is two cells (`prep`, `writer`). Two of
/// the five instantiate a `talky`, so the tree loses four actors. The handover
/// it used to write comes out of the recall bundle now; the template itself
/// still ships, deprecated, and nothing in these five names it any more.
///
/// Moved 40 -> 43 with GH #464: `collector@3.3.0` grew one cell, the
/// `menu-clock` timer that asks a tools hive what this agent's declared tools
/// look like, and three of the instantiated composites carry a collector (two
/// `talky`s and one `cogny`). It left again with GH #553, see below.
///
/// Moved 43 -> 46 with GH #471: three hives grew a `porter`, the one cell that
/// walks a hive's own tables out as a document and takes one back. Two of the
/// five declarations instantiate a `talky`, and every `talky` references a
/// `session-keeper` (**+2**); exactly one grows a `firewall` (**+1**).
/// `affinity` also grew one, and it costs nothing here — none of these five
/// declarations names it.
///
/// Moved 46 -> 47 with GH #450: the one `firewall` grew a `warden`, the cell
/// that holds a parked turn until a person answers.
///
/// Moved 47 -> 44 with GH #553, and this one SHRINKS: `collector@4.0.0` lost
/// its `menu-clock` timer -- the tool menu is asked for on the mutation receipt
/// now -- and three of the instantiated composites carry a collector (two
/// `talky`s and one `cogny`). RE-MEASURED with [`print_the_measurement`].
///
/// Moved 44 -> 46 with GH #783: `talky` grew a `schemas` cell, which declares
/// the sidecar sections that agent asks its own model for, and two of the five
/// declarations instantiate a `talky`.
///
/// Moved 46 -> 64 with GH #889: `talky` and `cogny` reference a `curator`
/// hive (`intake`, `policy`, `writer`, `ledger`, `summarizer`, `clock` -- six
/// cells), and three of the instantiated composites carry one (two `talky`s
/// and one `cogny`), so that is 3 x 6. RE-MEASURED with [`print_the_measurement`].
///
/// Moved 64 -> 68 with GH #892: every `curator` grew a seventh cell, `schemas`,
/// which answers the collector's menu question (3 x 1), and `cogny` grew the
/// talky's sidecar `splitter` (1 x 1). RE-MEASURED with
/// [`print_the_measurement`].
///
/// Moved 68 -> 71 with GH #893: every `curator` grew an eighth cell,
/// `history`, which serves the model's own wall (3 x 1). RE-MEASURED with
/// [`print_the_measurement`].
///
/// Moved 71 -> 74 with GH #895: every `curator` grew a ninth cell, `push`,
/// the recall push (3 x 1). Derived; the strand's cargo round measures it.
///
/// Moved 74 -> 77 with GH #896: every `curator` grew a tenth cell,
/// `handover`, which carries a session's handover block into the next one
/// (3 x 1). RE-MEASURED with [`print_the_measurement`].
///
/// Moved 77 -> 78 with GH #894: `cogny` grew `ask`, the cell that turns the
/// core's `ask_requester` call into its question back (1 x 1). Derived; the
/// strand's cargo round measures it.
///
/// Moved 78 -> 79 with GH #928: `argus` grew `door`, the cell that reads its
/// record out and takes a hint in, and `grow-argus.json` grows one argus
/// (1 x 1). Measured red in the strand's single-test run (79 against 78).
///
/// Moved 79 -> 82 with GH #926: every `curator` grew an eleventh cell,
/// `stats`, which counts its own ledger on `in_stats` (3 x 1). MEASURED.
///
/// Moved 82 -> 85 with GH #949: every `curator` grew a twelfth cell,
/// `reader`, which answers an app's read of its own round (3 x 1). Measured
/// red in the strand's single-test run (85 against 82).
///
/// Moved 85 -> 89 with GH #1061: `examples/meclaw-os/grow.json` grows `access`
/// around the two cells its seed checks in (`store`, `vault`), so the
/// instantiation stamps four (`invoke`, `policy`, `sweep`, `clock`).
/// COMPUTED in the strand (no cargo there); the builder's gate measures it.
///
/// Moved 89 -> 93 with GH #1247: every `talky` grew `route` and `decide`,
/// the route stamp of each turn (2 x 2). Measured red in the strand's run of
/// the gate's filterset (93 against 89).
///
/// Moved 93 -> 95 with GH #1248: every `talky` grew `quick`, the second
/// model cell behind its curator (2 x 1). Measured red in the strand's run
/// (95 against 93).
///
/// Moved 95 -> 99 with GH #1279: every `talky` grew
/// `screen_judge` and `screen_model`, the second stamp's screen form (2 x 2).
/// Measured red in the strand's run (99 against 95).
///
/// Moved 99 -> 103 with #1398: every `talky` grew the quick voice's siblings
/// `quick_spec` and `quick_bridge` (2 x 2). Measured red in the strand's gate
/// (103 against 99).
///
/// Moved 103 -> 109 with GH #1447: every shipped curator grew `lead` and
/// `lead_state`, the switch and its own store. Measured red in the strand's
/// gate (109 against 103).
///
/// Moved 109 -> 107 with GH #1474 (the lead leaves the curator): every
/// `curator` lost `lead` and `lead_state` (3 x -2), every `talky` grew the
/// hive `lead` with its cells `lead` and `state` (2 x 2; the hive root is a
/// scope marker and holds no row). Measured green in the strand's gate
/// (107, gate on 6f36dc1).
///
/// Moved 107 -> 109 with D54g (GH #1506): every `talky` grew `second_judge`,
/// the model that sharpens an unsure route stamp (2 x 1). COMPUTED in the
/// strand from the shipped tree (no run there); the first run measures it.
///
/// Moved 109 -> 112 with d58-3 (GH #1528, the judge of what was only
/// asked): every `curator` grew the cell `relevance` (3 x 1). Measured with
/// `print_the_measurement` on build03 after the rebase onto 0.87.0.
///
/// Moved 112 -> 115 with d54g (GH #1564, the end of the route wait): every
/// `collector` grew the cell `clock` (3 x 1). Measured in the strand's gate
/// on build03.
///
/// Moved 115 -> 113 with d54s (GH #1584, the early answer is gone): every
/// `talky` lost the cell `quick_spec` (2 x 1). Measured in the strand's
/// full run (113 against 115).
/// Moved 113 -> 116 with w3 wandtraeger (GH #1659, the wall travels): every
/// curator gained the cell `porter` (3 x 1: the curators of both `talky`s
/// and of `cogny`). Measured in the strand's run (116 against 113).
///
/// Moved 116 -> 112 with w4 schirmrichter (#1719, the screen judge is gone):
/// every `talky` lost `screen_judge` and `screen_model` (2 x 2). Measured by
/// `print_the_measurement` in the strand (112).
/// Moved 112 -> 110 on the pruef stack with w4 zweitrichter (GH #1718, the
/// second judge is taken out): every `talky` loses `second_judge` (2 x 1).
/// Measured by `print_the_measurement` on the stack (110).
const TEMPLATE_BORN_ROWS: usize = 110;

/// Distinct `registry.template` values across those rows. Fewer than the
/// eleven references above, because three scopes instantiate the same
/// `door`/`terminal`/`talky` — and larger than the six templates the
/// declarations actually NAME, by exactly the five sub-units the composites
/// REFERENCE rather than carry. That difference is the whole point of the wave;
/// [`REFERENCED_SUB_UNITS`] pins it by name.
/// MEASURED, not assumed: read off the first green run.
///
/// Moved 11 -> 10 with GH #298 (ruling Q11): no declaration names
/// `memory-drain` any more, so no registry row claims it.
///
/// Moved 10 -> 9 with GH #447 (ruling R1): `summarizer` left `talky`'s
/// composition, and it was the only route by which a row could claim it.
///
/// Moved 9 -> 10 with GH #889: `curator` arrives through the `talky`s' and the
/// `cogny`'s ref cell.
///
/// Moved 10 -> 11 with GH #1061: `access`, grown by `examples/meclaw-os`.
///
/// Moved 11 -> 12 with GH #1474: `lead` arrives through the `talky`s' ref
/// cell.
const DISTINCT_TEMPLATES: usize = 12;

/// The sub-units that appear in the registry although NO declaration names
/// them: they arrive through `talky`'s and `cogny`'s `cell.type: "ref"` cells.
/// Before this wave they were byte copies and every one of them claimed to be
/// an instance of the composite.
///
/// Moved from four to three with GH #447 (ruling R1): `summarizer` is no longer
/// one of `talky`'s refs. `session-keeper` stays — it is the clock, the
/// generation ledger and the ingress stamp, and none of those is memory work.
///
/// Moved from three to four with GH #889: `talky` and `cogny` reference a
/// `curator` between their collector and their brain.
///
/// Moved from four to five with GH #1474: `talky` references a `lead` beside
/// its curator.
const REFERENCED_SUB_UNITS: [&str; 5] = [
    "collector",
    "curator",
    "dispatcher",
    "lead",
    "session-keeper",
];

/// Rows in `colony.db`'s `edges` table after all five declarations — the
/// declarations' own wiring plus every edge the instantiated composites draw
/// inside themselves.
/// MEASURED, not assumed: read off the first green run. The spec sketch's 39 is
/// a guess about a fixture that never existed.
///
/// Moved 161 -> 167 with `session-keeper@2.0.3` (GH #343), in two steps of the
/// same change. Both counts are per `talky`, and exactly two of the five
/// declarations instantiate one (`never-forgets`, `meclaw-os`):
///
/// - **+4**: each of the keeper's two cells gained a door out to the hive path
///   for the new `reject` lane. 2 doors x 2 instances.
/// - **+2**: `talky` itself gained the subscriber for that lane
///   (`./session-keeper -> ./errors`), so a store that stopped answering is not
///   a silent room. 1 edge x 2 instances.
///
/// No other declaration moved: `firewall` and `memory-drain` report their
/// refusal on doors they already had, and `cogny` has no keeper.
///
/// Moved 167 -> 154 with GH #298 (ruling Q11), in three parts: -8 for the two
/// `memory-drain` instances' own four internal edges each, -3 for
/// `never-forgets` (four declaration edges touching `./drain` out, one
/// `./talky -> ./memory/keep` in) and -2 for `meclaw-os` (three out, one
/// `./talky -> ./sink` in).
///
/// Moved 154 -> 158 with GH #379: `talky@4.1.0` puts the sidecar `splitter` on
/// the answer path, which is +2 internal edges per instance (`brain ->
/// splitter` replaces `brain -> dispatcher`, and `splitter -> dispatcher` plus
/// `splitter -> .` are new), and two of the five declarations instantiate a
/// `talky`.
///
/// Moved 158 -> 160 with GH #267: the argus stops opening `colony.db` and
/// asks `/colony/ledger` instead, which is +2 edges per instance
/// (`./meter -> /colony/ledger` and `./probe -> /colony/ledger`). Exactly one of
/// the five declarations grows an `argus` (`examples/meclaw-os`), so the tree
/// gains two. They are the only edges in the tree whose endpoint is neither the
/// hive nor a child of it, and they are sanctioned: `/colony/ledger` is the
/// second entry of `MUTATION_DRAWABLE_VIRTUAL_ENDPOINTS`, beside `/colony/graph`
/// (GH #163).
///
/// Moved 160 -> 156 with GH #284: four declaration edges routed a `reject` or an
/// `error` into a node grown from `terminal`, which accepts the refusal and
/// drops it. All four were deleted rather than re-pointed — none was load-bearing
/// (`firewall` and `argus` declare no `required_drains`, and `talky`'s only
/// pairing is `in_prune -> prune`), so each emission becomes `no_route` and
/// localises itself in the dead-letter queue. One each in
/// `examples/meclaw-os/grow-argus.json` and `examples/never-forgets/grow.json`,
/// two in `examples/meclaw-os/grow.json`.
///
/// Moved 156 -> 160 with GH #55: `talky@4.2.0` draws the two tool lanes it used
/// to ask a parent for (`memory_recall` -> `in_memory_call`, `thread_recall` ->
/// `in_thread_call`) as internal edges of its own graph. Two of the five
/// declarations instantiate a `talky`, so the tree gains exactly four. No
/// declaration changed: this is the composite carrying wiring a parent no longer
/// has to draw, which is the whole of #55's edge half.
///
/// Moved 160 -> 145, and it is two changes rather than one:
///
/// - **-16**, GH #447 (ruling R1): `talky@4.3.0` dropped the `summarizer` ref.
///   That is 5 internal edges of the summarizer hive itself plus the 3 edges of
///   `talky` that named it (`./collector -> ./summarizer` and the two out of
///   it), and two of the five declarations instantiate a `talky`.
/// - **+1**, GH #451: `cogny@4.1.0` drew the `./dispatcher -> ./collector`
///   edge on `thread_recall` that was missing — the tool lane existed and had
///   no wire. Exactly one of the five grows a `cogny`.
///
/// Moved 145 -> 153 with GH #458, the identity lane. `talky@4.4.0` draws two
/// internal edges for it (`./collector -> ./brain` on `pack`,
/// `./collector -> .` on `pack_ack`) and two of the five declarations
/// instantiate a `talky`, so **+4**; `cogny@4.2.0` draws three, because the
/// pack goes to BOTH brains, and exactly one of the five grows a `cogny`, so
/// **+3**. The remaining **+1** is the receipt finding its way out of the
/// levels above: `pack_ack` is emitted by nothing inside a `member`, an `org`
/// or the shell, so each of them declares it and lets it out — and the example
/// stack grows exactly one edge for that on the path this count walks. The door
/// term is folded into an existing edge's condition in every composite and
/// costs no edge at all. No declaration changed. That exit is gone again since
/// GH #877: every receipt now ends at the member's own `./affinity`, so neither
/// the member nor the org nor the shell declares `pack_ack` or lets it out. The
/// count does not move for it -- none of the five declarations instantiates a
/// member, an org or the shell, and no example declaration draws the lane.
///
/// Moved 153 -> 154 with GH #462, the `steward` -> `argus` rename, and the whole
/// of the move is ONE edge in the control loop's own graph. Three edges changed
/// there and they very nearly cancel: **+1** the `alert` exit
/// (`./meter -> .` on `hop.route == 'alert'`), the third outbound lane beside
/// `mutate` and `error` — a watched symptom the meter counted with no model
/// asked; **+1** the `./receipts -> ./mutator` return edge, the repair of a
/// store answer to a mutator write that used to dead-letter as `no_route`; and
/// **-1** the `./mutator -> .` error edge, which was dead — nothing on that
/// path raises it. So the loop's hive goes 20 -> 21 edges, exactly one of the
/// five declarations grows one (`examples/meclaw-os/grow-argus.json`), and the
/// tree gains exactly one edge. The shell's own `alert` exit does NOT show up
/// here: no declaration of the five instantiates `meclaw-os`, so the shell's
/// graph is not part of this measurement at all.
///
/// Moved to 163 with GH #464, the asked-for tool menu, and RE-MEASURED with
/// [`print_the_measurement`] rather than added up -- the readout is the
/// authority here, because this constant moved twice in one wave.
/// `collector@3.3.0` brings ONE internal edge (`./menu-clock -> ./assemble`,
/// the tick -- since GH #553 the same one edge, drawn from the hive path
/// instead) and three of the instantiated composites carry a collector;
/// `talky@4.6.1` draws two more (`./collector -> ./brain` on `menu`,
/// `./collector -> .` on `schemas`) and two of the five grow a talky;
/// `cogny@4.3.0` draws three, because the menu reaches BOTH brains, and exactly
/// one of the five grows a cogny. The `in_menu` door term is folded into an
/// existing condition in both composites and costs no edge at all.
///
/// Moved 163 -> 181 with GH #471, and the sum is exact: a hive's transfer lane
/// is SIX internal edges -- the two doors (`. -> ./porter` on `in_export` and
/// on `in_import`), the round trip to its own store (`./porter -> ./<store>`
/// and back on the porter's own origin word) and the two exits (`dump` and
/// `reject`). Three of the hives these five declarations instantiate grew one:
/// a `session-keeper` inside each of the two `talky`s, and the one `firewall`.
/// 3 x 6 = 18, and RE-MEASURED with [`print_the_measurement`] rather than only
/// added up.
///
/// Moved 181 -> 187 with GH #475, and this sum is exact too: `talky@4.6.1`
/// forwards the keeper's two transfer lanes and carries its `dump` back out --
/// three edges, all of them pure transit -- and two of the five declarations
/// grow a talky. 2 x 3 = 6. No `assistant` and no `member` is among the five, so
/// the levels ABOVE the talky contribute nothing here; the same three edges cost
/// a member's own container fourteen instead of eleven per generation, which is
/// measured where a generation is grown. RE-MEASURED with
/// [`print_the_measurement`].
///
/// Moved 189 -> 194 with GH #555: the member, the org and the shell each carry
/// the import receipt out on `dump` now — it used to end inside the member, in
/// the one cell that read a transfer document and said nothing about it — and
/// the keeper's own completion word `export_done` crosses the assistant and the
/// talky beside it. Five declarations, five new edges. RE-MEASURED with
/// [`print_the_measurement`].
///
/// Moved 187 -> 195 with GH #449 / GH #450: `firewall@2.2.0` grew a fourth
/// cell, `warden`, and eight internal edges with it -- the screen's `hold`
/// route into it, the two hold ingress lanes, the store leg in both
/// directions, and its three exits (`pass`, `reject`, `hold`). Exactly one of
/// the five declarations grows a firewall, so the sum is 1 x 8. RE-MEASURED
/// with [`print_the_measurement`].
///
/// Moved 195 -> 190 with GH #528, and this one SHRINKS. `cogny@4.4.0` went from
/// 24 internal edges to 20: the lookup lane took four with it (the second seam
/// edge, the `pack` and `menu` fan-outs to `./brain_fast`, its `stop`/`length`
/// and error exits, and the `escalate_to_deep` loopback), and the declaration
/// pair of `./schemas` plus the `memory_recall` lane put three back. Exactly one
/// of the five declarations grows a cogny, so that is 1 x -4. The fifth is in
/// the declaration itself: `examples/meclaw-os/grow-cogny.json` drew three edges
/// and now draws two, because the `ask_memory` ingress is gone. RE-MEASURED with
/// [`print_the_measurement`].
///
/// Moved 190 -> 186 with GH #552, and this one shrinks too. `memory_recall` is
/// the memory hive's tool now, so the composites that used to serve it give the
/// internal edge back: `talky@5.0.0` goes from 31 to 30 and `cogny@5.0.0` from 20
/// to 19. Two of the five declarations grow a talky and one grows a cogny, so
/// that is 2 x -1 and 1 x -1. The fourth is in a declaration:
/// `examples/never-forgets/grow.json` drew three memory edges (the composite
/// loopback, the recall port and the bundle back) and draws two now, the two
/// edges every ordinary tool costs. RE-MEASURED with [`print_the_measurement`].
///
/// Moved 186 -> 189 with GH #553, and the sum is exact. The collector's own
/// edge count does NOT change: `./menu-clock -> ./assemble` on the tick is
/// replaced one-for-one by `. -> ./assemble` on `mutation_committed`, stamping
/// the same internal lane -- so the three instantiated collectors contribute
/// zero. What each COMPOSITE gains is one edge, `. -> ./collector`, because the
/// receipt now enters at the composite's own rim and has to be carried inwards;
/// two of the five declarations grow a talky and one grows a cogny, so that is
/// 3 x 1. No declaration of the five draws a receipt edge of its own, and that is
/// a fact about THESE five: they are the `meclaw-os` and `never-forgets`
/// examples, which grow a `talky` and no consumer of the lane, so neither opts
/// into `mutation_receipts`. The examples that DO have a consumer
/// (`organism`, `display-colony-view`) opt in and draw the fan-out, and they
/// are measured where they live —
/// `gh553_the_shipped_examples_follow_the_receipt.rs`. RE-MEASURED with
/// [`print_the_measurement`].
///
/// Moved 194 -> 198 with GH #783: `talky` grew the `in_menu` fan to its own
/// `./schemas` cell and the edge that carries that cell's answer into the
/// collector -- two internal edges -- and two of the five declarations grow a
/// talky, so that is 2 x 2. The `delete_context` the same strand put on the
/// twelve exit edges is a modifier and costs no edge. RE-MEASURED with
/// [`print_the_measurement`].
///
/// Moved 198 -> 200 with GH #834: `talky` carries the brief leg's request out
/// of its collector on one more exit edge (`./collector -> .` on `brief`), and
/// two of the five declarations grow a talky, so that is 2 x 1. The entrance
/// that takes the answer back in (`in_briefing`) widened an existing condition
/// and costs no edge.
///
/// Moved 200 -> 203 with GH #855: `talky@5.4.0` and `cogny@5.1.0` each carry
/// one more door edge (`. -> ./brain` on `in_model`, the model door), and the
/// declarations grow two talkies and one cogny, so that is 2 x 1 + 1 x 1.
///
/// Moved 203 -> 204 with GH #858: `argus@1.2.0` carries the model door
/// (`. -> ./judge` on `in_model`), and `grow-argus.json` grows one argus, so
/// that is 1 x 1. talky and cogny moved only prose.
///
/// Moved 204 -> 208 with GH #863: `talky@5.4.2`, `cogny@5.1.2` and
/// `argus@1.2.1` each carry one way back (`./brain -> .` resp. `./judge -> .`
/// on `has(hop.refused_subscriber)`, stamped `model_refused`), and the
/// declarations grow two talkies, one cogny and one argus, so that is
/// 2 x 1 + 1 x 1 + 1 x 1. The exclusion on the error and verdict edges is a
/// condition and costs no edge.
///
/// Moved 208 -> 272 with GH #889: every `talky` and `cogny` carries a
/// `curator` with 19 inner edges; `talky@6.0.0`'s own wiring grew 37 -> 39
/// and `cogny`'s 22 -> 25 (the round goes collector -> curator -> brain, the
/// brain taps the curator, pack/close/summarizer doors). Two talkies and one
/// cogny: 2 x (19 + 2) + 1 x (19 + 3). RE-MEASURED with [`print_the_measurement`].
///
/// Moved 272 -> 293 with GH #892: every `curator` carries three edges more
/// (the `in_schemas` door, the `tool_schemas` exit, the `sidecar` exit), and
/// `talky@6` and `cogny@5` four each of their own (talky: splitter -> curator,
/// collector -> curator on `schemas`, curator -> collector on `tool_schemas`,
/// curator -> `.` on `sidecar`; cogny: the splitter's four roads replace the
/// brain's two, plus the two menu edges). Two talkies and one cogny:
/// 2 x (3 + 4) + 1 x (3 + 4). RE-MEASURED with [`print_the_measurement`].
///
/// Moved 293 -> 311 with GH #893: every `curator` carries four edges more
/// (the `in_history_call` door into `./history`, its two ledger roads, the
/// `tool_result` exit), and `talky@6` and `cogny@5` two each of their own
/// (dispatcher -> curator on `history_*`, curator -> collector on
/// `tool_result`). Two talkies and one cogny: 2 x (4 + 2) + 1 x (4 + 2).
/// Derived, confirmed by the next run.
///
/// Moved 311 -> 341 with GH #895: every `curator` carries seven edges more
/// (the `in_recall_ask`/gap door onto `./policy`, the `in_gap_bundle` door onto
/// `./push`, `./policy -> ./push`, `./push -> ./intake` for the addendum, the
/// push's two ledger edges and its exit), `talky@6` and `cogny@5` three each
/// of their own (the collector's ask onto the curator replaces its exit, the
/// gap bundle's door, and the curator's second `recall` exit). Two talkies and
/// one cogny: 3 x 7 + 2 x 3 + 1 x 3. Derived; the strand's cargo round
/// measures it.
///
/// Moved 341 -> 364 with GH #896: every `curator` carries seven edges more
/// (its `handover` cell's two doors, its ledger round, its summarizer round
/// and its `sidecar` exit), and `talky@6` one of its own (`. -> ./curator` on
/// `in_renewed`). Two talkies and one cogny: 3 x 7 + 2 x 1. RE-MEASURED with
/// [`print_the_measurement`].
///
/// Moved 364 -> 368 with GH #894: `cogny@5` draws four edges of its own for
/// the consult contract (collector -> schemas and schemas -> collector, its
/// inner menu; dispatcher -> ask on `ask_requester`; ask -> `.` on `ask`);
/// the talkies draw none. One cogny: 1 x 4. Derived; the strand's cargo round
/// measures it.
///
/// Moved 368 -> 372 with GH #916: each `talky@6` draws one edge more (the pin
/// door `. -> ./curator` on `in_pin`), and `cogny@5` two (the same door, plus
/// the splitter's second road: every section its curator does not take leaves
/// on `.`). Two talkies and one cogny: 2 x 1 + 1 x 2. Measured red in the
/// strand gate (372 against 368).
///
/// Moved 372 -> 377 with GH #927: the one `argus` grown by
/// `grow-argus.json` draws five edges more -- the doors `. -> ./meter` on
/// `in_stats` and `. -> ./mutator` on `in_eval`, and the exits `./meter -> .`
/// on `stats` and `./mutator -> .` on `eval` and on `slot_update`. One argus:
/// 1 x 5. Measured red in the strand gate (377 against 372).
///
/// Moved 377 -> 383 with GH #928: the door of that one argus draws six edges
/// -- `. -> ./door` on `in_read`/`in_hint`, its two store round trips
/// (`./door -> ./charter`, `./charter -> ./door`, `./door -> ./receipts`,
/// `./receipts -> ./door`) and the exit `./door -> .` on `read`/`hint_ack`.
/// One argus: 1 x 6. Measured in the strand's single-test run (green at 383).
///
/// Moved 383 -> 401 with GH #926: every `curator` carries four edges more
/// (the `in_stats` door onto `./stats`, its two ledger roads, the `stats`
/// exit), and `talky@6` and `cogny@5` two each of their own (`. -> ./curator`
/// on `in_stats`, `./curator -> .` on `stats`). Two talkies and one cogny:
/// 3 x 4 + 2 x 2 + 1 x 2. MEASURED.
///
/// Moved 401 -> 403 with GH #940: every `session-keeper` carries one edge
/// more (`./stamp -> .` on `close`, the round change hands its generation
/// over), and each of the two talkies holds one keeper. MEASURED.
///
/// Moved 403 -> 430 with GH #949: every `curator` five more (the `in_read`
/// door onto `./reader`, its two ledger roads, the `read` exit, and the
/// `candidate_ack`/`thing_seen` exit of `./intake`; `in_candidate` widens the
/// intake door, no new edge), `talky@6` and `cogny@5` four each of their own
/// (the `in_candidate` and `in_read` doors onto `./curator`, the
/// `candidate_ack`/`thing_seen` and the `read` exits; the splitter's two
/// section edges only gained `things`). Two talkies and one cogny:
/// 3 x 5 + 2 x 4 + 1 x 4. Measured red in the strand's single-test run (430
/// against 403).
///
/// Moved 430 -> 434 with GH #953: every `session-keeper` one edge more
/// (`. -> ./stamp` on `in_answered`), and `talky@6` one of its own
/// (`./curator -> ./session-keeper` on `turn_write`, the answer receipt). Two
/// talkies, one keeper each: 2 x 1 + 2 x 1. Measured red in the strand's
/// single-test run (434 against 430).
///
/// Moved 434 -> 455 with GH #1061: `examples/meclaw-os/grow.json` grows
/// `access` (its fourteen internal edges) and draws seven of its own (ask and
/// sealed answer for `talky/brain` and `talky/curator/summarizer`, three
/// drains into the sink). COMPUTED in the strand; the builder's gate measures.
///
/// Then 434 -> 439 with GH #1079: every `curator` one edge more
/// (`./intake -> .` on `reject`, the word-for-word check's refusal), and
/// `talky@6` one of its own (`./curator -> ./errors` on `reject`); `cogny@5`
/// only widened two conditions. Two talkies and one cogny: 3 x 1 + 2 x 1.
/// Measured red in the strand's gate (439 against 434).
///
/// Both together after the merge of welle-vg/main with master: 434 + 21 + 5.
///
/// Moved 460 -> 463 with GH #1096: `access` carries seventeen internal edges
/// instead of fourteen (the watchdog round trip `./sweep -> ./clock` and
/// `./clock -> ./sweep`, and the nudge `./policy -> ./sweep`). One access in
/// the example: 1 x 3. Measured red in the integration run (463 against 460).
///
/// Moved 463 -> 470 with GH #1229 (R-AG-1, the clocks become watchdogs):
/// every `session-keeper` three edges more -- two arm events into `./close`
/// (`./sessions -> ./close` for the stamp's open and for the porter's import
/// of a generation) and the order `./close -> ./night` -- and `argus` one more
/// (`./meter -> ./clock`, the order). Two talkies, one keeper each, and one
/// argus: 2 x 3 + 1 x 1. Measured red in the strand's gate at 468 with two
/// keeper edges; the import arm of fix round 1 adds 2 x 1.
///
/// Moved 470 -> 489 with GH #1247 (the talky route/decide cells): every
/// `talky` eight edges more -- `./session-keeper -> ./route` on the turn,
/// `./route -> ./decide` and `./decide -> ./route`, `. -> ./decide` on the
/// model answer, `./decide -> .` on a refusal, `./route -> ./collector` on
/// the stamp, and the departure pair `./curator -> ./collector` and
/// `./curator -> .` for `consult`/`research` -- and every `curator` one more
/// (`./intake -> ./push` on `push_round`). Two talkies and three curators:
/// 2 x 8 + 3 x 1. Measured red in the strand's test run (489 against 470).
///
/// Moved 489 -> 501 with GH #1248 (the quick voice): every `talky` six edges
/// more -- `. -> ./quick` on the model answer, `./curator -> ./quick` on the
/// round, `./quick -> ./splitter`, `./quick -> ./curator`, `./quick -> ./errors`
/// and `./quick -> .` on a refusal. Two talkies: 2 x 6.
///
/// Moved 501 -> 503 with GH #1255: every `talky` one edge more (`./splitter ->
/// .` on `answer_check`, the sent answer for its declared checker); `cogny`'s
/// splitter copy draws none. Two talkies: 2 x 1. First measured red in the
/// strand's gate (472 against 470), carried onto 489 by the rebase and onto
/// 501 by the merge with GH #1248.
///
/// Moved 503 -> 506 with GH #1303: every `talky` and the `cogny` draw one edge
/// more, `. -> ./curator` on `in_note` (another hive's notes for the newest
/// turn). Two talkies and one cogny: 3 x 1. Measured red in the strand's gate
/// (506 against 503).
///
/// Moved 506 -> 512 with GH #1304: every `talky` draws three edges more,
/// `./route -> ./curator`, `./curator -> ./route` and `./route -> .`. Two
/// talkies: 2 x 3.
///
/// Moved 512 -> 519 with GH #1306: every `talky` two edges more
/// (`./splitter -> ./curator` on a stamped `answer_check`, `./curator -> .`
/// on `answer_check`) and every `curator` one more (`./intake -> .` on
/// `answer_check`). Two talkies and three curators: 2 x 2 + 3 x 1. First
/// measured red in the strand's gate (510 against 503), carried onto 512 by
/// the rebase over GH #1303/#1304.
///
/// Moved 519 -> 527 with GH #1305: every `talky` three edges more (the inner
/// door `. -> ./session-keeper`, `./session-keeper -> .` on `opened`,
/// `./collector -> .` on `inner_silent`) and its `session-keeper` one more
/// (`./stamp -> .` on `opened`). Two talkies: 2 x 4. Measured red on the
/// lane (527 against 519).
///
/// Moved 527 -> 531 with GH #1320: every `talky` two edges more, each round
/// (`./curator -> ./brain`, `./curator -> ./quick`) split into a person's
/// edge and an inner turn's edge that sets `hop.silence_ok`. Two talkies:
/// 2 x 2.
///
/// Moved 531 -> 544 with (#1275, the speculative quick answer): every
/// `talky` two edges more (`./quick -> ./curator` on `in_spec_llm`,
/// `./curator -> ./splitter` on `spec_release`) and every `curator` three more
/// (`. -> ./policy` on `in_spec_llm`, `./policy -> .` on `spec_release`,
/// `./policy -> ./intake` on `spec_tap`). Two talkies and three curators:
/// 2 x 2 + 3 x 3. Measured red in the strand's gate (544 against 531).
///
/// Moved 544 -> 592 with GH #1279: every `talky` eighteen edges
/// more (86 -> 104 as `templates/talky/README.md` counts them: the doors of
/// `in_delta`, `in_screen_topics`, `in_seed_ask` and `in_seed_line`, the exits
/// `seed`, `live_feed` and `propose`, the delta's decide pair and its stamp to
/// the curator, and the screen judge's legs) and every `curator` four more
/// (`./history -> .` on `seed`, `. -> ./policy` on `in_delta_stamp`,
/// `./policy -> .` on `live_feed` and on `propose`). Two talkies and three
/// curators: 2 x 18 + 3 x 4. Measured red in the strand's run (592 against
/// 544).
///
/// Moved 592 -> 594 with GH #1279: every `talky` one edge more,
/// `./route -> .` on a `stamp_out` with `hop.verdict` (the rim exit `verdict`,
/// 104 -> 105 in `templates/talky/README.md`). Two talkies: 2 x 1.
///
/// Moved 594 -> 601 with #1369 (what a call carried): every `talky` two edges
/// more (`. -> ./curator` on `in_call_end`, `./curator -> .` on `call_facts`,
/// 105 -> 107 in `templates/talky/README.md`) and every `curator` one more
/// (`./history -> .` on `call_facts`; the door rides the `./history` edge that
/// already carries `in_seed_ask`). Two talkies and three curators: 2 x 2 + 3 x 1.
/// Measured red in the strand's run (601 against 594).
///
/// Moved 601 -> 625 with GH #1398 (the quick voice's siblings): every `talky`
/// twelve edges more (107 -> 119 in `templates/talky/README.md`: the doors of
/// `./quick_spec` and `./quick_bridge`, the curator's two legs to each, the
/// spec's answer back to the curator and its refusal, the bridge's splitter,
/// answer, errors and refusal legs). Two talkies: 2 x 12. Measured red in the
/// strand's run (625 against 601).
/// Moved 625 -> 629 with GH #1401 (the call end closes its generation): every
/// `talky` one edge more (`. -> ./session-keeper` on `in_call_end`, 119 -> 120
/// in `templates/talky/README.md`) and every `session-keeper` one more
/// (`. -> ./close` on `in_call_end`). Two talkies, two keepers: 2 x 1 + 2 x 1.
/// Measured red in the strand's run (605 against 601 before the rebase onto
/// GH #1398).
/// Moved 629 -> 633 with GH #1411 (a sentence while the model streams): every
/// `talky` two edges more (`./brain -> .` and `./quick -> .` on `partial`,
/// 120 -> 122 in `templates/talky/README.md`). Two talkies: 2 x 2. Measured
/// red in the wave's second gate (633 against 629).
/// Moved 633 -> 643 with GH #1411 A1 (GH #1415, a kept speculation streams):
/// every `talky` two edges more (`./quick_spec -> ./curator` on
/// `in_spec_partial`, `./curator -> .` on `partial`, 122 -> 124 in
/// `templates/talky/README.md`) and every `curator` two more (`. -> ./policy`
/// on `in_spec_partial`, `./policy -> .` on `partial`). Two talkies, three
/// curators: 2 x 2 + 3 x 2.
/// Moved 643 -> 648 with GH #1440 (the role condenses itself): every `talky`
/// one edge more (`./brain -> ./curator` on `in_summary_self`, 124 -> 125 in
/// `templates/talky/README.md`) and every `curator` one more (`. -> ./policy`
/// on `in_summary_self`). Two talkies, three curators: 2 x 1 + 3 x 1.
/// Measured red in the strand's run (648 against 643).
/// Moved 648 -> 660 with GH #1447 (the curator's lead): every `curator` four
/// edges more (`./policy -> ./lead`, `./lead -> ./lead_state`, `./lead_state ->
/// ./lead`, `./lead -> ./policy`). Three curators: 3 x 4. Measured red in the
/// strand's run (660 against 648).
/// Moved 660 -> 672 with GH #1449 (the package line before the first call):
/// every `talky` four edges more (`./brain`, `./quick`, `./quick_spec` and
/// `./quick_bridge` -> `./curator` on `in_catalog`, 125 -> 129 in
/// `templates/talky/README.md`), every `curator` one more (`. -> ./policy` on
/// `in_catalog`) and the one `cogny` one more (`./brain -> ./curator`).
/// Two talkies, three curators, one cogny: 2 x 4 + 3 x 1 + 1 x 1.
/// Measured red in the strand's run (672 against 660).
/// Moved 672 -> 684 with GH #1450 (the catalog question at the session
/// start): every `talky` four edges more (`./curator` -> `./brain`,
/// `./quick`, `./quick_spec` and `./quick_bridge` on `catalog_ask`, 129 -> 133
/// in `templates/talky/README.md`), every `curator` one more (`./policy -> .`
/// on `catalog_ask`) and the one `cogny` one more (`./curator -> ./brain`).
/// Two talkies, three curators, one cogny: 2 x 4 + 3 x 1 + 1 x 1.
/// Measured red in the strand's run (684 against 672).
/// Moved 684 -> 693 with D58 target (OR-d58-2.target.15, the curator's ask
/// without a handle): every `talky` four edges more (`./curator` -> `./brain`,
/// `./quick`, `./quick_spec` and `./quick_bridge` on `catalog_ask` without
/// `hop.catalog_for`, 133 -> 137 in `templates/talky/README.md`) and the one
/// `cogny` one more (`./curator -> ./brain`). Two talkies, one cogny:
/// 2 x 4 + 1 x 1. Measured red in the strand's run (693 against 684).
/// Moved 693 -> 699 with GH #1474 (the lead leaves the curator): every
/// `curator` two edges fewer (the four inner edges of the switch out,
/// `./policy -> .` on the three lanes to the lead and `. -> ./policy` on
/// `in_lead` in), every `talky` two more (`./curator -> ./lead`,
/// `./lead -> ./curator`, 137 -> 139 in `templates/talky/README.md`) and the
/// four inner edges of its hive `lead`. Two talkies, three curators:
/// 3 x -2 + 2 x 2 + 2 x 4. Measured green in the strand's gate (699, gate
/// on 6f36dc1).
/// Moved 699 -> 708 with D58 note (GH #1477, the receipt of a shown note on
/// `note_receipt`) on top of the lead: every `curator` two edges more
/// (`./policy -> .` and `./history -> .`), every `talky` and the one `cogny`
/// one more (`./curator -> .`). Three curators, two talkies, one cogny:
/// 3 x 2 + 2 x 1 + 1 x 1. Lead and note together: 693 - 6 + 4 + 8 + 9 = 708.
/// Moved 708 -> 713 with D58 feed (GH #1481, an order to feed a running
/// session): every `curator` one edge more (`. -> ./policy` on `in_feed`)
/// and every `talky` one more (`. -> ./curator` on `in_feed`, 140 -> 141 in
/// `templates/talky/README.md`). Three curators, two talkies: 3 x 1 + 2 x 1.
/// Measured red in the strand's gate (713 against 708, gate on dbc0abe).
/// Moved 713 -> 717 with D58 moveout (GH #1476, the lead orders on the
/// curator's lane `in_feed`): every `talky` one edge more (`./lead ->
/// ./curator` on `in_feed`, 141 -> 142 in `templates/talky/README.md`) and
/// every hive `lead` one more (its rim edge `./lead -> .`, inner edges 4 -> 5).
/// Two talkies, two leads: 2 x 1 + 2 x 1. Measured red in the strand's run
/// (717 against 713, run on ae8e044c).
/// Moved 717 -> 731 with D54g (GH #1506, the second judge of the route
/// stamp): every `talky` seven edges more (142 -> 149 in
/// `templates/talky/README.md`: the second judge's `view_ask`
/// `./route -> ./curator` with `hop.first` and its view home
/// `./curator -> ./route`, the call `./route -> ./second_judge` and the
/// verdict `./second_judge -> ./route`, the model door `. -> ./second_judge`
/// on `in_model`, the exit `./second_judge -> .` of a refused subscriber,
/// and the hold `./route -> ./collector` that tells the collector how long
/// the stamp may take). Two talkies: 2 x 7. COMPUTED in the strand from
/// `params.graph.edges` (no run there); the first run measures it.
///
/// Moved 731 -> 758 with d58-3. grenzen (GH #1526): every `curator` two
/// edges more (`./policy -> ./history` on `in_limits`, the door `. ->
/// ./policy` on `in_limits_row`), every `talky` three more (the package line
/// `./decide -> ./curator`, two catalogue asks `./curator -> ./decide`):
/// 3 x 2 + 2 x 3 = 12. ballast (GH #1528): every `curator` four more (the
/// call `./policy -> ./relevance`, the verdict `./relevance -> ./policy`, the
/// model door `. -> ./relevance`, the exit `./relevance -> .`), every `talky`
/// and the `cogny` one more (the model door `. -> ./curator` on `in_model`):
/// 3 x 4 + 2 x 1 + 1 = 15. raten adds no edge. Derivation on the merged stack
/// (`params.graph.edges` per template, raten 72bd746093 -> stapel): curator
/// 72 -> 76, talky 152 -> 153, cogny 51 -> 52 on top of raten's 743 (= 731 +
/// 12): 743 + 15 = 758.
///
/// Moved 758 -> 760 with D54g b3err (GH #1536), merged in d58-3 stapel:
/// every `talky` one edge more (the failed bridge call of a delegated turn
/// `./quick_bridge -> ./errors`, talky 153 -> 154). Two talkies: 2 x 1.
///
/// Moved 760 -> 769 with d54g (GH #1564, the end of the route wait): every
/// `collector` grew three internal edges around its clock (the order
/// `./assemble -> ./clock`, the strike `./clock -> ./assemble` and the
/// clock's error answer `./clock -> ./assemble`), and three collectors are
/// instantiated (two talkies, one cogny): +9 = 3 x 3.
///
/// Moved 769 -> 730 with d54s (GH #1584, the early answer is gone): every
/// `talky` lost twelve edges (`./quick_spec` and its lanes, the curator's
/// `partial` exit, talky 154 -> 142; 2 x 12) and every `curator` five (the
/// lanes `in_spec_llm`, `in_spec_partial`, `spec_release`, `spec_tap`,
/// `partial`; 3 x 5): -39. Measured in the strand's run (730 against 769).
///
/// Moved 730 -> 735 with d54s abbruch (GH #1587, the cancel of a superseded
/// delegation): every `curator` one edge more (the door `. -> ./policy` on
/// `in_delegation_cancel`; 3 x 1) and every `talky` one more (`. ->
/// ./curator` on the same lane, talky 142 -> 143; 2 x 1): +5. Measured in the
/// route stack's run (735 against 730).
///
/// Moved 735 -> 737 with w1 fehlerwort (GH #1619, the one sentence of a
/// failed model call): every `talky` one edge more (`./errors -> .` on
/// `answer`, talky 143 -> 144; 2 x 1): +2. Measured in the strand's run (737
/// against 735).
///
/// Moved 737 -> 889 with w2 tuerskript (GH #1353, the params doors of the
/// sealed levels, written by `scripts/hive_doors.py` and by nothing else): per
/// sealed level one door edge per overlay cell and inner seal and the way back
/// of their answers -- every `talky` 26 (144 -> 170). Measured in
/// the strand's run (889 against 737).
///
/// Moved 889 -> 892 with w3 anstoss (GH #1658, the curator asks the memory
/// when a round opens): every `talky` one edge more (the keeper's turn
/// `./session-keeper -> ./curator` on `in_round_open`; the leg's way back
/// `./curator -> ./collector` on `bundle` replaced `./collector -> ./curator`
/// on `recall` one for one, talky 170 -> 171; 2 x 1), the `cogny` one more
/// (its entrance `. -> ./curator` and the way back `./curator -> ./collector`
/// in, `./collector -> ./curator` on `recall` out): +3. Measured in the
/// strand's run (892 against 889).
///
/// Moved 892 -> 894 with w3's heard turn (GH #1555) stacked on anstoss: every
/// `talky` carries one more edge, `./splitter -> ./curator` on `in_section`
/// for the silent call's stamp (stack 2: +2 against 889 -> 891), the example
/// holds two `talky`s; anstoss brought +3 (889 -> 892). Measured after the
/// merge of 177bc68cd: 894.
/// Moved 892 -> 916 with GH #1670 (the `code` tool's lanes):
/// every `talky` three edges more (`./dispatcher -> ./curator` on
/// `in_code_call`, the inner call `./curator -> .` and its result
/// `. -> ./curator` on `in_code_result`, talky 171 -> 174; 2 x 3), the
/// `cogny` the same three (60 -> 63), and every `curator` five (the door
/// `. -> ./policy` on both code lanes, `./policy -> ./history` and back for
/// an inner `history_*` call, `./policy -> .` on `tool` and on
/// `tool_result`, 84 -> 89; 3 x 5): +24. Measured in the strand's run (916
/// against 892).
/// Both stacked (GH #1672 after master e3bdee31b, the heard turn GH #1555 and
/// GH #1670): GH #1670's +24 on top of the heard turn's 894. Measured after the
/// merge: 918.
///
/// Moved 916 -> 925 with GH #1673 (the inner rows on the
/// wall): every `curator` three edges more, each a copy of an inner call or
/// result for `./intake` on `in_inner` (`./policy -> ./intake` on `tool`,
/// `./history -> ./intake` and `. -> ./intake` on a marked result), 89 -> 92;
/// 3 x 3: +9. Measured in the strand's run (925 against 916).
/// Stacked with GH #1672 (918) and GH #1673 (+9): 927, measured.
///
/// Moved 927 -> 930 with GH #1672 fix round 1 (review A I4 b): every
/// `curator` one edge more, `./policy -> ./intake` on `inner_row` (the answer
/// of `window_rows()` as an inner pair on the wall); 3 x 1: +3. Measured in
/// the strand's run (930 against 927).
///
/// Moved 894 -> 927 with w3 wandtraeger (GH #1659, the wall travels): each
/// `curator` draws six more edges (its lanes `in_export`/`in_import` to
/// `./porter` and `./ledger` and their answers out; 84 -> 90, 3 x 6), each
/// `talky` five (the curator's two doors and its exits `export_done`,
/// `dump` and the refusal as `error`; 171 -> 176, 2 x 5) and `cogny` five
/// (60 -> 65): +33. Measured in the strand's run (925 against 892); on top
/// of the heard turn 927 (MEASURED after the rebase onto e3bdee31b).
/// Both stacked (GH #1673 after master af0dd7750): the w3 strands'
/// +36 (930 against 894) and wandtraeger's +33 on the heard turn's 894: 963.
///
/// Moved 963 -> 966 with GH #1673 (review A I2, rest): every `curator`
/// one edge more, `./policy -> ./policy` on `code_more` (a script goes on in
/// the next message); 3 x 1: +3. Measured in the strand's run (966).
///
/// Moved 966 -> 944 with w4 schirmrichter (#1719): every `talky` lost the
/// eleven edges of its screen judge and model (2 x 11): -22. Measured by
/// `print_the_measurement` in the strand (944).
/// Moved 944 -> 924 on the pruef stack with w4 zweitrichter (GH #1718): every
/// `talky` ten edges fewer (the model and params doors of `./second_judge`,
/// its three exits, the call and the verdict back, the second `view_ask` and
/// its view home, the hold `./route -> ./collector`); 2 x 10: -20. Measured by
/// `print_the_measurement` on the stack (924).
const EDGES: usize = 924;

/// Cells that were on disk before the first declaration — the three seeds' own
/// cells (`hard-shell`'s `probe`, `never-forgets`'s `replay`,
/// `memory/episodes` and `memory/keep`). They carry NO template and NO chain,
/// which is what makes the chain assertion below non-vacuous.
/// MEASURED, not assumed: read off the first green run.
///
/// Moved 4 -> 6 with GH #1061: `examples/meclaw-os/seed` checks in the grant
/// half of `access` -- `access/store` (its seeded grants) and `access/vault`
/// (the cold deposit needs its config on disk, GH #1063).
const SEED_BORN_ROWS: usize = 6;

// ──────────────────────────────────────────────────────────────────────────────
// the tests
// ──────────────────────────────────────────────────────────────────────────────

/// The template references of the five, measured on the shipped files rather
/// than quoted from the spec sketch.
#[test]
fn the_five_declarations_name_twelve_templates() {
    let mut total = 0usize;
    for (file, _) in DECLARATIONS {
        let v = read_json(&repo(file));
        total += v["diff"]["add_nodes"]
            .as_array()
            .unwrap_or_else(|| panic!("{file} has no add_nodes array"))
            .iter()
            .filter(|n| n.get("template").is_some())
            .count();
    }
    assert_eq!(
        total, TEMPLATE_REFERENCES_IN_THE_FIVE,
        "the shipped declarations changed shape — re-read the module docs table \
         before moving the constant"
    );
}

/// The fixture spec acceptance 7 asked for: all five declarations commit, the
/// tree they build is measured rather than guessed, and it is the SAME tree
/// twice.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_example_mutations_build_the_same_tree_twice() {
    let (_td_a, a) = run_the_five().await;

    assert_eq!(
        a.template_born().len(),
        TEMPLATE_BORN_ROWS,
        "the number of template-born registry rows moved — a shipped template \
         gained or lost a cell. Re-measure and move the constant WITH a note."
    );
    assert_eq!(
        a.distinct_templates().len(),
        DISTINCT_TEMPLATES,
        "distinct registry.template values: {:?}",
        a.distinct_templates()
    );
    // The five sub-units NO declaration names are in the registry anyway: the
    // composites reference them, and staging resolved the references. If a ref
    // silently stopped resolving, this is where it shows.
    let declared: BTreeSet<String> = DECLARATIONS
        .iter()
        .flat_map(|(file, _)| {
            read_json(&repo(file))["diff"]["add_nodes"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .filter_map(|n| n["template"].as_str().map(str::to_string))
        .collect();
    for sub in REFERENCED_SUB_UNITS {
        assert!(
            !declared.contains(sub),
            "{sub} is named by a declaration — it is no longer proof that a ref \
             resolved"
        );
        assert!(
            a.distinct_templates().contains(sub),
            "{sub} is referenced by a composite but no registry row claims it: {:?}",
            a.distinct_templates()
        );
    }
    assert_eq!(a.edges, EDGES, "the persisted edge count moved");
    assert_eq!(
        a.rows.len() - a.template_born().len(),
        SEED_BORN_ROWS,
        "the seeds' own cells: {:?}",
        a.rows
            .iter()
            .filter(|r| r.template.is_none())
            .map(|r| &r.path)
            .collect::<Vec<_>>()
    );

    // `SELECT count(*) FROM registry WHERE template_chain IS NOT NULL` equals
    // the template-born row count: every cell that came from a template records
    // where it came from, and no cell that did not pretends to.
    let with_chain = a.rows.iter().filter(|r| r.template_chain.is_some()).count();
    assert_eq!(
        with_chain,
        a.template_born().len(),
        "template_chain and template disagree about which rows are \
         template-born — chained without a template, or born without a chain: {:?}",
        a.rows
            .iter()
            .filter(|r| r.template.is_some() != r.template_chain.is_some())
            .map(|r| &r.path)
            .collect::<Vec<_>>()
    );

    // Stable across two runs. Not just the counts — the whole persisted shape,
    // path by path, template by template, chain by chain.
    let (_td_b, b) = run_the_five().await;
    assert_eq!(
        b.edges, a.edges,
        "two runs of the same five declarations produced different edge counts"
    );
    assert_eq!(
        b.rows, a.rows,
        "two runs of the same five declarations produced different registry rows"
    );
}

/// How the four constants above are re-measured. Not a check — a readout, so
/// that moving a pinned number is one command and a look, never a guess:
///
/// ```text
/// cargo test -p meclaw-colony --test gh277_the_example_mutations_build_the_same_tree \
///     print_the_measurement -- --ignored --nocapture
/// ```
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore]
async fn print_the_measurement() {
    let (_td, run) = run_the_five().await;
    println!("TEMPLATE_BORN_ROWS = {}", run.template_born().len());
    println!("DISTINCT_TEMPLATES = {}", run.distinct_templates().len());
    println!("EDGES              = {}", run.edges);
    println!(
        "SEED_BORN_ROWS     = {}",
        run.rows.len() - run.template_born().len()
    );
    println!("distinct templates: {:?}", run.distinct_templates());
    for row in &run.rows {
        println!(
            "  {}\t{}\t{}",
            row.path,
            row.template.as_deref().unwrap_or("-"),
            row.template_chain.as_deref().unwrap_or("-")
        );
    }
}

/// GH #277's stated damage, measured closed: "which cells are instances of
/// `collector`?" had no answer, because a byte copy carries no origin. It has
/// one now — and it names the composite that placed each of them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn which_cells_are_instances_of_collector_has_an_answer() {
    let (_td, run) = run_the_five().await;

    let rows = run.paths_of("collector");
    assert!(
        !rows.is_empty(),
        "no registry row claims to be an instance of `collector` — the question \
         GH #277 asked is unanswerable again"
    );

    let inside_talky: Vec<&str> = rows
        .iter()
        .map(|r| r.path.as_str())
        .filter(|p| p.contains("/talky/collector/"))
        .collect();
    let inside_cogny: Vec<&str> = rows
        .iter()
        .map(|r| r.path.as_str())
        .filter(|p| p.contains("/cogny/collector/"))
        .collect();
    assert!(
        !inside_talky.is_empty(),
        "no collector inside talky: {:?}",
        rows.iter().map(|r| &r.path).collect::<Vec<_>>()
    );
    assert!(
        !inside_cogny.is_empty(),
        "no collector inside cogny: {:?}",
        rows.iter().map(|r| &r.path).collect::<Vec<_>>()
    );

    // Each row's chain names its composite: outermost first, the leaf last.
    for row in &rows {
        let raw = row
            .template_chain
            .as_deref()
            .unwrap_or_else(|| panic!("{} is a collector instance without a chain", row.path));
        let chain: Vec<Value> = meclaw_core::serde_json::from_str(raw)
            .unwrap_or_else(|e| panic!("{} chain is not JSON: {e} ({raw})", row.path));
        let names: Vec<String> = chain
            .iter()
            .map(|e| {
                e.get("template")
                    .or_else(|| e.get(0))
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string()
            })
            .collect();
        let composite = if row.path.contains("/talky/") {
            "talky"
        } else {
            "cogny"
        };
        assert_eq!(
            names.first().map(String::as_str),
            Some(composite),
            "{}: the chain does not start at the composite that placed it ({raw})",
            row.path
        );
        assert_eq!(
            names.last().map(String::as_str),
            Some("collector"),
            "{}: the chain does not end at the template the cell really is ({raw})",
            row.path
        );
    }
}
