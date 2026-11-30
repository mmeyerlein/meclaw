//! GH #1671 (R-78-4) -- the form of the menu is the curator's.
//!
//! WHY this file exists: the collector folded the menu (`fold_tools`) and wrote
//! the folded form into the tool slots, so the choice of the form lay with the
//! gatherer, not with the curator that builds every window -- and a target that
//! writes its tool calls as code (`tool_form` `code`, step 2) could never get
//! a form of its own. Now the collector gathers the whole menu with the full
//! declarations and folds nothing; `./policy` builds the classic form per call,
//! byte for byte the one the collector wrote, and stamps the folded families on
//! the call for the dispatcher behind the target.
//!
//! The yardstick of "byte for byte" is the collector that still folds:
//! `collector@7.0.1` carries the fold the collector had until this strand
//! (the fold's functions are word for word the same), run on the same menu.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;
use meclaw_core::serde_json::{Value, json};
use meclaw_testing::{code_stdin, run_shipped_script, shipped_script};
use std::collections::BTreeMap;

const ASSEMBLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../templates/collector/assemble/config.json"
);
const FOLDING_ASSEMBLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../templates/collector@7.0.1/assemble/config.json"
);
const DISPATCHER: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../templates/dispatcher/config.json"
);

fn tool(name: &str, description: &str, props: &[&str], required: &[&str]) -> Value {
    let mut p = meclaw_core::serde_json::Map::new();
    for k in props {
        p.insert(
            (*k).to_string(),
            json!({"type": "string", "description": format!("the {k}")}),
        );
    }
    json!({"type": "function", "function": {"name": name, "description": description,
           "parameters": {"type": "object", "properties": p, "required": required}}})
}

/// A menu with every case of the fold: two families by their first segment
/// (`web`, `history`), the longer family `file_ws` beside `file`, a tool
/// with its own `op` that a family shadows (`file`), one that stays
/// (`orga_change`), and single tools.
fn menu() -> Vec<Value> {
    vec![
        tool("bash", "Run a command.", &["cmd"], &["cmd"]),
        tool(
            "file",
            "The tools hive's own file tool.",
            &["op", "path"],
            &["op"],
        ),
        tool(
            "file_read",
            "Describe a file (address `fh-<12 hex>` or a path) -- path, kind, size. More follows.",
            &["file", "offset"],
            &["file"],
        ),
        tool(
            "file_write",
            "Write a file. It replaces the text.",
            &["file", "text"],
            &["file", "text"],
        ),
        tool(
            "file_ws_diff",
            "The diff of a workspace.",
            &["name"],
            &["name"],
        ),
        tool("file_ws_open", "Open a workspace.", &["name"], &[]),
        tool(
            "history_read",
            "Read rows of the wall.",
            &["from", "to"],
            &["from"],
        ),
        tool("history_search", "Search the wall.", &["query"], &["query"]),
        tool("orga_change", "Change the plan.", &["op", "item"], &["op"]),
        tool("weather", "The weather at a place.", &["place"], &["place"]),
        tool("web_fetch", "Fetch one page.", &["url"], &["url"]),
        tool("web_search", "Search the web.", &["query"], &["query"]),
    ]
}

/// The menu-merge phase of a collector over one answerer's row of `menu()`.
fn merge(script: &str, params: Value) -> Value {
    let rows = json!([{"answerer": "tools",
                       "tools": meclaw_core::serde_json::to_string(&menu()).unwrap(),
                       "unknown": "", "sidecar": "[]"}]);
    let doc = code_stdin(&json!({
        "target": "/main/collector",
        "header": {"hop": {"route": "cstore", "operation": "bundle"},
                   "context": {"col_phase": "menu-merge"}},
        "ttl": 64,
        "messages": [{"id": "c-menu-all", "type": "tool_result",
                      "text": rows.to_string()}],
        "results": [{"tool_call_id": "c-menu-all", "operation": "select"}],
        "params": params,
    }));
    let out = run_shipped_script(&shipped_script(script), &doc.to_string());
    assert!(out.status.success(), "the assembler exited non-zero");
    let v: Value = meclaw_core::serde_json::from_slice(&out.stdout).expect("json out");
    let all = match v {
        Value::Array(a) => a,
        other => vec![other],
    };
    let menus: Vec<&Value> = all
        .iter()
        .filter(|m| m["header"]["route"] == "menu")
        .collect();
    assert_eq!(menus.len(), 1, "one menu message: {all:#?}");
    menus[0].clone()
}

/// The leaves of a `tools` subtree, name -> text.
fn leaves(tools: &Value) -> BTreeMap<String, String> {
    tools
        .as_object()
        .map(|o| {
            o.iter()
                .filter(|(k, _)| k.as_str() != "$replace")
                .map(|(k, v)| {
                    (
                        k.clone(),
                        v["text"].as_str().unwrap_or_default().to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The menu the collector writes now (whole), handed to a curator whose
/// policy folds, and the call that leaves for the brain.
fn policy_call(fold: &str) -> Msg {
    let flat = merge(ASSEMBLE, json!({"tools": ["*"]}));
    let mut h = Hive::with(&[("policy", "fold_tools", json!(fold))]);
    h.curate(
        "s1",
        "t1",
        0,
        json!([user("what is the weather")]),
        json!({"tools": flat["system"]["tools"].clone()}),
    )
}

#[test]
fn the_collector_folds_nothing() {
    // Even a collector config that still names the old knob writes the whole
    // menu: one leaf per tool, each its full declaration as it came.
    let msg = merge(ASSEMBLE, json!({"tools": ["*"], "fold_tools": "1"}));
    let got = leaves(&msg["system"]["tools"]);
    let want: BTreeMap<String, String> = menu()
        .iter()
        .map(|t| {
            (
                t["function"]["name"].as_str().unwrap().to_string(),
                t.to_string(),
            )
        })
        .collect();
    assert_eq!(
        got.keys().collect::<Vec<_>>(),
        want.keys().collect::<Vec<_>>(),
        "{msg:#?}"
    );
    for (name, text) in &got {
        let a: Value = meclaw_core::serde_json::from_str(text).expect("a declaration");
        let b: Value = meclaw_core::serde_json::from_str(&want[name]).unwrap();
        assert_eq!(a, b, "{name}: the full declaration");
    }
    assert!(msg["header"].get("menu_folded").is_none(), "{msg:#?}");
    let cfg: Value = meclaw_core::serde_json::from_str(
        &std::fs::read_to_string(ASSEMBLE).expect("the template"),
    )
    .expect("json");
    assert!(
        cfg["params"].get("fold_tools").is_none(),
        "the knob left the collector"
    );
    assert!(cfg["contract"]["settings"].get("fold_tools").is_none());
}

#[test]
fn the_classic_form_is_byte_identical_to_the_collectors() {
    if !shipped() {
        return;
    }
    let folded = merge(FOLDING_ASSEMBLE, json!({"tools": ["*"], "fold_tools": "1"}));
    let want = leaves(&folded["system"]["tools"]);
    assert!(
        want.contains_key("web") && want.contains_key("file_ws"),
        "{want:#?}"
    );
    let call = policy_call("1");
    let got = leaves(&call.body["system"]["tools"]);
    assert_eq!(
        got, want,
        "the policy's classic form is the collector's fold, byte for byte: {:#?}",
        call.body["system"]
    );
    // Off (shipped), the menu goes as it came: flat.
    let flat = policy_call("0");
    let names: Vec<String> = leaves(&flat.body["system"]["tools"]).into_keys().collect();
    assert!(names.contains(&"web_search".to_string()), "{names:?}");
    assert!(flat.hop.get("tools_folded").is_none(), "{:?}", flat.hop);
}

#[test]
fn the_dispatcher_unfolds_by_the_policys_stamp() {
    if !shipped() {
        return;
    }
    let folding = merge(FOLDING_ASSEMBLE, json!({"tools": ["*"], "fold_tools": "1"}));
    let call = policy_call("1");
    // The stamp: the families the call's form folded, as the collector named them.
    assert_eq!(
        call.hop.get("tools_folded").and_then(Value::as_str),
        folding["header"]["menu_folded"].as_str(),
        "{:?}",
        call.hop
    );
    // The composites lift the stamp off the model call into the context.
    for comp in ["cogny", "talky"] {
        let raw = std::fs::read_to_string(format!("../../templates/{comp}/config.json"))
            .expect("composite config");
        let cfg: Value = meclaw_core::serde_json::from_str(&raw).expect("json");
        let edges = cfg["params"]["graph"]["edges"].as_array().expect("edges");
        let calls: Vec<&Value> = edges
            .iter()
            .filter(|e| {
                e["from"] == "./curator"
                    && e["condition"]
                        .as_str()
                        .is_some_and(|c| c.contains("'model_call'"))
            })
            .collect();
        assert!(!calls.is_empty(), "{comp}: no model-call edge");
        for e in calls {
            assert_eq!(
                e["modifier"]["set_context"]["tools_folded"],
                "has(hop.tools_folded) ? hop.tools_folded : ''",
                "{comp}: {e}"
            );
        }
    }
    // And the dispatcher unfolds a family call under that context.
    let doc = code_stdin(&json!({
        "target": "/main/dispatcher",
        "header": {"hop": {"finish_reason": "tool_calls"},
                   "context": {"tools_folded": call.hop["tools_folded"].clone()}},
        "ttl": 64,
        "messages": [{"origin": "assistant", "type": "tool_call", "id": "c1",
                      "text": json!({"name": "web", "arguments":
                          json!({"op": "search", "args": {"query": "tea"}}).to_string()})
                          .to_string()}],
        "params": {},
    }));
    let out = run_shipped_script(&shipped_script(DISPATCHER), &doc.to_string());
    assert!(out.status.success(), "the dispatcher exited non-zero");
    let v: Value = meclaw_core::serde_json::from_slice(&out.stdout).expect("json out");
    let all = match v {
        Value::Array(a) => a,
        other => vec![other],
    };
    let tool: Vec<&Value> = all
        .iter()
        .filter(|m| m["header"]["route"] == "tool")
        .collect();
    assert_eq!(tool.len(), 1, "{all:#?}");
    assert_eq!(tool[0]["header"]["tool_name"], "web_search", "{all:#?}");
}
