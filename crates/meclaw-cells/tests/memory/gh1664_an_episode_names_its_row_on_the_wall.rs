//! GH #1664 (strand verweis, R-67-1) -- an episode names its row on the wall.
//!
//! The curator's wall is the source of truth; the memory holds a copy of the
//! text and, since this issue, the reference back to the row it was copied
//! from: `wall_ref` with `curator` (the curator's path inside the member),
//! `seq`, `hash` and `nth`. It travels the way `turn_id` does -- off the
//! hop of the curator's `turn_write`, promoted to context by the member's
//! edge onto the hive's `in_episode` -- and lands in the episode's own column.
//!
//! What this file pins:
//!
//! 1. The member's edge promotes the reference, and the writer files it in the
//!    column (`an_episode_names_its_row_on_the_wall`).
//! 2. The per-turn lane refuses an episode without one, with a reason, the way
//!    it refuses one without an audience (`a_turn_write_without_a_reference_is_refused`).
//! 3. An episode that did not come down that lane needs none
//!    (`an_episode_from_elsewhere_needs_none`).
//! 4. A store from before the column grows it at boot and keeps its rows
//!    (`an_old_store_grows_the_column`).
//! 5. Export and import carry the column (`an_exported_episode_keeps_its_reference`).
//!
//! Everything runs the shipped writer script and the shipped store schema; no
//! provider, nothing spent.

// harness_fold: #[path = "support/memory_hive_subject.rs"]
#[allow(unused_imports)]
use crate::support; // harness_fold: mod support;

use meclaw_cells::store::StoreParams;
use meclaw_cells::store::ddl::{
    apply_canonical_ddl, apply_declared_schema_ddl, apply_fts_ddl, apply_index_ddl,
};
use meclaw_colony::db_transfer::{TransferOutcome, dispatch as transfer};
use meclaw_core::serde_json::{Map, Value, json};
use support::*;

const MEMBER_CONFIG: &str = "../../templates/member/config.json";
const AUDIENCE: &str = r#"["agent:egon","member:alex"]"#;
const CURATOR: &str = "./assistants/egon/talky/curator";

/// The reference as the curator's writer hands it on the hop.
fn wall_ref() -> Value {
    json!({"curator": CURATOR, "seq": 41, "hash": "9f2c1a", "nth": 0})
}

/// The member's shipped edge `./assistants -> ./memory-hive` on `turn_write`.
fn episode_edge() -> Value {
    read_json(std::path::Path::new(MEMBER_CONFIG))["params"]["graph"]["edges"]
        .as_array()
        .expect("member edges")
        .iter()
        .find(|e| {
            e["from"] == json!("./assistants")
                && e["to"] == json!("./memory-hive")
                && e["condition"]
                    .as_str()
                    .is_some_and(|c| c.contains("'turn_write'"))
        })
        .cloned()
        .expect("the member draws turn_write -> memory-hive `in_episode` (GH #527)")
}

/// One turn at the writer. `ctx` is the context the hive's door hands on.
fn write_turn(ctx: Value, origin: &str) -> Vec<Value> {
    let mut turn = json!({"origin": origin, "type": "text", "text": "the beam is spruce"});
    if origin == "peer" {
        turn["speaker_ref"] = json!("peer:p-1");
    }
    meclaw_testing::emit_all(
        &meclaw_testing::shipped_script(WRITER),
        &json!({"header": {"context": ctx, "hop": {"route": "in_episode"}},
                "messages": [turn]}),
    )
}

/// The context of a turn as the member's edge stamps it, with `wall_ref` as
/// the edge promotes it off the hop (`''` when the hop carries none).
fn turn_write_ctx(reference: Value) -> Value {
    json!({"mem_phase": "episode", "session_id": "s-1664", "turn_id": "s-1664#ab12cd34-0",
           "happened_at": "2026-11-26T10:00:00Z", "audience_set": AUDIENCE,
           "channel": "tg:1664", "speaker": "member:alex", "wall_ref": reference})
}

/// The episodes row the writer hands the store, if it wrote one.
fn episode_row(out: &[Value]) -> Option<Value> {
    out.iter()
        .filter(|m| m["header"]["route"] == json!("wstore"))
        .flat_map(|m| m["messages"].as_array().cloned().unwrap_or_default())
        .filter_map(|t| meclaw_core::serde_json::from_str::<Value>(t["text"].as_str()?).ok())
        .find(|op| op["table"] == json!("episodes") && op["operation"] == json!("insert"))
        .map(|op| op["row"].clone())
}

fn reject_reasons(out: &[Value]) -> Vec<String> {
    out.iter()
        .filter(|m| m["header"]["route"] == json!("reject"))
        .map(|m| {
            m["header"]["reject_reason"]
                .as_str()
                .unwrap_or("")
                .to_string()
        })
        .collect()
}

#[test]
fn an_episode_names_its_row_on_the_wall() {
    if !shipped() {
        return;
    }
    let edge = episode_edge();
    assert_eq!(
        edge["modifier"]["set_context"]["wall_ref"],
        json!("has(hop.wall_ref) ? hop.wall_ref : ''"),
        "the member's edge promotes the reference off the hop, the way it promotes          `turn_id`: {edge}"
    );

    let out = write_turn(turn_write_ctx(wall_ref()), "assistant");
    let row = episode_row(&out).unwrap_or_else(|| panic!("no episode was written: {out:?}"));
    let filed: Value = meclaw_core::serde_json::from_str(
        row["wall_ref"]
            .as_str()
            .expect("the column holds the reference as JSON text"),
    )
    .expect("the reference parses");
    assert_eq!(
        filed,
        wall_ref(),
        "the episode names its row on the wall: {row}"
    );
    assert_eq!(row["turn_id"], json!("s-1664#ab12cd34-0"));

    // The curator's writer stamps its header as strings; a number spelled so
    // is the same row.
    let spelled = json!({"curator": CURATOR, "seq": "41", "hash": "9f2c1a", "nth": "0"});
    let row = episode_row(&write_turn(turn_write_ctx(spelled), "user")).expect("written");
    let filed: Value =
        meclaw_core::serde_json::from_str(row["wall_ref"].as_str().unwrap()).expect("parses");
    assert_eq!(filed, wall_ref());
}

#[test]
fn a_turn_write_without_a_reference_is_refused() {
    if !shipped() {
        return;
    }
    let mut torn = wall_ref();
    torn.as_object_mut().expect("object").remove("hash");
    for (case, reference) in [
        ("none on the hop", json!("")),
        ("no hash", torn),
        (
            "no curator",
            json!({"curator": "", "seq": 1, "hash": "a", "nth": 0}),
        ),
        (
            "a negative seq",
            json!({"curator": CURATOR, "seq": -1, "hash": "a", "nth": 0}),
        ),
    ] {
        let out = write_turn(turn_write_ctx(reference), "user");
        assert_eq!(
            reject_reasons(&out),
            vec!["missing_wall_ref".to_string()],
            "{case}: the per-turn lane refuses an episode without its reference,              with a reason: {out:?}"
        );
        assert!(
            episode_row(&out).is_none(),
            "{case}: nothing reaches the store: {out:?}"
        );
    }
}

#[test]
fn an_episode_from_elsewhere_needs_none() {
    if !shipped() {
        return;
    }
    // A direct feed of `in_episode` (an import's drain, a hand-wired colony):
    // no edge stamped the key, so no reference is owed.
    let mut ctx = turn_write_ctx(json!(""));
    ctx.as_object_mut().expect("object").remove("wall_ref");
    let out = write_turn(ctx, "user");
    assert!(reject_reasons(&out).is_empty(), "{out:?}");
    let row = episode_row(&out).expect("written");
    assert_eq!(row["wall_ref"], json!(""), "{row}");

    // The other side of a peer channel, on the per-turn lane without one.
    let out = write_turn(turn_write_ctx(json!("")), "peer");
    assert!(reject_reasons(&out).is_empty(), "{out:?}");
    assert_eq!(episode_row(&out).expect("written")["wall_ref"], json!(""));
}

// ─────────────────────────────────────────────────────────── the column

fn shipped_params() -> Value {
    read_json(std::path::Path::new(STORE))["params"].clone()
}

fn old_params() -> Value {
    let mut p = shipped_params();
    p["schema"]["episodes"]
        .as_object_mut()
        .expect("episodes schema")
        .remove("wall_ref");
    p
}

fn open(conn: &rusqlite::Connection, params: &Value) {
    let p = StoreParams::parse(params).expect("the store params parse");
    apply_declared_schema_ddl(conn, &p).expect("schema");
    apply_index_ddl(conn, &p.indexes).expect("indexes");
    apply_canonical_ddl(conn, &p.canonical).expect("canonical");
    apply_fts_ddl(conn, &p.fts, &p.canonical).expect("fts");
}

fn store(params: &Value) -> rusqlite::Connection {
    let conn = rusqlite::Connection::open_in_memory().expect("open");
    meclaw_cells::store::query::install_connection_extensions(&conn).expect("extensions");
    open(&conn, params);
    conn
}

fn insert(conn: &rusqlite::Connection, params: &Value, row: Value) {
    let p = StoreParams::parse(params).expect("params");
    let out = meclaw_cells::store::ops::dispatch_with(
        conn,
        &json!({"operation": "insert", "table": "episodes", "row": row}),
        &p.canonical,
    )
    .expect("the op is well formed");
    assert_eq!(out.error_code, None, "{:?}", out.error_text);
}

fn episode(id: &str) -> Value {
    json!({"id": id, "session_id": "s-1664", "turn_id": "s-1664#0", "sender": "user",
           "speaker": "member:alex", "channel": "tg:1664", "audience_set": AUDIENCE,
           "content": "the beam is spruce", "happened_at": "2026-11-26T10:00:00Z",
           "recorded_at": "2026-11-26T10:00:01Z", "speaker_name": ""})
}

fn column(conn: &rusqlite::Connection, id: &str, col: &str) -> Option<String> {
    conn.query_row(
        &format!("SELECT {col} FROM episodes WHERE id = ?1"),
        [id],
        |r| r.get::<_, Option<String>>(0),
    )
    .expect("the row")
}

fn done(conn: &rusqlite::Connection, v: Value) -> (i64, Value) {
    let args: Map<String, Value> = v.as_object().expect("an object").clone();
    match transfer(conn, &args).expect("well formed") {
        TransferOutcome::Done {
            rows_affected,
            payload,
        } => (rows_affected, payload),
        other => panic!("expected Done, got {other:?}"),
    }
}

#[test]
fn an_old_store_grows_the_column() {
    let old = old_params();
    let conn = store(&old);
    insert(&conn, &old, episode("ep-old"));
    open(&conn, &shipped_params());
    assert_eq!(
        column(&conn, "ep-old", "wall_ref").as_deref(),
        Some(""),
        "an episode from before the column reads no reference"
    );
    assert_eq!(
        column(&conn, "ep-old", "content").as_deref(),
        Some("the beam is spruce"),
        "the row survives the boot that grows the column"
    );
}

#[test]
fn an_exported_episode_keeps_its_reference() {
    let params = shipped_params();
    let source = store(&params);
    let reference = wall_ref().to_string();
    let mut row = episode("ep-ref");
    row["wall_ref"] = json!(reference);
    insert(&source, &params, row);

    let (n, doc) = done(
        &source,
        json!({"operation": "export", "table": "episodes", "key": ["id"]}),
    );
    assert_eq!(n, 1);
    assert!(
        doc["schema"].get("wall_ref").is_some(),
        "the part declares the column: {doc}"
    );
    let target = store(&params);
    let (written, _) = done(
        &target,
        json!({"operation": "import", "table": "episodes", "key": doc["key"],
               "schema": doc["schema"], "rows": doc["rows"], "version": doc["version"]}),
    );
    assert_eq!(written, 1);
    assert_eq!(
        column(&target, "ep-ref", "wall_ref").as_deref(),
        Some(reference.as_str()),
        "the reference moves with the episode"
    );
}
