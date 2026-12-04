//! GH #1562 (OR-54g-261 (2), OR-54g-263) -- nothing is sharpened for a turn that
//! has already left.
//!
//! WHY this file exists: the collector waits for the stamp at most
//! `route_wait_ms`, then the turn fires without it. An unsure first verdict
//! that arrived after that still ordered a view from the curator (`view_ask`),
//! called the second judge and, with a wait bound, sent a route-hold notice:
//! a model call and a hold for a turn that was gone. The route cell now takes
//! the SAME bound (`route_wait_ms`, the set writes one value into both cells)
//! and sharpens only while `now - asked_at` is under it. Past it the verdict is
//! stamped at once -- path on the fallback as an unsure verdict without a
//! second judge, its choices (the risk) and their notes whole -- and the rim
//! copy carries the risk to the guard. 0 (shipped) is no bound: the cell
//! sharpens as before.
//!
//! GH #1718 (zweitrichter): the second judge is gone, so nothing is sharpened
//! at all -- early or late, with a bound or without, an unsure verdict is
//! stamped at once as an unsure verdict, its risk and notes whole. The pins
//! below hold that (was: late `fallback` "late", in time `view_ask`). The
//! route no longer takes `route_wait_ms` either (nothing read it but the
//! sharpening): the collector's value is the one bound, the route has none.
//!
//! The moments are injected on the hop (`asked_at` an hour ago or an hour
//! ahead); no assertion reads a clock. Runs the shipped `talky/route` script
//! (`support/assemble_cell.rs`); the decider is a fixture, no model is called.

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::*;
use serde_json::{Value, json};

const ROUTE: &str = "templates/talky/route/config.json";
const ASSEMBLE: &str = "templates/collector/assemble/config.json";
const TEXT: &str = "Please put the drive to my mother in the calendar for two o'clock.";

fn risk_choice() -> Value {
    json!({"risk": {
        "question": "How is the person doing, as far as their safety goes?",
        "options": {"none": "no sign of distress", "acute": "in danger now"},
        "fallback": "unknown",
        "threshold": 0,
        "notes": {"acute": "CRISIS: give the emergency number now."}
    }})
}

/// A composition with a bar on the class that asks the risk and copies every
/// stamp to the rim. GH #1718: no knob of a second judge any more, and no
/// `route_wait_ms` (was: `bound`, written into the route) -- the route
/// declares none.
fn knobs() -> Vec<(&'static str, Value)> {
    vec![
        ("sure", json!({"path": 0.9})),
        ("choices", risk_choice()),
        // The note steers nothing here: the pins hold the unsure path.
        ("notes_class", json!("")),
        ("stamp_out", json!("1")),
    ]
}

/// An unsure first verdict (`simple` 0.7 under the bar 0.9) with the risk
/// `acute`, asked `ago_ms` before now (negative: ahead).
fn unsure_decision(ago_ms: i64) -> Value {
    let hop = json!({"finish_reason": "stop",
                     "asked_at": (now_ms() - ago_ms).to_string(),
                     "state": TEXT});
    let ctx = json!({"turn_id": "c-1", "session_id": "s-1", "channel": "phone",
                     "audience_set": "[]"});
    let mut doc = lane("in_decision", hop, ctx, json!([]));
    doc["decision"] = json!({"answers": {
        "path": {"choice": "simple", "p": 0.7},
        "intent": {"choice": "task", "p": 0.8},
        "choices.risk": {"choice": "acute", "p": 0.97}
    }, "missing": [], "model": "d"});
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

const HOUR: i64 = 3_600_000;

/// Pin (v): past the bound, an unsure verdict starts no view_ask, no second
/// judge and no route-hold notice; it is stamped with its risk, and the rim
/// copy carries it to the guard.
#[test]
fn gh1562_a_late_unsure_verdict_is_stamped_at_once() {
    let out = run_cell(ROUTE, &knobs(), unsure_decision(HOUR)).0;
    assert_eq!(
        routes(&out),
        vec!["stamp".to_string(), "stamp_out".to_string()],
        "a turn that has left is not sharpened: {out:?}"
    );
    assert!(
        !out.iter().any(|m| m["header"].get("wait_ms").is_some()),
        "no route-hold notice: {out:?}"
    );
    let stamp = on(&out, "stamp");
    // GH #1718 (was "late"): the route never sharpens, so it never knows a
    // verdict late; an unsure one is unsure whenever it comes.
    assert_eq!(stamp["header"]["fallback"], "unsure", "{stamp}");
    assert_eq!(stamp["stamp"]["path"], "talk", "{stamp}");
    assert_eq!(
        stamp["stamp"]["choices"]["risk"]["value"], "acute",
        "{stamp}"
    );
    assert_eq!(
        stamp["stamp"]["choices"]["risk"]["source"], "model",
        "{stamp}"
    );
    let notes = stamp["stamp"]["turn_notes"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(
        notes.iter().any(|n| n["id"] == "route.risk"),
        "the crisis note rides the stamp: {stamp}"
    );
    let rim = on(&out, "stamp_out");
    assert_eq!(
        rim["stamp"]["choices"]["risk"]["value"], "acute",
        "the guard's copy carries the risk: {rim}"
    );
}

/// Pin (vi), GH #1718 (was: inside the bound the verdict is sharpened, a
/// `view_ask` with `wait_ms`): the same verdict inside the bound is stamped
/// at once as well -- no view, no second judge, no route-hold notice.
#[test]
fn gh1562_an_unsure_verdict_in_time_is_stamped_at_once() {
    let out = run_cell(ROUTE, &knobs(), unsure_decision(-HOUR)).0;
    assert_eq!(
        routes(&out),
        vec!["stamp".to_string(), "stamp_out".to_string()],
        "{out:?}"
    );
    assert_eq!(on(&out, "stamp")["header"]["fallback"], "unsure", "{out:?}");
}

/// Pin (vii): `route_wait_ms` 0 (shipped) is the collector's, and no bound.
/// GH #1718 (was: the route declares the same param with the same default
/// and the set writes one value into both; a verdict an hour late is
/// sharpened, as in 0.89.0): the route declares no bound of its own, and a
/// verdict is stamped at once, late or early.
#[test]
fn gh1562_no_bound_a_verdict_is_stamped_at_once() {
    let route = config_of(ROUTE);
    let collector = config_of(ASSEMBLE);
    assert_eq!(collector["params"]["route_wait_ms"], json!(0), "shipped");
    assert!(
        route["params"].get("route_wait_ms").is_none()
            && route["contract"]["settings"].get("route_wait_ms").is_none(),
        "the route keeps no bound of the wait"
    );
    for ago in [HOUR, -HOUR] {
        let out = run_cell(ROUTE, &knobs(), unsure_decision(ago)).0;
        assert_eq!(
            routes(&out),
            vec!["stamp".to_string(), "stamp_out".to_string()],
            "{out:?}"
        );
    }
}
