//! GH #1671 (R-78-4, fix round 1, review B I1) -- a tool
//! with a way of its own in a composition's dispatcher stays a direct call.
//!
//! WHY this file exists: on a code target a tool is a function of the script
//! unless the curator's `code_direct` names it. A tool the dispatcher handles
//! on its own way (`async_tools`, `handoff_tools`: a delegation, the question
//! back, the reply to a consult) loses that way inside a script: the inner
//! call carries no `hop.consult_id`, the consult edge drops it and the default
//! edge brings it to ./tools, which knows no such tool. The assistant
//! composition gives talky `reply_to_consult` as such a tool, so talky's
//! `code_direct` has to name it. The lock reads every shipped composition: the
//! ways of each dispatcher (its template's and the composition's override)
//! stand in `code_direct` of the curator beside it.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;
use meclaw_core::serde_json::{Value, json};
use std::collections::BTreeSet;

/// A tool list param: a JSON array, or a string with a JSON array or names
/// separated by commas.
fn names_of(v: &Value) -> BTreeSet<String> {
    match v {
        Value::Array(a) => a
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        Value::String(s) if s.trim_start().starts_with('[') => {
            names_of(&meclaw_core::serde_json::from_str(s).unwrap_or(Value::Null))
        }
        Value::String(s) => s
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .collect(),
        _ => BTreeSet::new(),
    }
}

/// The dispatcher's own ways in one override block.
fn ways(over: &Value) -> BTreeSet<String> {
    let mut w = names_of(&over["async_tools"]);
    w.extend(names_of(&over["handoff_tools"]));
    w
}

/// The composite templates with a curator and a dispatcher beside it.
fn composites() -> Vec<String> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(repo("templates"))
        .expect("templates")
        .flatten()
    {
        let name = e.file_name().to_string_lossy().to_string();
        if name.contains('@') {
            continue;
        }
        let dir = e.path();
        if dir.join("curator/config.json").is_file() && dir.join("dispatcher/config.json").is_file()
        {
            out.push(name);
        }
    }
    out.sort();
    out
}

#[test]
fn a_reply_to_a_consult_stays_a_direct_call() {
    if !shipped() {
        return;
    }
    let comps = composites();
    assert!(comps.contains(&"talky".to_string()), "{comps:?}");
    // (place, composite, the dispatcher's ways, the curator's code_direct)
    let mut cases: Vec<(String, String, BTreeSet<String>, Value)> = Vec::new();
    for c in &comps {
        let cur = read_json(&repo(&format!("templates/{c}/curator/config.json")));
        let direct = cur["override_params"]["policy"]["code_direct"].clone();
        let disp = read_json(&repo(&format!("templates/{c}/dispatcher/config.json")));
        let own = ways(&disp["override_params"]);
        cases.push((format!("templates/{c}"), c.clone(), own, direct));
    }
    // Every shipped cell that refs a composite and overrides its dispatcher.
    for e in std::fs::read_dir(repo("templates"))
        .expect("templates")
        .flatten()
    {
        let tname = e.file_name().to_string_lossy().to_string();
        if tname.contains('@') {
            continue;
        }
        for sub in std::fs::read_dir(e.path()).into_iter().flatten().flatten() {
            let p = sub.path().join("config.json");
            if !p.is_file() {
                continue;
            }
            let cfg = read_json(&p);
            if cfg["cell"]["type"] != "ref" {
                continue;
            }
            let target = cfg["cell"]["template"].as_str().unwrap_or_default();
            let base = target.split('@').next().unwrap_or_default().to_string();
            let Some((own, direct)) = cases
                .iter()
                .find(|(place, b, _, _)| *b == base && *place == format!("templates/{base}"))
                .map(|c| (c.2.clone(), c.3.clone()))
            else {
                continue;
            };
            let over = &cfg["override_params"];
            let mut w = own.clone();
            w.extend(ways(&over["dispatcher"]));
            let mut d = direct.clone();
            if let Some(extra) = over["curator/policy"]["code_direct"].as_array() {
                d = json!(extra);
            }
            let place = format!("templates/{tname}/{}", sub.file_name().to_string_lossy());
            cases.push((place, base, w, d));
        }
    }
    let mut seen_reply = false;
    for (place, base, w, direct) in &cases {
        for name in w {
            let (hit, _) = policy_scope(
                json!({}),
                "direct_way(ARGS['name'], ARGS['direct'])",
                json!({"name": name, "direct": direct}),
            );
            assert_eq!(
                hit,
                json!(true),
                "{place} ({base}): the dispatcher's own way {name} is no direct call ({direct})"
            );
            seen_reply |= name == "reply_to_consult";
        }
    }
    assert!(
        seen_reply,
        "the assistant composition's reply_to_consult was read: {cases:?}"
    );
}
