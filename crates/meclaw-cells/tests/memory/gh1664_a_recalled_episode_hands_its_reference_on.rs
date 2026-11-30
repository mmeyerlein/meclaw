//! GH #1664 (strand verweis, R-67-1) -- a recalled episode hands its
//! reference on.
//!
//! The memory keeps beside every episode from a curator the row on the wall it
//! was copied from (`wall_ref`, `{curator, seq, hash, nth}`). The recall hands that
//! reference on with the episode, as a FIELD of the bundle's JSON -- tier 0 on
//! the item of `episodes`, tier 1 on the episode candidate -- and never as a word
//! of the text lines: the curator's `recall_in_wall` reads those lines as quotes,
//! so they stay byte for byte what they were. An episode without a reference
//! (from elsewhere, or from before the column) carries no key.
//!
//! Everything runs the shipped `params.script_inline` of `recall` against
//! injected store replies -- no colony, no model, nothing spent.

// harness_fold: #[path = "support/memory_hive_subject.rs"]
#[allow(unused_imports)]
use crate::support; // harness_fold: mod support;

use meclaw_core::serde_json::{self, Value, json};

const RECALL_CONFIG: &str = "../../templates/memory-hive/recall/config.json";
const AUDIENCE: &str = r#"["agent:egon","member:alex"]"#;
const CHANNEL: &str = "direct:alex";
const SESSION: &str = "s-1664";
const QUESTION: &str = "Which wood is the beam?";
const AT: &str = "2026-11-26T10:00:00.000000Z";

fn run(doc: &Value) -> Vec<Value> {
    meclaw_testing::emit_all(&meclaw_testing::shipped_script(RECALL_CONFIG), doc)
}

/// The reference as `./writer` keeps it in the column: canonical JSON text.
fn wall_ref() -> Value {
    json!({"curator": "./assistants/egon/talky/curator", "hash": "9f2c1a", "nth": 0, "seq": 41})
}

fn column(reference: &Value) -> Value {
    json!(serde_json::to_string(reference).expect("json"))
}

/// One episode row as the store answers it, with `wall_ref` set to `col`
/// (`None`: a row from before the column, the key is not there at all).
fn episode(id: &str, content: &str, col: Option<Value>) -> Value {
    let mut row = json!({"id": id, "session_id": SESSION, "sender": "user",
                         "speaker": "member:alex", "content": content,
                         "happened_at": AT, "recorded_at": AT,
                         "channel": CHANNEL, "audience_set": AUDIENCE});
    if let Some(col) = col {
        row["wall_ref"] = col;
    }
    row
}

fn ctx(phase: &str, tier: &str) -> Value {
    json!({"mem_phase": phase, "recall_id": "r1", "memory_tier": tier,
           "recall_query": QUESTION, "recall_as_of": "2026-11-27T00:00:00Z",
           "recall_window_from": "", "recall_window_to": "",
           "audience_now": ["agent:egon", "member:alex"], "channel": CHANNEL,
           "session_id": SESSION, "turn_id": "s-1664#9"})
}

/// A store BUNDLE reply: N `tool_result` turns plus the `results[]` slot.
fn bundle_reply(context: Value, legs: &[(&str, Value)]) -> Value {
    json!({
        "header": {"context": context,
                   "hop": {"operation": "bundle", "rows_affected": 1, "bundle_errors": 0}},
        "messages": legs.iter().map(|(id, rows)| json!(
            {"origin": "tool", "type": "tool_result", "id": id, "text": rows.to_string()}))
            .collect::<Vec<_>>(),
        "results": legs.iter().map(|(id, _)| json!(
            {"tool_call_id": id, "operation": "select", "rows_affected": 1,
             "duration_ms": 0})).collect::<Vec<_>>()
    })
}

/// The store call with tool-call id `id` among everything emitted.
fn call(out: &[Value], id: &str) -> Value {
    out.iter()
        .flat_map(|m| m["messages"].as_array().cloned().unwrap_or_default())
        .find(|t| t["type"] == "tool_call" && t["id"] == id)
        .map(|t| serde_json::from_str(t["text"].as_str().expect("text")).expect("args"))
        .unwrap_or_else(|| panic!("no store call {id} in {out:#?}"))
}

fn asks_the_column(op: &Value) -> bool {
    op["columns"]
        .as_array()
        .is_some_and(|c| c.contains(&json!("wall_ref")))
}

/// The bundle message, its JSON and its text lines.
fn bundle_of(out: &[Value]) -> (Value, String) {
    let msg = out
        .iter()
        .find(|m| m["header"]["route"] == "bundle")
        .unwrap_or_else(|| panic!("no bundle: {out:#?}"));
    let json: Value = serde_json::from_str(
        msg["system"]["memory"]["bundle"]["text"]
            .as_str()
            .expect("bundle json"),
    )
    .expect("bundle parses");
    let text = msg["messages"][0]["text"]
        .as_str()
        .expect("text")
        .to_string();
    (json, text)
}

/// The tier-0 bundle for a session whose turns are `rows`.
fn tier0(rows: Value) -> (Value, String) {
    bundle_of(&run(&bundle_reply(
        ctx("legs", "0"),
        &[
            ("r-leg-episodes", rows),
            ("r-leg-beliefs", json!([])),
            ("r-leg-foresight", json!([])),
            ("r-leg-mutes", json!([])),
        ],
    )))
}

fn scratch(leg: &str, payload: &Value) -> Value {
    json!({"request_id": "r1", "leg": leg, "payload": payload.to_string(), "fired": 1})
}

/// The tier-1 bundle for one episode candidate hydrated from `row`.
fn tier1(row: Value) -> (Value, String) {
    let fused = json!({
        "candidates": [{"kind": "episode", "id": "e-1", "score": 0.075,
                        "legs": ["keyword"]}],
        "legs_present": ["keyword"],
        "leg_sizes": {"keyword": 1, "semantic": 0, "graph": 0, "temporal": 0},
        "leg_capped": {},
        "semantic_degraded": false
    });
    let rows = json!([
        scratch("fused", &fused),
        scratch("hyd-ep", &json!([row])),
        scratch("hyd-fact", &json!([])),
        scratch("hyd-axis", &json!([]))
    ]);
    bundle_of(&run(&json!({
        "header": {"context": ctx("t1-emit", "1"), "hop": {"operation": "select"}},
        "messages": [{"origin": "tool", "type": "tool_result", "id": "r",
                      "text": rows.to_string()}]
    })))
}

/// The hydration the tier-1 legs phase asks for one semantic episode hit.
fn hydration() -> Value {
    let join = run(&bundle_reply(
        ctx("t1-join", "1"),
        &[
            ("r-join-anchor", json!([])),
            (
                "r-join-sem",
                json!([{"owner_id": "e-1", "model_id": "m-1",
                        "owner_table": "episodes", "distance": 10}]),
            ),
        ],
    ));
    // The join parks its page under the leg `sem`.
    let sem: Value = join
        .iter()
        .flat_map(|m| m["messages"].as_array().cloned().unwrap_or_default())
        .filter(|t| t["type"] == "tool_call")
        .map(|t| serde_json::from_str::<Value>(t["text"].as_str().expect("text")).expect("args"))
        .find(|a| a["table"] == "recall_scratch" && a["row"]["leg"] == "sem")
        .map(|a| serde_json::from_str(a["row"]["payload"].as_str().expect("payload")).expect("sem"))
        .unwrap_or_else(|| panic!("no parked sem in {join:#?}"));
    let legs = json!({"kw-ep": [], "kw-fact": [], "temporal": [], "self": [], "beliefs": [],
                      "anchors": [], "axis": {}, "model": {"model_id": "m-1", "dim": 1024}});
    let out = run(&bundle_reply(
        ctx("t1-legs", "1"),
        &[
            ("r-legs-sem-aud", json!([])),
            (
                "r-legs-sem-aud-ep",
                json!([episode("e-1", "The beam is spruce.", None)]),
            ),
            (
                "r-legs-read",
                json!([scratch("legs", &legs), scratch("sem", &sem)]),
            ),
        ],
    ));
    call(&out, "r-hyd-ep")
}

#[test]
fn a_recalled_episode_hands_its_reference_on() {
    // The two reads an episode of a bundle comes from ask for the column: the
    // tier-0 session leg and the tier-1 hydration.
    let ask = run(&json!({
        "header": {"context": ctx("", "0"), "hop": {"route": "in_query"}},
        "messages": [{"origin": "user", "type": "text", "text": QUESTION}]
    }));
    let leg = call(&ask, "r-leg-episodes");
    assert!(asks_the_column(&leg), "tier 0 reads wall_ref: {leg}");
    let hyd = hydration();
    assert!(asks_the_column(&hyd), "tier 1 hydrates wall_ref: {hyd}");

    // Tier 0: the item carries the reference as an object; the line is the
    // line of a row without one, byte for byte.
    let words = "The beam is spruce.";
    let (with, with_text) = tier0(json!([episode("e-1", words, Some(column(&wall_ref())))]));
    let (without, without_text) = tier0(json!([episode("e-1", words, None)]));
    let (empty, empty_text) = tier0(json!([episode("e-1", words, Some(json!("")))]));
    assert_eq!(
        with["episodes"][0]["wall_ref"],
        wall_ref(),
        "tier 0 hands the reference on: {with}"
    );
    assert_eq!(
        with_text, without_text,
        "the text line of the bundle is unchanged"
    );
    assert!(
        !with_text.contains("9f2c1a") && !with_text.contains("wall_ref"),
        "the reference is no word of the line: {with_text}"
    );
    for (b, t) in [(&without, &without_text), (&empty, &empty_text)] {
        assert!(
            b["episodes"][0].get("wall_ref").is_none(),
            "an episode without a reference carries no key: {b}"
        );
        assert_eq!(t, &with_text);
    }

    // Tier 1: the same on the episode candidate.
    let (with, with_text) = tier1(episode("e-1", words, Some(column(&wall_ref()))));
    let (without, without_text) = tier1(episode("e-1", words, Some(json!(""))));
    let cand = |b: &Value| {
        b["candidates"]
            .as_array()
            .and_then(|c| c.iter().find(|c| c["kind"] == "episode").cloned())
            .unwrap_or_else(|| panic!("an episode candidate: {b}"))
    };
    assert_eq!(
        cand(&with)["wall_ref"],
        wall_ref(),
        "tier 1 hands the reference on: {with}"
    );
    assert!(
        cand(&without).get("wall_ref").is_none(),
        "an episode without a reference carries no key: {without}"
    );
    assert_eq!(
        with_text, without_text,
        "the text lines of the tier-1 bundle are unchanged"
    );
    assert!(
        !with_text.contains("9f2c1a") && !with_text.contains("wall_ref"),
        "the reference is no word of the lines: {with_text}"
    );
}
