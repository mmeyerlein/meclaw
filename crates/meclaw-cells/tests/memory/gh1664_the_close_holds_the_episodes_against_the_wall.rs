//! GH #1664 (strand verweis, R-67-1) -- the close holds the episodes against
//! the wall.
//!
//! The curator's wall is the source of truth; an episode is its copy and names
//! its row (`wall_ref`). The curator's close batch names the reference of
//! every episode of the session in its body slot `wall_refs`; the close pass
//! of the memory parks that list beside its window read and, at the apply,
//! marks every episode whose row the list does not hold -- or holds under
//! another hash -- with `wall_unresolved` and counts it on the report.
//! Nothing is deleted.
//!
//! What this file pins:
//!
//! 1. An episode whose row the batch does not name is marked `missing` and
//!    counted; a batch without the slot checks nothing
//!    (`the_close_counts_every_episode_whose_row_is_missing`).
//! 2. A row named under another hash is marked `hash`, and the row stays in
//!    the store with every other column as it was
//!    (`a_reference_with_another_hash_is_marked_and_kept`).
//!
//! 3. Only the episodes the close round may see are held against its batch:
//!    one of an earlier room of the session gets no mark
//!    (`a_close_marks_only_what_its_round_can_see`).
//!
//! The shipped close-glue script and the shipped store schema; no provider,
//! nothing spent.

// harness_fold: #[path = "support/memory_hive_subject.rs"]
#[allow(unused_imports)]
use crate::support; // harness_fold: mod support;

use meclaw_cells::store::StoreParams;
use meclaw_cells::store::ddl::{
    apply_canonical_ddl, apply_declared_schema_ddl, apply_fts_ddl, apply_index_ddl,
};
use meclaw_core::serde_json::{self, Value, json};
use meclaw_testing::{emit_all, shipped_script};
use support::*;

const CLOSE: &str = "../../templates/memory-hive/close-glue/config.json";
const SESSION: &str = "s-1664";
const AUDIENCE: &str = r#"["agent:a","member:e"]"#;
const CURATOR: &str = "./assistants/a/talky/curator";

/// A reference as the curator names it.
fn reference(seq: u64, hash: &str) -> Value {
    json!({"curator": CURATOR, "seq": seq, "hash": hash, "nth": 0})
}

/// The reference as the episode's column holds it (the writer's canonical
/// JSON text), or "" for an episode that filed none.
fn filed(reference: Option<Value>) -> Value {
    match reference {
        Some(r) => json!(serde_json::to_string(&r).expect("text")),
        None => json!(""),
    }
}

/// One episode of the session as the window reads it.
fn turn(id: &str, sender: &str, at: &str, reference: Option<Value>) -> Value {
    turn_in(AUDIENCE, id, sender, at, reference)
}

/// One episode recorded in the room `audience`.
fn turn_in(audience: &str, id: &str, sender: &str, at: &str, reference: Option<Value>) -> Value {
    json!({"id": id, "session_id": SESSION, "turn_id": id, "sender": sender,
           "speaker": "", "content": format!("turn {id}"), "happened_at": at,
           "recorded_at": at, "channel": "direct:e", "audience_set": audience,
           "mute_source": "", "wall_ref": filed(reference)})
}

fn parked(kind: &str, payload: Value) -> Value {
    json!({"key": format!("close:{SESSION}"), "kind": kind,
           "created_at": "2026-11-26T10:00:00Z", "payload": payload.to_string()})
}

/// The meeting of one run: the window (marked as checked when the batch
/// named a list), the other sets empty, the closer's verdict of each of
/// `groups` groups.
fn meeting(turns: Vec<Value>, named: Option<Value>, groups: u64) -> Value {
    let mut window = json!({"rows": turns, "truncated": false});
    let mut rows = Vec::new();
    if let Some(list) = named {
        window["wall_checked"] = json!(true);
        rows.push(parked(
            "wall_refs",
            json!({"rows": list, "truncated": false}),
        ));
    }
    rows.splice(0..0, [parked("turns", window)]);
    for kind in ["facts", "topics", "exceptions", "mutes"] {
        rows.push(parked(kind, json!({"rows": [], "truncated": false})));
    }
    for g in 0..groups {
        rows.push(parked(
            "verdict",
            json!({"close_group": g, "nothing_to_add": true, "forget": []}),
        ));
    }
    Value::Array(rows)
}

fn run(phase: &str, hop: Value, body: Value) -> Vec<Value> {
    run_in(AUDIENCE, 0, phase, hop, body)
}

/// One step of the pass in the close round `round`, at the group `group`.
fn run_in(round: &str, group: u64, phase: &str, hop: Value, body: Value) -> Vec<Value> {
    let mut b = body;
    b["params"] = read_json(std::path::Path::new(CLOSE))["params"].clone();
    b["header"] = json!({"context": {"mem_phase": phase, "session_id": SESSION,
                                     "audience_set": round, "channel": "direct:e",
                                     "close_group": group.to_string()},
                         "hop": hop});
    let out = emit_all(&shipped_script(CLOSE), &b);
    assert_the_declaration_admits(CLOSE, &out);
    out
}

/// The apply of one run over the meeting.
fn close(turns: Vec<Value>, named: Option<Value>) -> Vec<Value> {
    close_in(AUDIENCE, turns, named, 1)
}

/// The apply of one run in the close round `round` over `groups` rooms,
/// after the verdict of the last of them.
fn close_in(round: &str, turns: Vec<Value>, named: Option<Value>, groups: u64) -> Vec<Value> {
    run_in(
        round,
        groups - 1,
        "close-apply",
        json!({"operation": "select"}),
        json!({"messages": [{"origin": "tool", "type": "tool_result",
                              "text": meeting(turns, named, groups).to_string()}]}),
    )
}

/// Every store op the pass sent, with its phase.
fn ops(out: &[Value]) -> Vec<(String, Value)> {
    out.iter()
        .filter(|m| m["header"]["route"] == "cstore")
        .flat_map(|m| {
            let phase = m["header"]["phase"].as_str().unwrap_or("").to_string();
            m["messages"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter_map(move |t| {
                    let op = serde_json::from_str::<Value>(t["text"].as_str()?).ok()?;
                    Some((phase.clone(), op))
                })
        })
        .collect()
}

fn marks(out: &[Value]) -> Vec<Value> {
    ops(out)
        .into_iter()
        .filter(|(_, op)| op["table"] == "episodes" && op["operation"] == "update")
        .map(|(_, op)| op)
        .collect()
}

fn report(out: &[Value]) -> Value {
    out.iter()
        .find(|m| m["header"]["route"] == "close_report")
        .map(|m| m["header"].clone())
        .unwrap_or_else(|| panic!("no close_report: {out:?}"))
}

fn assert_nothing_deleted(out: &[Value]) {
    for (phase, op) in ops(out) {
        assert_ne!(
            op["operation"], "delete",
            "{phase}: the close deletes nothing: {op}"
        );
    }
}

#[test]
fn the_close_counts_every_episode_whose_row_is_missing() {
    if !shipped() {
        return;
    }
    // The window reads the reference with every episode, and a batch that
    // names the wall parks its list in the same bundle -- no hop more.
    let batch = json!({"messages": [], "rounds": [],
                       "wall_refs": [reference(1, "a1"), reference(2, "b2")]});
    let out = run("window", json!({}), batch);
    let sent = ops(&out);
    assert_eq!(out.len(), 1, "one emission, as without the slot: {out:?}");
    let parked_list = sent
        .iter()
        .find(|(_, op)| op["table"] == "scratch" && op["row"]["kind"] == "wall_refs")
        .unwrap_or_else(|| panic!("the list is parked: {sent:?}"));
    let list: Value =
        serde_json::from_str(parked_list.1["row"]["payload"].as_str().expect("payload"))
            .expect("payload json");
    assert_eq!(
        list["rows"],
        json!([reference(1, "a1"), reference(2, "b2")])
    );
    let window = sent
        .iter()
        .find(|(_, op)| op["table"] == "episodes" && op["operation"] == "select")
        .unwrap_or_else(|| panic!("the window is read: {sent:?}"));
    assert!(
        window.1["columns"]
            .as_array()
            .expect("columns")
            .contains(&json!("wall_ref")),
        "the window reads the reference: {}",
        window.1
    );
    // The bundle's answer parks the window, saying the list is this run's.
    let answer = run(
        "turns",
        json!({"operation": "bundle"}),
        json!({"messages": [
            {"origin": "tool", "type": "tool_result", "id": "c-wall-refs", "text": "[]"},
            {"origin": "tool", "type": "tool_result", "id": "c-window",
             "text": json!([turn("e1", "user", "2026-11-26T09:00:00Z", None)]).to_string()}
        ]}),
    );
    let park = ops(&answer)
        .into_iter()
        .find(|(_, op)| op["row"]["kind"] == "turns")
        .unwrap_or_else(|| panic!("the window is parked: {answer:?}"));
    let payload: Value =
        serde_json::from_str(park.1["row"]["payload"].as_str().expect("payload")).expect("json");
    assert_eq!(payload["wall_checked"], json!(true), "{payload}");
    assert_eq!(
        payload["rows"].as_array().map(Vec::len),
        Some(1),
        "{payload}"
    );

    // The apply: e3's row is not in the list, the peer filed none, e2's seq
    // came spelled as text -- the same row.
    let turns = vec![
        turn(
            "e1",
            "user",
            "2026-11-26T09:00:00Z",
            Some(reference(1, "a1")),
        ),
        turn(
            "e2",
            "assistant",
            "2026-11-26T09:00:05Z",
            Some(reference(2, "b2")),
        ),
        turn(
            "e3",
            "user",
            "2026-11-26T09:01:00Z",
            Some(reference(3, "c3")),
        ),
        turn("e4", "peer", "2026-11-26T09:01:05Z", None),
    ];
    let named = json!([reference(1, "a1"),
                       {"curator": CURATOR, "seq": "2", "hash": "b2", "nth": "0"}]);
    let out = close(turns.clone(), Some(named));
    assert_eq!(
        report(&out)["wall_unresolved"],
        json!(1),
        "one episode names a row the batch does not hold: {out:?}"
    );
    assert_eq!(
        marks(&out),
        vec![json!({"operation": "update", "table": "episodes",
                    "set": {"wall_unresolved": "missing"},
                    "where": {"id": {"in": ["e3"]}}})],
        "{out:?}"
    );
    assert_nothing_deleted(&out);

    // A batch that names an empty list holds none of the three.
    let out = close(turns.clone(), Some(json!([])));
    assert_eq!(report(&out)["wall_unresolved"], json!(3), "{out:?}");
    assert_nothing_deleted(&out);

    // A close without the slot checks nothing and marks nothing.
    let out = close(turns, None);
    assert_eq!(report(&out)["wall_unresolved"], json!(0), "{out:?}");
    assert!(marks(&out).is_empty(), "{out:?}");
}

#[test]
fn a_close_marks_only_what_its_round_can_see() {
    if !shipped() {
        return;
    }
    // One session, two rooms: Alex and the agent first, then Bob joins. The
    // close runs in the room at its end, and the curator's batch names only
    // the rows that round may see (`covers` and the gate on the wall), so the
    // early episode of {a, e} is not in it. It stands on the wall all the
    // same: it gets no mark and is not counted. The late room's episode the
    // batch does not name is marked as before.
    const LATE: &str = r#"["agent:a","member:b","member:e"]"#;
    let turns = vec![
        turn_in(
            AUDIENCE,
            "e1",
            "user",
            "2026-11-26T09:00:00Z",
            Some(reference(1, "a1")),
        ),
        turn_in(
            LATE,
            "e2",
            "user",
            "2026-11-26T09:05:00Z",
            Some(reference(2, "b2")),
        ),
        turn_in(
            LATE,
            "e3",
            "assistant",
            "2026-11-26T09:05:05Z",
            Some(reference(3, "c3")),
        ),
        turn_in(
            r#"["*"]"#,
            "e4",
            "user",
            "2026-11-26T09:06:00Z",
            Some(reference(4, "d4")),
        ),
    ];
    let out = close_in(LATE, turns, Some(json!([reference(2, "b2")])), 3);
    assert_eq!(
        marks(&out),
        vec![json!({"operation": "update", "table": "episodes",
                    "set": {"wall_unresolved": "missing"},
                    "where": {"id": {"in": ["e3", "e4"]}}})],
        "only the episodes the close round sees are held against its batch: {out:?}"
    );
    assert_eq!(report(&out)["wall_unresolved"], json!(2), "{out:?}");
    assert_nothing_deleted(&out);
}

// ─────────────────────────────────────────────────────────── the store

fn store() -> (rusqlite::Connection, StoreParams) {
    let params = read_json(&repo("templates/memory-hive/store/config.json"))["params"].clone();
    let p = StoreParams::parse(&params).expect("the store params parse");
    let conn = rusqlite::Connection::open_in_memory().expect("open");
    meclaw_cells::store::query::install_connection_extensions(&conn).expect("extensions");
    apply_declared_schema_ddl(&conn, &p).expect("schema");
    apply_index_ddl(&conn, &p.indexes).expect("indexes");
    apply_canonical_ddl(&conn, &p.canonical).expect("canonical");
    apply_fts_ddl(&conn, &p.fts, &p.canonical).expect("fts");
    (conn, p)
}

fn dispatch(conn: &rusqlite::Connection, p: &StoreParams, op: &Value) {
    let out = meclaw_cells::store::ops::dispatch_with(conn, op, &p.canonical)
        .expect("the op is well formed");
    assert_eq!(out.error_code, None, "{op}: {:?}", out.error_text);
}

#[test]
fn a_reference_with_another_hash_is_marked_and_kept() {
    if !shipped() {
        return;
    }
    let mine = turn(
        "e1",
        "user",
        "2026-11-26T09:00:00Z",
        Some(reference(7, "old")),
    );
    let out = close(vec![mine.clone()], Some(json!([reference(7, "new")])));
    assert_eq!(report(&out)["wall_unresolved"], json!(1), "{out:?}");
    let marked = marks(&out);
    assert_eq!(
        marked,
        vec![json!({"operation": "update", "table": "episodes",
                    "set": {"wall_unresolved": "hash"},
                    "where": {"id": {"in": ["e1"]}}})],
        "the row is named under another hash: {out:?}"
    );
    assert_nothing_deleted(&out);

    // The mark through the shipped store: the row stays, only the mark moved.
    let (conn, p) = store();
    let mut row = mine.clone();
    row.as_object_mut().expect("row").remove("mute_source");
    dispatch(
        &conn,
        &p,
        &json!({"operation": "insert", "table": "episodes", "row": row}),
    );
    dispatch(&conn, &p, &marked[0]);
    let kept: (String, String, String) = conn
        .query_row(
            "SELECT content, wall_ref, wall_unresolved FROM episodes WHERE id = 'e1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .expect("the episode is still there");
    assert_eq!(
        kept,
        (
            "turn e1".to_string(),
            mine["wall_ref"].as_str().expect("text").to_string(),
            "hash".to_string()
        )
    );
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM episodes", [], |r| r.get(0))
        .expect("count");
    assert_eq!(n, 1);
}
