//! GH #1659 -- every curator of a member exports its own wall, and an import
//! puts each wall back into the curator at the same path.
//!
//! A generation holds three curators: one in each talky (`./talky`,
//! `./talky-chat`) and one in `./cogny`. The member's transfer doors reach each
//! of them the way they reach the session keepers since GH #712: an export that
//! names a generation walks every curator in it, each files its wall under its
//! path in the generation (`<run>/talky/curator`, `<run>/talky-chat/curator`,
//! `<run>/cogny/curator`) and says `export_done` naming that path; an import part
//! names the curator on `hop.import_hive` and lands in the curator at the same
//! path of the generation `context.assistant` names.
//!
//! **What is measured.** The shipped member and two generations grown from what
//! `grow_level` renders. A first export wakes every ledger (no curator here has
//! served a turn). One row of its own is then written into each of `scribe`'s
//! three walls, and a second export must carry each row in its own curator's
//! directory and nowhere else. Imported into `coach`, each wall lands in the
//! curator at the same path, and only there.
//!
//! **Substitutions, named:** the `llm` type is an inert lazy double (no turn runs
//! here: a transfer is no turn), and the fence every store writes inside is this
//! run's tempdir. Guarded like every template-reading test (GH #49).

use meclaw_cells::code::CodeCellFactory;
use meclaw_cells::store::StoreCellFactory;
use meclaw_cells::timer::TimerCellFactory;
use meclaw_cells::vault::VaultCellFactory;
use meclaw_cells::{
    BashCellFactory, EditCellFactory, FileCellFactory, McpCellFactory, WebFetchCellFactory,
    WebSearchCellFactory,
};
use meclaw_colony::{
    CellFactory, CellFactoryRegistry, ColonyMsg, MutationDoorOutcome, RespawnFn, SpawnedCellKind,
    WakeFn, bootstrap_from_filesystem,
};
use meclaw_core::serde_json::{Map, Value, from_str, json, to_string_pretty};
use meclaw_core::{Body, JsonValue, Message, MessageBuilder, Path, Uuid};
use meclaw_testing::{ColonyHandle, emit_one, shipped_script, wait};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

const RECV_TIMEOUT: Duration = Duration::from_secs(60);
const MEMBER: &str = "alex";
/// The generation whose curators are exported.
const SCRIBE: &str = "scribe";
/// The generation the export is imported into.
const COACH: &str = "coach";
/// The first export: it wakes every ledger it walks.
const RUN: &str = "run1659-wake";
/// The second export: each wall carries one row of its own by now.
const RUN2: &str = "run1659";
/// The round every row is said to.
const AUDIENCE: &str = r#"["member:alex","agent:scribe"]"#;
/// The curators of one generation, by their path in it -- the name each one
/// files its wall under and is addressed by on the way back in.
const CURATORS: [&str; 3] = ["talky/curator", "talky-chat/curator", "cogny/curator"];

fn repo(rel: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

// ═══════════════════════════════════════════════════════════════ the recipe

/// One rendered `grow_level` declaration, produced by the SHIPPED recipe script.
fn grow_level(params: Value) -> Value {
    let out = emit_one(
        &shipped_script(
            repo("templates/builder/recipes/config.json")
                .to_str()
                .expect("a utf-8 path"),
        ),
        &json!({
            "target": "/os/builder/recipes",
            "header": {"hop": {"route": "recipe"}, "context": {}},
            "ttl": 64,
            "messages": [{"origin": "tool", "type": "tool_result", "id": "",
                          "text": json!({"recipe": "grow_level", "request": "grow a generation",
                                         "params": params}).to_string()}],
        }),
    );
    let decls = out["manifest"]
        .as_array()
        .unwrap_or_else(|| panic!("the recipe rendered no manifest: {out}"));
    assert_eq!(
        decls.len(),
        1,
        "a level is ONE declaration -- the node and its edges are one decision"
    );
    decls[0].clone()
}

// ═════════════════════════════════════════════════════════ the inert brain

/// A lazy factory that accepts every params block and never runs anything. It
/// stands in for `llm`: three of them travel with a generation, and a spawned
/// one talks to a provider over the network.
///
/// `is_lazy() == true` registers the cell as `Dormant`. The `WakeFn` and
/// `RespawnFn` are reachable through a delivery and a restart, so they are
/// written correctly rather than left as `unimplemented!()` — a panic on either
/// path would take the whole colony task with it.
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
        _idle_timeout: Option<Duration>,
        _cell_timeout: i64,
        _message_timeout: Option<Duration>,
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
                let _peace_keep = peace_tx;
                while rx.recv().await.is_some() {}
            });
            (tx, join, peace_rx, backstop_rx)
        });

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

fn factories() -> Vec<(String, Arc<dyn CellFactory>)> {
    vec![
        (
            "code".to_string(),
            Arc::new(CodeCellFactory) as Arc<dyn CellFactory>,
        ),
        ("store".to_string(), Arc::new(StoreCellFactory)),
        ("timer".to_string(), Arc::new(TimerCellFactory)),
        // The tool surface a generation carries. None of it is exercised here;
        // it is registered because a cell type with no factory is a cell that
        // never enters the registry, and a generation missing its tools is not
        // the generation this file claims to have grown.
        ("bash".to_string(), Arc::new(BashCellFactory)),
        ("edit".to_string(), Arc::new(EditCellFactory)),
        ("file".to_string(), Arc::new(FileCellFactory)),
        ("mcp".to_string(), Arc::new(McpCellFactory)),
        ("vault".to_string(), Arc::new(VaultCellFactory)),
        ("web_fetch".to_string(), Arc::new(WebFetchCellFactory)),
        ("web_search".to_string(), Arc::new(WebSearchCellFactory)),
        ("llm".to_string(), Arc::new(InertCellFactory)),
    ]
}

fn registry() -> CellFactoryRegistry {
    let mut r = CellFactoryRegistry::new();
    for (name, f) in factories() {
        r.insert(name, f);
    }
    r
}

// ══════════════════════════════════════════════════════════════ the plumbing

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

fn write_json(path: &std::path::Path, v: &Value) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, to_string_pretty(v).unwrap()).unwrap();
}

fn rows(db: &std::path::Path, sql: &str) -> Vec<Vec<String>> {
    if !db.is_file() {
        return Vec::new();
    }
    let conn = rusqlite::Connection::open(db).expect("open cell.db");
    let mut st = match conn.prepare(sql) {
        Ok(st) => st,
        // The store creates its tables when it first wakes; a keeper nobody has
        // spoken to yet has a file and no schema, and that is an empty ledger
        // rather than a defect.
        Err(_) => return Vec::new(),
    };
    let n = st.column_count();
    st.query_map([], |r| {
        Ok((0..n)
            .map(|i| {
                r.get::<_, Option<String>>(i)
                    .unwrap_or_default()
                    .unwrap_or_default()
            })
            .collect::<Vec<String>>())
    })
    .expect("query")
    .collect::<Result<Vec<_>, _>>()
    .expect("rows")
}

/// Every `${VAR}` the library references WITHOUT a default, bound to a dummy,
/// plus the four crons this file pushes out of the way. A nightly close, a menu
/// refresh, a dream or an identity push firing mid-run would emit into edges no
/// test topology drew — and the nightly close would end the very session the
/// export is supposed to carry.
fn dummy_env(source: &std::path::Path) -> String {
    let mut names = std::collections::BTreeSet::new();
    let mut stack = vec![source.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let Ok(raw) = std::fs::read_to_string(&p) else {
                continue;
            };
            let mut rest = raw.as_str();
            while let Some(start) = rest.find("${") {
                rest = &rest[start + 2..];
                let Some(end) = rest.find('}') else { break };
                let name = &rest[..end];
                if !name.contains(":-")
                    && !name.is_empty()
                    && name
                        .chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
                {
                    names.insert(name.to_string());
                }
                rest = &rest[end + 1..];
            }
        }
    }
    // Only the provider lane is left to fill: since GH #138 the two crons this
    // helper used to append (`AFFINITY_PUSH_CRON`, `KEEPER_NIGHT_CRON`) are
    // params of the cells that read them, and are pushed out of the run's way
    // with an `override_params` entry instead of with a line here.
    names
        .into_iter()
        .map(|n| format!("{n}=dummy-{n}\n"))
        .collect()
}

/// The nightly consolidation, pushed to a date this run cannot reach.
///
/// It was a `MEMORY_DREAM_CRON=` line in the `.env` above until GH #138. The
/// hive's schedule is a LITERAL of `memory-hive/clock`'s own params now, so
/// such a line would be read by nothing at all: the night would fire into this
/// run and nobody would say so. `override_params` replaces the whole
/// `schedules` key -- the key that EXISTS under a timer's params, which is the
/// only kind GH #294 accepts -- and the timer plans on what it finds there
/// (`crates/meclaw-cells/tests/gh138_memory_hive_params.rs` is the proof).
fn quiet_night() -> Value {
    json!({"schedules": [{
        "schedule_id": "0190a3f2-0000-7000-8000-00000000dead",
        "schedule_name": "nightly-dream",
        "cron": "0 0 4 1 1 *",
        "emit_to": "../dream-glue",
        "emit_body": {"messages": [{"origin": "user", "type": "text", "text": "nightly-dream"}]},
        "emit_headers": {}
    }]})
}

/// The record hive's push tick, pushed to a date this run cannot reach.
///
/// It was an `AFFINITY_PUSH_CRON=` line in the `.env` above until GH #138. The
/// hive's cadence is a LITERAL of `affinity/clock`'s own params now, so such a
/// line would be read by nothing at all: the lane would tick into this run
/// every five minutes and nobody would say so. `override_params` replaces the
/// whole `schedules` key -- the key that EXISTS under a timer's params, which
/// is the only kind GH #294 accepts -- and the timer plans on what it finds
/// there (`crates/meclaw-cells/tests/gh138_affinity_firewall_params.rs` is the
/// proof).
fn quiet_push() -> Value {
    json!({"schedules": [{
        "schedule_id": "0190a3f2-0000-7000-8000-00000000beef",
        "schedule_name": "affinity-push",
        "cron": "0 0 4 1 1 *",
        "emit_to": "../push",
        "emit_body": {"messages": [{"origin": "user", "type": "text", "text": "affinity-push"}]},
        "emit_headers": {}
    }]})
}

/// A code cell that appends every message it is handed to one file per lane, so
/// a wait can be a wait for something that HAD to arrive.
///
/// **One line per message, appended — never a rewritten document.** A `code`
/// cell is a stateless dispatcher whose default `max_concurrency` is 4
/// (`CodeParams::effective_max_concurrency`), so two arrivals close enough
/// together run as two overlapping subprocesses. The earlier body read the
/// whole lane file, appended to what it had read and wrote it back — the last
/// writer then erased every receipt that had arrived while it was working, and
/// a wait on that lane spent its whole window on a lane that had in fact
/// delivered (GH #587, measured there; GH #588, the same form here).
///
/// A single `O_APPEND` write places each line whole and at the end instead, so
/// no execution can observe — let alone overwrite — another one's, and the
/// return value is checked so a short write falls loudly rather than leaving
/// half a line lying there. A reader that meets a line mid-flight fails to
/// parse it and retries, which is why an arrival can never be miscounted.
fn flag_cell(dir: &str) -> Value {
    json!({
        "cell": {"type": "code"},
        "params": {"runner": "python3", "flag_dir": dir, "sandbox": {"trust": "trusted"},
                   "script_inline": r#"
import sys, json, os
doc = json.load(sys.stdin)
hop = (doc["envelope"].get("header") or {}).get("hop") or {}
path = os.path.join(doc["params"]["flag_dir"], str(hop.get("route") or "unknown") + ".jsonl")
blob = (json.dumps({"hop": hop}) + "\n").encode("utf-8")
fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o644)
try:
    written = os.write(fd, blob)
finally:
    os.close(fd)
if written != len(blob):
    sys.exit("short write: %d of %d bytes" % (written, len(blob)))
sys.stdout.write(json.dumps([]))
"#},
        "contract": {"version": "1.0.0", "settings": {}, "multi_send_capable": true,
                     "emits": {}, "consumes": {}}
    })
}

/// The shell the member is grown into: a members container, and a flag cell that
/// takes every lane the member level raises.
async fn boot(
    td: &tempfile::TempDir,
    flag_dir: &std::path::Path,
    fence: &std::path::Path,
) -> ColonyHandle {
    let root = td.path();
    copy_tree(&repo("templates"), &root.join("templates"));
    // The keeper's nightly close sweep, pushed to a date this run cannot reach.
    // It was a `KEEPER_NIGHT_CRON` line in the `.env` below until GH #138: the
    // schedule is a LITERAL of `session-keeper/night`'s own params now, so such
    // a line is read by nothing at all -- the sweep would fire into this run and
    // nobody would say so. The library copy is this tree's own, so writing the
    // key into it is what an `override_params` entry does to a staged config
    // (`crates/meclaw-cells/tests/gh138_keeper_summarizer_dispatcher_params.rs`
    // is the proof that the timer plans on what it finds there).
    meclaw_testing::quiet_keeper_night(&root.join("templates/session-keeper"));
    // GH #555 — the keeper four levels down writes its OWN ledger, inside the
    // fence its store declares. A generation is grown from the library rather
    // than from a manifest this file writes (that is the whole of GH #476), so
    // the fence is set on the library copy this colony instantiates from: the
    // shipped default is an absolute path outside this tempdir, and a test that
    // wrote there would measure the machine it runs on.
    // GH #1659: every curator's ledger writes its wall inside the same fence.
    for rel in [
        "templates/session-keeper/sessions/config.json",
        "templates/curator/ledger/config.json",
    ] {
        let p = root.join(rel);
        let mut cfg: Value = from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        cfg["params"]["transfer"]["base_path"] = json!(fence.to_str().unwrap());
        write_json(&p, &cfg);
    }
    std::fs::create_dir_all(flag_dir).unwrap();
    let lanes = [
        "answer",
        "ack",
        "reject",
        "error",
        "write",
        "turn_write",
        "prune",
        "build",
        "close_report",
        "export_done",
        "dump",
        "pack_ack",
    ];
    let mut edges = vec![
        json!({"from": ".", "to": "./members",
               "condition": "has(hop.route) && hop.route == 'in_turn'"}),
        json!({"from": ".", "to": "./members",
               "condition": "has(hop.route) && hop.route == 'in_export'"}),
        json!({"from": ".", "to": "./members",
               "condition": "has(hop.route) && hop.route == 'in_import'"}),
    ];
    for lane in lanes {
        edges.push(json!({"from": "./members", "to": "./flag",
                          "condition": format!("has(hop.route) && hop.route == '{lane}'")}));
    }
    write_json(
        &root.join("main/config.json"),
        &json!({"cell": {"type": "hive"}, "params": {"graph": {"edges": edges}}}),
    );
    write_json(
        &root.join("main/members/config.json"),
        &json!({"cell": {"type": "hive"}}),
    );
    write_json(
        &root.join("main/flag/config.json"),
        &flag_cell(flag_dir.to_str().unwrap()),
    );
    std::fs::write(root.join(".env"), dummy_env(&root.join("templates"))).unwrap();

    let h = ColonyHandle::new_with_factories_at(td, factories());
    let (ack_tx, ack_rx) = oneshot::channel();
    h.inbox_tx
        .send(ColonyMsg::RescanTemplates {
            templates_root: root.join("templates"),
            ack: ack_tx,
        })
        .await
        .expect("rescan");
    ack_rx
        .await
        .expect("rescan ack")
        .expect("GH #440: the rescan must not have aborted");
    bootstrap_from_filesystem(root, &registry(), &h.runtime())
        .await
        .expect("the shell must boot");
    h
}

async fn apply(h: &ColonyHandle, payload: Value) -> MutationDoorOutcome {
    let (ack_tx, ack_rx) = oneshot::channel();
    h.inbox_tx
        .send(ColonyMsg::MutationDoor {
            payload,
            reply_to: None,
            trace_id: Uuid::now_v7(),
            parent_message_id: Uuid::now_v7(),
            ack: ack_tx,
        })
        .await
        .expect("send manifest");
    ack_rx.await.expect("manifest ack")
}

/// The container wiring `examples/memory-import/build_import.py` writes, read
/// from the shipped script rather than repeated here. The member's own level is
/// not what this file is measuring — the generation inside it is.
fn container_edges() -> Vec<Value> {
    let out = std::process::Command::new("python3")
        .arg("-c")
        .arg(format!(
            "import json, runpy, sys\n\
             m = runpy.run_path({})\n\
             sys.stdout.write(json.dumps(m['edges']({})))\n",
            meclaw_core::serde_json::to_string(
                repo("examples/memory-import/build_import.py")
                    .to_str()
                    .unwrap()
            )
            .unwrap(),
            meclaw_core::serde_json::to_string(MEMBER).unwrap(),
        ))
        .output()
        .expect("python3");
    assert!(
        out.status.success(),
        "build_import.edges() did not run: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    from_str(&String::from_utf8_lossy(&out.stdout)).expect("edges are json")
}

fn member_manifest(export_dir: &std::path::Path) -> Value {
    // Since GH #555 an instance says ONE thing about files: the fence each
    // holder's own store writes inside. There is no cell to relax and no
    // sandbox to substitute — the writer is the substrate.
    let mut over = json!({"memory-hive/clock": quiet_night(),
                          "affinity/clock": quiet_push()});
    for (hive, cell) in [
        ("memory-hive", "store"),
        ("affinity", "store"),
        ("firewall", "rules"),
    ] {
        over[format!("{hive}/{cell}")] =
            json!({"transfer": {"base_path": export_dir.to_str().unwrap()}});
    }
    json!({"manifest": [{
        // The declaration stands AT the container it grows into (GH #503),
        // which is the form `build_import.py` writes and the form
        // `container_edges()` above is spelled in: `.` is `/members`, the
        // member is named bare, and the path it lands at is unchanged.
        "scope": "/members",
        "diff": {
            "add_nodes": [{"name": MEMBER, "template": "member@2.12.0",
                           "override_params": over}],
            "add_edges": container_edges(),
        }
    }]})
}

/// One generation, as a WISH. Nothing about the wiring is typed out here: the
/// node and all fourteen edges come out of `grow_level`, which is the whole
/// point of the file.
fn grown_generation(name: &str) -> Value {
    let decl = grow_level(json!({
        "scope": format!("/members/{MEMBER}"), "level": "assistant", "name": name,
        "template": "assistant@4.1.3",
        // The three brains of a generation are the doubles named in the header,
        // and a `ctx` key is still required: the model is a RESOLVED literal in
        // the template's `requires`, and the mutation refuses a generation whose
        // brain has no name for what it infers with, double or not.
        "ctx": {"model": "double/no-network", "model_fast": "double/no-network",
                "model_surface": "double/no-network"}}));
    json!({"manifest": [decl]})
}

// ══════════════════════════════════════════════════════════════════ waiting

async fn dead_letters(h: &ColonyHandle) -> Vec<(String, String, String)> {
    h.drain_dead_letters()
        .await
        .iter()
        .map(|d| {
            (
                d.sender_path.as_str().to_string(),
                d.resolved_target.as_str().to_string(),
                d.reason.as_code().to_string(),
            )
        })
        .collect()
}

async fn wait_for(p: &std::path::Path, what: &str, h: &ColonyHandle) {
    wait::until_some_with(
        &format!("{what} arrives at {}", p.display()),
        move || {
            let here = p.exists().then_some(());
            async move { here }
        },
        move || async move { format!("dead letters: {:?}", dead_letters(h).await) },
    )
    .await
}

/// The recorder's append log for one lane.
fn lane_file(flags: &std::path::Path, lane: &str) -> std::path::PathBuf {
    flags.join(format!("{lane}.jsonl"))
}

/// Every message the recorder has finished placing on that lane. A line that is
/// still being placed does not parse and is simply not there yet.
fn lane_entries(p: &std::path::Path) -> Vec<Value> {
    std::fs::read_to_string(p)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| from_str::<Value>(l).ok())
        .collect()
}

fn send_at(
    target: &str,
    route: &str,
    hop_extra: &[(&str, Value)],
    ctx: &[(&str, Value)],
) -> Message {
    let mut hop = Map::new();
    hop.insert("route".to_string(), json!(route));
    for (k, v) in hop_extra {
        hop.insert((*k).to_string(), v.clone());
    }
    let mut context = Map::new();
    for (k, v) in ctx {
        context.insert((*k).to_string(), v.clone());
    }
    MessageBuilder::new(Path::new(target))
        .hop(hop)
        .context(context)
        .body(Body::Inline(json!({"messages": []})))
        .build()
}

// ══════════════════════════════════════════════════════════════════ the run

/// Wait until the recorder holds at least `want` entries on one lane that match.
async fn wait_lane(
    flags: &std::path::Path,
    lane: &str,
    want: usize,
    keep: impl Fn(&Value) -> bool,
    h: &ColonyHandle,
) -> Vec<Value> {
    let keep = &keep;
    let matching = move || -> Vec<Value> {
        lane_entries(&lane_file(flags, lane))
            .into_iter()
            .filter(|e| keep(e))
            .collect()
    };
    wait::until_some_with(
        &format!("`{lane}` holds {want} matching entr(y/ies)"),
        move || {
            let got = matching();
            async move { (got.len() >= want).then_some(got) }
        },
        move || async move {
            format!(
                "{} matching -- dead letters: {:?}",
                matching().len(),
                dead_letters(h).await
            )
        },
    )
    .await
}

fn shipped() -> bool {
    [
        "templates/builder/recipes/config.json",
        "templates/member/config.json",
        "templates/assistant/config.json",
        "templates/talky/config.json",
        "templates/cogny/config.json",
        "templates/curator/config.json",
        "templates/curator/ledger/config.json",
        "examples/memory-import/build_import.py",
    ]
    .iter()
    .all(|rel| repo(rel).is_file())
}

/// The ledger `cell.db` of one curator of one generation.
fn ledger_db(td: &tempfile::TempDir, agent: &str, curator: &str) -> std::path::PathBuf {
    td.path().join(format!(
        "main/members/{MEMBER}/assistants/{agent}/{curator}/ledger/cell.db"
    ))
}

/// The hash a curator's own wall row carries: 64 hex digits, one per curator.
fn hash_for(curator: &str) -> String {
    let n = CURATORS.iter().position(|c| *c == curator).unwrap() + 1;
    format!("{n:02x}c1659{:057x}", n)
}

/// One row of its own on one curator's wall, written beside the running store.
fn grow_wall(db: &std::path::Path, curator: &str) {
    let conn = rusqlite::Connection::open(db).unwrap();
    conn.busy_timeout(RECV_TIMEOUT).unwrap();
    let cols: Vec<(String, String)> = conn
        .prepare("SELECT name, COALESCE(type, '') FROM pragma_table_info('wall') ORDER BY cid")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert!(!cols.is_empty(), "{db:?} has no wall");
    let names = cols
        .iter()
        .map(|(c, _)| format!("\"{c}\""))
        .collect::<Vec<_>>()
        .join(",");
    let marks = (1..=cols.len())
        .map(|n| format!("?{n}"))
        .collect::<Vec<_>>()
        .join(",");
    let vals: Vec<rusqlite::types::Value> = cols
        .iter()
        .map(|(c, ty)| {
            use rusqlite::types::Value as V;
            match c.as_str() {
                "hash" => V::Text(hash_for(curator)),
                "seq" => V::Integer(1_792_051_200_000_000),
                "kind" => V::Text("user".into()),
                "audience_set" => V::Text(AUDIENCE.into()),
                "session_id" => V::Text(format!("{curator}:s1")),
                "turn_id" => V::Text(format!("{curator}:s1#0")),
                "at" | "turn_at" => V::Text("2026-10-11T08:00:00.000000Z".into()),
                "final" => V::Integer(1),
                _ if ty.to_ascii_uppercase().starts_with("INT") => V::Integer(0),
                _ => V::Text(String::new()),
            }
        })
        .collect();
    conn.execute(
        &format!("INSERT INTO wall ({names}) VALUES ({marks})"),
        rusqlite::params_from_iter(vals),
    )
    .unwrap_or_else(|e| panic!("{curator}: {e}"));
}

fn hashes(db: &std::path::Path) -> Vec<String> {
    rows(db, "SELECT hash FROM wall ORDER BY hash")
        .into_iter()
        .map(|r| r[0].clone())
        .collect()
}

fn is_curator(e: &Value) -> bool {
    e["hop"]["export_hive"]
        .as_str()
        .is_some_and(|s| s.ends_with("/curator"))
}

/// One export of `scribe`, waited for: every curator's marker and its word.
async fn export(
    h: &ColonyHandle,
    flags: &std::path::Path,
    fence: &std::path::Path,
    run: &str,
    seen: usize,
) {
    h.send(send_at(
        &format!("/members/{MEMBER}"),
        "in_export",
        &[("export_to", json!(run))],
        &[("assistant", json!(SCRIBE))],
    ))
    .await;
    for curator in CURATORS {
        wait_for(
            &fence.join(run).join(curator).join("seed/export_final.json"),
            &format!("the marker of {curator}'s wall"),
            h,
        )
        .await;
    }
    wait_lane(flags, "export_done", seen + CURATORS.len(), is_curator, h).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn each_curator_of_a_member_exports_its_own_wall() {
    if !shipped() {
        return;
    }
    let td = tempfile::TempDir::new().unwrap();
    let flags = td.path().join("flags");
    let fence = td.path().join("exports");
    std::fs::create_dir_all(&fence).unwrap();
    let h = boot(&td, &flags, &fence).await;
    let outcome = apply(&h, member_manifest(&fence)).await;
    assert!(
        outcome.is_committed(),
        "the shipped member must commit; got {outcome:?}"
    );
    for name in [SCRIBE, COACH] {
        let outcome = apply(&h, grown_generation(name)).await;
        assert!(
            outcome.is_committed(),
            "{name} must commit; got {outcome:?}"
        );
    }

    // ── a first export: it reaches every curator, and wakes its ledger ──────
    export(&h, &flags, &fence, RUN, 0).await;
    for curator in CURATORS {
        grow_wall(&ledger_db(&td, SCRIBE, curator), curator);
    }

    // ── the export that counts: each wall in its own directory ──────────────
    export(&h, &flags, &fence, RUN2, CURATORS.len()).await;
    let run = fence.join(RUN2);
    for curator in CURATORS {
        let wall = std::fs::read_to_string(run.join(curator).join("seed/wall.jsonl"))
            .unwrap_or_else(|e| panic!("{curator}'s wall: {e}"));
        for other in CURATORS {
            assert_eq!(
                wall.contains(&hash_for(other)),
                other == curator,
                "{curator}'s directory must carry its own row and no other ({other}): {wall}"
            );
        }
    }
    let done = wait_lane(&flags, "export_done", 2 * CURATORS.len(), is_curator, &h).await;
    let mut said: Vec<(String, String)> = done[CURATORS.len()..]
        .iter()
        .map(|e| {
            (
                e["hop"]["export_hive"].as_str().unwrap_or("").to_string(),
                e["hop"]["seed_dir"].as_str().unwrap_or("").to_string(),
            )
        })
        .collect();
    said.sort();
    let mut want: Vec<(String, String)> = CURATORS
        .iter()
        .map(|c| (c.to_string(), format!("{RUN2}/{c}/seed")))
        .collect();
    want.sort();
    assert_eq!(
        said, want,
        "each curator says export_done for itself, under its path"
    );
    let marker: Value = from_str(
        &std::fs::read_to_string(run.join("talky/curator/seed/export_final.json")).unwrap(),
    )
    .unwrap();
    assert!(
        marker["tables"].as_array().is_some_and(|t| !t.is_empty()),
        "{marker}"
    );

    // ── the way back in: coach receives each wall at the same path ──────────
    for curator in CURATORS {
        h.send(send_at(
            &format!("/members/{MEMBER}"),
            "in_import",
            &[
                ("import_hive", json!(curator)),
                ("import_from", json!(RUN2)),
            ],
            &[("assistant", json!(COACH))],
        ))
        .await;
    }
    let dumps = wait_lane(&flags, "dump", CURATORS.len(), is_curator, &h).await;
    let mut landed: Vec<String> = dumps
        .iter()
        .map(|e| e["hop"]["export_hive"].as_str().unwrap_or("").to_string())
        .collect();
    landed.sort();
    let mut names: Vec<String> = CURATORS.iter().map(|c| c.to_string()).collect();
    names.sort();
    assert_eq!(landed, names, "each part reached one curator: {dumps:?}");
    for curator in CURATORS {
        assert_eq!(
            hashes(&ledger_db(&td, COACH, curator)),
            vec![hash_for(curator)],
            "coach's {curator} holds the wall of scribe's {curator} and nothing else"
        );
        assert_eq!(
            hashes(&ledger_db(&td, SCRIBE, curator)),
            vec![hash_for(curator)],
            "the import was addressed to coach and left scribe's {curator} as it was"
        );
    }
    assert!(
        !lane_file(&flags, "reject").exists() && !lane_file(&flags, "error").exists(),
        "a walk refused something: {:?} {:?}",
        lane_entries(&lane_file(&flags, "reject")),
        lane_entries(&lane_file(&flags, "error"))
    );
    let dl = dead_letters(&h).await;
    assert!(dl.is_empty(), "the transfer dead-lettered; got {dl:?}");
    h.shutdown().await;
}

fn is_refusal(e: &Value) -> bool {
    e["hop"]["reject_reason"].as_str() == Some("wall_not_empty")
}

/// I1 of the review (GH #1659): a refused import reaches the member's door
/// with its reason and the name of the curator that refused it. Every curator
/// of `scribe` holds a row, so each import of the set it exported meets a wall
/// that is not empty: the door hears `error` three times, each carrying
/// `hop.reject_reason` `wall_not_empty`, `hop.export_hive` the curator's
/// path and `hop.port_run` (the transfer's refusal, told apart from a turn's),
/// and no wall moved.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_import_tells_the_door_why_and_which_curator() {
    if !shipped() {
        return;
    }
    let td = tempfile::TempDir::new().unwrap();
    let flags = td.path().join("flags");
    let fence = td.path().join("exports");
    std::fs::create_dir_all(&fence).unwrap();
    let h = boot(&td, &flags, &fence).await;
    let outcome = apply(&h, member_manifest(&fence)).await;
    assert!(
        outcome.is_committed(),
        "the shipped member must commit; got {outcome:?}"
    );
    let outcome = apply(&h, grown_generation(SCRIBE)).await;
    assert!(
        outcome.is_committed(),
        "{SCRIBE} must commit; got {outcome:?}"
    );

    export(&h, &flags, &fence, RUN, 0).await;
    for curator in CURATORS {
        grow_wall(&ledger_db(&td, SCRIBE, curator), curator);
    }
    for curator in CURATORS {
        h.send(send_at(
            &format!("/members/{MEMBER}"),
            "in_import",
            &[("import_hive", json!(curator)), ("import_from", json!(RUN))],
            &[("assistant", json!(SCRIBE))],
        ))
        .await;
    }
    let refused = wait_lane(&flags, "error", CURATORS.len(), is_refusal, &h).await;
    let mut who: Vec<String> = refused
        .iter()
        .map(|e| e["hop"]["export_hive"].as_str().unwrap_or("").to_string())
        .collect();
    who.sort();
    let mut names: Vec<String> = CURATORS.iter().map(|c| c.to_string()).collect();
    names.sort();
    assert_eq!(
        who, names,
        "each refusal names the curator that refused it: {refused:?}"
    );
    for e in &refused {
        assert!(
            e["hop"].get("port_run").is_some(),
            "a transfer refusal carries hop.port_run: {e}"
        );
    }
    for curator in CURATORS {
        assert_eq!(
            hashes(&ledger_db(&td, SCRIBE, curator)),
            vec![hash_for(curator)],
            "a refused import wrote nothing into {curator}"
        );
    }
    assert!(
        lane_entries(&lane_file(&flags, "dump"))
            .iter()
            .all(|e| !is_curator(e)),
        "a refused import has no dump: {:?}",
        lane_entries(&lane_file(&flags, "dump"))
    );
    h.shutdown().await;
}
