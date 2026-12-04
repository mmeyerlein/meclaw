//! w4 schirmrichter (#1719) -- the screen form comes from the decider alone.
//!
//! WHY this file exists (R-W4-1: per turn only the decider and the speaker of
//! the round compute): talky's `./screen_judge` heard every turn beside
//! `./route` and asked `./screen_model` once -- a third model call per turn
//! wherever a set switched it on (a lab run on set 0.81 counted 41 calls of
//! `talky/screen_model` beside 37 of `talky/decide`). Both cells are gone
//! (R-54-8: removed, not switched off); the screen form is the product choice
//! `screen_form` that `./route` already asks in the decider's one call.
//!
//! 1. No cell, edge, door or credential list of talky names a screen judge or
//!    its model: no turn can reach a third model.
//! 2. The product choice `screen_form` rides on the route stamp and its rim
//!    copy, and every such rim stamp -- a failed decider's included, with the
//!    choice's fallback -- is the presenter's verdict (`hop.verdict` "1",
//!    rim route `verdict`). `./route` is the one cell that leaves the rim on
//!    `verdict`: the presenter in its stamp mode closes a turn when a stamp
//!    arrives, so with the decider as the only source of the form its beat is
//!    one stamp per turn, as before.

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::{config_of, hop_str, lane, now_ms, repo, run_cell};
use serde_json::{Value, json};

const TALKY: &str = "templates/talky/config.json";
const ROUTE: &str = "templates/talky/route/config.json";
const RECIPES: &str = "templates/builder/recipes/config.json";

fn ctx() -> Value {
    json!({"turn_id": "c-1", "channel": "tg:1", "audience_set": "[\"m-1\"]"})
}

fn form_choice() -> Value {
    json!({"screen_form": {
        "question": "How should the screen take part in the answer to this request?",
        "options": {"active": "the screen is the answer",
                    "accompanying": "the screen adds a picture",
                    "referring": "the voice points to the screen",
                    "none": "nothing on the screen helps"},
        "fallback": "unknown"}})
}

// Asked an hour ahead: the duration clamps to 0, so no start time of the
// cell's process ever makes a verdict late (dev-rules § 11).
fn decision(hop: Value, answers: Value) -> Value {
    let mut h = json!({"asked_at": (now_ms() + 3_600_000).to_string()});
    for (k, v) in hop.as_object().expect("hop") {
        h[k] = v.clone();
    }
    let mut doc = lane("in_decision", h, ctx(), json!([]));
    doc["decision"] = json!({"answers": answers, "missing": [], "model": "d"});
    doc
}

fn on<'a>(out: &'a [Value], route: &str) -> &'a Value {
    out.iter()
        .find(|m| m["header"]["route"] == route)
        .unwrap_or_else(|| panic!("no {route} in {out:?}"))
}

#[test]
fn no_screen_model_call_per_turn() {
    for cell in ["screen_judge", "screen_model"] {
        assert!(
            !repo(&format!("templates/talky/{cell}")).exists(),
            "talky still ships ./{cell}"
        );
    }
    let talky = config_of(TALKY);
    let graph = talky["params"]["graph"].to_string();
    let contract = talky["params"]["contract"].to_string();
    let recipes = config_of(RECIPES).to_string();
    for name in ["screen_judge", "screen_model"] {
        assert!(!graph.contains(name), "a talky edge names {name}");
        assert!(!contract.contains(name), "talky's contract names {name}");
        assert!(
            !recipes.contains(&format!("/{name}")),
            "the builder's recipe grants {name}"
        );
    }
}

#[test]
fn the_screen_form_rides_on_the_deciders_stamp() {
    let over = [("choices", form_choice()), ("stamp_out", json!("1"))];
    let sure = json!({"path": {"choice": "simple", "p": 0.9},
                      "intent": {"choice": "question", "p": 0.8},
                      "choices.screen_form": {"choice": "accompanying", "p": 0.9}});
    let failed = json!({"finish_reason": "error", "error_code": "upstream_timeout"});
    for (name, hop, answers, form) in [
        (
            "sure",
            json!({"finish_reason": "stop"}),
            sure,
            "accompanying",
        ),
        ("failed", failed, json!({}), "unknown"),
    ] {
        let out = run_cell(ROUTE, &over, decision(hop, answers)).0;
        assert_eq!(on(&out, "stamp")["stamp"]["screen_form"], form, "{name}");
        let rim = on(&out, "stamp_out");
        assert_eq!(rim["stamp"]["screen_form"], form, "{name}: {rim}");
        assert_eq!(hop_str(rim, "verdict"), "1", "{name}: {rim}");
        assert_eq!(hop_str(rim, "turn_id"), "c-1", "{name}: {rim}");
        assert_eq!(
            out.iter()
                .filter(|m| m["header"]["route"] == "stamp_out")
                .count(),
            1,
            "{name}: one rim stamp per turn"
        );
    }

    // The rim's `verdict` has one source: the route stamp. An exit carries
    // `verdict` when it sets that route, or when it sets none and lets a
    // `verdict` of its cell pass as it is (the old screen judge's exit did).
    let edges = config_of(TALKY)["params"]["graph"]["edges"]
        .as_array()
        .expect("edges")
        .clone();
    let verdict: Vec<&Value> = edges
        .iter()
        .filter(|e| e["to"] == ".")
        .filter(|e| match e["modifier"]["set_hop"]["route"].as_str() {
            Some(route) => route == "'verdict'",
            None => e["condition"]
                .as_str()
                .unwrap_or("")
                .contains("hop.route == 'verdict'"),
        })
        .collect();
    assert_eq!(verdict.len(), 1, "{verdict:?}");
    assert_eq!(verdict[0]["from"], "./route", "{verdict:?}");
}
