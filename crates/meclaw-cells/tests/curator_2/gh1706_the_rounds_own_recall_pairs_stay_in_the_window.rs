//! GH #1706 -- the model sees its own recall results of the running round.
//!
//! WHY this file exists: with `recall: false` in its profile a target's
//! window drops the wall rows of kind `recall` (`fast_items`, `no_kinds_of`),
//! and the wall files every `memory_recall` pair under that kind -- the
//! collector's pushed one and the model's own call alike. In the lab (case W3,
//! stage b, a real model on the brain) the model called `memory_recall`, its
//! result never reached the next call of the same round, and it asked again:
//! nine calls with byte-identical windows until `max_iter` 8 ended the round
//! with the cap text. The rule this file pins: the pairs the model called
//! itself in the running round stay in the window; the memory's pushed pair
//! (`call_recall_<16 hex>`) and every recall pair of an earlier round still
//! fall. One run per way a profile with `recall` off reaches the cut: a
//! profile without `keep_recent` (the lab's brain variant), and the shipped
//! profiles of `talky/quick` and `talky/quick_bridge` (the short window).
//! The rows are synthetic, built after the form of the lab trace.
//!
//! Runs the shipped curator hive (`support/curator_hive.rs`); no model.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;
// harness_fold: #[path = "support/curator_target.rs"]
#[allow(unused_imports)]
use crate::curator_target; // harness_fold: mod curator_target;

use curator_hive::*;
use curator_target::*;
use meclaw_core::serde_json::{Value, json};

/// The model's own `memory_recall` of the earlier round (a provider id).
const OLD_ID: &str = "toolu_01earlierroundrecall";
/// What that lookup found.
const OLD_FIND: &str = "WHAT WAS SAID\n  user: \"The umbrella is in the hallway.\"";
/// The model's own `memory_recall` of the running round (a provider id).
const NEW_ID: &str = "toolu_01runningroundrecall";
/// What that lookup found: the words the model asked for.
const NEW_FIND: &str = "WHAT WAS SAID\n  user: \"The strudel recipe is from my neighbour.\"";
/// The memory's pushed pair of the running round (collector form).
const PUSH_ID: &str = "call_recall_00000000000017a6";
/// What the push carried.
const PUSH_FIND: &str = "WHAT THIS MEMORY HOLDS\n  user: \"pushed, not asked for\"";

/// The shipped `window_profile` of a talky cell.
fn shipped_profile(cell: &str) -> Value {
    let p = read_json(&repo(&format!("templates/talky/{cell}/config.json")))["params"]
        ["window_profile"]
        .clone();
    assert_eq!(
        p["recall"],
        json!(false),
        "check of the setup: {cell} keeps the memory out"
    );
    p
}

/// The messages of the one call the curate `calls` ends with, whatever
/// target it went to.
fn messages_of(h: &Hive, calls: &[Msg]) -> String {
    let c = the_call(h, calls);
    c.body
        .get("messages")
        .map(|m| m.to_string())
        .unwrap_or_default()
}

/// One lookup round of turn `turn`: the person's words (beside `push`, the
/// pairs the collector brings with them), the model calls `memory_recall`
/// itself, the next call of the same round brings the pair. The messages of
/// that next call.
fn lookup_round(
    h: &mut Hive,
    turn: &str,
    words: &str,
    push: Vec<Value>,
    id: &str,
    find: &str,
) -> String {
    let mut first = push;
    first.push(user(words));
    let calls = curate_for(h, Some("seat"), turn, 0, Value::Array(first), json!({}));
    let c = the_call(h, &calls);
    answer(
        h,
        &c,
        "tool_calls",
        warm_usage(),
        json!([tool_call(id, "memory_recall")]),
    );
    let calls = curate_for(
        h,
        Some("seat"),
        turn,
        1,
        json!([tool_call(id, "memory_recall"), tool_result(id, find)]),
        json!({}),
    );
    messages_of(h, &calls)
}

/// What the second call of the running round shows, for a target with
/// `profile`: `(own pair, push, earlier round's pair)`.
fn seen(profile: Value) -> (bool, bool, bool) {
    let mut h = Hive::with(&[]);
    announce_profile(&mut h, "seat", profile);
    turn_for(
        &mut h,
        "seat",
        "t0",
        "Good morning.",
        "Good morning to you.",
    );
    lookup_round(
        &mut h,
        "t1",
        "Where is my umbrella?",
        vec![],
        OLD_ID,
        OLD_FIND,
    );
    let calls = curate_for(&mut h, Some("seat"), "t1", 2, json!([]), json!({}));
    if let Some(c) = calls.first() {
        answer(
            &mut h,
            c,
            "stop",
            warm_usage(),
            json!([said("In the hallway.")]),
        );
    }
    let m = lookup_round(
        &mut h,
        "t2",
        "From whom did I have the strudel recipe?",
        vec![
            tool_call(PUSH_ID, "memory_recall"),
            tool_result(PUSH_ID, PUSH_FIND),
        ],
        NEW_ID,
        NEW_FIND,
    );
    (
        m.contains(NEW_ID) && m.contains("my neighbour"),
        m.contains(PUSH_ID),
        m.contains(OLD_ID),
    )
}

#[test]
fn gh1706_the_rounds_own_recall_pairs_stay_in_the_window() {
    if !shipped() {
        return;
    }
    for (way, profile) in [
        ("no keep_recent (the lab's brain)", json!({"recall": false})),
        ("talky/quick", shipped_profile("quick")),
        ("talky/quick_bridge", shipped_profile("quick_bridge")),
    ] {
        assert_eq!(
            seen(profile),
            (true, false, false),
            "{way}: (own pair of the running round, the memory's push, the earlier round's pair)"
        );
    }
    // Counter-arm: with the memory on, the push stands as well -- the cut
    // above is the profile's, not a lost pair.
    assert!(seen(json!({"recall": true})).1, "recall on: the push");
}

/// The cut alone, as `fast_items` sees it: the running round `t2` keeps the
/// model's own pair, the push and the earlier round's pair fall.
#[test]
fn gh1706_fast_items_keeps_only_the_running_rounds_own_pairs() {
    if !shipped() {
        return;
    }
    let els = [
        (1, user("Where is my umbrella?"), "t1", ""),
        (2, tool_call(OLD_ID, "memory_recall"), "t1", "recall"),
        (3, tool_result(OLD_ID, OLD_FIND), "t1", "recall"),
        (4, said("In the hallway."), "t1", "assistant"),
        (5, tool_call(PUSH_ID, "memory_recall"), "t2", "recall"),
        (6, tool_result(PUSH_ID, PUSH_FIND), "t2", "recall"),
        (
            7,
            user("From whom did I have the strudel recipe?"),
            "t2",
            "user",
        ),
        (8, tool_call(NEW_ID, "memory_recall"), "t2", "recall"),
        (9, tool_result(NEW_ID, NEW_FIND), "t2", "recall"),
    ];
    let items: Vec<Value> = els
        .iter()
        .map(|(s, el, _, _)| json!([s, el, "", false]))
        .collect();
    let wall: Vec<Value> = els
        .iter()
        .map(|(s, _, t, k)| json!({"seq": s, "session_id": "s1", "turn_id": t, "kind": k}))
        .collect();
    let (got, err) = policy_scope(
        json!({}),
        "[x[0] for x in fast_items(ARGS['items'], ARGS['wall'], 0, ('s1', 't2'), ('recall',))]",
        json!({"items": items, "wall": wall}),
    );
    assert_eq!(got, json!([1, 4, 7, 8, 9]), "{err}");
}
