//! GH #1292 (S2) -- the menu row of a turn answerer never folds, and its empty
//! answer is written.
//!
//! WHY this file exists: the menu merge is answerer-blind. With the fold on,
//! two client tools `look_at` and `look_around` became a family `look` the
//! caller never declared (and whose calls the dispatcher would unfold), and a
//! turn that brought no client tools left the last turn's ones standing: an
//! empty menu answer is parked, never recorded (GH #529). Client tools are
//! valid for one turn (OR-SA-2), so the collector's `turn_answerers` (default
//! `[]`, the simple agent `["client"]`) names the answerers whose rows stand
//! outside the fold and whose empty answer empties their row.

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::*;
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn decl(name: &str) -> Value {
    json!({"name": name, "description": format!("{name} does it."),
           "parameters": {"type": "object", "properties": {}}})
}

fn rows(client: &[&str]) -> Value {
    json!([
        {"answerer": "client", "tools": client.iter().map(|n| decl(n)).collect::<Vec<_>>()},
        {"answerer": "tools", "tools": [decl("web_search"), decl("web_fetch")]}
    ])
}

fn turn_on() -> Vec<(&'static str, Value)> {
    vec![("turn_answerers", json!(["client"]))]
}

fn names(msg: &Value) -> BTreeSet<String> {
    msg["system"]["tools"]
        .as_object()
        .unwrap_or_else(|| panic!("no tools subtree: {msg}"))
        .keys()
        .filter(|k| *k != "$replace")
        .cloned()
        .collect()
}

fn want(v: &[&str]) -> BTreeSet<String> {
    v.iter().map(|s| (*s).to_string()).collect()
}

fn merge(over: &[(&str, Value)], rows: Value) -> Vec<Value> {
    assemble(
        over,
        bundle_reply("menu-merge", "", &[("c-menu-all", rows)]),
    )
}

fn empty_answer(over: &[(&str, Value)]) -> Vec<Value> {
    let mut doc = lane(
        "in_menu",
        json!({}),
        json!({"tool_answerer": "client"}),
        json!([]),
    );
    doc["schemas"] = json!([]);
    assemble(over, doc)
}

/// GH #1671 (R-78-4): the fold is the policy's, so the collector writes every
/// row whole and MARKS a turn answerer's tools (`turn_answerer`); the policy
/// keeps the marked ones single beside its fold and strips the mark. The fold
/// half of this statement and `the_seam_names_no_family_of_a_turn_answerer`
/// moved to `curator_lead/gh1671_the_policy_folds_what_the_collector_folded.rs`
/// (`a_turn_answerers_tools_stay_flat_in_the_policys_form`).
#[test]
fn a_turn_answerers_rows_never_fold() {
    let out = merge(&turn_on(), rows(&["look_at", "look_around"]));
    let menu = out.first().unwrap_or_else(|| panic!("nothing written"));
    assert_eq!(
        names(menu),
        want(&["look_around", "look_at", "web_fetch", "web_search"]),
        "the collector folds nothing: {menu}"
    );
    let text = |n: &str| {
        menu["system"]["tools"][n]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    assert!(text("look_at").contains("\"turn_answerer\""), "{menu}");
    assert!(text("look_around").contains("\"turn_answerer\""), "{menu}");
    assert!(!text("web_search").contains("turn_answerer"), "{menu}");

    // Shipped default: no row is marked.
    let out = merge(&[], rows(&["look_at", "look_around"]));
    assert!(
        !out[0]["system"]["tools"]
            .to_string()
            .contains("turn_answerer")
    );
}

#[test]
fn a_turn_answerers_empty_answer_writes_its_empty_row() {
    let out = empty_answer(&turn_on());
    let put = call(in_phase(&out, "menu-merge"), "c-menu-put");
    assert_eq!(put["row"]["answerer"], "client", "{put}");
    assert_eq!(put["row"]["tools"], json!([]), "{put}");

    // Shipped default: an empty answer is parked (GH #529).
    assert!(empty_answer(&[]).is_empty());
}

#[test]
fn an_emptied_turn_menu_revokes_even_when_it_was_the_only_one() {
    let out = merge(&turn_on(), json!([{"answerer": "client", "tools": []}]));
    let menu = out.first().unwrap_or_else(|| panic!("nothing written"));
    assert_eq!(menu["system"]["tools"], json!({"$replace": true}), "{menu}");

    // Shipped default: no rows with a declaration write nothing.
    assert!(merge(&[], json!([{"answerer": "client", "tools": []}])).is_empty());
}
