//! GH #1657 (wave w3, strand entscheider; R-34-3) -- a contribution may name a
//! CLASS instead of a target: the topic for deciders.
//!
//! WHY this file exists: before, whoever contributed to the deciders' section
//! had to know the name of each decider's target, and a target it did not
//! name never saw the contribution. Now a contribution on `in_part` may say
//! `class` instead of `target`, and `./history` gives it to every view whose
//! target is a decider -- what a decider is, the target's catalog line says
//! (its provider, `decisions`), which `./policy` hands `./history` with the
//! target's limits (lane `in_limits`, kept as `limits:<target>`); never a
//! name, never a list of names, never a word of the asker. A view for a
//! target that speaks (a line of another provider, or no line) never sees it.
//! `until` ends such a contribution as it ends one named for a target. The
//! section of a target -- the contributions named for it -- travels with
//! every view of that target and with no other. Every leaf of a decider's
//! view carries the arrival of its contribution as `at` (RFC 3339), so the
//! route lets the oldest fall first (OR-w3.entscheider.1).
//!
//! The producer exists only here (prewarm and timer apps come after wave 7,
//! R-NX-33). Runs the shipped `./history` against the hive's ledger.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;
// harness_fold: #[path = "support/history_judge.rs"]
#[allow(unused_imports)]
use crate::history_judge; // harness_fold: mod history_judge;
// harness_fold: #[path = "support/history_view.rs"]
#[allow(unused_imports)]
use crate::history_view; // harness_fold: mod history_view;

use curator_hive::*;
use history_judge::*;
use history_view::*;
use meclaw_core::serde_json::{Map, Value, json};

/// The class of the deciders: the provider a decider's catalog line names.
const DECIDERS: &str = "decisions";

/// The history cell as shipped, its clock at `now`.
fn at_clock(now: &str) -> (String, Map<String, Value>) {
    history_params(
        &[
            ("place", json!("Berlin")),
            ("timezone", json!("Europe/Berlin")),
            ("now_utc", json!(now)),
        ],
        &[],
    )
}

/// The producer of this test: one contribution for the `class` on
/// `in_part`, with an `until` when one is given.
fn topic_for(
    h: &Hive,
    params: &(String, Map<String, Value>),
    class: &str,
    source: &str,
    value: Value,
    until: Option<&str>,
) -> Run {
    let mut body = json!({"messages": [], "class": class, "source": source, "value": value});
    if let Some(u) = until {
        body["until"] = json!(u);
    }
    drive(
        h,
        params,
        "in_part",
        json!({"session_id": "s-now"}),
        json!({}),
        body,
    )
}

/// The catalog line of `target` as `./policy` hands it on (lane
/// `in_limits`): its window and, when `provider` is not `""`, its provider.
fn line_of(h: &Hive, params: &(String, Map<String, Value>), target: &str, provider: &str) {
    let mut limits = json!({"target": target, "input_soft": 8000, "chars_per_token": 3});
    if !provider.is_empty() {
        limits["provider"] = json!(provider);
    }
    let run = drive(
        h,
        params,
        "in_limits",
        json!({"session_id": "s-now"}),
        json!({}),
        json!({"messages": [], "limits": limits}),
    );
    assert!(
        run.out.is_empty(),
        "in_limits answers nothing: {:?}",
        run.out
    );
}

/// One view of the running turn for `target`; the ask names nothing but the
/// target -- what the target is, its line says.
fn view_of(h: &Hive, params: &(String, Map<String, Value>), target: &str) -> Msg {
    let ask = json!({"turns": 4, "budget_tokens": 1500, "target": target});
    the_view(&drive(
        h,
        params,
        "in_view_ask",
        json!({"session_id": "s-now", "turn_id": "t2"}),
        json!({}),
        json!({"messages": [], "view_ask": ask}),
    ))
}

/// The sources of the family of `target` in a view, sorted.
fn sources(view: &Msg, target: &str) -> Vec<String> {
    let mut out: Vec<String> = view.body["system"]
        .get(target)
        .and_then(Value::as_object)
        .map(|f| f.keys().cloned().collect())
        .unwrap_or_default();
    out.sort();
    out
}

fn wall() -> Hive {
    let mut h = Hive::new();
    said_turn(&mut h, 1, "s-now", "t1", "the choir", "the choir");
    h
}

#[test]
fn a_topic_for_deciders_reaches_every_decider_view() {
    let h = wall();
    let params = at_clock(NOW);
    let put = topic_for(
        &h,
        &params,
        DECIDERS,
        "prewarm",
        json!("trains to Hamburg"),
        None,
    );
    assert!(put.out.is_empty(), "in_part answers nothing: {:?}", put.out);

    // Every target whose line is a decider's -- the route's, the screen
    // judge's, any third -- and no view ask names more than its target.
    for target in ["decide", "screen_judge", "a_third_decider"] {
        line_of(&h, &params, target, DECIDERS);
        let view = view_of(&h, &params, target);
        let got = leaf(&view, target, "prewarm");
        assert_eq!(
            got["text"],
            json!("trains to Hamburg"),
            "the topic for deciders stands in the view of {target}: {:?}",
            view.body["system"]
        );
        assert_eq!(
            got["at"],
            json!(NOW),
            "the leaf names the arrival of its contribution: {got}"
        );
    }
}

#[test]
fn a_topic_for_deciders_reaches_no_speaking_model() {
    let h = wall();
    let params = at_clock(NOW);
    let _ = topic_for(
        &h,
        &params,
        DECIDERS,
        "prewarm",
        json!("trains to Hamburg"),
        None,
    );
    // A speaking model's view: its line names another provider (`voice`),
    // or there is no line of it at all (`chat`).
    line_of(&h, &params, "voice", "anthropic");
    for target in ["voice", "chat"] {
        let _ = part(&h, &params, target, "presenter", json!("the screen"), "");
        let view = view_of(&h, &params, target);
        assert_eq!(
            sources(&view, target),
            vec!["presenter".to_string()],
            "a view of a speaking model ({target}) holds its own section, no topic for \
             deciders: {:?}",
            view.body["system"]
        );
        assert!(
            target == "voice" || leaf(&view, target, "presenter").get("at").is_none(),
            "a view of a target without a line keeps its leaves {{text}}: {:?}",
            view.body["system"]
        );
    }
    // Nor a start window (review B M3): a seed of the decider's own target
    // (`seed_target`) names the target's contribution and no topic for deciders.
    line_of(&h, &params, "decide", DECIDERS);
    let _ = part(
        &h,
        &params,
        "decide",
        "weather",
        json!("rain from noon"),
        "",
    );
    let seeded = history_params(
        &[
            ("place", json!("Berlin")),
            ("timezone", json!("Europe/Berlin")),
            ("now_utc", json!(NOW)),
            ("seed_target", json!("decide")),
        ],
        &[],
    );
    let seed = seed_ask(&h, &seeded, "s-now");
    let seed = seed
        .out
        .iter()
        .find(|m| m.route() == "seed")
        .unwrap_or_else(|| panic!("one seed: {:?}", seed.out));
    let line = fact_line(seed);
    assert!(
        line.contains("weather: rain from noon"),
        "the seed names the target's own contribution: {line}"
    );
    assert!(
        !line.contains("trains to Hamburg") && !line.contains("prewarm"),
        "a start window carries no topic for deciders: {line}"
    );
    // A view without a target has no system part at all.
    let plain = the_view(&view_ask(&h, &params, "", "s-now", "t2"));
    assert!(
        plain.body.get("system").is_none_or(Value::is_null),
        "{:?}",
        plain.body
    );
}

#[test]
fn the_class_comes_from_the_targets_line_not_its_name() {
    let h = wall();
    let params = at_clock(NOW);
    let _ = topic_for(
        &h,
        &params,
        DECIDERS,
        "prewarm",
        json!("trains to Hamburg"),
        None,
    );
    // Named like the shipped decider, but its line is another provider's.
    line_of(&h, &params, "decide", "openai");
    // Named like nothing, but its line is a decider's.
    line_of(&h, &params, "kettle", DECIDERS);

    let named = view_of(&h, &params, "decide");
    assert!(
        named.hop.get("degraded").is_none(),
        "the view of a line of another provider is read whole: {:?}",
        named.hop
    );
    assert!(
        sources(&named, "decide").is_empty(),
        "a target's name makes no decider: {:?}",
        named.body["system"]
    );
    let lined = view_of(&h, &params, "kettle");
    assert_eq!(
        sources(&lined, "kettle"),
        vec!["prewarm".to_string()],
        "the line makes the decider: {:?}",
        lined.body["system"]
    );
    // The line decides as it stands now: the same name, a decider's line.
    line_of(&h, &params, "decide", DECIDERS);
    let renamed = view_of(&h, &params, "decide");
    assert_eq!(
        sources(&renamed, "decide"),
        vec!["prewarm".to_string()],
        "a newer line of the same target is the one read: {:?}",
        renamed.body["system"]
    );
}

#[test]
fn a_topic_past_its_until_is_gone() {
    let h = wall();
    let before = at_clock(NOW);
    line_of(&h, &before, "decide", DECIDERS);
    let _ = topic_for(
        &h,
        &before,
        DECIDERS,
        "timer",
        json!("the tea is ready at two"),
        Some("2026-10-30T02:00:00Z"),
    );
    let view = view_of(&h, &before, "decide");
    assert_eq!(
        sources(&view, "decide"),
        vec!["timer".to_string()],
        "{:?}",
        view.body
    );

    let after = at_clock("2026-10-30T02:00:01Z");
    let view = view_of(&h, &after, "decide");
    assert!(
        sources(&view, "decide").is_empty(),
        "a topic past its until stands no more: {:?}",
        view.body["system"]
    );
}

#[test]
fn the_section_travels_with_every_view_of_its_target_and_no_other() {
    let h = wall();
    let params = at_clock(NOW);
    let _ = part(
        &h,
        &params,
        "decide",
        "weather",
        json!("rain from noon"),
        "",
    );

    // Every target a decider's line, then every target's line without a provider.
    for provider in [DECIDERS, ""] {
        for target in ["decide", "screen_judge", "voice"] {
            line_of(&h, &params, target, provider);
        }
        let own = view_of(&h, &params, "decide");
        assert_eq!(
            leaf(&own, "decide", "weather")["text"],
            json!("rain from noon"),
            "the section rides every view of its target (provider {provider:?}): {:?}",
            own.body["system"]
        );
        for other in ["screen_judge", "voice"] {
            let view = view_of(&h, &params, other);
            assert!(
                sources(&view, other).is_empty() && view.body["system"].get("decide").is_none(),
                "the section of decide rides no view of {other} (provider {provider:?}): {:?}",
                view.body["system"]
            );
        }
    }
}

#[test]
fn a_topic_and_a_section_leaf_are_dated_by_their_arrival() {
    let h = wall();
    line_of(&h, &at_clock(NOW), "decide", DECIDERS);
    let _ = topic_for(
        &h,
        &at_clock(NOW),
        DECIDERS,
        "prewarm",
        json!("trains"),
        None,
    );
    let later = "2026-10-30T01:05:00Z";
    let _ = part(&h, &at_clock(later), "decide", "weather", json!("rain"), "");

    let view = view_of(&h, &at_clock("2026-10-30T01:10:00Z"), "decide");
    assert_eq!(
        sources(&view, "decide"),
        vec!["prewarm".to_string(), "weather".to_string()],
        "{:?}",
        view.body["system"]
    );
    assert_eq!(leaf(&view, "decide", "prewarm")["at"], json!(NOW));
    assert_eq!(leaf(&view, "decide", "weather")["at"], json!(later));
}

#[test]
fn the_first_turn_of_a_decider_session_reads_the_topic() {
    // No earlier turn on the wall: the view has no blocks to read, and the
    // class's contributions travel alone in the second ledger round
    // (review wire I2).
    let h = Hive::new();
    let params = at_clock(NOW);
    line_of(&h, &params, "decide", DECIDERS);
    let _ = topic_for(
        &h,
        &params,
        DECIDERS,
        "prewarm",
        json!("trains to Hamburg"),
        None,
    );
    let view = view_of(&h, &params, "decide");
    assert!(
        view.hop.get("degraded").is_none(),
        "the first turn's view is read whole: {:?}",
        view.hop
    );
    assert_eq!(
        view.body["messages"],
        json!([]),
        "no earlier turn: {:?}",
        view.body
    );
    let got = leaf(&view, "decide", "prewarm");
    assert_eq!(
        got["text"],
        json!("trains to Hamburg"),
        "the first turn of a decider's session gets the topic for deciders: {:?}",
        view.body["system"]
    );
    assert_eq!(got["at"], json!(NOW), "dated by its arrival: {got}");
}

#[test]
fn a_newer_line_without_a_provider_takes_the_class_away() {
    let h = wall();
    let params = at_clock(NOW);
    let _ = topic_for(
        &h,
        &params,
        DECIDERS,
        "prewarm",
        json!("trains to Hamburg"),
        None,
    );
    let _ = part(&h, &params, "kettle", "weather", json!("rain"), "");
    line_of(&h, &params, "kettle", DECIDERS);
    let decider = view_of(&h, &params, "kettle");
    assert_eq!(
        sources(&decider, "kettle"),
        vec!["prewarm".to_string(), "weather".to_string()],
        "{:?}",
        decider.body["system"]
    );
    // The same target, a newer line that names no provider (review wire M4).
    line_of(&h, &params, "kettle", "");
    let plain = view_of(&h, &params, "kettle");
    assert!(
        plain.hop.get("degraded").is_none(),
        "read whole: {:?}",
        plain.hop
    );
    assert_eq!(
        sources(&plain, "kettle"),
        vec!["weather".to_string()],
        "a line without a provider makes no decider: {:?}",
        plain.body["system"]
    );
    assert!(
        leaf(&plain, "kettle", "weather").get("at").is_none(),
        "and its own leaves stay {{text}}: {:?}",
        plain.body["system"]
    );
}
