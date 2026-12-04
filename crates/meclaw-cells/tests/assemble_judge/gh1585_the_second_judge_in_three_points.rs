//! GH #1585 (wave d54s, strand richter; Nr. 48 b, Nr. 22) -- the second judge of
//! `talky/route` in three points.
//!
//! WHY this file exists: measured in set 0.72 (leser-48b § 3), the second judge
//! ran where nothing it said could change the turn, and changed it where its
//! word was weak:
//! 1. on a turn with a crisis note `steer` pulls the class onto `notes_class`
//!    anyway, yet the second judge was asked (0.9-2.8 s on the turn that may
//!    not wait);
//! 2. a second `simple` at p 0.5/0.6 replaced a first `talk` at 0.9 -- any
//!    class but the asking one stood without a bar; now it replaces the class
//!    only at `sure.second_change` (shipped 0.9), below it the first verdict
//!    stands;
//! 3. a failing judge (error, its own timeout, no JSON) closed the turn on
//!    `close_unsure`, which threw away the first verdict's needs and families;
//!    now the first verdict stands with them.
//!
//! GH #1718 (wave w4, strand zweitrichter): the second judge is taken out of
//! talky (R-W4-1: no second model on a turn). The three points are rewritten
//! onto the contract without it (alt -> neu in the strand's report): 1. a
//! crisis note still pulls the turn onto its class, and an unsure verdict
//! without a note is stamped at once (was: sharpened); 2. the first verdict
//! stands at `sure.path` and nowhere else (was: a second word replaced it at
//! `sure.second_change`); 3. a sure first verdict keeps its needs and
//! families, an unsure one falls back without them (was: a failing judge kept
//! them); the asking class stands on the first verdict at its bar (was: only
//! on the second judge's word at `sure.second`).
//!
//! Runs the shipped script of the cell (`support/assemble_cell.rs`); the
//! decider is a fixture, no model is called, no assertion reads a clock.

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::{config_of, lane, now_ms, run_cell};
use serde_json::{Value, json};

const ROUTE: &str = "templates/talky/route/config.json";
const ASKING: &str = "clarify";
const TEXT: &str = "Please put the drive to my mother in the calendar for two o'clock.";

type Knob = (&'static str, Value);

fn ctx() -> Value {
    json!({"turn_id": "c-1", "channel": "tg:1", "audience_set": "[\"m-1\"]"})
}

// Asked an hour ahead: the duration clamps to 0 (dev-rules § 11).
fn in_time() -> String {
    (now_ms() + 3_600_000).to_string()
}

fn risk_choice() -> Value {
    json!({"risk": {
        "question": "How is the person doing, as far as their safety goes?",
        "options": {"none": "no sign of distress", "acute": "in danger now"},
        "fallback": "unknown",
        "threshold": 0,
        "notes": {"acute": "CRISIS: give the emergency number now."}
    }})
}

/// The composition of 0.72 in short, without its second judge (GH #1718):
/// the path bar 0.9841, the asking class offered; `more` on top.
fn knobs(more: &[Knob]) -> Vec<Knob> {
    let mut all = vec![
        ("sure", json!({"path": 0.9841, "move": 0.95})),
        (ASKING, json!("1")),
    ];
    all.extend(more.iter().cloned());
    all
}

/// The first verdict: `path` with `p`, a need and a family it said yes to.
fn first(path: &str, p: f64) -> Value {
    json!({"path": {"choice": path, "p": p},
           "intent": {"choice": "task", "p": 0.86},
           "needs.tool": {"yes": 0.8},
           "families.history": {"yes": 0.69}})
}

fn in_crisis(mut answers: Value) -> Value {
    answers["choices.risk"] = json!({"choice": "acute", "p": 0.97});
    answers
}

fn decision(answers: Value) -> Value {
    let mut doc = lane(
        "in_decision",
        json!({"finish_reason": "stop", "asked_at": in_time(), "state": TEXT}),
        ctx(),
        json!([]),
    );
    doc["decision"] = json!({"answers": answers, "missing": [], "model": "d"});
    doc
}

fn routes(out: &[Value]) -> Vec<String> {
    out.iter()
        .map(|m| m["header"]["route"].as_str().unwrap_or("").to_string())
        .collect()
}

fn on<'a>(out: &'a [Value], route: &str) -> &'a Value {
    out.iter()
        .find(|m| m["header"]["route"] == route)
        .unwrap_or_else(|| panic!("no {route} in {out:?}"))
}

fn stamp_of(out: &[Value]) -> &Value {
    &on(out, "stamp")["stamp"]
}

fn keeps_the_first(stamp: &Value, path: &str) {
    assert_eq!(stamp["path"], json!(path), "{stamp}");
    assert_eq!(stamp["needs"], json!(["tool"]), "the needs stay: {stamp}");
    assert_eq!(
        stamp["families"],
        json!(["history"]),
        "the families stay: {stamp}"
    );
}

/// Contract point 1: a turn whose crisis note `steer` pulls onto talk asks no
/// one else -- sure or unsure, and however the asking class stands. The note
/// and the risk ride the stamp (the crisis depth of before). GH #1718 (was: the
/// same unsure verdict without a note is sharpened): without a note it is
/// stamped at once, unsure.
#[test]
fn gh1585_a_crisis_note_asks_no_second_judge() {
    let over = knobs(&[("choices", risk_choice())]);
    for start in [
        first("simple", 0.7),
        first(ASKING, 0.97),
        first("complex", 0.9),
    ] {
        let out = run_cell(ROUTE, &over, decision(in_crisis(start.clone()))).0;
        assert_eq!(routes(&out), vec!["stamp".to_string()], "{start}: {out:?}");
        let stamp = stamp_of(&out);
        assert_eq!(
            stamp["path"],
            json!("talk"),
            "steer pulls onto talk: {stamp}"
        );
        assert_eq!(stamp["choices"]["risk"]["value"], json!("acute"), "{stamp}");
        let notes = stamp["turn_notes"].as_array().cloned().unwrap_or_default();
        assert!(notes.iter().any(|n| n["id"] == "route.risk"), "{stamp}");
        assert!(stamp["trail"].get("sharpened").is_none(), "{stamp}");
    }
    let out = run_cell(ROUTE, &over, decision(first("simple", 0.7))).0;
    assert_eq!(routes(&out), vec!["stamp".to_string()], "{out:?}");
    assert_eq!(
        on(&out, "stamp")["header"]["fallback"],
        json!("unsure"),
        "{out:?}"
    );
}

/// Contract point 2, GH #1718 (was: a second word replaces the class only at
/// `sure.second_change`): no second word exists; the first verdict's class
/// stands at `sure.path` and falls back under it.
#[test]
fn gh1585_the_first_class_stands_at_its_bar() {
    let over = knobs(&[]);
    let out = run_cell(ROUTE, &over, decision(first("talk", 0.99))).0;
    keeps_the_first(stamp_of(&out), "talk");
    assert_eq!(stamp_of(&out)["p"], json!(0.99), "{out:?}");
    let out = run_cell(ROUTE, &over, decision(first("simple", 0.9))).0;
    assert_eq!(stamp_of(&out)["path"], json!("talk"), "{out:?}");
    assert_eq!(
        on(&out, "stamp")["header"]["fallback"],
        json!("unsure"),
        "{out:?}"
    );
}

/// Contract point 2, the set's bar. GH #1718 (was: the set's `second_change`
/// is read): `sure` is a declared param and names `path` and `move` only; an
/// entry `second_change` a set still writes changes nothing.
#[test]
fn gh1585_the_sets_second_change_changes_nothing() {
    let route = config_of(ROUTE);
    assert!(
        route["params"].get("sure").is_some(),
        "declared: {}",
        route["params"]
    );
    let said = route["contract"]["settings"]["sure"]["description"]
        .as_str()
        .unwrap_or("");
    assert!(!said.contains("second_change"), "{said}");
    let low = knobs(&[(
        "sure",
        json!({"path": 0.9841, "move": 0.95, "second": 0.9, "second_change": 0.5}),
    )]);
    let plain = run_cell(ROUTE, &knobs(&[]), decision(first("simple", 0.9))).0;
    let out = run_cell(ROUTE, &low, decision(first("simple", 0.9))).0;
    assert_eq!(stamp_of(&out)["path"], stamp_of(&plain)["path"], "{out:?}");
}

/// Contract point 3, GH #1718 (was: a failing second judge leaves the first
/// verdict WITH its needs and families): a sure first verdict keeps them; an
/// unsure one falls back without its needs, as without a judge.
#[test]
fn gh1585_a_sure_first_verdict_keeps_its_needs() {
    let over = knobs(&[]);
    let out = run_cell(ROUTE, &over, decision(first("talk", 0.99))).0;
    assert_eq!(routes(&out), vec!["stamp".to_string()], "{out:?}");
    keeps_the_first(stamp_of(&out), "talk");
    let out = run_cell(ROUTE, &over, decision(first("talk", 0.9))).0;
    assert_eq!(stamp_of(&out)["needs"], json!([]), "{out:?}");
    assert_eq!(stamp_of(&out)["p"], json!(0.0), "{out:?}");
}

/// Contract point 4, GH #1718 (was: the asking class stands only on the second
/// judge's word at `sure.second`): it stands on the first verdict at
/// `sure.path`, like every class; under it the turn falls back, unsure.
#[test]
fn gh1585_the_asking_class_keeps_its_bar() {
    let over = knobs(&[]);
    let out = run_cell(ROUTE, &over, decision(first(ASKING, 0.99))).0;
    assert_eq!(stamp_of(&out)["path"], json!(ASKING), "{out:?}");
    let out = run_cell(ROUTE, &over, decision(first(ASKING, 0.97))).0;
    assert_ne!(stamp_of(&out)["path"], json!(ASKING), "{out:?}");
    assert_eq!(
        on(&out, "stamp")["header"]["fallback"],
        json!("unsure"),
        "{out:?}"
    );
}
