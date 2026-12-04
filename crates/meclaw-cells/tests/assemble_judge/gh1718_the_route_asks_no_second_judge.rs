//! GH #1718 (wave w4, strand zweitrichter) -- `talky/route` asks no second judge.
//!
//! WHY this file exists: set 0.78 switched a second judge on at the decider's
//! stamp (`./second_judge`, OR-54g-72). An unsure first verdict made the route
//! order a view and call a second model on the same turn -- a model call beside
//! the decider and the speaker (R-W4-1). In the lab it ran into its own timeout
//! every time and the route fell back on `talk`; where it answered in time it
//! tipped the decider's route (`simple` 0.92 became `complex`). The judge is
//! taken out, not switched off (R-54-8): an unsure statement goes as it went
//! without a judge -- it is dropped, the stamp leaves at once on the fallback.
//!
//! Runs the shipped script of the cell (`support/assemble_cell.rs`); the
//! decider and the would-be second judge are fixtures, no model is called, no
//! assertion reads a clock.

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::{config_of, lane, now_ms, repo, run_cell, talky_view_of};
use serde_json::{Value, json};

const ROUTE: &str = "templates/talky/route/config.json";
const TALKY: &str = "templates/talky/config.json";
const JUDGE: &str = "second_judge";
const TEXT: &str = "Please put the walk with my neighbour in the calendar for four o'clock.";

type Knob = (&'static str, Value);

fn ctx() -> Value {
    json!({"turn_id": "z-1", "channel": "tg:1", "audience_set": "[\"m-1\"]"})
}

// Asked an hour ahead: the duration clamps to 0 (dev-rules § 11).
fn in_time() -> String {
    (now_ms() + 3_600_000).to_string()
}

/// The knobs of set 0.78 at `route` (bars, the sharpened class, the judge's
/// route and its wait), as far as the route still declares them -- the door
/// refuses an override the cell does not carry, so a set without the judge
/// writes only these; `more` on top.
fn set_078(more: &[Knob]) -> Vec<Knob> {
    let declared = config_of(ROUTE)["params"].clone();
    let mut all: Vec<Knob> = vec![
        (
            "sure",
            json!({"path": 0.9841, "move": 0.95, "second": 0.9, "second_change": 0.9}),
        ),
        ("sharpen", json!(["path"])),
        ("second_judge", json!(JUDGE)),
        ("second_wait_ms", json!(5000)),
    ];
    all.retain(|(k, _)| declared.get(*k).is_some());
    all.extend(more.iter().cloned());
    all
}

/// The same set without the judge: only the bar of the class.
fn without_judge() -> Vec<Knob> {
    vec![("sure", json!({"path": 0.9841, "move": 0.95}))]
}

fn first(path: &str, p: f64) -> Value {
    json!({"path": {"choice": path, "p": p},
           "intent": {"choice": "task", "p": 0.86},
           "needs.tool": {"yes": 0.8},
           "families.history": {"yes": 0.69}})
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

fn on<'a>(out: &'a [Value], route: &str) -> Option<&'a Value> {
    out.iter().find(|m| m["header"]["route"] == route)
}

fn carried(msg: &Value) -> Value {
    let mut hop = json!({});
    for (k, v) in msg["header"].as_object().expect("header") {
        if k != "route" {
            hop[k.as_str()] = v.clone();
        }
    }
    hop["asked_at"] = json!(in_time());
    hop
}

fn wall() -> Value {
    json!({"turns": [], "topic": "", "screen": {"topics": []},
           "now": {"iso": "2026-10-30T09:00:00+01:00", "weekday": "Friday",
                   "timezone": "Europe/Berlin"},
           "place": "Berlin"})
}

/// The turn as the composite carries it: the first verdict, and wherever the
/// route still orders a view for a second judge and calls it, the view and the
/// judge's `word` fed back -- so a route that still asks a second model shows
/// what its word does to the stamp.
fn settled(over: &[Knob], answers: Value, word: Value) -> Vec<Value> {
    let out = run_cell(ROUTE, over, decision(answers)).0;
    let Some(ask) = on(&out, "view_ask").filter(|m| m["header"].get("second_at").is_some()) else {
        return out;
    };
    let (messages, system) = talky_view_of(&wall());
    let mut view = lane("in_second_view", carried(ask), ctx(), messages);
    view["system"] = system;
    let called = run_cell(ROUTE, over, view).0;
    let Some(call) = on(&called, JUDGE) else {
        return called;
    };
    let answer = lane(
        "in_second",
        dict_with(carried(call), json!({"finish_reason": "stop"})),
        ctx(),
        json!([{"origin": "assistant", "type": "text", "text": word.to_string()}]),
    );
    run_cell(ROUTE, over, answer).0
}

fn dict_with(mut a: Value, b: Value) -> Value {
    for (k, v) in b.as_object().expect("object") {
        a[k.as_str()] = v.clone();
    }
    a
}

fn stamp_of(out: &[Value]) -> &Value {
    &on(out, "stamp").unwrap_or_else(|| panic!("no stamp in {out:?}"))["stamp"]
}

/// Pin 1: a turn whose first verdict is unsure leaves ONE stamp at once -- no
/// view for a second judge, no call on the judge's route, whatever the set
/// still writes.
#[test]
fn an_unsure_stamp_calls_no_second_model() {
    for answers in [
        first("simple", 0.7),
        first("clarify", 0.99),
        first("talk", 0.5),
    ] {
        let out = run_cell(
            ROUTE,
            &set_078(&[("clarify", json!("1"))]),
            decision(answers.clone()),
        )
        .0;
        assert_eq!(
            routes(&out),
            vec!["stamp".to_string()],
            "{answers}: {out:?}"
        );
        assert!(
            out.iter().all(|m| m["header"].get("second_at").is_none()),
            "{answers}: no sharpening starts: {out:?}"
        );
    }
}

/// Pin 2: the decider's route is the route of the turn. A `simple` the
/// decider is sure of stays `simple`; one under the set's bar goes on the
/// fallback as it does without a judge -- never onto a class a second model
/// named (red with the judge: `simple` 0.92 became `complex`).
#[test]
fn a_sure_simple_route_stays_simple() {
    let word = json!({"path": {"choice": "complex", "p": 0.95}});
    let sure = set_078(&[(
        "sure",
        json!({"path": 0.9, "second": 0.9, "second_change": 0.9}),
    )]);
    let out = settled(&sure, first("simple", 0.92), word.clone());
    assert_eq!(stamp_of(&out)["path"], json!("simple"), "{out:?}");
    let out = settled(&set_078(&[]), first("simple", 0.92), word);
    assert_ne!(
        stamp_of(&out)["path"],
        json!("complex"),
        "the second word tipped it: {out:?}"
    );
    assert_eq!(stamp_of(&out)["path"], json!("talk"), "{out:?}");
}

/// Pin 3: the composite holds no second judge -- no cell, no edge, no door, no
/// knob of the route and no lane of its script names it.
#[test]
fn talky_has_no_second_judge_cell() {
    assert!(
        !repo("templates/talky/second_judge").exists(),
        "the cell directory is gone"
    );
    let talky = config_of(TALKY).to_string();
    assert!(
        !talky.contains("second_judge"),
        "talky names no second judge"
    );
    let route = config_of(ROUTE);
    for knob in ["second_judge", "second_wait_ms", "sharpen"] {
        assert!(route["params"].get(knob).is_none(), "param {knob} is gone");
        assert!(
            route["contract"]["settings"].get(knob).is_none(),
            "setting {knob} is gone"
        );
    }
    let script = route["params"]["script_inline"].as_str().unwrap_or("");
    for lane in ["in_second_view", "in_second", "second_change", "second_at"] {
        assert!(!script.contains(lane), "the script knows no {lane}");
    }
}

/// Pin 4: an unsure turn under the set's knobs leaves exactly as the same turn
/// without a judge -- the same messages, byte for byte.
#[test]
fn an_unsure_turn_routes_as_without_a_judge() {
    for answers in [
        first("simple", 0.7),
        first("complex", 0.9),
        first("talk", 0.95),
    ] {
        let with = run_cell(ROUTE, &set_078(&[]), decision(answers.clone())).0;
        let without = run_cell(ROUTE, &without_judge(), decision(answers.clone())).0;
        assert_eq!(with, without, "{answers}");
        assert_eq!(
            on(&with, "stamp").map(|m| m["header"]["fallback"].clone()),
            Some(json!("unsure")),
            "{answers}: {with:?}"
        );
    }
}

/// Pin 5 (Auftrag 2): no consumer asks for a key of a second judge -- the
/// builder's table of credential consumers names none, so no grant, no
/// v-lane and no handle is drawn for a cell that is gone.
#[test]
fn no_consumer_asks_for_a_second_judge_key() {
    let recipes = config_of("templates/builder/recipes/config.json");
    let script = recipes["params"]["script_inline"].as_str().unwrap_or("");
    assert!(!script.is_empty(), "the recipe ships its script");
    assert!(!script.contains(JUDGE), "the recipe names no second judge");
    for template in ["talky", "talky-chat"] {
        assert!(
            !repo(&format!("templates/{template}/{JUDGE}")).exists(),
            "templates/{template} holds no second judge"
        );
    }
}

/// Pin 6: `route_wait_ms` is the collector's bound alone. The route read it
/// only to sharpen; with the judge gone nothing reads it, so the route no
/// longer declares it (R-54-8) and a set cannot write it there.
#[test]
fn the_route_declares_no_wait_of_its_own() {
    let route = config_of(ROUTE);
    assert!(
        route["params"].get("route_wait_ms").is_none(),
        "param route_wait_ms is gone"
    );
    assert!(
        route["contract"]["settings"].get("route_wait_ms").is_none(),
        "setting route_wait_ms is gone"
    );
    let collector = config_of("templates/collector/assemble/config.json");
    assert!(
        collector["params"].get("route_wait_ms").is_some(),
        "the collector keeps the one bound of the wait"
    );
}
