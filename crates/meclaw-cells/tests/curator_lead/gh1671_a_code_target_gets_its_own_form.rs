//! GH #1671 (R-78-4, step 2) -- a target that writes its
//! tool calls as code gets the code form of the menu.
//!
//! WHY this file exists: the catalogue row of a model says how it writes its
//! tool calls (`tool_form` `code`, GH #1665). Such a target gets ONE tool,
//! `code`, and a leaf of the system part with one signature line per operation
//! (name, parameters with type and whether they are required, the first
//! sentence of the description), ordered by family and made out of the full
//! declarations the collector gathered; `help(...)` in the script gives the
//! whole description of one. A function is what goes on the route `tool` to an
//! answerer; a tool with a way of its own in the dispatcher (delegation,
//! question back) stays a direct call beside `code`. No tool is offered in both
//! forms, the choice holds per target, and the round's scope holds on the sheet.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;
use meclaw_core::serde_json::{Value, json};
use meclaw_testing::{code_stdin, run_shipped_script, shipped_script};
use std::collections::{BTreeMap, BTreeSet};

const ASSEMBLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../templates/collector/assemble/config.json"
);

/// The sheet leaf of a code target.
const SHEET: &str = "code.functions";
/// The tools with a way of their own in these tests' dispatcher.
const DIRECT: [&str; 2] = ["ask_requester", "consult_*"];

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

/// Two families (`web`, `history`), single tools, and the two tools with a
/// way of their own (the question back, a delegation).
fn menu() -> Vec<Value> {
    vec![
        tool(
            "ask_requester",
            "Ask the requester one question.",
            &["question"],
            &["question"],
        ),
        tool("bash", "Run a command.", &["cmd"], &["cmd"]),
        tool(
            "consult_cogny",
            "Hand the request to the backend.",
            &["request"],
            &["request"],
        ),
        tool(
            "file_read",
            "Describe a file (address `fh-<12 hex>` or a path) -- path, kind, size. More follows.",
            &["file", "offset"],
            &["file"],
        ),
        tool(
            "history_read",
            "Read rows of the wall.",
            &["from", "to"],
            &["from"],
        ),
        tool("history_search", "Search the wall.", &["query"], &["query"]),
        tool("weather", "The weather at a place.", &["place"], &["place"]),
        tool("web_fetch", "Fetch one page.", &["url"], &["url"]),
        tool("web_search", "Search the web.", &["query"], &["query"]),
    ]
}

fn names() -> BTreeSet<String> {
    menu()
        .iter()
        .map(|t| t["function"]["name"].as_str().unwrap().to_string())
        .collect()
}

/// The whole menu as the collector writes it (menu-merge phase).
fn whole_menu() -> Value {
    let rows = json!([{"answerer": "tools",
                       "tools": meclaw_core::serde_json::to_string(&menu()).unwrap(),
                       "unknown": "", "sidecar": "[]"}]);
    let doc = code_stdin(&json!({
        "target": "/main/collector",
        "header": {"hop": {"route": "cstore", "operation": "bundle"},
                   "context": {"col_phase": "menu-merge"}},
        "ttl": 64,
        "messages": [{"id": "c-menu-all", "type": "tool_result", "text": rows.to_string()}],
        "results": [{"tool_call_id": "c-menu-all", "operation": "select"}],
        "params": {"tools": ["*"]},
    }));
    let out = run_shipped_script(&shipped_script(ASSEMBLE), &doc.to_string());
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
    menus[0]["system"]["tools"].clone()
}

/// A curator whose policy folds, with two targets: `brain` (classic) and
/// `coder`, whose catalogue row names the code form.
fn two_target_hive() -> Hive {
    let mut h = Hive::with(&[
        ("policy", "fold_tools", json!("1")),
        ("policy", "code_direct", json!(DIRECT)),
    ]);
    h.name_main_target();
    h.lane(
        "in_catalog",
        json!({}),
        json!({"package_of": "/comp/coder"}),
        json!({"messages": [], "package": {"model": "test/coder", "tool_form": "code"},
               "window_profile": {}, "system_order": []}),
    );
    h
}

/// One round's call to `target` with the whole menu.
fn call_to(h: &mut Hive, target: &str, session: &str) -> Msg {
    let before = h.routed(target).len();
    let hop = json!({"session_id": session, "turn_id": "t1", "iter": "0", "phase": "",
                     "target": target});
    let ctx = json!({"session_id": session, "turn_id": "t1", "iter": "0",
                     "channel": "test", "audience_set": ROUND_E});
    h.lane(
        "in_curate",
        ctx,
        hop,
        json!({"messages": [user("what is the weather")],
               "system": {"tools": whole_menu()}}),
    );
    let calls = h.routed(target);
    assert_eq!(calls.len(), before + 1, "one call to {target}: {calls:#?}");
    calls[before].clone()
}

fn leaves_of(call: &Msg) -> BTreeMap<String, String> {
    system_leaves(&call.body["system"]).into_iter().collect()
}

fn tool_names(call: &Msg) -> BTreeSet<String> {
    leaves_of(call)
        .into_keys()
        .filter_map(|p| p.strip_prefix("tools.").map(str::to_string))
        .collect()
}

/// The names the sheet has a signature line for.
fn sheet_names(sheet: &str) -> BTreeSet<String> {
    sheet
        .lines()
        .filter_map(|l| l.strip_prefix("- "))
        .filter_map(|l| l.split('(').next())
        .map(str::to_string)
        .collect()
}

fn strings(v: &Value) -> BTreeSet<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_code_target_gets_one_tool_and_the_signatures() {
    if !shipped() {
        return;
    }
    let mut h = two_target_hive();
    let call = call_to(&mut h, "coder", "s1");
    let leaves = leaves_of(&call);
    let tools = tool_names(&call);
    assert_eq!(
        tools,
        ["ask_requester", "code", "consult_cogny"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        "the code target gets `code` and only the tools with a way of their own: {leaves:#?}"
    );
    let code: Value =
        meclaw_core::serde_json::from_str(&leaves["tools.code"]).expect("a declaration");
    assert_eq!(code["function"]["name"], "code", "{code:#}");
    assert_eq!(
        code["function"]["parameters"]["required"],
        json!(["source"]),
        "{code:#}"
    );
    let desc = code["function"]["description"].as_str().unwrap_or_default();
    assert!(
        desc.contains(SHEET) && desc.contains("help("),
        "the tool names its sheet and help: {desc}"
    );
    assert!(
        desc.contains("heavy computation"),
        "the tool says heavy computation does not belong in the REPL: {desc}"
    );
    // The sheet: one line per function, by family, nothing folded.
    let sheet = leaves
        .get(SHEET)
        .unwrap_or_else(|| panic!("no sheet: {leaves:#?}"));
    let want: BTreeSet<String> = names()
        .into_iter()
        .filter(|n| n != "ask_requester" && n != "consult_cogny")
        // GH #1672 step 3 (R-W3-2): the curator's own function beside the tools.
        .chain(["window_rows".to_string()])
        .collect();
    assert_eq!(sheet_names(sheet), want, "{sheet}");
    assert!(
        sheet.contains("- web_search(query: str): Search the web."),
        "{sheet}"
    );
    let heads: Vec<&str> = sheet.lines().filter(|l| l.starts_with("## ")).collect();
    assert_eq!(
        heads,
        vec!["## history", "## web", "## other"],
        "ordered by family: {sheet}"
    );
    let web = sheet.find("## web").unwrap();
    assert!(sheet[web..].contains("- web_fetch("), "{sheet}");
    assert_eq!(
        call.hop.get("tools_folded").and_then(Value::as_str),
        Some(""),
        "the dispatcher unfolds nothing for a code target: {:?}",
        call.hop
    );
    // help(...): the whole description of one function, out of its full declaration.
    let (got, _) = policy_scope(
        json!({}),
        "code_help(code_menu(ARGS['menu'], {}, ARGS['direct'])[0], 'file_read')",
        json!({"menu": menu(), "direct": DIRECT}),
    );
    let help = got.as_str().unwrap_or_default();
    assert!(
        help.starts_with("file_read(file: str, offset?: str)"),
        "{help}"
    );
    assert!(
        help.contains("More follows.") && help.contains("the offset"),
        "the whole description: {help}"
    );
    let (none, _) = policy_scope(
        json!({}),
        "code_help(code_menu(ARGS['menu'], {}, ARGS['direct'])[0], 'ask_requester')",
        json!({"menu": menu(), "direct": DIRECT}),
    );
    assert_eq!(none, Value::Null, "a direct tool has no help in the script");
    // The round's scope holds on the sheet: a function outside it is not there,
    // and the target is allowed `code` beside the direct tools the scope names.
    let (cut, _) = policy_scope(
        json!({}),
        "[[decl_name(t) for t in m] for m in code_menu(ARGS['menu'], ARGS['scope'], ARGS['direct'])] \
         + [code_scope(ARGS['scope'], *code_menu(ARGS['menu'], ARGS['scope'], ARGS['direct']))]",
        json!({"menu": menu(), "direct": DIRECT,
               "scope": {"allow": ["web_search", "history", "ask_requester"],
                         "deny": ["history_search"]}}),
    );
    assert_eq!(
        cut,
        json!([["history_read", "web_search"], ["ask_requester", "consult_cogny"],
               {"allow": ["code", "ask_requester"]}]),
        "{cut:#}"
    );
}

#[test]
fn a_signature_names_types_and_what_is_required() {
    let decl = json!({"type": "function", "function": {
        "name": "history_read",
        "description": "Read rows of the wall. Pages by `from`.",
        "parameters": {"type": "object", "properties": {
            "from": {"type": "integer"},
            "query": {"type": "string"},
            "kinds": {"type": "array", "items": {"type": "string"}},
            "mode": {"type": "string", "enum": ["raw", "short"]},
            "raw": {"type": "boolean"},
            "where": {"type": "object"},
            "share": {"type": "number"},
            "any": {}},
        "required": ["from", "query"]}}});
    // The parameters stand in the order the declaration's JSON holds them
    // (here serde's, sorted by name).
    let (got, _) = policy_scope(json!({}), "signature_line(ARGS)", decl.clone());
    assert_eq!(
        got,
        json!(
            "history_read(any?: any, from: int, kinds?: list[str], mode?: 'raw'|'short', \
               query: str, raw?: bool, share?: float, where?: dict): Read rows of the wall."
        ),
    );
    // The sheet's head says what a function returns: the tool's value, else its text.
    let (sheet, _) = policy_scope(json!({}), "code_sheet([ARGS])", decl);
    let sheet = sheet.as_str().unwrap_or_default().to_string();
    assert!(sheet.contains("value") && sheet.contains("text"), "{sheet}");
    assert!(
        sheet.contains("- history_read(any?: any, from: int,"),
        "{sheet}"
    );
}

#[test]
fn a_tool_with_its_own_way_stays_a_direct_call() {
    if !shipped() {
        return;
    }
    let mut h = two_target_hive();
    let call = call_to(&mut h, "coder", "s1");
    let leaves = leaves_of(&call);
    for name in ["ask_requester", "consult_cogny"] {
        let got: Value = meclaw_core::serde_json::from_str(&leaves[&format!("tools.{name}")])
            .expect("a declaration");
        let want = menu()
            .into_iter()
            .find(|t| t["function"]["name"] == name)
            .unwrap();
        assert_eq!(got, want, "{name}: the full declaration, a direct call");
    }
    // The composites name the tools of their dispatcher's own ways.
    for (comp, name) in [("cogny", "ask_requester"), ("talky", "consult_cogny")] {
        let cfg = read_json(&repo(&format!("templates/{comp}/curator/config.json")));
        let direct = cfg["override_params"]["policy"]["code_direct"].clone();
        let (hit, _) = policy_scope(
            json!({}),
            "direct_way(ARGS['name'], ARGS['direct'])",
            json!({"name": name, "direct": direct}),
        );
        assert_eq!(hit, json!(true), "{comp}: {name} stays direct ({direct})");
    }
    // Shipped, the template names none: a curator without such ways keeps every
    // tool a function.
    let shipped = cell_config("policy")["params"]["code_direct"].clone();
    assert_eq!(shipped, json!([]), "{shipped}");
}

#[test]
fn no_tool_is_offered_in_both_forms() {
    if !shipped() {
        return;
    }
    let mut h = two_target_hive();
    let call = call_to(&mut h, "coder", "s1");
    let leaves = leaves_of(&call);
    let direct: BTreeSet<String> = tool_names(&call)
        .into_iter()
        .filter(|n| n != "code")
        .collect();
    let mut funcs = sheet_names(&leaves[SHEET]);
    // GH #1672 step 3 (R-W3-2): `window_rows` is the curator's own
    // function on the sheet, no tool of the menu.
    assert!(
        funcs.remove("window_rows"),
        "the window function stands on the sheet"
    );
    assert!(
        direct.is_disjoint(&funcs),
        "both forms: {direct:?} {funcs:?}"
    );
    let all: BTreeSet<String> = direct.union(&funcs).cloned().collect();
    assert_eq!(all, names(), "every tool in exactly one form");
    // The help of the script knows exactly the functions of the sheet.
    let (helped, _) = policy_scope(
        json!({}),
        "sorted(n for n in ARGS['names'] if code_help(code_menu(ARGS['menu'], {}, ARGS['direct'])[0], n))",
        json!({"menu": menu(), "direct": DIRECT, "names": names()}),
    );
    assert_eq!(strings(&helped), funcs);
    // A scope name of a function (GH #1346) is the tool `code` on a code target.
    let (named, _) = policy_scope(
        json!({}),
        "(globals().update(FORM_CODE={'web_search': {}}), [menu_name(n, [], ['code']) for n in ARGS])[1]",
        json!(["web_search", "ask_requester"]),
    );
    assert_eq!(named, json!(["code", "ask_requester"]));
}

#[test]
fn two_targets_of_one_curator_get_their_own_form() {
    if !shipped() {
        return;
    }
    let mut h = two_target_hive();
    let classic = call_to(&mut h, "brain", "s1");
    let code = call_to(&mut h, "coder", "s2");
    let c_tools = tool_names(&classic);
    assert!(
        c_tools.contains("web") && c_tools.contains("history"),
        "brain folds: {c_tools:?}"
    );
    assert!(!c_tools.contains("code"), "{c_tools:?}");
    assert!(
        !leaves_of(&classic).contains_key(SHEET),
        "a classic target has no sheet"
    );
    assert_eq!(
        classic.hop.get("tools_folded").and_then(Value::as_str),
        Some("history,web"),
        "{:?}",
        classic.hop
    );
    let k_tools = tool_names(&code);
    assert!(
        k_tools.contains("code") && !k_tools.contains("web"),
        "{k_tools:?}"
    );
    assert!(leaves_of(&code).contains_key(SHEET));
    // And a classic call after the code call is the classic one again: its
    // stamp names the folded families, and nothing of the code form reaches it
    // (the tree the target holds did not move, so the delta carries no tool).
    let again = call_to(&mut h, "brain", "s3");
    assert_eq!(
        again.hop.get("tools_folded").and_then(Value::as_str),
        Some("history,web"),
        "{:?}",
        again.hop
    );
    let a_leaves = leaves_of(&again);
    assert!(
        !a_leaves.contains_key("tools.code") && !a_leaves.contains_key(SHEET),
        "{a_leaves:#?}"
    );
}
