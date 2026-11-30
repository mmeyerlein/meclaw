//! GH #1673 (R-67-1, R-78-5) -- the inner calls of a `code` call stand on the wall.
//!
//! WHY this file exists: a `code` call runs a script in `./policy`; every tool the
//! script calls leaves the curator as an inner call (route `tool`, `hop.code_mark` the
//! id of the `code` call) and its result comes back on `in_code_result` (the form of
//! GH #1670). The model sees only the `code` pair; the inner pairs are the
//! script's. They still belong to the conversation: the wall is the source of everything
//! that happened (R-67-1), a session is rebuilt from it, and the model must be able to
//! look an inner result up later. So each inner call and each inner result stands raw on
//! the wall, exactly once, as a kind of its own (`inner_call`, `inner_result`), written
//! by `./intake` -- the one writer of the wall stays one. The curator's edges hand
//! `./intake` a copy of each beside its way (`in_inner`); the test feeds them at that
//! border, in the form of GH #1670, because the script that sends them is GH #1672's.
//!
//! The pins:
//! - every inner call and its result stands raw on the wall, once, though each arrives
//!   twice (a redelivery);
//! - an inner row is never a message of a window, and never an episode;
//! - `history_search` finds an inner result, also when it asks for the kind by name.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;
use curator_hive::*;

use meclaw_core::serde_json::{self as sj, Value, json};

const SESSION: &str = "s-1673";
const CODE_ID: &str = "code-1673";
const INNER_ID: &str = "code-1673:0.1";
const RESULT_WORDS: &str = "High tide at Harwich is at 06:12";

fn round_ctx(turn: &str) -> Value {
    json!({"session_id": SESSION, "turn_id": turn, "iter": "1", "channel": "test",
           "audience_set": ROUND_E})
}

/// The inner call as `./policy` sends it out (GH #1670: route `tool`, flat name,
/// own id, the mark of the `code` call, one `tool_call` turn with the arguments).
fn inner_call() -> Value {
    json!({"origin": "assistant", "type": "tool_call", "id": INNER_ID,
           "text": "{\"query\":\"tide tables Harwich\"}"})
}

/// Its result as the answerer hands it back (one `tool_result` turn under the id).
fn inner_result() -> Value {
    json!({"origin": "tool", "type": "tool_result", "id": INNER_ID, "text": RESULT_WORDS})
}

fn send_inner_call(h: &mut Hive, turn: &str) {
    h.from_cell(
        "./policy",
        "tool",
        round_ctx(turn),
        json!({"tool_name": "web_search", "tool_call_id": INNER_ID, "code_mark": CODE_ID}),
        json!({"messages": [inner_call()]}),
    );
}

fn send_inner_result(h: &mut Hive, turn: &str) {
    let mut ctx = round_ctx(turn);
    ctx["code_mark"] = json!(CODE_ID);
    h.lane(
        "in_code_result",
        ctx,
        json!({"tool_name": "web_search", "tool_call_id": INNER_ID, "error_code": ""}),
        json!({"messages": [inner_result()]}),
    );
}

/// The wall rows of the two inner kinds, with their block bodies, in seq order.
fn inner_rows(h: &Hive) -> Vec<Vec<Value>> {
    h.rows(
        "SELECT w.kind, b.body, w.session_id, w.turn_id, w.audience_set, w.episode_idx \
         FROM wall w JOIN blocks b ON b.hash = w.hash \
         WHERE w.kind IN ('inner_call', 'inner_result') ORDER BY w.seq",
    )
}

#[test]
fn every_inner_call_stands_raw_on_the_wall_once() {
    if !shipped() {
        return;
    }
    let mut h = Hive::new();
    for _ in 0..2 {
        send_inner_call(&mut h, "t-1");
        send_inner_result(&mut h, "t-1");
    }
    let rows = inner_rows(&h);
    assert_eq!(
        rows.len(),
        2,
        "one row per inner call and result: {rows:?} {:?}",
        h.stderr
    );
    assert_eq!(rows[0][0], "inner_call");
    assert_eq!(rows[1][0], "inner_result");
    let body = |r: &Vec<Value>| -> Value {
        sj::from_str(r[1].as_str().expect("a block body")).expect("the body is the element")
    };
    assert_eq!(body(&rows[0]), inner_call(), "the call stands raw");
    assert_eq!(body(&rows[1]), inner_result(), "the result stands raw");
    for r in &rows {
        assert_eq!(r[2], SESSION, "the row is of the call's session");
        assert_eq!(r[3], "t-1", "the row is of the call's turn");
        assert_eq!(r[4], ROUND_E, "the row carries the round's audience");
    }
    // The one writer: every write of an inner row reached the ledger from ./intake.
    let writers: Vec<&String> = h
        .ledger_ops
        .iter()
        .filter(|(_, op)| op["table"] == "wall" && op.to_string().contains("inner_"))
        .map(|(from, _)| from)
        .collect();
    assert!(
        !writers.is_empty() && writers.iter().all(|f| *f == "intake"),
        "{writers:?}"
    );
}

#[test]
fn an_inner_row_is_never_a_window_message() {
    if !shipped() {
        return;
    }
    let mut h = Hive::new();
    h.curate(
        SESSION,
        "t-1",
        0,
        json!([user("When is high tide tomorrow?")]),
        Value::Null,
    );
    send_inner_call(&mut h, "t-1");
    send_inner_result(&mut h, "t-1");
    assert_eq!(
        inner_rows(&h).len(),
        2,
        "the inner rows stand: {:?}",
        h.stderr
    );
    let call = h.curate(
        SESSION,
        "t-2",
        0,
        json!([user("And the day after?")]),
        Value::Null,
    );
    let sent = sj::to_string(&call.body).expect("json");
    assert!(
        sent.contains("When is high tide tomorrow?"),
        "the wall reaches the window: {sent}"
    );
    assert!(
        sent.contains("And the day after?"),
        "the turn reaches the window: {sent}"
    );
    assert!(
        !sent.contains(INNER_ID),
        "no inner call in the window: {sent}"
    );
    assert!(
        !sent.contains(RESULT_WORDS),
        "no inner result in the window: {sent}"
    );
    for r in inner_rows(&h) {
        assert!(r[5].is_null(), "an inner row is no episode: {r:?}");
    }
}

/// One `history_search` call of a later turn, as the dispatcher edge hands it in.
fn search(h: &mut Hive, args: Value) -> Value {
    h.out.clear();
    let ctx = json!({"session_id": SESSION, "turn_id": "t-3", "iter": "1",
                     "curator_call": "cc-1673", "audience_set": ROUND_E});
    let hop = json!({"tool_name": "history_search", "tool_call_id": "call-1673-search"});
    let body = json!({"messages": [{"origin": "assistant", "type": "tool_call",
                                    "id": "call-1673-search", "text": args.to_string()}]});
    h.lane("in_history_call", ctx, hop, body);
    let answers = h.routed("tool_result");
    assert_eq!(answers.len(), 1, "one call, one answer: {:?}", h.out);
    let turns = answers[0].messages();
    sj::from_str(turns[0]["text"].as_str().expect("a text")).expect("one JSON object")
}

#[test]
fn the_search_finds_an_inner_result() {
    if !shipped() {
        return;
    }
    let mut h = Hive::new();
    send_inner_call(&mut h, "t-1");
    send_inner_result(&mut h, "t-1");
    for args in [
        json!({"query": "Harwich"}),
        json!({"query": "Harwich", "kinds": ["inner_result"]}),
    ] {
        let answer = search(&mut h, args.clone());
        let hits = answer["hits"].as_array().cloned().unwrap_or_default();
        assert!(
            hits.iter().any(|x| x["kind"] == "inner_result"
                && x["excerpt"].as_str().unwrap_or("").contains("Harwich")),
            "{args}: the inner result is a hit: {answer}"
        );
    }
}
