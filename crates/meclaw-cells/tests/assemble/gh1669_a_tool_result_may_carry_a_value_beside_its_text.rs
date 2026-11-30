//! GH #1669 (R-NX-18) -- a tool result may carry a VALUE beside its text.
//!
//! WHY this file exists: the fourteen `orga_*` tools answer with text and append
//! their answer object as JSON to its end (leser-orga-modelle § 2: the text is
//! the lines, a blank line, then the object). A classic model reads that; a
//! script that calls a tool would have to cut the object out of prose that is
//! not stable. The convention (`templates/tools/README.md` § *A value beside
//! the text*) lets a tool hand the same object as a structured value beside
//! the text, in the body slot `values` (`{tool_call_id: value}`, the form
//! of the curate's `tool_errors`).
//!
//! Where the value can ride, measured, not assumed: a turn of `messages[]` is
//! closed (`$defs/TurnObject` in `crates/meclaw-core/schemas/ubf-body.json`,
//! `additionalProperties: false`), so a `value` on the turn dead-letters as
//! `invalid_ubf_body`; a top-level body slot is open in the same schema. So the
//! value is a body slot, and the first pin proves that a tool of the tools hive
//! hands it out of the hive's exit unchanged, beside an unchanged text.
//!
//! The second pin is the classic target: the collector and `./intake` read the
//! text as before, byte for byte, and no value reaches the turn a classic
//! model reads. Today both stop the slot at their door (the collector keeps
//! a tool result's `messages[]` and nothing else, GH #252; `./intake` stashes
//! named slots only) -- carrying it to a script is Takt 2's change, and this
//! pin is what that change has to keep green.

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::*;
use meclaw_cells::code::CodeCellFactory;
use meclaw_colony::{CellFactory, CellFactoryRegistry, bootstrap_from_filesystem};
use meclaw_core::{Body, Message, MessageBuilder, Path};
use meclaw_testing::ColonyHandle;
use meclaw_testing::topologies::phase_3a::CaptureCell;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::mpsc;

const TURN: &str = "gh1669-channel#0001";
const CALL: &str = "call-1";

/// The object an orga answer carries today at the end of its text.
fn value() -> Value {
    json!({"ok": true, "op": "find",
           "items": [{"id": "t-1", "title": "Call the plumber", "status": "open"}],
           "count": 1})
}

/// The text of such an answer as it stands today: the lines, a blank line,
/// then the object. The convention does not touch it.
fn text() -> String {
    format!("1 open task:\n- t-1 Call the plumber (open)\n\n{}", value())
}

/// The convention's README, the one place the slot is named.
fn readme() -> String {
    let p = repo("templates/tools/README.md");
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

// ─────────────────────────────────────────── the tools hive with one answering tool

fn write_json(root: &std::path::Path, rel: &str, v: &Value) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
    std::fs::write(p, serde_json::to_string_pretty(v).expect("json")).expect("write");
}

/// Copy the shipped template cell by cell (only `config.json` travels), as
/// `gh286_one_call_reaches_exactly_one_tool` does.
fn copy_cells(src: &std::path::Path, dst: &std::path::Path) {
    std::fs::create_dir_all(dst).expect("mkdir");
    for entry in std::fs::read_dir(src).expect("read_dir") {
        let entry = entry.expect("entry");
        let from = entry.path();
        if from.is_dir() {
            copy_cells(&from, &dst.join(entry.file_name()));
        } else if entry.file_name() == "config.json" {
            std::fs::copy(&from, dst.join("config.json")).expect("copy");
        }
    }
}

const SURFACE: &str = r#"
import sys, json
doc = json.load(sys.stdin)
hop = ((doc["envelope"].get("header") or {}).get("hop") or {})
sys.stdout.write(json.dumps({
    "header": {"route": "call",
               "tool_name": str(hop.get("tool_name") or ""),
               "tool_call_id": str(hop.get("tool_call_id") or "")},
    "messages": doc["body"].get("messages", [])}))
"#;

fn code_cell(script: &str, emits: Value, purpose: &str) -> Value {
    json!({
        "cell": {"type": "code"},
        "params": {"runner": "python3", "script_inline": script, "external_timeout_ms": 10000},
        "contract": {"version": "1.0.0", "settings": {}, "emits": emits,
                     "consumes": {"body": {"messages": {"type": "array", "required": true}}},
                     "capabilities": ["shell:exec"]},
        "description": {"purpose": purpose, "use_when": "Test fixture only.",
                        "not_in_scope": "Not a template."}
    })
}

/// The tool of the test hive: it stands at `weather/` and stamps the operation
/// the shipped exit edge takes, and answers with the text AND the value.
fn tool_script() -> String {
    format!(
        r#"
import sys, json
doc = json.load(sys.stdin)
hop = ((doc["envelope"].get("header") or {{}}).get("hop") or {{}})
cid = str(hop.get("tool_call_id") or "")
value = json.loads({value:?})
sys.stdout.write(json.dumps({{
    "header": {{"route": "served", "operation": "weather", "tool_call_id": cid}},
    "messages": [{{"origin": "tool", "type": "tool_result", "id": cid,
                  "text": {text:?}}}],
    "values": {{cid: value}}}}))
"#,
        value = value().to_string(),
        text = text(),
    )
}

/// The contract of the tool: a body with the turn and the slot `values`.
fn tool_emits() -> Value {
    json!({
        "body": {"messages": {"type": "array", "required": true},
                 "values": {"type": "object", "required": false}},
        "hop": {"route": {"type": "string", "values": ["served"], "required": true},
                "operation": {"type": "string", "values": ["weather"], "required": true},
                "tool_call_id": {"type": "string", "required": false}}})
}

fn build_tree(root: &std::path::Path) {
    write_json(
        root,
        "main/config.json",
        &json!({"cell": {"type": "hive"}, "params": {"graph": {"edges": [
            {"from": "./surface", "to": "./tools",
             "condition": "has(hop.route) && hop.route == 'call'",
             "modifier": {"set_hop": {"route": "'tool_call'"}}},
            {"from": "./tools", "to": "/sink",
             "condition": "has(hop.route) && hop.route == 'tool_result'"}
        ]}}}),
    );
    write_json(
        root,
        "main/surface/config.json",
        &code_cell(
            SURFACE,
            json!({
        "body": {"messages": {"type": "array", "required": true}},
        "hop": {"route": {"type": "string", "values": ["call"], "required": true},
                "tool_name": {"type": "string", "required": false},
                "tool_call_id": {"type": "string", "required": false}}}),
            "Test stand-in for the caller that hands the tools hive one call.",
        ),
    );
    copy_cells(&repo("templates/tools"), &root.join("main/tools"));
    assert!(
        root.join("main/tools/weather/config.json").exists(),
        "no weather occupant"
    );
    // Occupants that need a provider, a network or a filesystem stand in as
    // `code` doubles, as in gh286; only `weather` is called below.
    for entry in std::fs::read_dir(root.join("main/tools")).expect("read_dir") {
        let dir = entry.expect("entry").path();
        let cfg = dir.join("config.json");
        if !cfg.exists() {
            continue;
        }
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&cfg).expect("read"))
            .expect("config json");
        let ty = v["cell"]["type"].as_str().unwrap_or_default();
        if ty != "code" && ty != "hive" {
            let rel = format!(
                "main/tools/{}/config.json",
                dir.file_name().expect("name").to_string_lossy()
            );
            write_json(
                root,
                &rel,
                &code_cell(
                    &tool_script(),
                    tool_emits(),
                    "Test double for an occupant this pin never calls.",
                ),
            );
        }
    }
    write_json(
        root,
        "main/tools/weather/config.json",
        &code_cell(
            &tool_script(),
            tool_emits(),
            "Test tool that answers with a text and a value.",
        ),
    );
}

async fn served_answer() -> Message {
    let td = tempfile::tempdir().expect("tempdir");
    build_tree(td.path());
    let factories = || -> Vec<(String, Arc<dyn CellFactory>)> {
        vec![(
            "code".to_string(),
            Arc::new(CodeCellFactory) as Arc<dyn CellFactory>,
        )]
    };
    let h = ColonyHandle::new_with_factories_at(&td, factories());
    let (tx, mut rx) = mpsc::channel::<Message>(16);
    h.spawn(Path::new("/sink"), move || CaptureCell::new(tx.clone()))
        .await;
    let mut registry = CellFactoryRegistry::new();
    for (name, f) in factories() {
        registry.insert(name, f);
    }
    bootstrap_from_filesystem(td.path(), &registry, &h.runtime())
        .await
        .expect("bootstrap_from_filesystem");
    let mut hop = serde_json::Map::new();
    hop.insert("tool_name".into(), json!("weather"));
    hop.insert("tool_call_id".into(), json!(CALL));
    h.send(
        MessageBuilder::new(Path::new("/surface"))
            .body(Body::Inline(json!({"messages": [
                {"origin": "assistant", "type": "tool_call", "id": CALL, "text": "{}"}]})))
            .hop(hop)
            .ttl(200)
            .build(),
    )
    .await;
    tokio::time::timeout(meclaw_testing::deadline::HANG, rx.recv())
        .await
        .ok()
        .flatten()
        .expect("the tool's answer never left the hive")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_tool_result_may_carry_a_value_beside_its_text() {
    // The convention is written down where the hive's contract is.
    let doc = readme();
    assert!(
        doc.contains("## A value beside the text"),
        "the convention has no section"
    );
    assert!(doc.contains("`values`"), "the convention names no slot");

    let m = served_answer().await;
    let Body::Inline(body) = &m.body else {
        panic!("inline expected")
    };
    assert_eq!(
        m.headers.hop.get("route"),
        Some(&json!("tool_result")),
        "{:?}",
        m.headers.hop
    );
    let msgs = body["messages"].as_array().expect("messages");
    assert_eq!(msgs.len(), 1, "{body}");
    assert_eq!(
        msgs[0]["text"],
        json!(text()),
        "the text is the text of before: {body}"
    );
    assert_eq!(
        body["values"],
        json!({CALL: value()}),
        "the value beside it: {body}"
    );
    // The value is the object at the end of the text, not a second schema.
    let tail = text()
        .rsplit("\n\n")
        .next()
        .map(str::to_string)
        .expect("tail");
    assert_eq!(
        serde_json::from_str::<Value>(&tail).expect("tail json"),
        body["values"][CALL]
    );
}

// ─────────────────────────────────────────────── the classic round, collector + intake

fn result_turn() -> Value {
    json!({"origin": "tool", "type": "tool_result", "id": CALL, "text": text()})
}

/// The parked `tool` row of an `in_tool` arrival that carries the value.
fn parked() -> Value {
    let mut doc = lane(
        "in_tool",
        json!({}),
        json!({"turn_id": TURN, "iter": "0"}),
        json!([result_turn()]),
    );
    doc["values"] = json!({CALL: value()});
    let out = assemble(&[], doc);
    assert_eq!(out.len(), 1, "{out:?}");
    let row = calls_of(&out[0])
        .into_iter()
        .map(|(_, a)| a)
        .find(|a| a["table"] == "round" && a["row"]["role"] == "tool")
        .unwrap_or_else(|| panic!("no parked tool row: {out:?}"));
    serde_json::from_str(row["row"]["turn"].as_str().expect("turn text")).expect("turn json")
}

/// The curate of the iteration whose tool row is `tool_row` (as in
/// `fu2_p2_a_failed_tool_result_keeps_its_code`).
fn curate_of(tool_row: &Value) -> Value {
    let window = json!({"turns": [{"role": "user", "turn_id": TURN, "text": "what is open?"}]});
    let call = json!([{"origin": "assistant", "type": "tool_call", "id": CALL,
                       "text": "{\"name\":\"orga_find\",\"arguments\":\"{}\"}"}]);
    let rows = json!([
        {"turn_id": TURN, "iter": 0, "role": "leg-window", "turn": window.to_string(),
         "fired": 1, "recorded_at": "2026-11-26T10:00:00.000000Z"},
        {"turn_id": TURN, "iter": 0, "role": "assistant", "turn": call.to_string(),
         "fired": 0, "recorded_at": "2026-11-26T10:00:00.000000Z"},
        {"turn_id": TURN, "iter": 0, "role": "tool", "turn": tool_row.to_string(),
         "fired": 0, "recorded_at": "2026-11-26T10:00:01.000000Z"}
    ]);
    let back = assemble(
        &[],
        bundle_reply("round-check", TURN, &[("c-round-check-read", rows)]),
    );
    on_route(&back, "curate").clone()
}

/// The stash `./intake` parks for the curate (step A, `a-put`).
fn intake_stash(curate: &Value) -> Value {
    let mut hop = curate["header"].clone();
    hop["route"] = json!("in_curate");
    let mut doc = curate.clone();
    doc["header"] = json!({"context": {"session_id": SESSION, "turn_id": TURN, "iter": "0"},
                           "hop": hop});
    let (out, err) = run_cell("templates/curator/intake/config.json", &[], doc);
    let put = out
        .iter()
        .flat_map(calls_of)
        .find(|(id, _)| id == "a-put")
        .unwrap_or_else(|| panic!("intake parked nothing: {out:?} {err}"))
        .1;
    serde_json::from_str(put["row"]["value"].as_str().expect("stash text")).expect("stash json")
}

#[test]
fn a_classic_round_reads_the_text_as_before() {
    // The collector parks the result turn as it came: the text byte for byte.
    let row = parked();
    assert_eq!(row, result_turn(), "parked as it came: {row}");

    // The curate's turn -- what a classic model reads -- is the text of before
    // and carries no value, on the turn or beside it.
    let c = curate_of(&row);
    let wire = c["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .find(|m| m["type"] == "tool_result" && m["id"] == CALL)
        .cloned()
        .unwrap_or_else(|| panic!("no result in the curate: {c}"));
    assert_eq!(wire, result_turn(), "{wire}");
    assert!(c.get("values").is_none(), "{c}");

    // `./intake` files the same turn, the text unchanged.
    let stash = intake_stash(&c);
    let filed = stash["messages"]
        .as_array()
        .expect("stash messages")
        .iter()
        .find(|m| m["type"] == "tool_result" && m["id"] == CALL)
        .cloned()
        .unwrap_or_else(|| panic!("intake filed no result: {stash}"));
    assert_eq!(filed["text"], json!(text()), "{filed}");
    assert!(stash.get("values").is_none(), "{stash}");
}
