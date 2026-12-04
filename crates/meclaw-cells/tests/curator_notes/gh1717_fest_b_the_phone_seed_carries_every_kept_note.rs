//! w4 fest (GH #1717), second order -- the phone seed and its feed carry
//! every kept note.
//!
//! WHY this file exists: a start window on the phone carries at most
//! `seed_entries_max` notes of `./history`, the best ranked, and the own feed
//! of a running session (`feed_own` `context`) packs the newest units into
//! its feed budget -- a note that must stand in every call (an anchor of the
//! companion's character, say) was cut like any other. With the knob
//! `keep_classes` (`./history` for the seed, `./policy` for the feed;
//! shipped `[]`) a note of a held class is never left out of either: it counts
//! first, and when the held notes alone are over the bound they still go and
//! a mark says so (`over_share`). Shipped, the seed and the feed of before.
//!
//! The hive runs in one process (`support/curator_hive.rs`); no model.

// harness_fold: #[path = "support/curator_feed.rs"]
#[allow(unused_imports)]
use crate::curator_feed; // harness_fold: mod curator_feed;
// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;
// harness_fold: #[path = "support/curator_live.rs"]
#[allow(unused_imports)]
use crate::curator_live; // harness_fold: mod curator_live;
// harness_fold: #[path = "support/note_once.rs"]
#[allow(unused_imports)]
use crate::note_once; // harness_fold: mod note_once;

use curator_feed::*;
use curator_hive::*;
use curator_live::{VOICE_SESSION, closed_turn, live_keys};
use meclaw_core::serde_json::{Value, json};
use note_once::post;

const KEEP: &str = "anchor-k";

fn line(c: char) -> String {
    c.to_string().repeat(40)
}

fn note(id: &str, text: &str, priority: u8, class: Option<&str>) -> Value {
    let mut n = json!({"id": id, "source": "probe", "text": text, "scope": "session",
                       "priority": priority});
    if let Some(k) = class {
        n["class"] = json!(k);
    }
    n
}

/// The `notes` marks of the ledger, parsed.
fn note_marks(h: &Hive) -> Vec<Value> {
    h.rows("SELECT value FROM marks WHERE kind = 'notes' ORDER BY seq")
        .into_iter()
        .map(|r| meclaw_core::serde_json::from_str(r[0].as_str().unwrap_or("{}")).unwrap())
        .collect()
}

/// The start window of [`FEED_LIVE`], its ask naming `limits` (`None`: none).
fn start(h: &mut Hive, limits: Option<Value>) -> Msg {
    h.out.clear();
    let mut hop = json!({"session_id": VOICE_SESSION, "reason": "start", "renewal_n": 0,
                         "live": FEED_LIVE});
    if let Some(l) = limits {
        hop["limits"] = l;
    }
    h.lane(
        "in_seed_ask",
        json!({"audience_set": ROUND_E, "live": FEED_LIVE}),
        hop,
        json!({"messages": []}),
    );
    let seeds = h.routed("seed");
    assert_eq!(seeds.len(), 1, "one seed: {:?} {:?}", h.out, h.stderr);
    seeds[0].clone()
}

/// The one `Notes:` line of a seed, "" for none.
fn notes_line(seed: &Msg) -> String {
    seed.messages()
        .iter()
        .filter_map(|m| m["text"].as_str())
        .find(|t| t.starts_with("Notes: "))
        .unwrap_or("")
        .to_string()
}

/// The params of both readers: `keep` as `keep_classes` of `./history` and
/// `./policy` (None: unset), `over` on top.
fn hive(keep: Option<Value>, over: &[(&'static str, &'static str, Value)]) -> Hive {
    let mut all: Vec<(&str, &str, Value)> = over.to_vec();
    if let Some(k) = keep {
        all.push(("history", "keep_classes", k.clone()));
        all.push(("policy", "keep_classes", k));
    }
    feed_hive(&all)
}

/// A start window with `seed_entries_max` `max` over `notes`: its notes line
/// and the `notes` marks.
fn seed(keep: Option<Value>, max: i64, notes: Value) -> (String, Vec<Value>) {
    let mut h = hive(keep, &[("history", "seed_entries_max", json!(max))]);
    post(&mut h, notes);
    let s = start(&mut h, None);
    assert!(h.emit_violations.is_empty(), "{:?}", h.emit_violations);
    (notes_line(&s), note_marks(&h))
}

/// The limits of an own-session target: `feed_budget` tokens at 3 characters.
fn limits(feed_budget: usize) -> Value {
    json!({"model": "test/own-session", "start_budget": 8192, "feed_budget": feed_budget,
           "chars_per_token": 3, "profile": {"feed_own": "context"}})
}

/// The words of a feed (`payload`).
fn words(m: &Msg) -> String {
    m.body
        .get("payload")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// A running session fed after its start window: a big classed note (over
/// the feed budget alone, the older) and a small plain one (the newer). The
/// words of the feeds of two closed turns and the `mark` of each feed mark.
fn feed(keep: Option<Value>) -> (Vec<String>, Vec<Value>) {
    let mut h = hive(keep, &[("policy", "live_feed", json!("1"))]);
    clear_of_midnight();
    start(&mut h, Some(limits(40)));
    post(
        &mut h,
        json!([note("big", &line('b').repeat(4), 5, Some(KEEP))]),
    );
    post(&mut h, json!([note("small", &line('s'), 5, None)]));
    let mut said = Vec::new();
    for t in ["t4", "t5"] {
        closed_turn(&mut h, SESSION, t, &live_keys(FEED_LIVE));
        let sent = feeds_of(&h, "context");
        assert!(sent.len() <= 1, "{sent:?} {:?}", h.stderr);
        said.push(sent.first().map(words).unwrap_or_default());
    }
    assert!(h.emit_violations.is_empty(), "{:?}", h.emit_violations);
    let marks = feed_marks_of(&h, "context")
        .into_iter()
        .map(|m| m.value["mark"].clone())
        .collect();
    (said, marks)
}

#[test]
fn the_phone_seed_carries_every_kept_note() {
    if !shipped() {
        return;
    }
    let three = json!([
        note("low", &line('l'), 7, Some(KEEP)),
        note("top", &line('t'), 0, None),
        note("mid", &line('m'), 3, None)
    ]);
    // Seed, within the bound: the held note of the lowest rank stands, the
    // room left takes the top of the others; no mark.
    let (held, marks) = seed(Some(json!([KEEP])), 2, three.clone());
    assert!(
        held.contains(&line('l')) && held.contains(&line('t')),
        "{held}"
    );
    assert!(!held.contains(&line('m')), "{held}");
    assert!(marks.is_empty(), "within the bound no mark: {marks:?}");
    // Shipped (unset, [], a class no note carries): the seed of before.
    let (plain, plain_marks) = seed(None, 2, three.clone());
    assert!(!plain.contains(&line('l')), "{plain}");
    assert!(plain_marks.is_empty());
    for k in [json!([]), json!(["not-carried"])] {
        assert_eq!(
            seed(Some(k.clone()), 2, three.clone()),
            (plain.clone(), vec![]),
            "{k}"
        );
    }
    // Seed, the held notes alone over the bound: both go, the other stays
    // out, and the mark says the bound was torn.
    let (over, marks) = seed(
        Some(json!([KEEP])),
        1,
        json!([
            note("a", &line('a'), 6, Some(KEEP)),
            note("b", &line('b'), 7, Some(KEEP)),
            note("top", &line('t'), 0, None)
        ]),
    );
    assert!(
        over.contains(&line('a')) && over.contains(&line('b')),
        "{over}"
    );
    assert!(!over.contains(&line('t')), "{over}");
    assert_eq!(marks.len(), 1, "{marks:?}");
    assert_eq!(marks[0]["over_share"], json!(true), "{marks:?}");
    assert_eq!(marks[0]["call"], json!(FEED_LIVE), "{marks:?}");

    // The feed: the held note goes first and whole although it is over the
    // feed budget alone; the plain note waits for the next turn.
    let (said, marks) = feed(Some(json!([KEEP])));
    let big = format!("Notes: {}", line('b').repeat(4));
    assert_eq!(said[0], big, "{said:?}");
    assert_eq!(said[1], format!("Notes: {}", line('s')), "{said:?}");
    assert_eq!(marks[0]["over_share"], json!(true), "{marks:?}");
    assert_eq!(marks[0]["waiting"], json!(1), "{marks:?}");
    assert!(marks[1].get("over_share").is_none(), "{marks:?}");
    // Shipped: the newest that fits goes first, the big one alone after.
    let (plain, plain_marks) = feed(None);
    assert_eq!(plain[0], format!("Notes: {}", line('s')), "{plain:?}");
    assert_eq!(plain[1], big, "{plain:?}");
    assert!(plain_marks.iter().all(|m| m.get("over_share").is_none()));
    for k in [json!([]), json!(["not-carried"])] {
        assert_eq!(
            feed(Some(k.clone())),
            (plain.clone(), plain_marks.clone()),
            "{k}"
        );
    }
}
