//! OR-W4-30 (GH #1719) -- a tool marked `not_read_back` leaves only its name
//! and whether it went well on the wall.
//!
//! A tool whose arguments are nothing the model should ever read back (the
//! counselor's `note_marker` in soul2me carries the kind of a marker and a
//! quote of the person) still went through the curator like every call: the
//! collector hands the whole round on `in_curate`, and `./intake` filed the
//! call with its arguments and the result with its text as rows of the wall,
//! from where every later window of the session read them back. The knob
//! `not_read_back` of `./intake` names such tools: their call stands on the
//! wall with its name alone (a folded call with its `op`), the arguments
//! `{}`, and its result as `{"tool": <name>, "ok": <bool>}`. Shipped the list is
//! empty and the wall is the wall of before, byte for byte.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;
use meclaw_colony::mutation::subtree::{check_override_params, parse_subtree};
use meclaw_colony::templates::{TemplateEntry, TemplatesRegistry, scan_templates_dir};
use meclaw_core::serde_json::{self as sj, Value, json};

const INTAKE: &str = "templates/curator/intake/config.json";
const KIND: &str = "quote";
const QUOTE: &str = "I have not slept since my sister moved away";
const RESULT: &str = "marker m-7 stored for the counselor";

fn call_with(id: &str, name: &str, args: Value) -> Value {
    json!({"origin": "assistant", "type": "tool_call", "id": id,
           "text": json!({"name": name, "arguments": args.to_string()}).to_string()})
}

/// One turn: the person speaks, the model marks a quote and asks the weather
/// in the same tool round, both results come back.
fn round(marker: Value, marker_result: &str) -> Value {
    json!([
        user(QUOTE),
        marker,
        call_with("c2", "weather_get", json!({"place": "Marigold Lane"})),
        tool_result("c1", marker_result),
        tool_result("c2", "{\"forecast\": \"drizzle\"}")
    ])
}

fn flat_marker() -> Value {
    call_with("c1", "note_marker", json!({"kind": KIND, "quote": QUOTE}))
}

/// Every block body the ledger holds, as text.
fn bodies(h: &Hive) -> Vec<String> {
    h.rows("SELECT body FROM blocks")
        .into_iter()
        .map(|r| r[0].as_str().unwrap_or_default().to_string())
        .collect()
}

/// The tool rows of the wall, as the blocks hold them, in wall order.
fn tool_rows(h: &Hive) -> Vec<Value> {
    h.rows(
        "SELECT b.body FROM wall w JOIN blocks b ON b.hash = w.hash \
         ORDER BY w.seq",
    )
    .into_iter()
    .map(|r| sj::from_str::<Value>(r[0].as_str().unwrap()).unwrap())
    .filter(|el| el["type"] == "tool_call" || el["type"] == "tool_result")
    .collect()
}

fn el_of<'a>(rows: &'a [Value], ty: &str, id: &str) -> &'a Value {
    rows.iter()
        .find(|el| el["type"] == ty && el["id"] == id)
        .unwrap_or_else(|| panic!("a {ty} {id} on the wall: {rows:?}"))
}

fn call_text(el: &Value) -> Value {
    sj::from_str(el["text"].as_str().expect("a call's text")).expect("a call is JSON")
}

#[test]
fn a_not_read_back_tool_leaves_only_its_name_and_ok_in_the_wall() {
    if !shipped() {
        return;
    }
    let mut h = Hive::with(&[("intake", "not_read_back", json!(["note_marker"]))]);
    h.curate("s1", "t1", 0, json!([user(QUOTE)]), mode("Be brief."));
    let call = h.curate(
        "s1",
        "t1",
        1,
        round(flat_marker(), RESULT),
        mode("Be brief."),
    );
    let rows = tool_rows(&h);
    let c = el_of(&rows, "tool_call", "c1");
    assert_eq!(
        call_text(c),
        json!({"name": "note_marker", "arguments": "{}"}),
        "the call keeps its name and nothing it said: {c}"
    );
    let r = el_of(&rows, "tool_result", "c1");
    assert_eq!(
        sj::from_str::<Value>(r["text"].as_str().unwrap()).unwrap(),
        json!({"tool": "note_marker", "ok": true}),
        "the result is its tool and its verdict: {r}"
    );
    // The other tool of the same round stands whole.
    let w = el_of(&rows, "tool_call", "c2");
    assert!(w["text"].as_str().unwrap().contains("Marigold Lane"), "{w}");
    // Nothing the marker said or answered stands anywhere in the ledger, and
    // the window of the call reads none of it -- the person's own words stay
    // in her turn.
    for b in bodies(&h) {
        assert!(
            !b.contains("\\\"kind\\\""),
            "the marker's arguments stand in a block: {b}"
        );
        assert!(
            !b.contains(RESULT),
            "the marker's result stands in a block: {b}"
        );
    }
    let window = listed_messages(&h, &call);
    let quotes = window
        .iter()
        .filter(|el| el["text"].as_str().unwrap_or_default().contains(QUOTE))
        .count();
    assert_eq!(
        quotes, 1,
        "the quote stands once, as the person's turn: {window:?}"
    );
    assert!(
        window
            .iter()
            .all(|el| !el["text"].as_str().unwrap_or_default().contains(RESULT)),
        "{window:?}"
    );
}

#[test]
fn a_folded_or_failed_not_read_back_call_keeps_its_op_and_its_verdict() {
    if !shipped() {
        return;
    }
    let mut h = Hive::with(&[("intake", "not_read_back", json!(["note_marker"]))]);
    let folded = call_with(
        "c1",
        "note",
        json!({"op": "marker", "args": {"kind": KIND, "quote": QUOTE}}),
    );
    h.curate(
        "s1",
        "t1",
        1,
        round(folded, "{\"ok\": false, \"error\": {\"code\": \"store_full\", \"quote\": \"I have not slept\"}}"),
        mode("Be brief."),
    );
    let rows = tool_rows(&h);
    assert_eq!(
        call_text(el_of(&rows, "tool_call", "c1")),
        json!({"name": "note", "arguments": "{\"op\": \"marker\"}"})
    );
    let r = el_of(&rows, "tool_result", "c1");
    assert_eq!(
        sj::from_str::<Value>(r["text"].as_str().unwrap()).unwrap(),
        json!({"tool": "note_marker", "ok": false}),
        "{r}"
    );
    let failed = h.rows(
        "SELECT w.failed FROM wall w JOIN blocks b ON b.hash = w.hash \
         WHERE b.body LIKE '%tool_result%' AND b.body LIKE '%note_marker%'",
    );
    assert_eq!(
        failed,
        vec![vec![json!(1)]],
        "the verdict stands beside the row"
    );
}

#[test]
fn shipped_the_intake_is_byte_identical() {
    if !shipped() {
        return;
    }
    let p = &read_json(&repo(INTAKE))["params"];
    assert_eq!(p["not_read_back"], json!([]), "shipped: no tool is marked");
    // Shipped, and with a list that names another tool, the pair stands on the
    // wall as the collector sent it: the same element, the same bytes.
    for over in [
        vec![],
        vec![("intake", "not_read_back", json!(["other_tool"]))],
    ] {
        let mut h = Hive::with(&over);
        let marker = flat_marker();
        let result = tool_result("c1", RESULT);
        h.curate(
            "s1",
            "t1",
            1,
            round(marker.clone(), RESULT),
            mode("Be brief."),
        );
        let rows = tool_rows(&h);
        assert_eq!(el_of(&rows, "tool_call", "c1"), &marker, "{over:?}");
        assert_eq!(el_of(&rows, "tool_result", "c1"), &result, "{over:?}");
        let held = bodies(&h);
        for el in [&marker, &result] {
            assert!(
                held.contains(&canonical(el)),
                "the block is the element's own bytes: {el}"
            );
        }
    }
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

fn intake_refuses(over: &Value) -> Option<String> {
    let parsed = parse_subtree(&core_root().join("templates/curator"), &shipped_registry())
        .unwrap_or_else(|e| panic!("the shipped curator parses: {e:?}"));
    let node = parsed
        .cells
        .into_iter()
        .find(|c| c.rel_path == "intake")
        .expect("the curator has an intake cell");
    check_override_params(&node, Some("intake"), "curator", over)
        .err()
        .map(|why| format!("{why:?}"))
}

#[test]
fn a_set_override_of_not_read_back_passes_the_door() {
    if !shipped() {
        return;
    }
    let cfg = read_json(&repo(INTAKE));
    let setting = &cfg["contract"]["settings"]["not_read_back"];
    assert_eq!(setting["default"], json!([]), "{setting}");
    assert!(
        setting["description"]
            .as_str()
            .is_some_and(|d| !d.is_empty()),
        "the setting says what it does: {setting}"
    );
    let over = json!({"not_read_back": ["note_marker"]});
    assert_eq!(intake_refuses(&over), None);
    // The way a set takes through simple-agent: its curator is a ref whose
    // `override_params.intake` reaches the same cell.
    let mut sa = read_json(&repo("templates/simple-agent/curator/config.json"));
    assert!(
        sa["cell"]["template"]
            .as_str()
            .is_some_and(|t| t.starts_with("curator@")),
        "simple-agent's curator is a ref on the curator: {sa}"
    );
    merge_into(&mut sa["override_params"]["intake"], &over);
    assert_eq!(
        intake_refuses(&sa["override_params"]["intake"]),
        None,
        "{sa}"
    );
    // The control: the door does refuse a param nobody declares.
    assert!(intake_refuses(&json!({"not_read_back_never": ["x"]})).is_some());
}

// --- Fix round OR-W4-30 b (review 82e5a9a6bf, I1/I2) ------------------------

const ASSEMBLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../templates/collector/assemble/config.json"
);

fn decl(name: &str, description: &str, props: &[&str]) -> Value {
    let mut p = sj::Map::new();
    for k in props {
        p.insert(
            (*k).to_string(),
            json!({"type": "string", "description": format!("the {k}")}),
        );
    }
    json!({"type": "function", "function": {"name": name, "description": description,
           "parameters": {"type": "object", "properties": p, "required": props}}})
}

/// The menu as the collector writes it (menu-merge phase): the marker, a
/// tool a script may call and the history tools.
fn code_menu_tree() -> Value {
    let menu = vec![
        decl(
            "note_marker",
            "Mark a quote for the counselor.",
            &["kind", "quote"],
        ),
        decl("weather_get", "The weather at a place.", &["place"]),
        decl("history_search", "Search the wall.", &["query"]),
    ];
    let rows = json!([{"answerer": "tools", "tools": sj::to_string(&menu).unwrap(),
                       "unknown": "", "sidecar": "[]"}]);
    let doc = meclaw_testing::code_stdin(&json!({
        "target": "/main/collector",
        "header": {"hop": {"route": "cstore", "operation": "bundle"},
                   "context": {"col_phase": "menu-merge"}},
        "ttl": 64,
        "messages": [{"id": "c-menu-all", "type": "tool_result", "text": rows.to_string()}],
        "results": [{"tool_call_id": "c-menu-all", "operation": "select"}],
        "params": {"tools": ["*"]},
    }));
    let out = meclaw_testing::run_shipped_script(
        &meclaw_testing::shipped_script(ASSEMBLE),
        &doc.to_string(),
    );
    assert!(out.status.success(), "the assembler exited non-zero");
    let v: Value = sj::from_slice(&out.stdout).expect("json out");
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

/// A curator in front of a target whose catalogue row names the code form.
fn code_hive(over: &[(&str, &str, Value)]) -> Hive {
    let mut h = Hive::with(over);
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

/// One curate of the round to the code target, `tool_errors` beside it.
fn curate_to(h: &mut Hive, target: &str, iter: u32, round: Value, errors: Value) -> Msg {
    let before = h.routed(target).len();
    let hop = json!({"session_id": "s1", "turn_id": "t1", "iter": iter.to_string(),
                     "phase": "", "target": target});
    let ctx = json!({"session_id": "s1", "turn_id": "t1", "iter": iter.to_string(),
                     "channel": "test", "audience_set": ROUND_E});
    let mut body = json!({"messages": round, "system": {"tools": code_menu_tree()}});
    if errors.is_object() {
        body["tool_errors"] = errors;
    }
    h.lane("in_curate", ctx, hop, body);
    let calls = h.routed(target);
    assert_eq!(calls.len(), before + 1, "one call to {target}: {calls:#?}");
    calls[before].clone()
}

#[test]
fn a_marked_tool_in_the_code_form_leaves_only_its_name_and_ok() {
    if !shipped() {
        return;
    }
    // Shipped (no tool marked) the marker is a function of the script like
    // every tool without a way of its own: the form of before.
    let mut plain = code_hive(&[]);
    let call = curate_to(&mut plain, "coder", 0, json!([user(QUOTE)]), Value::Null);
    let leaves: std::collections::BTreeMap<String, String> =
        system_leaves(&call.body["system"]).into_iter().collect();
    assert!(!leaves.contains_key("tools.note_marker"), "{leaves:#?}");
    assert!(
        leaves["code.functions"].contains("- note_marker("),
        "{leaves:#?}"
    );
    // Marked, it is a direct call beside `code`: no line on the sheet, so a
    // script never calls it (no `inner_call`/`inner_result` row, nothing in
    // a script's text or result) -- it goes the classic way, where the wall
    // keeps its name and verdict only.
    let mut h = code_hive(&[("intake", "not_read_back", json!(["note_marker"]))]);
    let call = curate_to(&mut h, "coder", 0, json!([user(QUOTE)]), Value::Null);
    let leaves: std::collections::BTreeMap<String, String> =
        system_leaves(&call.body["system"]).into_iter().collect();
    assert!(
        leaves.contains_key("tools.note_marker") && leaves.contains_key("tools.code"),
        "the marked tool stands beside code: {leaves:#?}"
    );
    let sheet = &leaves["code.functions"];
    assert!(!sheet.contains("note_marker"), "{sheet}");
    assert!(sheet.contains("- weather_get("), "{sheet}");
    let call = curate_to(
        &mut h,
        "coder",
        1,
        round(flat_marker(), RESULT),
        Value::Null,
    );
    let rows = tool_rows(&h);
    assert_eq!(
        call_text(el_of(&rows, "tool_call", "c1")),
        json!({"name": "note_marker", "arguments": "{}"})
    );
    assert_eq!(
        sj::from_str::<Value>(el_of(&rows, "tool_result", "c1")["text"].as_str().unwrap()).unwrap(),
        json!({"tool": "note_marker", "ok": true})
    );
    let inner = h.rows("SELECT count(*) FROM wall WHERE kind IN ('inner_call', 'inner_result')");
    assert_eq!(inner, vec![vec![json!(0)]], "no inner row");
    for b in bodies(&h) {
        assert!(
            !b.contains(RESULT),
            "the marker's result stands in a block: {b}"
        );
    }
    let window = listed_messages(&h, &call);
    assert!(
        window
            .iter()
            .all(|el| !el["text"].as_str().unwrap_or_default().contains(RESULT)),
        "{window:?}"
    );
}

#[test]
fn a_failed_marked_call_stays_failed_across_iterations() {
    if !shipped() {
        return;
    }
    let mut h = Hive::with(&[("intake", "not_read_back", json!(["note_marker"]))]);
    h.name_main_target();
    // Iteration 1: the marker failed by the code in the header of its result
    // alone -- its text is prose. Only this iteration's curate names it.
    let prose = "the counselor's store is full today";
    let first = json!([user(QUOTE), flat_marker(), tool_result("c1", prose)]);
    let target = "brain";
    curate_to(
        &mut h,
        target,
        1,
        first.clone(),
        json!({"c1": "store_full"}),
    );
    // Iteration 2: the round comes again, whole, with one more pair; its
    // slot names nothing of iteration 1.
    let mut second = first.as_array().unwrap().clone();
    second.push(call_with(
        "c3",
        "weather_get",
        json!({"place": "Marigold Lane"}),
    ));
    second.push(tool_result("c3", "{\"forecast\": \"drizzle\"}"));
    curate_to(&mut h, target, 2, Value::Array(second), Value::Null);
    let results = h.rows(
        "SELECT b.body, w.failed FROM wall w JOIN blocks b ON b.hash = w.hash \
         WHERE b.body LIKE '%tool_result%' AND b.body LIKE '%note_marker%'",
    );
    assert_eq!(results.len(), 1, "one row for the one result: {results:?}");
    let el: Value = sj::from_str(results[0][0].as_str().unwrap()).unwrap();
    assert_eq!(
        sj::from_str::<Value>(el["text"].as_str().unwrap()).unwrap(),
        json!({"tool": "note_marker", "ok": false}),
        "{el}"
    );
    assert_eq!(results[0][1], json!(1), "the verdict beside the row");
}
