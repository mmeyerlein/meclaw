//! w4 takt (GH #1716) -- the lead's gate `listen_sections.when` can say
//! "every heard turn".
//!
//! WHY this file exists: a heard turn of a running session (`live_turn`
//! `listen`) got its one silent call only when the route stamp's choices met
//! the gate `listen_sections.when` (GH #1538); a set could name the strained
//! and acute moments, but not "every turn the person said": an empty gate read
//! as off. `"when": "always"` is that gate -- every heard turn gets exactly
//! one silent call, in the order of the turns, whatever its stamp's choices;
//! the voice has answered the turn already and nothing of the turn waits on
//! the call. No other model call goes per turn. Shipped, the knob is empty and
//! the gate over choices reads as before.
//!
//! The hive in one process (`support/curator_hive.rs`), the composite's
//! shipped edges, every knob as an instance's override; no model.

// harness_fold: #[path = "support/assistant_followup.rs"]
#[allow(unused_imports)]
use crate::assistant_followup; // harness_fold: mod assistant_followup;
// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;
// harness_fold: #[path = "support/curator_live.rs"]
#[allow(unused_imports)]
use crate::curator_live; // harness_fold: mod curator_live;

use assistant_followup::curator;
use curator_hive::*;
use curator_live::{LIVE, live_keys};
use meclaw_core::serde_json::{self as sj, Value, json};

/// The knob of the lead.
const KNOB: &str = "listen_sections";
/// The kind of the silent call.
const KIND: &str = "sections";
/// The target the pins name.
const TARGET: &str = "quick_bridge";
/// The session of the running call.
const SESSION: &str = "phone-session-1";

/// The gate that says "every heard turn".
fn always() -> Value {
    json!(json!({"target": TARGET, "when": "always"}).to_string())
}

/// The gate over the stamp's choices, as GH #1538 ships its example.
fn over_choices() -> Value {
    json!(
        json!({"target": TARGET,
               "when": {"depth": ["important"], "risk": ["strained", "acute"]}})
        .to_string()
    )
}

fn choice(value: &str, source: &str) -> Value {
    json!({"value": value, "p": if source == "model" { 0.9 } else { 0.0 }, "source": source})
}

fn choices(depth: Value, risk: Value) -> Value {
    json!(json!({"depth": depth, "risk": risk}).to_string())
}

/// A hive whose running session's turns are only heard, `over` on top.
fn hearing(over: &[(&str, &str, Value)]) -> Hive {
    let mut all: Vec<(&str, &str, Value)> = vec![
        ("policy", "live_feed", json!("1")),
        ("lead", "live_turn", json!("listen")),
    ];
    all.extend(over.iter().cloned());
    curator(&all).reporting_composite("talky")
}

/// The heard turn `turn` of the running session: the person's words and
/// the voice's answer, its stamp's choices on the seam (`None`: none).
fn heard_turn(h: &mut Hive, turn: &str, words: &str, choices: Option<Value>) {
    let mut hop = json!({"session_id": SESSION, "turn_id": turn, "iter": "0", "phase": "",
                         "path": "talk", "needs": "", "families": ""});
    let mut ctx = json!({"session_id": SESSION, "turn_id": turn, "iter": "0",
                         "channel": "test", "audience_set": ROUND_E, "path": "talk"});
    for (k, v) in obj(live_keys(LIVE)) {
        hop[k.as_str()] = v.clone();
        ctx[k.as_str()] = v;
    }
    if let Some(c) = choices {
        hop["choices"] = c;
    }
    h.lane(
        "in_curate",
        ctx,
        hop,
        json!({"messages": [user(words), said("I hear you.")]}),
    );
}

/// Every model call or errand in `h.out`.
fn calls(h: &Hive) -> Vec<Msg> {
    h.out
        .iter()
        .filter(|m| m.route() == "model_call" || m.route() == "errand")
        .cloned()
        .collect()
}

fn marks(h: &Hive, kind: &str) -> Vec<Value> {
    h.rows(&format!(
        "SELECT value FROM marks WHERE kind = '{kind}' ORDER BY seq"
    ))
    .into_iter()
    .map(|r| sj::from_str(r[0].as_str().unwrap_or("null")).unwrap_or(Value::Null))
    .collect()
}

/// The turns of a running call: what the person said and the stamp's choices
/// -- met, none, the route model's fallback, under the old gate.
fn turns() -> Vec<(&'static str, &'static str, Option<Value>)> {
    vec![
        (
            "phone-turn-1",
            "My knee has hurt since yesterday.",
            Some(choices(
                choice("important", "model"),
                choice("strained", "model"),
            )),
        ),
        ("phone-turn-2", "The weather is fine today.", None),
        (
            "phone-turn-3",
            "We had soup for lunch.",
            Some(choices(
                choice("everyday", "fallback"),
                choice("calm", "fallback"),
            )),
        ),
        (
            "phone-turn-4",
            "My grandson visits on Sunday.",
            Some(choices(
                choice("everyday", "model"),
                choice("calm", "model"),
            )),
        ),
    ]
}

/// `"when": "always"`: each heard turn sends exactly one silent call to the
/// knob's target, the calls leave in the order of the turns, and none of the
/// turns parks -- whatever the stamp's choices say, and none waits on the
/// answer of an earlier one.
#[test]
fn every_heard_turn_gets_one_silent_call_when_the_gate_says_always() {
    if !shipped() {
        return;
    }
    let mut h = hearing(&[("lead", KNOB, always())]);
    let mut order = Vec::new();
    for (turn, said, c) in turns() {
        h.out.clear();
        heard_turn(&mut h, turn, said, c.clone());
        let sent = calls(&h);
        assert_eq!(
            sent.len(),
            1,
            "{turn} ({c:?}): one silent call: {:?} {:?}",
            h.out,
            h.stderr
        );
        let call = &sent[0];
        assert_eq!(call.route(), "model_call", "{turn}: {call:?}");
        assert_eq!(call.hop["call_kind"], json!(KIND), "{turn}: {call:?}");
        assert_eq!(call.hop["target"], json!(TARGET), "{turn}: {call:?}");
        assert_eq!(
            call.body.get("tool_scope"),
            Some(&json!({"allow": []})),
            "{turn}: the silent call has no tool: {call:?}"
        );
        order.push(call.hop["turn_id"].clone());
    }
    let want: Vec<Value> = turns().iter().map(|(t, _, _)| json!(t)).collect();
    assert_eq!(
        order, want,
        "the silent calls leave in the order of the turns"
    );
    assert!(
        marks(&h, "turn_parked").is_empty(),
        "no heard turn parks: {:?}",
        marks(&h, "turn_parked")
    );
}

/// The voice has answered the heard turn before the curator sees it, and
/// nothing of the turn hangs on the silent call: the lead's verdict names no
/// target, no feed and no wait, its one side entry is the silent call; the
/// call leaves in the delivery of the turn, and the next heard turn's call
/// leaves while the first is still unanswered.
#[test]
fn the_voice_never_waits_for_the_silent_call() {
    if !shipped() {
        return;
    }
    let mut h = hearing(&[("lead", KNOB, always())]);
    let mut first = Vec::new();
    for (i, (turn, said, c)) in turns().into_iter().take(2).enumerate() {
        h.out.clear();
        heard_turn(&mut h, turn, said, c);
        let row: Value =
            sj::from_str(&h.lead_state(&format!("verdict:{SESSION}"))).unwrap_or(Value::Null);
        let v = &row["verdict"];
        assert_eq!(
            v["target"],
            json!(""),
            "{turn}: the voice's turn has no target: {row}"
        );
        assert_eq!(v["reason"], json!("listen"), "{turn}: {row}");
        assert_eq!(v["wait"], json!({}), "{turn}: no wait on the turn: {row}");
        assert_eq!(
            v["feed"],
            json!([]),
            "{turn}: no feed hangs on the turn: {row}"
        );
        assert_eq!(
            v["side"],
            json!([{"when": KIND, "target": TARGET}]),
            "{turn}: the one side entry is the silent call: {row}"
        );
        let sent = calls(&h);
        assert_eq!(
            sent.len(),
            1,
            "{turn}: the call leaves with the turn: {:?}",
            h.stderr
        );
        if i == 0 {
            first = sent;
        } else {
            assert_ne!(
                sent[0].hop["turn_id"], first[0].hop["turn_id"],
                "the second turn's call leaves before the first is answered"
            );
        }
    }
}

/// Shipped the knob is empty and the gate over choices reads as before: no
/// silent call off, one only over the gate, an empty gate stays off (said),
/// and `always` reaches only a heard turn.
#[test]
fn shipped_the_gate_is_unchanged() {
    if !shipped() {
        return;
    }
    let cfg = read_json(&repo("templates/lead/lead/config.json"));
    assert_eq!(cfg["params"][KNOB], json!(""), "the knob ships empty");
    assert_eq!(
        cfg["contract"]["settings"][KNOB]["default"],
        json!(""),
        "the contract's default is empty"
    );
    let [t1, _, _, t4]: [_; 4] = turns().try_into().expect("four turns");
    // Shipped: no call, the turn parks as heard.
    let mut h = hearing(&[]);
    h.out.clear();
    heard_turn(&mut h, t1.0, t1.1, t1.2.clone());
    assert!(calls(&h).is_empty(), "shipped: no call: {:?}", calls(&h));
    assert_eq!(
        marks(&h, "turn_parked"),
        vec![json!({"reason": "listen", "iter": 0})],
        "shipped: the turn is heard as before"
    );
    // The gate over choices: one call over it, none under it.
    for ((turn, said, c), want) in [(t1.clone(), 1), (t4.clone(), 0)] {
        let mut h = hearing(&[("lead", KNOB, over_choices())]);
        h.out.clear();
        heard_turn(&mut h, turn, said, c);
        assert_eq!(calls(&h).len(), want, "{turn}: {:?}", h.stderr);
    }
    // An empty gate is no gate: off, and said.
    let empty = json!(json!({"target": TARGET, "when": {}}).to_string());
    let mut h = hearing(&[("lead", KNOB, empty)]);
    h.out.clear();
    heard_turn(&mut h, t1.0, t1.1, t1.2.clone());
    assert!(
        calls(&h).is_empty(),
        "an empty gate is off: {:?}",
        calls(&h)
    );
    // `always` only reaches a heard turn: a turn of its own is called as
    // before, no silent call.
    let mut h = hearing(&[("lead", KNOB, always())]);
    h.out.clear();
    h.lane(
        "in_curate",
        json!({"session_id": "text-1", "turn_id": "text-turn-1", "iter": "0",
               "channel": "test", "audience_set": ROUND_E, "path": "talk"}),
        json!({"session_id": "text-1", "turn_id": "text-turn-1", "iter": "0", "phase": "",
               "path": "talk", "needs": "", "families": ""}),
        json!({"messages": [user(t1.1)]}),
    );
    let sent = calls(&h);
    assert_eq!(sent.len(), 1, "{:?} {:?}", h.out, h.stderr);
    assert!(
        sent[0].hop.get("call_kind").is_none(),
        "a turn of its own is no silent call: {:?}",
        sent[0]
    );
}
