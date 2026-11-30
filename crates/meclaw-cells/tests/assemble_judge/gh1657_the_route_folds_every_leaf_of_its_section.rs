//! GH #1657 (wave w3, strand entscheider, R-34-3) -- the route folds every leaf of
//! the deciders' section into the decide state, within the window's budget.
//!
//! WHY this file exists: the curator already gives the decider a view of its
//! target (`in_view_ask`), and contributions per target exist (`in_part`: one
//! leaf per source in the family of the target). `talky/route` read only the two
//! leaves its `view_sources` names (the screen topics, the person's
//! how-questions); a contribution of a third source reached the view and never
//! the decider. Now:
//!
//! 1. every OTHER leaf of the target's family is folded as `- <source>: <text>`
//!    under its own block, oldest first by the leaf's `at` (a leaf without one
//!    is older than every dated one, by source name among themselves); the two
//!    named leaves keep their place and form, and a view without other leaves
//!    gives the bytes of before; the family of another target is not read;
//! 2. the sum counts against the view's `budget_tokens` beside the turns and
//!    the hints: what does not fit falls whole, oldest first, and the block
//!    ends on a mark counting what was shown and the total.
//!
//! No producer ships (the prewarm and timer apps come after wave 7, R-NX-33):
//! the test is the producer -- it writes the leaves as `./history` hands them
//! to a view (`{text}`, structured values as their JSON text).
//!
//! Runs the SHIPPED `talky/route` script over one `in_view` arrival.

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::{lane, now_ms, run_cell};
use serde_json::{Value, json};

const ROUTE: &str = "templates/talky/route/config.json";
const TEXT: &str = "Is my tea ready?";

/// The view of talky's target `decide` as `./history` answers it, with
/// `family` as the target's leaves and a moment in the leaf `frame`.
fn view(family: Value, turns: Value, budget: Option<u64>) -> Value {
    let mut doc = lane(
        "in_view",
        json!({"state": TEXT, "asked_at": (now_ms() + 3_600_000).to_string()}),
        json!({"turn_id": "c-1", "channel": "tg:1", "audience_set": "[\"m-1\"]"}),
        turns,
    );
    doc["system"] = json!({
        "frame": {"text": "now: 2026-11-26T09:00:00+01:00\nweekday: Thursday\ntimezone: Europe/Berlin\nplace: Berlin"},
        "topic": {"text": "the morning"},
        "decide": family,
        "brain": {"elsewhere": {"text": "a leaf of another target"}}
    });
    if let Some(b) = budget {
        doc["budget_tokens"] = json!(b);
    }
    doc
}

fn decide_of(doc: Value) -> Value {
    let out = run_cell(ROUTE, &[("judge_context", json!("1"))], doc).0;
    out.into_iter()
        .find(|m| m["header"]["route"] == "decide")
        .unwrap_or_else(|| panic!("no decide call"))["decide"]
        .clone()
}

fn state_of(doc: Value) -> String {
    decide_of(doc)["state"].as_str().expect("state").to_string()
}

/// The two named leaves as talky's composition fills them.
fn named() -> Value {
    json!({
        "presenter": {"text": json!([{"name": "weather", "purpose": "the weather today"},
                                      {"name": "calendar", "purpose": "the appointments"}]).to_string()},
        "affinity": {"text": json!([{"question": "The kettle or the timer?",
                                     "answer": "the timer", "class": "simple"}]).to_string()}
    })
}

/// `named()` plus three contributions of other sources: one without `at` and
/// two dated ones, given newest first so the order is the route's.
fn with_others() -> Value {
    let mut f = named();
    f["timer"] = json!({"text": "the tea timer rings at 09:10", "at": "2026-11-26T08:30:00Z"});
    f["weather"] = json!({"text": "rain from noon", "at": "2026-11-26T07:00:00+00:00"});
    f["prewarm"] = json!({"text": "the morning news are ready"});
    f
}

const BLOCK: &str = "Also known for this decision (oldest first):";

#[test]
fn the_route_folds_every_leaf_of_its_section() {
    let decide = decide_of(view(with_others(), json!([]), None));
    let state = decide["state"].as_str().expect("state");
    let block = format!(
        "{BLOCK}\n- prewarm: the morning news are ready\n- weather: rain from noon\n- timer: the tea timer rings at 09:10\n\n"
    );
    assert!(
        state.contains(&block),
        "every other leaf, oldest first:\n{state}"
    );
    // The named leaves keep place and form: the hints as their block, the screen
    // topics as the screen question, never as a fact line.
    assert!(
        state.contains("- asked \"The kettle or the timer?\", the person answered \"the timer\" (class: simple)"),
        "{state}"
    );
    assert!(!state.contains("- presenter:"), "{state}");
    assert!(!state.contains("- affinity:"), "{state}");
    assert!(
        decide["questions"].get("screen.topic").is_some(),
        "the screen leaf still asks its question: {decide}"
    );
    // The family of another target is not the deciders' section.
    assert!(!state.contains("another target"), "{state}");
    // The block stands after the hints and before the moment.
    let hints_at = state.find("How this person meant").expect("hints");
    let block_at = state.find(BLOCK).expect("block");
    let now_at = state.find("Now: ").expect("now");
    assert!(hints_at < block_at && block_at < now_at, "{state}");

    // Without other leaves the decide call is the one of before, byte for byte.
    let before = decide_of(view(named(), json!([]), None));
    assert!(
        !before["state"].as_str().unwrap().contains(BLOCK),
        "{before}"
    );
    let stripped = state.replace(&block, "");
    assert_eq!(
        stripped,
        before["state"].as_str().unwrap(),
        "only the block is new"
    );
    assert_eq!(
        decide["questions"], before["questions"],
        "no question is new"
    );
}

/// A fact line and its tokens by the token-estimate block (UTF-8 bytes over
/// three, rounded up): what the view's budget counts it at.
fn line(source: &str, text: &str) -> (String, u64) {
    let l = format!("- {source}: {text}");
    let t = l.len().div_ceil(3) as u64;
    (l, t)
}

#[test]
fn leaves_over_the_wire_budget_fall_oldest_first_and_are_counted() {
    let mut family = json!({});
    family["timer"] = json!({"text": "the tea timer rings at 09:10", "at": "2026-11-26T08:30:00Z"});
    family["weather"] = json!({"text": "rain from noon", "at": "2026-11-26T07:00:00Z"});
    family["prewarm"] = json!({"text": "the morning news are ready"});
    let lines = [
        line("prewarm", "the morning news are ready"),
        line("weather", "rain from noon"),
        line("timer", "the tea timer rings at 09:10"),
    ];
    let total: u64 = lines.iter().map(|(_, t)| t).sum();

    // All fit: every leaf, no mark.
    let state = state_of(view(family.clone(), json!([]), Some(total)));
    for (l, _) in &lines {
        assert!(state.contains(l.as_str()), "{l}\n{state}");
    }
    assert!(!state.contains("[cut:"), "{state}");

    // A turn in the window takes its tokens from the same budget: the oldest
    // leaf (the undated one) falls whole, and the mark counts it.
    let said = "x".repeat((lines[0].1 * 3) as usize);
    let turns = json!([{"origin": "user", "type": "text", "text": said}]);
    let state = state_of(view(family.clone(), turns, Some(total)));
    assert!(
        !state.contains(&lines[0].0),
        "the oldest falls first: {state}"
    );
    assert!(
        state.contains(&lines[1].0) && state.contains(&lines[2].0),
        "{state}"
    );
    let mark = format!(
        "...[cut: 2 of 3 contributions shown, {} of {total} tokens; budget of the window]",
        lines[1].1 + lines[2].1
    );
    assert!(state.contains(&mark), "{mark}\n{state}");

    // Room for less than the newest: never half a leaf, the next oldest falls.
    let state = state_of(view(
        family.clone(),
        json!([]),
        Some(lines[2].1 + lines[1].1 / 2),
    ));
    assert!(!state.contains(&lines[1].0), "{state}");
    assert!(state.contains(&lines[2].0), "the newest stays: {state}");
    let mark = format!(
        "...[cut: 1 of 3 contributions shown, {} of {total} tokens; budget of the window]",
        lines[2].1
    );
    assert!(state.contains(&mark), "{mark}\n{state}");

    // No room at all: the block says it held contributions and showed none.
    let state = state_of(view(family, json!([]), Some(1)));
    assert!(!state.contains("- timer:"), "{state}");
    let mark =
        format!("...[cut: 0 of 3 contributions shown, 0 of {total} tokens; budget of the window]");
    assert!(state.contains(&mark), "{mark}\n{state}");
    assert!(
        state.ends_with(&format!("The request now:\n{TEXT}")),
        "{state}"
    );
}

/// A view of the second judge's own ask (`in_second_view`, D54g): the request
/// and the first verdict ride on the hop, `family` is the target's family.
fn second_view(family: Value, budget: Option<u64>) -> Value {
    let later = (now_ms() + 3_600_000).to_string();
    let first = json!({"path": {"choice": "simple", "p": 0.7}}).to_string();
    let mut doc = lane(
        "in_second_view",
        json!({"state": TEXT, "first": first, "asked_at": later, "second_at": later}),
        json!({"turn_id": "c-1", "channel": "tg:1", "audience_set": "[\"m-1\"]"}),
        json!([]),
    );
    doc["system"] = json!({
        "frame": {"text": "now: 2026-11-26T09:00:00+01:00\nweekday: Thursday\ntimezone: Europe/Berlin\nplace: Berlin"},
        "decide": family
    });
    if let Some(b) = budget {
        doc["budget_tokens"] = json!(b);
    }
    doc
}

/// The family the second judge's call carries for the target `decide`.
fn second_family(doc: Value) -> Value {
    let knobs = [
        ("second_judge", json!("judge_two")),
        ("sharpen", json!(["path"])),
    ];
    let out = run_cell(ROUTE, &knobs, doc).0;
    out.into_iter()
        .find(|m| m["header"]["route"] == "judge_two")
        .unwrap_or_else(|| panic!("no call to the second judge"))["system"]["decide"]
        .clone()
}

/// GH #1657 (fix round 1 of the bundle, review B I2): the second judge's
/// window is a model's lasting system tree. The section of the deciders goes
/// there folded -- the two named leaves in the form of before (`{text}`, no
/// `at`), every other leaf in ONE leaf `section` with the lines, the order and
/// the budget of the first decider's block -- and the family is marked
/// `$replace`, so a contribution that ended (`until`, gone from the view)
/// falls out of the judge's tree too: the next view's family is all it holds.
#[test]
fn the_second_judge_reads_the_section_folded_and_replaced() {
    let mut family = with_others();
    family["presenter"]["at"] = json!("2026-11-26T06:00:00Z");
    let got = second_family(second_view(family.clone(), None));
    assert_eq!(
        got["$replace"],
        json!(true),
        "the family holds this view only: {got}"
    );
    assert_eq!(
        got["presenter"],
        json!({"text": named()["presenter"]["text"]}),
        "a named leaf keeps its form, without `at`: {got}"
    );
    assert_eq!(got["affinity"], named()["affinity"], "{got}");
    assert_eq!(
        got["section"]["text"],
        json!(format!(
            "{BLOCK}\n- prewarm: the morning news are ready\n- weather: rain from noon\n- timer: the tea timer rings at 09:10"
        )),
        "every other leaf in one, oldest first: {got}"
    );
    let mut keys: Vec<&String> = got.as_object().expect("a family").keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        ["$replace", "affinity", "presenter", "section"],
        "no raw contribution stands in the judge's tree: {got}"
    );

    // The budget of the first decider's block: no room, nothing shown, counted.
    let cut = second_family(second_view(family.clone(), Some(1)));
    let text = cut["section"]["text"].as_str().expect("the section");
    assert!(!text.contains("- timer:"), "{cut}");
    assert!(
        text.contains("...[cut: 0 of 3 contributions shown, 0 of "),
        "{cut}"
    );

    // The contributions ended (`until`): the next view has the named leaves
    // alone, and the `$replace` takes the section out of the judge's tree.
    let ended = second_family(second_view(named(), None));
    assert_eq!(ended["$replace"], json!(true), "{ended}");
    assert!(ended.get("section").is_none(), "{ended}");
    assert!(ended.get("timer").is_none(), "{ended}");
}
