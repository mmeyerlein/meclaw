//! GH #1714 (w4 einantwort), fix round 1 (review A, M1) -- a dropped sentence
//! reaches no window of the next round.
//!
//! WHY this file exists: `a_dropped_sentence_leaves_a_mark_and_no_window_row`
//! (in `gh1714_one_answer_beside_a_waited_call`) shows "no window row" only
//! by the missing `answer` at the dispatcher. The sentence still rides on the
//! `calls` lane beside its call. This pin follows it the whole way, with the
//! shipped scripts: the dispatcher under `stamped` without the bridge's stamp,
//! the collector's `in_calls` filing the round's assistant row, and the next
//! fan-in of the round -- whose `curate` carries the turn, the call and its
//! result, in that order, and nothing else.

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::{DISPATCHER, assemble, bundle_reply, calls_of, lane, run_cell};
use serde_json::{Value, json};

const TURN: &str = "t1";
const QUESTION: &str = "what does the train to Hamburg cost?";
const SENTENCE: &str = "I am checking the official fares now.";

fn row(role: &str, turn: Value) -> Value {
    json!({"turn_id": TURN, "iter": 0, "role": role, "turn": turn.to_string(),
           "fired": 0, "recorded_at": "2026-09-29T10:00:01.000000Z"})
}

#[test]
fn gh1714_a_dropped_sentence_reaches_no_window_of_the_next_round() {
    // The dispatcher under `stamped`, the round without the bridge's stamp.
    let model = json!({
        "header": {"context": {"session_id": "s1", "turn_id": TURN, "iter": "0"},
                   "hop": {"finish_reason": "tool_calls"}},
        "messages": [
            {"origin": "assistant", "type": "tool_call", "id": "c1",
             "text": json!({"name": "web_search", "arguments": "{}"}).to_string()},
            {"origin": "assistant", "type": "text", "text": SENTENCE}
        ]
    });
    let (out, _) = run_cell(DISPATCHER, &[("interim", json!("stamped"))], model);
    let calls = out
        .iter()
        .find(|m| m["header"]["route"] == "calls")
        .unwrap_or_else(|| panic!("the bundle leaves on calls: {out:?}"));
    assert!(
        calls.to_string().contains(SENTENCE),
        "check of the setup: the sentence rides beside its call: {calls}"
    );

    // The collector's `in_calls` files the round's assistant row.
    let filed = assemble(
        &[],
        lane(
            "in_calls",
            json!({"async_calls": calls["header"]["async_calls"],
                   "handoff_calls": calls["header"]["handoff_calls"]}),
            json!({"turn_id": TURN, "iter": "0"}),
            calls["messages"].clone(),
        ),
    );
    let assistant = filed
        .iter()
        .flat_map(calls_of)
        .map(|(_, op)| op)
        .find(|op| op["operation"] == "insert" && op["row"]["role"] == "assistant")
        .unwrap_or_else(|| panic!("in_calls files the assistant row: {filed:?}"));
    let assistant_turn: Value =
        serde_json::from_str(assistant["row"]["turn"].as_str().expect("the row's turn"))
            .expect("json");

    // The next fan-in of the round: the turn, the filed row, the call's result.
    let window = json!({"turns": [{"role": "user", "text": QUESTION, "consult_id": ""}],
                        "deferred": 0, "deferred_turns": []});
    let rows = json!([
        row("leg-window", window),
        row("assistant", assistant_turn.clone()),
        row(
            "tool",
            json!({"origin": "tool", "type": "tool_result", "id": "c1",
                           "text": "49 euro"})
        )
    ]);
    let mut doc = bundle_reply("round-check", TURN, &[("c-round-check-read", rows)]);
    doc["header"]["context"]["iter"] = json!("0");
    let out = assemble(&[], doc);
    let seam = out
        .iter()
        .find(|m| m["header"]["route"] == "curate")
        .unwrap_or_else(|| panic!("the round goes on: {out:?}"));
    let shape: Vec<(String, String)> = seam["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .map(|m| {
            (
                m["type"].as_str().unwrap_or_default().to_string(),
                m["text"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .take(40)
                    .collect(),
            )
        })
        .collect();
    let call_text: String = assistant_turn[0]["text"]
        .as_str()
        .unwrap_or_default()
        .chars()
        .take(40)
        .collect();
    assert_eq!(
        shape,
        vec![
            ("text".to_string(), QUESTION.to_string()),
            ("tool_call".to_string(), call_text),
            ("tool_result".to_string(), "49 euro".to_string()),
        ],
        "the window of the next round: the turn, the call, its result: {seam}"
    );
}
