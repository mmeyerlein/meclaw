//! GH #1660 -- every episode of the curator names its row on the wall.
//!
//! WHY this file exists: the wall of the curator is the source of truth
//! (R-67-1); the memory held only a copy of the text and a `turn_id` that
//! resolves inside the curator alone, so nothing in the memory named the row
//! an episode came from, and a lost row went unnoticed. `./intake` knows the
//! row's `seq`, block hash and `nth` when it files the episode; it now hands
//! them on, and `./writer` puts them in the head of every `turn_write` as
//! `wall_ref` {curator, seq, hash, nth}, `curator` the curator's own path.
//! The close batch (`write`) names the same reference for every episode of
//! the session (`wall_refs`), so the memory can match its episodes against
//! the wall. The text still travels: it is derived, the wall is the source.
//!
//! The hive in one process (`support/curator_hive.rs`); no model.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;
use meclaw_core::serde_json::{Value, json};

/// The curator's path in its member (GH #1660, OR-w3.verweiskopf.1): the
/// test hive runs at `/x/curator`, outside any member, so the path from the
/// root without its leading slash.
const CURATOR: &str = "x/curator";
const FACT: &str = "The pharmacy on Main Street is open until eight tonight.";

/// One turn of the person and its answer; every `turn_write` it sent.
fn one_turn(h: &mut Hive, session: &str, turn: &str, ask: &str, reply: &str) -> Vec<Msg> {
    let call = h.curate(session, turn, 0, json!([user(ask)]), mode("Be brief."));
    let mut written = h.routed("turn_write");
    h.out.clear();
    h.tap(&call, "stop", json!({}), json!([said(reply)]));
    written.extend(h.routed("turn_write"));
    written
}

/// The `wall_ref` of one episode, checked for its form.
fn reference(m: &Msg) -> Value {
    let r = m.hop.get("wall_ref").cloned().unwrap_or(Value::Null);
    assert_eq!(r["curator"], CURATOR, "the curator's own path: {:?}", m.hop);
    assert!(r["seq"].is_i64(), "a seq: {r}");
    assert!(
        r["hash"].as_str().is_some_and(|s| !s.is_empty()),
        "a hash: {r}"
    );
    assert!(r["nth"].is_i64(), "an nth: {r}");
    r
}

/// The wall row a reference names, as `(kind, final, hash, nth)`.
fn row_of(h: &Hive, r: &Value) -> Vec<Vec<Value>> {
    h.rows(&format!(
        "SELECT kind, final, hash, nth FROM wall WHERE seq = {}",
        r["seq"]
    ))
}

#[test]
fn every_episode_of_the_curator_names_its_row() {
    if !shipped() {
        return;
    }
    let mut h = Hive::new();
    h.name_main_target();
    let written = one_turn(&mut h, "s1", "t1", "Is the pharmacy open?", "Until eight.");
    assert_eq!(
        written.len(),
        2,
        "the person's turn and the answer: {written:?}"
    );
    let refs: Vec<Value> = written.iter().map(reference).collect();
    assert_ne!(
        refs[0]["seq"], refs[1]["seq"],
        "two rows, two references: {refs:?}"
    );
    for m in &written {
        assert!(
            !m.messages().is_empty(),
            "the text still travels: {:?}",
            m.body
        );
    }
}

#[test]
fn the_reference_is_the_row_the_wall_holds() {
    if !shipped() {
        return;
    }
    let mut h = Hive::new();
    h.name_main_target();
    let written = one_turn(&mut h, "s1", "t1", "Is the pharmacy open?", "Until eight.");
    assert!(!written.is_empty(), "{:?}", h.stderr);
    for m in &written {
        let r = reference(m);
        let origin = m.messages()[0]["origin"].clone();
        let rows = row_of(&h, &r);
        assert_eq!(rows.len(), 1, "one row for {r}: {rows:?}");
        let row = &rows[0];
        assert_eq!(row[0], origin, "the row of the episode's own kind: {row:?}");
        assert_eq!(row[2], r["hash"], "the hash the wall holds: {row:?}");
        assert_eq!(row[3], r["nth"], "the nth the wall holds: {row:?}");
    }
}

#[test]
fn the_close_batch_names_the_reference_of_every_episode() {
    if !shipped() {
        return;
    }
    let mut h = Hive::new();
    h.name_main_target();
    let mut written = one_turn(&mut h, "s1", "t1", "Is the pharmacy open?", "Until eight.");
    written.extend(one_turn(&mut h, "s1", "t2", "And tomorrow?", "From nine."));
    let mut want: Vec<Value> = written.iter().map(reference).collect();
    h.out.clear();
    h.lane(
        "in_close",
        json!({"session_id": "s1", "audience_set": ROUND_E}),
        json!({"session_id": "s1"}),
        json!({"messages": []}),
    );
    let batch = h.routed("write");
    assert_eq!(batch.len(), 1, "{:?} {:?}", h.out, h.stderr);
    let mut got: Vec<Value> = batch[0].body["wall_refs"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        got.len(),
        batch[0].messages().len(),
        "one reference per message of the batch: {:?}",
        batch[0].body
    );
    let key = |v: &Value| v["seq"].as_i64().unwrap_or(-1);
    want.sort_by_key(key);
    got.sort_by_key(key);
    assert_eq!(got, want, "the same reference the episodes carried");
}

#[test]
fn a_fact_only_line_names_its_row_too() {
    if !shipped() {
        return;
    }
    let mut h = Hive::new();
    h.name_main_target();
    h.out.clear();
    let only_fact = format!("```sidecar\n{{\"fact\": \"{FACT}\"}}\n```");
    h.lane(
        "in_curate",
        json!({"session_id": "s1", "turn_id": "s1#0", "iter": "0", "channel": "test",
               "audience_set": ROUND_E}),
        json!({"session_id": "s1", "turn_id": "s1#0", "iter": "0", "phase": "",
               "line_only": "1"}),
        json!({"messages": [said(&only_fact)]}),
    );
    let written = h.routed("turn_write");
    assert_eq!(
        written.len(),
        1,
        "the line is one episode: {:?} {:?}",
        h.out,
        h.stderr
    );
    let r = reference(&written[0]);
    let rows = row_of(&h, &r);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0][0], "assistant");
    assert_eq!(rows[0][1], json!(1), "the said line: {rows:?}");
    assert_eq!(rows[0][2], r["hash"], "{rows:?}");
}

/// OR-w3.verweiskopf.1: the curator is named by its path in the member -- the
/// name that outlives a rebirth (core-fluss.md, Strang wandtraeger) -- never
/// by the colony path above the member.
#[test]
fn the_curator_is_named_by_its_path_in_the_member() {
    if !shipped() {
        return;
    }
    for (target, want) in [
        (
            "/os/orgs/lab/members/m1/assistants/agent/talky/curator/writer",
            "assistants/agent/talky/curator",
        ),
        ("/talky/curator/writer", "talky/curator"),
    ] {
        let (got, said) = cell_scope("writer", json!({}), "curator_of(ARGS)", json!(target));
        assert_eq!(got, json!(want), "{target}: {said}");
    }
}
