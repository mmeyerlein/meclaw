//! GH #1659 -- a curator's wall leaves its colony as a seed set and comes
//! back into a fresh one, row for row, and the search finds what came back.
//!
//! Until now a rebirth moved four holders (memory-hive, affinity, firewall,
//! session-keeper) and left the curator's ledger behind: the wall, its blocks,
//! the marks and the hive's pointers stayed in the old colony, so the memory
//! kept episodes whose raw words were gone. `./ledger` now declares the fence
//! of the substrate's `transfer` slot (`params.transfer.base_path`, the same
//! param the memory-hive's store carries) and `./porter` names the walk and its
//! keys -- one message out on `in_export`, one message in on `in_import`.
//!
//! The two curators stand at `/old/m/curator` and `/new/m/curator`: the same
//! node under the same level, which is what a reborn colony is, so both
//! porters file the wall under the same name (`m/curator`).
//!
//! Three properties, one per way this could look finished and be wrong:
//!
//! * **The wall reads the same.** Every table of the walk, every column,
//!   compared as data, each table carrying rows -- a total would be satisfied
//!   by one table that moved and eleven that stayed empty on both sides.
//! * **The search finds an imported row.** `history_search` reaches its rows
//!   through the ledger's full-text index over `blocks`; a row that landed
//!   without its index entry is a row no model can find.
//! * **`seq`, hash and times are the ones the old wall had**, not minted
//!   anew: the memory's references into the wall hang on them.
//!
//! Guarded like every template-reading test (GH #49): a tree that does not
//! carry the library is skipped, never judged.

use meclaw_cells::LlmCellFactory;
use meclaw_cells::code::CodeCellFactory;
use meclaw_cells::store::StoreCellFactory;
use meclaw_cells::timer::TimerCellFactory;
use meclaw_colony::{
    CellFactory, CellFactoryRegistry, ColonyMsg, MutationDoorOutcome, bootstrap_from_filesystem,
};
use meclaw_core::serde_json::{Map, Value, from_str, json, to_string_pretty};
use meclaw_core::{Body, MessageBuilder, Path, Uuid};
use meclaw_testing::ColonyHandle;
use meclaw_testing::deadline::HANG;
use meclaw_testing::wait;
use std::sync::Arc;
use tokio::sync::oneshot;

/// The directory of ONE run, named by the caller and passed through untouched.
const RUN: &str = "run-1659";
/// The name both porters file the wall under: the curator node and its level.
const NODE: &str = "m/curator";
const AUDIENCE: &str = r#"["member:alex"]"#;
const SESSION: &str = "gh1659-room:s1";
/// The words the search has to find on the other side.
const HERON: &str = "the blue heron came back to the pond";
/// A second round on the same wall: its rows must stay out of the first's.
const OTHER: &str = r#"["member:sam"]"#;
/// Rows written into every table of the source ledger.
const ROWS: usize = 2;
/// The first `seq` of the source wall: a fixed instant, microseconds.
const SEQ0: i64 = 1_792_051_200_000_000;

fn repo(rel: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

fn shipped() -> bool {
    [
        "templates/curator/config.json",
        "templates/curator/ledger/config.json",
    ]
    .iter()
    .all(|rel| repo(rel).is_file())
}

/// The walk the shipped porter names -- read off the shipped config, so this
/// test cannot measure a walk of its own invention.
fn walk() -> Vec<String> {
    let path = repo("templates/curator/porter/config.json");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        // Before the porter exists the walk is every table the ledger declares.
        let led: Value = from_str(
            &std::fs::read_to_string(repo("templates/curator/ledger/config.json")).unwrap(),
        )
        .unwrap();
        return led["params"]["schema"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
    };
    let cfg: Value = from_str(&raw).expect("the porter is json");
    let script = cfg["params"]["script_inline"]
        .as_str()
        .expect("the porter is a script cell");
    let start = script.find("WALK = [").expect("the porter names a WALK");
    let end = script[start..].find(']').expect("WALK is a list") + start;
    script[start + 7..=end]
        .replace('\n', " ")
        .trim_matches(|c| c == '[' || c == ']' || c == ' ')
        .split(',')
        .map(|s| s.trim().trim_matches('"').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn factories() -> Vec<(String, Arc<dyn CellFactory>)> {
    vec![
        (
            "code".to_string(),
            Arc::new(CodeCellFactory) as Arc<dyn CellFactory>,
        ),
        ("store".to_string(), Arc::new(StoreCellFactory)),
        ("timer".to_string(), Arc::new(TimerCellFactory)),
        ("llm".to_string(), Arc::new(LlmCellFactory)),
    ]
}

fn registry() -> CellFactoryRegistry {
    let mut r = CellFactoryRegistry::new();
    for (name, f) in factories() {
        r.insert(name, f);
    }
    r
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

fn write_json(path: &std::path::Path, v: &Value) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, to_string_pretty(v).unwrap()).unwrap();
}

/// Every `${VAR}` the library references WITHOUT a default, bound to a dummy.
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
    names
        .into_iter()
        .map(|n| format!("{n}=dummy-{n}\n"))
        .collect()
}

/// A code cell that appends every message it is handed to one file per lane
/// (GH #587: one `O_APPEND` write, never a read-modify-write).
fn flag_cell(dir: &str) -> Value {
    json!({
        "cell": {"type": "code"},
        "params": {"runner": "python3", "flag_dir": dir, "sandbox": {"trust": "trusted"},
                   "script_inline": r#"
import sys, json, os
doc = json.load(sys.stdin)
hop = (doc["envelope"].get("header") or {}).get("hop") or {}
body = doc.get("body") or {}
path = os.path.join(doc["params"]["flag_dir"], str(hop.get("route") or "unknown") + ".jsonl")
blob = (json.dumps({"hop": hop, "messages": body.get("messages") or []}) + "\n").encode("utf-8")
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

/// The lanes a curator answers a transfer or a tool call on.
const LANES: [&str; 5] = ["export_done", "dump", "reject", "tool_result", "stats"];

/// Two levels, `old/m` and `new/m`, each with a flag cell; the curators
/// arrive through the mutation door, with the edges to their flag.
async fn boot(td: &tempfile::TempDir) -> ColonyHandle {
    let root = td.path();
    copy_tree(&repo("templates"), &root.join("templates"));
    // A grown subtree is active only where an edge crosses into it, level by
    // level from the root -- an island stays inactive.
    let down = |to: &str| json!({"from": ".", "to": to, "condition": "has(hop.route)"});
    write_json(
        &root.join("main/config.json"),
        &json!({"cell": {"type": "hive"},
                "params": {"graph": {"edges": [down("./old"), down("./new")]}}}),
    );
    for side in ["old", "new"] {
        write_json(
            &root.join(format!("main/{side}/config.json")),
            &json!({"cell": {"type": "hive"}, "params": {"graph": {"edges": [down("./m")]}}}),
        );
        write_json(
            &root.join(format!("main/{side}/m/config.json")),
            &json!({"cell": {"type": "hive"}}),
        );
        let flags = root.join(format!("flags/{side}"));
        std::fs::create_dir_all(&flags).unwrap();
        write_json(
            &root.join(format!("main/{side}/m/flag/config.json")),
            &flag_cell(flags.to_str().unwrap()),
        );
    }
    std::fs::create_dir_all(root.join("fence")).unwrap();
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
    for side in ["old", "new"] {
        let outcome = apply(&h, curator_manifest(side, &root.join("fence"))).await;
        assert!(
            outcome.is_committed(),
            "growing the shipped curator at /{side}/m must commit; got {outcome:?}"
        );
    }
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

/// One shipped curator, with the one thing an instance has to say about files:
/// the fence its ledger writes inside.
fn curator_manifest(side: &str, fence: &std::path::Path) -> Value {
    let cond = LANES
        .iter()
        .map(|l| format!("hop.route == '{l}'"))
        .collect::<Vec<_>>()
        .join(" || ");
    let version = from_str::<Value>(
        &std::fs::read_to_string(repo("templates/curator/template.json")).unwrap(),
    )
    .unwrap()["version"]
        .as_str()
        .unwrap()
        .to_string();
    json!({"manifest": [{"scope": format!("/{side}/m"), "ctx": {"model": "gh1659-model"}, "diff": {
        "add_nodes": [{"name": "curator", "template": format!("curator@{version}"),
                       "override_params": {"ledger": {"transfer": {
                           "base_path": fence.to_str().unwrap()}}}}],
        "add_edges": [{"from": "./curator", "to": "./flag",
                       "condition": format!("has(hop.route) && ({cond})")},
                      {"from": ".", "to": "./curator",
                       "condition": "has(hop.route) && (hop.route == 'in_export' || \
                                     hop.route == 'in_import' || hop.route == 'in_history_call' || \
                                     hop.route == 'in_stats')"}]}}]})
}

fn ledger_db(root: &std::path::Path, side: &str) -> std::path::PathBuf {
    root.join(format!("main/{side}/m/curator/ledger/cell.db"))
}

/// One read of the ledger through the curator's own door (`in_stats`, read
/// only), so its store wakes and creates its tables before anything is
/// written beside it.
async fn wake_ledger(h: &ColonyHandle, root: &std::path::Path, side: &str) {
    lane(
        h,
        side,
        json!({"route": "in_stats", "stats_tag": "gh1659-wake",
               "stats_from": "2026-10-01T00:00:00Z", "stats_to": "2026-10-02T00:00:00Z",
               "stats_kinds": "[\"calls\"]"}),
        json!({}),
        json!({"messages": []}),
    )
    .await;
    wait_lane(h, root, side, "stats").await;
}

/// The ledger's tables, once its store has created them.
async fn wait_ledger(h: &ColonyHandle, db: &std::path::Path) {
    wait::until_some_with(
        &format!("the ledger at {db:?} creates its tables"),
        move || {
            let done = matches!(ledger_tables(db), Ok(3)).then_some(());
            async move { done }
        },
        move || async move {
            let dir = db.parent().unwrap();
            let names = |d: &std::path::Path| -> Vec<String> {
                std::fs::read_dir(d)
                    .map(|rd| {
                        rd.flatten()
                            .map(|e| e.file_name().to_string_lossy().into_owned())
                            .collect()
                    })
                    .unwrap_or_default()
            };
            format!(
                "{:?}; curator: {:?}; ledger: {:?} -- dead letters: {:?}",
                ledger_tables(db),
                names(dir.parent().unwrap()),
                names(dir),
                h.drain_dead_letters()
                    .await
                    .iter()
                    .map(|d| (
                        d.sender_path.as_str().to_string(),
                        d.resolved_target.as_str().to_string(),
                        d.reason.as_code()
                    ))
                    .collect::<Vec<_>>()
            )
        },
    )
    .await
}

/// How many of the ledger's three tables its store has created.
fn ledger_tables(db: &std::path::Path) -> rusqlite::Result<i64> {
    rusqlite::Connection::open(db).and_then(|conn| {
        conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name IN \
             ('wall', 'blocks', 'snapshots')",
            [],
            |r| r.get::<_, i64>(0),
        )
    })
}

/// Columns of one table with their declared type, in table order.
fn columns(conn: &rusqlite::Connection, table: &str) -> Vec<(String, String)> {
    conn.prepare("SELECT name, COALESCE(type, '') FROM pragma_table_info(?1) ORDER BY cid")
        .unwrap()
        .query_map([table], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// The hash of row `i`: 64 hex digits whose short id (the first twelve)
/// differs from row to row.
fn hash_of(i: usize) -> String {
    format!("{:02x}a1659{:057x}", i + 1, i + 1)
}

fn text_of(i: usize) -> &'static str {
    if i == 0 {
        HERON
    } else {
        "a quiet afternoon in the garden"
    }
}

fn at_of(i: usize) -> String {
    format!("2026-10-1{}T08:00:00.000000Z", i + 1)
}

/// One value per column of row `i` of `table`: the columns that tie the
/// tables together get the values a real ledger would give them, every other
/// one a value of its own type that names its table, column and row.
fn value_of(table: &str, col: &str, ty: &str, i: usize) -> rusqlite::types::Value {
    value_in(table, col, ty, i, AUDIENCE, text_of(i))
}

/// `value_of` for a row said to `audience` in the words `text`.
fn value_in(
    table: &str,
    col: &str,
    ty: &str,
    i: usize,
    audience: &str,
    text: &str,
) -> rusqlite::types::Value {
    use rusqlite::types::Value as V;
    let element = json!({"origin": "user", "text": text, "type": "text"}).to_string();
    let int = ty.to_ascii_uppercase().starts_with("INT");
    match (table, col) {
        (_, "hash") => V::Text(hash_of(i)),
        ("blocks", "body") => V::Text(element),
        ("blocks", "chars") => V::Integer(text.len() as i64),
        ("blocks", "kind") | ("wall", "kind") => V::Text("user".into()),
        (_, "seq") => V::Integer(SEQ0 + i as i64),
        (_, "session_id") => V::Text(SESSION.into()),
        (_, "turn_id") => V::Text(format!("{SESSION}#{i}")),
        (_, "audience_set") => V::Text(audience.into()),
        (_, "at") | (_, "first_seen") | (_, "turn_at") | (_, "started_at") => V::Text(at_of(i)),
        ("wall", "final") => V::Integer(1),
        ("wall", "failed") => V::Integer(0),
        ("wall", "iter") | ("wall", "nth") => V::Integer(0),
        _ if int => V::Integer(1000 + i as i64),
        _ => V::Text(format!("{table}-{col}-{i}")),
    }
}

/// `ROWS` rows into every table of the walk of the source ledger, written
/// beside the running store (the full-text triggers fire on this connection
/// as on the store's own: `blocks` is indexed with SQLite's own trigram).
fn grow_source(db: &std::path::Path) {
    grow_with(db, &|i| (AUDIENCE, text_of(i)));
}

/// `grow_source` with the round and the words of each row chosen by the caller.
fn grow_with(db: &std::path::Path, row: &dyn Fn(usize) -> (&'static str, &'static str)) {
    let conn = rusqlite::Connection::open(db).unwrap();
    conn.busy_timeout(HANG).unwrap();
    for table in walk() {
        let cols = columns(&conn, &table);
        assert!(!cols.is_empty(), "the ledger has no table {table}");
        let names = cols
            .iter()
            .map(|(c, _)| format!("\"{c}\""))
            .collect::<Vec<_>>()
            .join(",");
        let marks = (1..=cols.len())
            .map(|n| format!("?{n}"))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!("INSERT INTO \"{table}\" ({names}) VALUES ({marks})");
        for i in 0..ROWS {
            let vals: Vec<rusqlite::types::Value> = cols
                .iter()
                .map(|(c, ty)| {
                    let (audience, text) = row(i);
                    value_in(&table, c, ty, i, audience, text)
                })
                .collect();
            conn.execute(&sql, rusqlite::params_from_iter(vals))
                .unwrap_or_else(|e| panic!("{table} row {i}: {e}"));
        }
    }
}

/// Every row of one table, every column, sorted.
fn rows_of(db: &std::path::Path, table: &str) -> Vec<Vec<String>> {
    let conn =
        rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap_or_else(|e| panic!("{}: {e}", db.display()));
    let cols: Vec<String> = columns(&conn, table).into_iter().map(|(c, _)| c).collect();
    assert!(!cols.is_empty(), "{table} does not exist in {db:?}");
    let sql = format!(
        "SELECT {} FROM \"{table}\"",
        cols.iter()
            .map(|c| format!("CAST(COALESCE(\"{c}\", '') AS TEXT)"))
            .collect::<Vec<_>>()
            .join(",")
    );
    let mut st = conn.prepare(&sql).unwrap();
    let mut out: Vec<Vec<String>> = st
        .query_map([], |r| {
            (0..cols.len())
                .map(|i| r.get::<_, String>(i))
                .collect::<rusqlite::Result<Vec<String>>>()
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    out.sort();
    out
}

fn lane_entries(root: &std::path::Path, side: &str, lane: &str) -> Vec<Value> {
    std::fs::read_to_string(root.join(format!("flags/{side}/{lane}.jsonl")))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| from_str::<Value>(l).ok())
        .collect()
}

async fn wait_lane(h: &ColonyHandle, root: &std::path::Path, side: &str, lane: &str) -> Value {
    wait_nth(h, root, side, lane, 0).await
}

/// The `n`th entry (from 0) on one lane of one side.
async fn wait_nth(
    h: &ColonyHandle,
    root: &std::path::Path,
    side: &str,
    lane: &str,
    n: usize,
) -> Value {
    wait::until_some_with(
        &format!("entry {n} on `{lane}` of /{side}/m"),
        move || {
            let v = lane_entries(root, side, lane).into_iter().nth(n);
            async move { v }
        },
        move || async move {
            let seen: Vec<(&str, Vec<Value>)> = LANES
                .iter()
                .map(|l| (*l, lane_entries(root, side, l)))
                .collect();
            format!(
                "lanes: {seen:?} -- dead letters: {:?}",
                h.drain_dead_letters()
                    .await
                    .iter()
                    .map(|d| (
                        d.sender_path.as_str().to_string(),
                        d.resolved_target.as_str().to_string(),
                        d.reason.as_code()
                    ))
                    .collect::<Vec<_>>()
            )
        },
    )
    .await
}

async fn lane(h: &ColonyHandle, side: &str, hop: Value, ctx: Value, body: Value) {
    let hop: Map<String, Value> = hop.as_object().cloned().unwrap();
    let ctx: Map<String, Value> = ctx.as_object().cloned().unwrap();
    h.send(
        MessageBuilder::new(Path::new(&format!("/{side}/m/curator")))
            .hop(hop)
            .context(ctx)
            .body(Body::Inline(body))
            .build(),
    )
    .await;
}

/// The whole round trip: grow the old wall, export it, import it into the
/// new, empty one. Hands back the colony, the export receipt and the import
/// receipt.
async fn round_trip(td: &tempfile::TempDir) -> (ColonyHandle, Value, Value) {
    round_trip_with(td, grow_source).await
}

/// The old wall, grown by `grow` and exported. Hands back the colony and the
/// export receipt.
async fn export_old(td: &tempfile::TempDir, grow: fn(&std::path::Path)) -> (ColonyHandle, Value) {
    let root = td.path();
    let h = boot(td).await;
    wake_ledger(&h, root, "old").await;
    wait_ledger(&h, &ledger_db(root, "old")).await;
    grow(&ledger_db(root, "old"));
    let exported = export_now(&h, root).await;
    (h, exported)
}

async fn export_now(h: &ColonyHandle, root: &std::path::Path) -> Value {
    lane(
        h,
        "old",
        json!({"route": "in_export", "export_to": RUN}),
        json!({}),
        json!({"messages": []}),
    )
    .await;
    wait_lane(h, root, "old", "export_done").await
}

async fn import_now(h: &ColonyHandle) {
    lane(
        h,
        "new",
        json!({"route": "in_import", "import_from": RUN}),
        json!({}),
        json!({"messages": []}),
    )
    .await;
}

/// `round_trip` with the old wall grown by `grow`.
async fn round_trip_with(
    td: &tempfile::TempDir,
    grow: fn(&std::path::Path),
) -> (ColonyHandle, Value, Value) {
    let root = td.path();
    let h = boot(td).await;
    // Only the old side is woken: the new wall's first message is the import.
    wake_ledger(&h, root, "old").await;
    wait_ledger(&h, &ledger_db(root, "old")).await;
    grow(&ledger_db(root, "old"));
    lane(
        &h,
        "old",
        json!({"route": "in_export", "export_to": RUN}),
        json!({}),
        json!({"messages": []}),
    )
    .await;
    let exported = wait_lane(&h, root, "old", "export_done").await;
    let seed = root.join("fence").join(RUN).join(NODE).join("seed");
    assert!(
        seed.join("export_final.json").is_file(),
        "the marker stands beside the parts: {exported:?}"
    );
    lane(
        &h,
        "new",
        json!({"route": "in_import", "import_from": RUN}),
        json!({}),
        json!({"messages": []}),
    )
    .await;
    let imported = wait_lane(&h, root, "new", "dump").await;
    assert!(
        lane_entries(root, "new", "reject").is_empty(),
        "{:?}",
        lane_entries(root, "new", "reject")
    );
    (h, exported, imported)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_wall_exported_and_imported_reads_the_same() {
    if !shipped() {
        return;
    }
    let td = tempfile::tempdir().unwrap();
    let (_h, exported, imported) = round_trip(&td).await;
    let root = td.path();
    // The seed set as it was written, said once: the reader of the format on
    // the other side of a rebirth (an operator's tool) is held to these files.
    let seed = root.join("fence").join(RUN).join(NODE).join("seed");
    let mut parts: Vec<_> = std::fs::read_dir(&seed)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    parts.sort();
    for p in &parts {
        println!(
            "=== {}\n{}",
            p.file_name().unwrap().to_string_lossy(),
            std::fs::read_to_string(p).unwrap()
        );
    }
    let tables = walk();
    assert_eq!(
        tables.len(),
        12,
        "every table of the ledger travels: {tables:?}"
    );
    assert_eq!(
        parts.len(),
        tables.len() + 1,
        "one part per table and the marker: {parts:?}"
    );
    assert_eq!(exported["hop"]["export_hive"], json!(NODE), "{exported:?}");
    assert_eq!(
        exported["hop"]["export_of"],
        json!(tables.len()),
        "{exported:?}"
    );
    let mut total = 0;
    for table in &tables {
        let old = rows_of(&ledger_db(root, "old"), table);
        let new = rows_of(&ledger_db(root, "new"), table);
        // The rows grown beside the store, plus the ledger's birth seed (state).
        assert!(
            old.len() >= ROWS,
            "{table} carries rows on the old side: {old:?}"
        );
        assert_eq!(old, new, "{table} reads the same on both sides");
        total += old.len();
    }
    // The new wall was born with the template's own seed (`state`), the same
    // rows the old one was born with: the target wins those keys, every other
    // row is new.
    let born = std::fs::read_to_string(repo("templates/curator/ledger/seed/state.jsonl"))
        .unwrap()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count()
        - 1;
    assert_eq!(
        imported["hop"]["rows_written"],
        json!(total - born),
        "every row but the birth seed is new to the fresh wall: {imported:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_imported_row_is_found_by_the_search() {
    if !shipped() {
        return;
    }
    let td = tempfile::tempdir().unwrap();
    let (h, _, _) = round_trip(&td).await;
    let root = td.path();
    // The index the search reads stands on the new side, built as the rows
    // landed.
    let conn = rusqlite::Connection::open_with_flags(
        ledger_db(root, "new"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let indexed: i64 = conn
        .query_row(
            "SELECT count(*) FROM blocks_fts WHERE blocks_fts MATCH '\"blue heron\"'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(indexed, 1, "the imported block is in the full-text index");
    // And the model's own search finds it, by its short id.
    let call = "gh1659-call";
    lane(
        &h,
        "new",
        json!({"route": "in_history_call", "tool_call_id": call,
               "tool_name": "history_search", "session_id": SESSION,
               "turn_id": format!("{SESSION}#9"), "iter": "0"}),
        json!({"audience_set": AUDIENCE, "session_id": SESSION,
               "turn_id": format!("{SESSION}#9"), "channel": "gh1659-room"}),
        json!({"messages": [{"origin": "assistant", "type": "tool_call", "id": call,
                             "name": "history_search",
                             "text": json!({"query": "blue heron"}).to_string()}]}),
    )
    .await;
    let got = wait_lane(&h, root, "new", "tool_result").await;
    let text = got["messages"][0]["text"]
        .as_str()
        .unwrap_or("")
        .to_string();
    assert!(
        got["hop"]["error_code"].as_str().unwrap_or("").is_empty(),
        "the search answers: {got:?}"
    );
    assert!(
        text.contains(&hash_of(0)[..12]),
        "the search names the imported block: {got:?}"
    );
    assert!(
        !text.contains(&hash_of(1)[..12]),
        "and only the block it matched: {got:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_import_keeps_seq_hash_and_time() {
    if !shipped() {
        return;
    }
    let td = tempfile::tempdir().unwrap();
    let (_h, _, _) = round_trip(&td).await;
    let conn = rusqlite::Connection::open_with_flags(
        ledger_db(td.path(), "new"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let wall: Vec<(i64, String, String, String)> = conn
        .prepare("SELECT seq, hash, at, turn_at FROM wall ORDER BY seq")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let want: Vec<(i64, String, String, String)> = (0..ROWS)
        .map(|i| (SEQ0 + i as i64, hash_of(i), at_of(i), at_of(i)))
        .collect();
    assert_eq!(wall, want, "the wall keeps its seq, hashes and times");
    let blocks: Vec<(String, String)> = conn
        .prepare("SELECT hash, first_seen FROM blocks ORDER BY hash")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        blocks,
        (0..ROWS)
            .map(|i| (hash_of(i), at_of(i)))
            .collect::<Vec<_>>(),
        "a block keeps its hash and when it was first seen"
    );
    let marks: Vec<(i64, String)> = conn
        .prepare("SELECT seq, at FROM marks ORDER BY seq")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        marks,
        (0..ROWS)
            .map(|i| (SEQ0 + i as i64, at_of(i)))
            .collect::<Vec<_>>(),
        "a mark keeps its seq and time"
    );
}

/// Every table of the walk, every row, as data.
fn snapshot(db: &std::path::Path) -> Vec<(String, Vec<Vec<String>>)> {
    walk()
        .into_iter()
        .map(|t| {
            let r = rows_of(db, &t);
            (t, r)
        })
        .collect()
}

/// One row on the wall of `db` and nowhere else: a wall that is not empty.
fn one_wall_row(db: &std::path::Path) {
    let conn = rusqlite::Connection::open(db).unwrap();
    conn.busy_timeout(HANG).unwrap();
    let cols = columns(&conn, "wall");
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
        .map(|(c, ty)| value_of("wall", c, ty, 7))
        .collect();
    conn.execute(
        &format!("INSERT INTO wall ({names}) VALUES ({marks})"),
        rusqlite::params_from_iter(vals),
    )
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_import_into_a_wall_with_rows_is_refused() {
    if !shipped() {
        return;
    }
    let td = tempfile::tempdir().unwrap();
    let root = td.path();
    let (h, _) = export_old(&td, grow_source).await;
    // The new wall already holds one row of its own: a curator that served a
    // turn before the import came.
    wake_ledger(&h, root, "new").await;
    wait_ledger(&h, &ledger_db(root, "new")).await;
    one_wall_row(&ledger_db(root, "new"));
    let before = snapshot(&ledger_db(root, "new"));
    import_now(&h).await;
    let refused = wait_lane(&h, root, "new", "reject").await;
    assert_eq!(
        refused["hop"]["reject_reason"],
        json!("wall_not_empty"),
        "a wall with rows refuses the import and says why: {refused:?}"
    );
    assert!(
        lane_entries(root, "new", "dump").is_empty(),
        "a refused import has no receipt: {:?}",
        lane_entries(root, "new", "dump")
    );
    assert_eq!(
        snapshot(&ledger_db(root, "new")),
        before,
        "nothing of the document landed beside the wall's own row"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_second_import_changes_nothing() {
    if !shipped() {
        return;
    }
    let td = tempfile::tempdir().unwrap();
    let root = td.path();
    let (h, _, _) = round_trip(&td).await;
    let after = snapshot(&ledger_db(root, "new"));
    import_now(&h).await;
    let again = wait_lane(&h, root, "new", "reject").await;
    assert_eq!(
        again["hop"]["reject_reason"],
        json!("wall_not_empty"),
        "the wall the first import filled is a wall with rows: {again:?}"
    );
    assert_eq!(
        lane_entries(root, "new", "dump").len(),
        1,
        "one receipt, the first import's"
    );
    assert_eq!(
        snapshot(&ledger_db(root, "new")),
        after,
        "the second import left the wall as the first one did"
    );
}

/// Row 0 is said to `AUDIENCE`, row 1 to `OTHER`; both name a heron.
fn two_rounds(db: &std::path::Path) {
    grow_with(db, &|i| {
        if i == 0 {
            (AUDIENCE, HERON)
        } else {
            (OTHER, "a grey heron stood in the reeds")
        }
    });
}

async fn search(
    h: &ColonyHandle,
    root: &std::path::Path,
    audience: &str,
    nth: usize,
) -> (Value, String) {
    let call = format!("gh1659-call-{nth}");
    lane(
        h,
        "new",
        json!({"route": "in_history_call", "tool_call_id": call,
               "tool_name": "history_search", "session_id": SESSION,
               "turn_id": format!("{SESSION}#9"), "iter": "0"}),
        json!({"audience_set": audience, "session_id": SESSION,
               "turn_id": format!("{SESSION}#9"), "channel": "gh1659-room"}),
        json!({"messages": [{"origin": "assistant", "type": "tool_call", "id": call,
                             "name": "history_search",
                             "text": json!({"query": "heron"}).to_string()}]}),
    )
    .await;
    let got = wait_nth(h, root, "new", "tool_result", nth).await;
    let text = got["messages"][0]["text"]
        .as_str()
        .unwrap_or("")
        .to_string();
    (got, text)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_round_sees_its_imported_past_and_no_other() {
    if !shipped() {
        return;
    }
    let td = tempfile::tempdir().unwrap();
    let root = td.path();
    let (h, _, _) = round_trip_with(&td, two_rounds).await;
    for (nth, (audience, mine, theirs)) in [(AUDIENCE, 0, 1), (OTHER, 1, 0)].into_iter().enumerate()
    {
        let (got, text) = search(&h, root, audience, nth).await;
        assert!(
            got["hop"]["error_code"].as_str().unwrap_or("").is_empty(),
            "the search answers {audience}: {got:?}"
        );
        assert!(
            text.contains(&hash_of(mine)[..12]),
            "{audience} finds its own imported past: {got:?}"
        );
        assert!(
            !text.contains(&hash_of(theirs)[..12]),
            "{audience} sees no row of the other round: {got:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_export_is_no_turn() {
    if !shipped() {
        return;
    }
    let td = tempfile::tempdir().unwrap();
    let root = td.path();
    let h = boot(&td).await;
    wake_ledger(&h, root, "old").await;
    wait_ledger(&h, &ledger_db(root, "old")).await;
    grow_source(&ledger_db(root, "old"));
    let before = snapshot(&ledger_db(root, "old"));
    export_now(&h, root).await;
    // No row on the wall, no mark, no call, no window: the ledger the export
    // walked is the ledger it was.
    assert_eq!(
        snapshot(&ledger_db(root, "old")),
        before,
        "the export wrote into the wall it walked"
    );
    import_now(&h).await;
    wait_lane(&h, root, "new", "dump").await;
    // And the import wrote what the document carried and nothing about itself.
    assert_eq!(
        snapshot(&ledger_db(root, "new")),
        before,
        "the import wrote something of its own beside the document"
    );
    for side in ["old", "new"] {
        for l in ["tool_result", "reject"] {
            assert!(
                lane_entries(root, side, l).is_empty(),
                "a transfer raised {l} at /{side}: {:?}",
                lane_entries(root, side, l)
            );
        }
    }
}
