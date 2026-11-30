//! GH #1671 (R-78-4) -- the statements of the fold, at its new place.
//!
//! WHY this file exists: until GH #1671 the collector folded the menu
//! (`fold_tools`, GH #1244/#1246/#1260/#1272/#1292) and its tests read the fold
//! off the collector's menu message and its seam. The fold is the curator's
//! now (`./policy` builds the classic form per call), so the same statements
//! are made against the policy: the fold of a menu (gh529 § 4), the scope in
//! families (gh845 § 11), the op tools at hint level (gh1272) and a turn
//! answerer's tools beside the fold (gh1292). The collector-side halves stay
//! in their files: it gathers, marks a turn answerer's tools and folds nothing.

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

/// A bare declaration with typed parameters: `props` in declared order,
/// `required` the ones without `?` on the signature line.
fn typed(name: &str, description: &str, props: &[&str], required: &[&str]) -> Value {
    let mut p = meclaw_core::serde_json::Map::new();
    for k in props {
        p.insert((*k).to_string(), json!({"type": "string"}));
    }
    json!({"name": name, "description": description,
           "parameters": {"type": "object", "properties": p, "required": required}})
}

/// The menu of gh529 § 4 with every case of R-WM-2 in it: the file family
/// (write declared first), the workspace family of its own, the tools hive's
/// `file` with its own `op`, a two-member `web` family, an orga family
/// beside the single op tool `orga_change`, and one tool under the minimum
/// size of two.
fn fold_menu_of_gh529() -> Vec<Value> {
    vec![
        typed(
            "file_write",
            "Write a file. It replaces the text.",
            &["file", "text"],
            &["file", "text"],
        ),
        typed(
            "file_read",
            "Describe a file (address `fh-<12 hex>` or a path) -- path, kind, size. \
               More sentences follow.",
            &["file", "offset"],
            &["file"],
        ),
        typed("file_ws_open", "Open a workspace.", &["name"], &[]),
        typed(
            "file_ws_diff",
            "The diff of a workspace.",
            &["name"],
            &["name"],
        ),
        typed(
            "file",
            "The tools hive's own file tool.",
            &["op", "path"],
            &["op"],
        ),
        typed("web_search", "Search the web.", &["query"], &["query"]),
        typed("web_fetch", "Fetch one page.", &["url"], &["url"]),
        typed("bash", "Run a command.", &["cmd"], &["cmd"]),
        typed("orga_find", "Find a record.", &["query"], &["query"]),
        typed("orga_note", "Note a record.", &["text"], &["text"]),
        typed(
            "orga_change",
            "Change a record.",
            &["op", "id"],
            &["op", "id"],
        ),
        typed(
            "memory_recall",
            "Recall from memory.",
            &["query"],
            &["query"],
        ),
    ]
}

/// The policy's fold of `menu` with the fold on: name -> declaration, and the
/// families it folded.
fn policy_fold(menu: &[Value]) -> (BTreeMap<String, Value>, Vec<String>) {
    let (got, _) = policy_scope(json!({"fold_tools": "1"}), "fold_menu(ARGS)", json!(menu));
    let tools = got[0].as_array().expect("tools").clone();
    let fams = got[1]
        .as_array()
        .expect("families")
        .iter()
        .map(|v| v.as_str().unwrap_or_default().to_string())
        .collect();
    let by_name = tools
        .into_iter()
        .map(|t| {
            let f = if t.get("function").is_some() {
                t["function"].clone()
            } else {
                t.clone()
            };
            (f["name"].as_str().unwrap_or_default().to_string(), t)
        })
        .collect();
    (by_name, fams)
}

fn fn_of(t: &Value) -> &Value {
    if t.get("function").is_some() {
        &t["function"]
    } else {
        t
    }
}

/// gh529 `a_folded_menu_groups_the_tools_by_their_name_prefix`, at the policy.
#[test]
fn the_policys_fold_groups_the_tools_by_their_name_prefix() {
    let (tools, fams) = policy_fold(&fold_menu_of_gh529());
    let names: Vec<&str> = tools.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        vec![
            "bash",
            "file",
            "file_ws",
            "memory_recall",
            "orga",
            "orga_change",
            "web"
        ],
        "first name segment, the workspace its own family, op tools single, a family needs \
         two members"
    );
    assert_eq!(fams, vec!["file", "file_ws", "orga", "web"]);
    assert_eq!(
        fn_of(&tools["file"])["parameters"]["properties"]["op"]["enum"],
        json!(["read", "write", "help"]),
        "the tools hive's `file` loses to the file family: the `file` leaf is the family"
    );
    // gh529 `menu_count` "7" and `menu_shadowed` "file", moved here (the policy
    // writes no header): the fold gives seven entries, each name once (a
    // single `file` beside the family would be an eighth), and the one tool of
    // the menu that is neither on the fold nor a member of a folded family --
    // the shadowed one -- is the tools hive's `file`.
    let (count, _) = policy_scope(
        json!({"fold_tools": "1"}),
        "len(fold_menu(ARGS)[0])",
        json!(fold_menu_of_gh529()),
    );
    assert_eq!(count, json!(7), "seven entries, no name twice");
    let (shadowed, _) = policy_scope(
        json!({"fold_tools": "1"}),
        "sorted(decl_name(t) for t in ARGS if t not in fold_menu(ARGS)[0] \
         and t not in [m for ts in families_of(ARGS).values() for m in ts])",
        json!(fold_menu_of_gh529()),
    );
    assert_eq!(
        shadowed,
        json!(["file"]),
        "the tools hive's `file` loses to the family"
    );
}

/// gh529 `a_family_declares_an_op_enum_one_signature_line_per_op_and_free_args`.
#[test]
fn a_family_of_the_policy_declares_an_op_enum_one_signature_line_per_op_and_free_args() {
    let (tools, _) = policy_fold(&fold_menu_of_gh529());
    let file = fn_of(&tools["file"]);
    let params = &file["parameters"];
    assert_eq!(params["required"], json!(["op", "args"]));
    assert_eq!(
        params["properties"]["args"]["type"], "object",
        "free args: {params:#?}"
    );
    assert!(
        params["properties"]["args"]["description"]
            .as_str()
            .is_some_and(|d| d.contains("`{}`")),
        "an op without parameters (help) passes `{{}}`: {params:#?}"
    );
    assert!(params["properties"]["args"].get("properties").is_none());
    let text = file["description"].as_str().expect("description");
    let lines: Vec<&str> = text.lines().filter(|l| l.starts_with("- ")).collect();
    assert_eq!(
        lines,
        vec![
            "- read(file, offset?): Describe a file -- path, kind, size.",
            "- write(file, text): Write a file.",
            "- help(op?, query?): the full schema of one op, or the op list.",
        ],
        "first sentence, no address phrase, `?` for the optional, sorted, help last: {text}"
    );
}

/// gh529 `the_first_sentence_of_a_family_names_its_ops` (OR-WG-4).
#[test]
fn the_first_sentence_of_a_policy_family_names_its_ops() {
    let (tools, _) = policy_fold(&fold_menu_of_gh529());
    for (family, ops) in [("file", "read, write"), ("web", "fetch, search")] {
        let text = fn_of(&tools[family])["description"]
            .as_str()
            .unwrap_or_default();
        let first = text.lines().next().unwrap_or_default();
        let end = first.find(". ").map_or(first.len(), |i| i + 1);
        let sentence = &first[..end];
        assert!(
            sentence.contains(&format!("`{family}`: {ops}")) && sentence.contains("`help`"),
            "the first sentence names the ops and the way to their arguments: {sentence:?}"
        );
    }
}

/// gh529 `the_fold_ships_off_and_is_one_switch`: the switch is the policy's.
#[test]
fn the_policys_fold_ships_off_and_is_one_switch() {
    let (a, _) = policy_fold(&fold_menu_of_gh529());
    let (b, _) = policy_fold(&fold_menu_of_gh529());
    assert_eq!(
        json!(a).to_string(),
        json!(b).to_string(),
        "the same menu gives the same bytes"
    );
    let (off, _) = policy_scope(json!({}), "FOLD_TOOLS", json!(null));
    assert_eq!(off, json!(false), "shipped off");
    let cfg = cell_config("policy");
    assert_eq!(cfg["params"]["fold_tools"], "0");
    assert_eq!(cfg["contract"]["settings"]["fold_tools"]["default"], "0");
    assert_eq!(cfg["params"]["fold_families"], json!(["file_ws"]));
    assert_eq!(cfg["params"]["hint_own_op"], "0");
    assert!(script_of("policy").contains("FOLD_TOOLS = switch_on(P.get(\"fold_tools\"))"));
}

/// gh845 `a_scope_in_op_names_reaches_the_brain_in_families_with_its_hint`
/// (T5-05): the policy states a channel's scope as its folded menu names it.
#[test]
fn a_scope_in_op_names_reaches_the_brain_in_families_with_its_hint() {
    let tool = |n: &str| typed(n, &format!("{n}."), &[], &[]);
    let menu: Vec<Value> = [
        "file_read",
        "file_write",
        "web_search",
        "web_fetch",
        "bash",
        "orga_find",
        "orga_note",
    ]
    .iter()
    .map(|n| tool(n))
    .collect();
    let scope = json!({"allow": ["file_read", "bash", "orga_find"],
                       "deny": ["web_search", "web_fetch", "file_write"]});
    let (got, _) = policy_scope(
        json!({"fold_tools": "1"}),
        "family_scope(ARGS[0], ARGS[1], ARGS[2])",
        json!([scope, menu, ["orga_note"]]),
    );
    assert_eq!(
        got,
        json!({"allow": ["file", "bash", "orga"], "deny": ["web"], "hint": ["orga"]}),
        "one allowed op keeps its family, a partly denied family stays, a wholly denied \
         one falls, the hint is a family"
    );
    // The families the stamp names: the scope does not narrow them.
    let (_, fams) = policy_fold(&menu);
    assert_eq!(fams.join(","), "file,orga,web");
}

/// The menu-merge phase of the shipped collector over `rows` (the store's
/// `menu` rows), its one menu message.
fn merge(rows: Value, params: Value) -> Value {
    let doc = code_stdin(&json!({
        "target": "/main/collector",
        "header": {"hop": {"route": "cstore", "operation": "bundle"},
                   "context": {"col_phase": "menu-merge"}},
        "ttl": 64,
        "messages": [{"id": "c-menu-all", "type": "tool_result", "text": rows.to_string()}],
        "results": [{"tool_call_id": "c-menu-all", "operation": "select"}],
        "params": params,
    }));
    let out = run_shipped_script(&shipped_script(ASSEMBLE), &doc.to_string());
    assert!(out.status.success(), "the assembler exited non-zero");
    let v: Value = meclaw_core::serde_json::from_slice(&out.stdout).expect("json out");
    let all = match v {
        Value::Array(a) => a,
        other => vec![other],
    };
    all.into_iter()
        .find(|m| m["header"]["route"] == "menu")
        .expect("one menu message")
}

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

fn call_with(over: &[(&str, &str, Value)], tools: Value) -> Msg {
    let mut h = Hive::with(over);
    h.curate(
        "s1",
        "t1",
        0,
        json!([user("hello")]),
        json!({"tools": tools}),
    )
}

/// gh1272 `talky_menu_offers_unfolded_ops_as_hints`: with `hint_own_op` the op
/// tool goes at hint level, the family stays whole, and the call names both.
#[test]
fn talky_menu_offers_unfolded_ops_as_hints() {
    if !shipped() {
        return;
    }
    let file = json!({"type": "function", "function": {"name": "file",
        "description": "Work on the files of the workspace. Read, list or write.",
        "parameters": {"type": "object", "properties": {
            "op": {"type": "string", "enum": ["read", "list", "write"]},
            "path": {"type": "string"}}}}});
    let menu = vec![
        file,
        typed("web_search", "Search the web.", &["query"], &[]),
        typed("web_fetch", "Fetch one page.", &["url"], &[]),
    ];
    let (scope, _) = policy_scope(
        json!({"fold_tools": "1", "hint_own_op": "1"}),
        "family_scope({}, ARGS, [], own_op_names(ARGS))",
        json!(menu),
    );
    assert_eq!(
        scope,
        json!({"hint": ["file"]}),
        "the op tool goes at hint level"
    );
    let flat = merge(
        json!([{"answerer": "tools", "tools": menu}]),
        json!({"tools": ["*"]}),
    );
    let on = call_with(
        &[
            ("policy", "fold_tools", json!("1")),
            ("policy", "hint_own_op", json!("1")),
        ],
        flat["system"]["tools"].clone(),
    );
    assert_eq!(
        on.hop.get("tools_hinted").and_then(Value::as_str),
        Some("file"),
        "{:?}",
        on.hop
    );
    assert_eq!(
        on.hop.get("tools_folded").and_then(Value::as_str),
        Some("web"),
        "{:?}",
        on.hop
    );
    // Shipped off: no hint level, no list on the call.
    let off = call_with(
        &[("policy", "fold_tools", json!("1"))],
        flat["system"]["tools"].clone(),
    );
    assert!(off.hop.get("tools_hinted").is_none(), "{:?}", off.hop);
}

fn bare(name: &str) -> Value {
    json!({"name": name, "description": format!("{name} does it."),
           "parameters": {"type": "object", "properties": {}}})
}

fn client_rows() -> Value {
    json!([
        {"answerer": "client", "tools": [bare("look_at"), bare("look_around")]},
        {"answerer": "tools", "tools": [bare("web_search"), bare("web_fetch")]}
    ])
}

/// Pin (GH #1292 at its new place, orchestrator ruling of step 1): the
/// collector marks a turn answerer's tools on the menu, and the policy keeps
/// them single beside its fold, without the mark -- the stamp names no family
/// of theirs. Was gh1292 `a_turn_answerers_rows_never_fold` and
/// `the_seam_names_no_family_of_a_turn_answerer` at the collector.
#[test]
fn a_turn_answerers_tools_stay_flat_in_the_policys_form() {
    if !shipped() {
        return;
    }
    let marked = merge(
        client_rows(),
        json!({"tools": ["*"], "turn_answerers": ["client"]}),
    );
    let held = leaves(&marked["system"]["tools"]);
    for n in ["look_at", "look_around"] {
        assert!(
            held[n].contains("\"turn_answerer\""),
            "{n} carries the mark: {held:#?}"
        );
    }
    assert!(!held["web_search"].contains("turn_answerer"), "{held:#?}");

    let fold = [("policy", "fold_tools", json!("1"))];
    let call = call_with(&fold, marked["system"]["tools"].clone());
    let sent = leaves(&call.body["system"]["tools"]);
    assert_eq!(
        sent.keys().cloned().collect::<BTreeSet<_>>(),
        ["look_around", "look_at", "web"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        "the client tools stay single, the own family folds: {sent:#?}"
    );
    assert!(
        sent.values().all(|t| !t.contains("turn_answerer")),
        "no mark reaches a model: {sent:#?}"
    );
    assert_eq!(
        call.hop.get("tools_folded").and_then(Value::as_str),
        Some("web"),
        "a client tool pair is no family the dispatcher unfolds: {:?}",
        call.hop
    );

    // Fold off: the mark is stripped all the same, the menu flat.
    let flat = call_with(&[], marked["system"]["tools"].clone());
    let sent = leaves(&flat.body["system"]["tools"]);
    assert!(
        sent.contains_key("look_at") && sent.contains_key("web_search"),
        "{sent:#?}"
    );
    assert!(
        sent.values().all(|t| !t.contains("turn_answerer")),
        "{sent:#?}"
    );

    // Without `turn_answerers` every row folds as before.
    let plain = merge(client_rows(), json!({"tools": ["*"]}));
    let call = call_with(&fold, plain["system"]["tools"].clone());
    let sent = leaves(&call.body["system"]["tools"]);
    assert_eq!(
        sent.keys().cloned().collect::<BTreeSet<_>>(),
        ["look", "web"].iter().map(|s| s.to_string()).collect(),
        "{sent:#?}"
    );
}
