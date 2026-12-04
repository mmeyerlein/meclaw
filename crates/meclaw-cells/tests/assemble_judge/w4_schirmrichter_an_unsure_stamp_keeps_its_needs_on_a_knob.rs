//! w4 schirmrichter (#1719, OR-W4-47) -- an unsure stamp keeps its needs on a knob.
//!
//! WHY this file exists: 18 of 36 memory questions of the lab run went through an
//! unsure `path` (the chosen class under `threshold`), and the unsure stamp of
//! `./route` drops the needs the decider said yes to. The collector's wait for the
//! memory reads the needs of the stamp, so on half of the memory questions it never
//! waited. The needs are their own yes/no questions, like the families (#1412,
//! `unsure_families`): with `unsure_needs` "1" an unsure stamp keeps the needs the
//! decider said yes to at `yes_threshold`. No second model call: the answers are
//! the ones of the one decide call.
//!
//! 1. Knob on: the unsure stamp names the needs at or over `yes_threshold`, and
//!    nothing else of the unsure stamp moves (path, p, families, fallback).
//! 2. Shipped (`unsure_needs` "0"): the unsure stamp names no need, byte for byte
//!    the stamp of before.
//! 3. A set's override of the knob passes the door (`check_override_params`).

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::{config_of, lane, now_ms, run_cell, run_cell_stdout};
use meclaw_colony::mutation::subtree::{check_override_params, parse_subtree};
use meclaw_colony::templates::{TemplateEntry, TemplatesRegistry, scan_templates_dir};
use serde_json::{Value, json};

const ROUTE: &str = "templates/talky/route/config.json";

fn ctx() -> Value {
    json!({"turn_id": "c-1", "channel": "tg:1"})
}

// Asked an hour ahead: the duration clamps to 0, so no start time of the
// cell's process ever makes a verdict late (dev-rules § 11).
fn decision(answers: Value) -> Value {
    let hop = json!({"finish_reason": "stop", "asked_at": (now_ms() + 3_600_000).to_string()});
    let mut doc = lane("in_decision", hop, ctx(), json!([]));
    doc["decision"] = json!({"answers": answers, "missing": [], "model": "d"});
    doc
}

fn stamp_of(out: &[Value]) -> Value {
    out.iter()
        .find(|m| m["header"]["route"] == "stamp")
        .unwrap_or_else(|| panic!("no stamp in {out:?}"))
        .clone()
}

/// A memory question the decider is unsure of: `path` simple 0.53 under the
/// shipped `threshold` 0.6, a yes to `needs.tool` and to `families.history`.
fn memory_unsure() -> Value {
    json!({
        "path": {"choice": "simple", "p": 0.53},
        "intent": {"choice": "question", "p": 0.8},
        "needs.tool": {"yes": 0.9},
        "needs.reasoning": {"yes": 0.5},
        "needs.research": {"yes": 0.2},
        "families.history": {"yes": 0.95},
        "families.web": {"yes": 0.1}
    })
}

const SHIPPED_UNSURE: &str = r#"{"header": {"route": "stamp", "turn_id": "c-1", "path": "talk", "fallback": "unsure"}, "messages": [], "stamp": {"turn_id": "c-1", "path": "talk", "p": 0.0, "intent": "question", "needs": [], "families": [], "duration": 0}}"#;

#[test]
fn an_unsure_stamp_keeps_its_needs_when_the_knob_is_on() {
    let m = stamp_of(
        &run_cell(
            ROUTE,
            &[("unsure_needs", json!("1"))],
            decision(memory_unsure()),
        )
        .0,
    );
    let s = &m["stamp"];
    // The needs at or over `yes_threshold` (0.5 shipped) stand, sorted.
    assert_eq!(s["needs"], json!(["reasoning", "tool"]), "{m}");
    // Nothing else of the unsure stamp moves: the fallback way, p 0, no family
    // (`unsure_families` stays off), no yes-values.
    assert_eq!(s["path"], "talk", "{m}");
    assert_eq!(s["p"], 0.0, "{m}");
    assert_eq!(s["families"], json!([]), "{m}");
    assert!(s.get("needs_yes").is_none(), "{m}");
    assert_eq!(m["header"]["fallback"], "unsure", "{m}");

    // JSON true reads as on, like every switch of the cell.
    let m = stamp_of(
        &run_cell(
            ROUTE,
            &[("unsure_needs", json!(true))],
            decision(memory_unsure()),
        )
        .0,
    );
    assert_eq!(m["stamp"]["needs"], json!(["reasoning", "tool"]), "{m}");

    // Both knobs on: the unsure stamp keeps its needs and its families.
    let both = [
        ("unsure_needs", json!("1")),
        ("unsure_families", json!("1")),
    ];
    let m = stamp_of(&run_cell(ROUTE, &both, decision(memory_unsure())).0);
    assert_eq!(m["stamp"]["needs"], json!(["reasoning", "tool"]), "{m}");
    assert_eq!(m["stamp"]["families"], json!(["history"]), "{m}");

    // A failed decider still stamps no need: the knob is of the unsure path alone.
    let mut failed = decision(json!({}));
    failed["header"]["hop"]["finish_reason"] = json!("error");
    failed["header"]["hop"]["error_code"] = json!("decision_uncalibrated");
    let m = stamp_of(&run_cell(ROUTE, &[("unsure_needs", json!("1"))], failed).0);
    assert_eq!(m["header"]["fallback"], "error", "{m}");
    assert_eq!(m["stamp"]["needs"], json!([]), "{m}");
}

#[test]
fn shipped_an_unsure_stamp_drops_its_needs() {
    let cfg = config_of(ROUTE);
    assert_eq!(cfg["params"]["unsure_needs"], "0", "{}", cfg["params"]);
    let setting = &cfg["contract"]["settings"]["unsure_needs"];
    assert_eq!(setting["default"], "0", "{setting}");
    assert!(
        setting["description"]
            .as_str()
            .is_some_and(|d| !d.is_empty()),
        "the setting unsure_needs says what it does: {setting}"
    );
    let out = run_cell_stdout(ROUTE, &[], decision(memory_unsure())).0;
    assert_eq!(
        out.trim_end(),
        SHIPPED_UNSURE,
        "shipped, the unsure stamp is the stamp of before"
    );
    let out = run_cell_stdout(
        ROUTE,
        &[("unsure_needs", json!("0"))],
        decision(memory_unsure()),
    )
    .0;
    assert_eq!(out.trim_end(), SHIPPED_UNSURE, "\"0\" is the shipped stamp");
}

fn core_root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn shipped_registry() -> TemplatesRegistry {
    let scanned = scan_templates_dir(&core_root().join("templates")).unwrap_or_default();
    TemplatesRegistry::from_entries(
        scanned
            .into_iter()
            .map(|s| TemplateEntry {
                template_id: format!("scan-{}", s.name),
                name: s.name,
                version: s.version,
                filesystem_path: s.filesystem_path,
            })
            .collect(),
    )
}

#[test]
fn a_set_override_of_the_needs_knob_passes_the_door() {
    let parsed = parse_subtree(&core_root().join("templates/talky"), &shipped_registry())
        .unwrap_or_else(|e| panic!("the shipped talky template parses: {e:?}"));
    let node = parsed
        .cells
        .into_iter()
        .find(|c| c.rel_path == "route")
        .expect("talky has a route cell");
    let over = json!({"unsure_needs": "1"});
    if let Err(why) = check_override_params(&node, Some("route"), "talky", &over) {
        panic!("a set's {over} on talky/route must pass the door: {why:?}");
    }
    // The control: the door does refuse a param no template declares.
    assert!(
        check_override_params(
            &node,
            Some("route"),
            "talky",
            &json!({"unsure_never_declared": "1"})
        )
        .is_err(),
        "check of the setup: an undeclared param is refused"
    );
}
