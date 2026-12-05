//! GH #1738 (w4 teil-7, K2) -- in the silent call of a heard turn the
//! person's words of that turn say "now" whenever an earlier turn of the
//! window is framed as the person's own.
//!
//! WHY this file exists: GH #1337 frames the person's words only when
//! something else stands before them in their element. The turn that opened
//! the window with a folded recall keeps the past frame from then on; the
//! next heard turn ("Ja.") has nothing before it in its element and stood
//! bare. Measured in the soul2me run w4-teil-7 (scherbe-0, request L17419):
//! the silent call's window held "[the person -- their own words]" around
//! turn 1, a recall round, then "Ja." without a frame -- the only label
//! "their own words" pointed at the wrong turn, and the model copied the
//! turn-1 sentence into `said` and `quote` (L17540 `profile_unquoted`,
//! L17509 `quote_not_in_source`; teil-4 L19339 the same, 2 of 2). The text
//! path, where a notes block stands before "Ja.", framed it "now" and wrote
//! `said "Ja."` right (teil-4 K5). Structure only, never a reading of words.
//! Filter: `test(/gh1738_silentframe/)`.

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
use meclaw_core::serde_json::{Value, json};

/// The frame of the person's words in the element of the running round.
const NOW: &str = "[the person, now -- their own words to you]";
/// The frame of the person's words in an element of an earlier round.
const PAST: &str = "[the person -- their own words]";
const RECALL_FRAME: &str = "[memory, from before this turn -- not said now]";
const SESSION: &str = "phone-session-1";
const FIRST: &str = "I cannot eat strawberries.";
const ASKED: &str = "Shall I remember that you cannot eat strawberries?";
const YES: &str = "Yes.";
const NOTED: &str = "Good, I will remember that.";

/// The lead's `listen_sections`: a target and a gate over the stamp's choices.
fn listen() -> Value {
    json!(
        json!({"target": "brain",
               "when": {"depth": ["important"], "risk": ["strained", "acute"]}})
        .to_string()
    )
}

fn choice(value: &str) -> Value {
    json!({"value": value, "p": 0.9, "source": "model"})
}

/// A talky curator whose running session only hears its turns: every heard
/// turn goes out as the silent sections call (GH #1538).
fn hearing() -> Hive {
    let mut h = curator(&[
        ("policy", "live_feed", json!("1")),
        ("lead", "live_turn", json!("listen")),
        ("lead", "listen_sections", listen()),
    ])
    .reporting_composite("talky");
    h.out.clear();
    h
}

/// One heard turn `turn` with `messages`: the model calls it sent.
fn heard(h: &mut Hive, turn: &str, messages: Value) -> Vec<Msg> {
    h.out.clear();
    let mut hop = json!({"session_id": SESSION, "turn_id": turn, "iter": "0", "phase": "",
                         "path": "talk", "needs": "", "families": "",
                         "choices": json!({"depth": choice("important"),
                                           "risk": choice("strained")}).to_string()});
    let mut ctx = json!({"session_id": SESSION, "turn_id": turn, "iter": "0",
                         "channel": "test", "audience_set": ROUND_E, "path": "talk"});
    for (k, v) in obj(live_keys(LIVE)) {
        hop[k.as_str()] = v.clone();
        ctx[k.as_str()] = v;
    }
    h.lane("in_curate", ctx, hop, json!({"messages": messages}));
    h.out
        .iter()
        .filter(|m| m.route() == "model_call")
        .cloned()
        .collect()
}

/// The one silent call of a heard turn.
fn silent(h: &mut Hive, turn: &str, messages: Value) -> Msg {
    let sent = heard(h, turn, messages);
    assert_eq!(sent.len(), 1, "one silent call: {:?} {:?}", h.out, h.stderr);
    assert_eq!(sent[0].hop["call_kind"], json!("sections"), "{:?}", sent[0]);
    sent[0].clone()
}

/// A heard round: the words, the memory's recall round, the spoken answer.
fn round(words: &str, recall: &str, spoken: &str) -> Value {
    json!([
        user(words),
        tool_call(recall, "memory_recall"),
        tool_result(recall, "WHAT WAS SAID\n  user: \"hello\""),
        said(spoken),
    ])
}

/// The id and frame the person's `words` close their element with.
fn framed(words: &str, frame: &str) -> String {
    format!("[#{}] {frame}\n{words}", short_id(&user(words)))
}

/// The texts of the person's elements in `c`, in order.
fn persons(c: &Msg) -> Vec<String> {
    c.messages()
        .iter()
        .filter(|m| m["origin"] == json!("user") && m["type"] == json!("text"))
        .map(|m| m["text"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// The window form of teil-7 L17419: turn 1 opened the window with a
/// folded recall and is framed as past, turn 2 brings its own recall round
/// and a bare yes -- the silent call frames the yes as now.
#[test]
fn gh1738_silentframe_the_heard_yes_says_now() {
    if !shipped() {
        return;
    }
    let mut h = hearing();
    let c1 = silent(
        &mut h,
        "t1",
        round(FIRST, "call_recall_0123456789abc001", ASKED),
    );
    let p1 = persons(&c1);
    assert!(
        p1.last()
            .is_some_and(|t| t.contains(RECALL_FRAME) && t.ends_with(&framed(FIRST, NOW))),
        "turn 1 opens the window, its recall folded, its words now: {:?}",
        c1.messages()
    );
    let c2 = silent(
        &mut h,
        "t2",
        round(YES, "call_recall_0123456789abc002", NOTED),
    );
    let p2 = persons(&c2);
    assert_eq!(p2.len(), 2, "turn 1 and turn 2: {p2:?}");
    assert!(
        p2[0].contains(RECALL_FRAME) && p2[0].ends_with(&framed(FIRST, PAST)),
        "turn 1 stays framed as past: {p2:?}"
    );
    assert_eq!(
        p2[1],
        framed(YES, NOW),
        "the heard turn's words carry the now frame: {p2:?}"
    );
    // One label per turn, each on its own turn: the past one on turn 1,
    // the now one on the words of the turn the call annotates.
    let all: String = p2.join("\n");
    assert_eq!(all.matches(NOW).count(), 1, "{p2:?}");
    assert_eq!(all.matches(PAST).count(), 1, "{p2:?}");
}

/// Without a framed earlier turn the heard turn's words stay as GH #1337
/// left them: bare, nothing before them -- the silent call adds a frame
/// only where an earlier one would point at the wrong turn.
#[test]
fn gh1738_silentframe_no_earlier_frame_leaves_the_words_bare() {
    if !shipped() {
        return;
    }
    let mut h = hearing();
    let _ = silent(&mut h, "t1", json!([user(FIRST), said(ASKED)]));
    let c2 = silent(&mut h, "t2", json!([user(YES), said(NOTED)]));
    let p2 = persons(&c2);
    for t in &p2 {
        assert!(!t.contains("[the person"), "no frame anywhere: {p2:?}");
    }
    assert_eq!(
        p2.last().cloned().unwrap_or_default(),
        format!("[#{}] {YES}", short_id(&user(YES)))
    );
}
