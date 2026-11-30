//! OR-W2-55 (GH #1661) -- a delegation round is booked without a feed entry.
//!
//! WHY this file exists: `./policy` told the lead of a delegation round's
//! first call (`lead_note` "round", condition `delegation`) only when the
//! verdict carried a feed entry for it. The lead names one only when it knows
//! the duration (booked rounds or a default of the set), so a family without
//! a default was never booked and never learned its duration (set 0.76: 15 of
//! 18 families). Now the note goes at every first call of a delegation round,
//! with or without an entry; the feed itself is unchanged -- the voice hears
//! only what has an entry.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;
// harness_fold: #[path = "support/curator_feed.rs"]
#[allow(unused_imports)]
use crate::curator_feed; // harness_fold: mod curator_feed;
// harness_fold: #[path = "support/curator_moveout.rs"]
#[allow(unused_imports)]
use crate::curator_moveout; // harness_fold: mod curator_moveout;

use curator_feed::feed_marks_of;
use curator_hive::*;
use curator_moveout::{answer_call, booked, table_turns};
use meclaw_core::serde_json::{Value, json};

const ASK: &str = "What is the weather tomorrow?";
/// The collector keys a delegation round `<turn>~<deadline_ms>~<hex8>`.
const ROUND_1: &str = "t1~4102444800000~ab12cd34";
const ROUND_2: &str = "t2~4102444800000~cd34ef56";

/// A delegation route and the advise on, but no default for any family: the
/// lead knows no duration of `weather` until it booked one.
fn no_default() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        ("lead", "event_routes", json!("delegation:quick_bridge")),
        ("lead", "horizon_feed", json!("1")),
    ]
}

fn hive() -> Hive {
    let mut h = Hive::with(&no_default()).reporting_composite("talky");
    h.check_emits = true;
    h
}

/// A curate of the delegation round `turn` (delegation `id`) at `iter`. No
/// tool is needed: no required tool round (`must_call`), no errand
/// (`external`) -- only the condition `delegation` can hold.
fn seam(h: &mut Hive, turn: &str, id: &str, iter: &str, body: Value) {
    h.out.clear();
    let hop = json!({"session_id": "s1", "turn_id": turn, "iter": iter, "phase": "",
                         "live": "call-9", "path": "simple", "needs": "",
                         "families": "weather", "delegation_id": id});
    let ctx = json!({"session_id": "s1", "turn_id": turn, "iter": iter,
                     "channel": "test", "audience_set": ROUND_E, "path": "simple",
                     "delegation_id": id});
    h.lane("in_curate", ctx, hop, body);
}

/// The round's call (not a side call).
fn the_call(h: &Hive) -> Msg {
    let calls: Vec<Msg> = h
        .out
        .iter()
        .filter(|q| q.route() == "model_call" && q.hop.get("call_kind") != Some(&json!("side")))
        .cloned()
        .collect();
    assert_eq!(
        calls.len(),
        1,
        "the round's call: {:?} {:?}",
        h.out,
        h.stderr
    );
    calls[0].clone()
}

fn horizons(h: &Hive) -> Vec<Msg> {
    h.routed("live_feed")
        .into_iter()
        .filter(|m| m.hop.get("section") == Some(&json!("horizon")))
        .collect()
}

/// The delegation round's call answered: the answer closes the round.
fn finish(h: &mut Hive) {
    let call = the_call(h);
    assert!(
        call.hop.get("interim").is_none(),
        "no required tool round: {:?}",
        call.hop
    );
    answer_call(
        h,
        &call,
        "stop",
        json!({}),
        json!([said("Cloudy, 4 to 9 degrees.")]),
    );
}

/// The first call of a delegation round whose family has no duration: the
/// lead's clock starts all the same, and the round's end books it.
#[test]
fn a_delegation_without_a_feed_entry_is_still_booked() {
    if !shipped() {
        return;
    }
    let mut h = hive();
    seam(&mut h, ROUND_1, "d1", "0", json!({"messages": [user(ASK)]}));
    assert!(
        horizons(&h).is_empty(),
        "no seconds known, none said: {:?}",
        h.out
    );
    assert_eq!(
        table_turns(&h, "horizon_turn:s1"),
        vec![ROUND_1.to_string()],
        "the lead was told of the delegation's round: {:?} {:?}",
        h.lead_rows("SELECT key, value FROM state ORDER BY key"),
        h.stderr
    );
    finish(&mut h);
    assert_eq!(
        booked(&h, "weather").len(),
        1,
        "booked under the first family: {:?} {:?}",
        h.lead_rows("SELECT key, value FROM state ORDER BY key"),
        h.stderr
    );
}

/// After its first booked round, the family's next delegation is advised
/// with the duration it learned.
#[test]
fn a_family_learns_its_duration_from_its_first_rounds() {
    if !shipped() {
        return;
    }
    let mut h = hive();
    seam(&mut h, ROUND_1, "d1", "0", json!({"messages": [user(ASK)]}));
    finish(&mut h);
    seam(
        &mut h,
        ROUND_2,
        "d2",
        "0",
        json!({"messages": [user("And on Sunday?")]}),
    );
    let f = horizons(&h);
    assert_eq!(
        f.len(),
        1,
        "the learned duration is said: {:?} {:?}",
        h.out,
        h.stderr
    );
    assert_eq!(f[0].hop["live"], json!("call-9"), "the delegation's voice");
    assert_eq!(f[0].hop["turn_id"], json!(ROUND_2));
    assert_eq!(f[0].body["family"], json!("weather"));
    assert_eq!(f[0].body["way"], json!("quick_bridge"));
    assert!(f[0].body["seconds"].is_u64(), "{:?}", f[0].body);
}

/// Without an entry the voice hears nothing new: no feed, no feed mark --
/// only the lead is told.
#[test]
fn without_an_entry_the_voice_hears_nothing_new() {
    if !shipped() {
        return;
    }
    let mut h = hive();
    seam(&mut h, ROUND_1, "d1", "0", json!({"messages": [user(ASK)]}));
    assert!(h.routed("live_feed").is_empty(), "no feed: {:?}", h.out);
    assert!(feed_marks_of(&h, "horizon").is_empty(), "no feed mark");
    let call = the_call(&h);
    assert_eq!(
        call.hop["target"],
        json!("quick_bridge"),
        "the route: {:?}",
        call.hop
    );
    assert!(h.emit_violations.is_empty(), "{:?}", h.emit_violations);
}
