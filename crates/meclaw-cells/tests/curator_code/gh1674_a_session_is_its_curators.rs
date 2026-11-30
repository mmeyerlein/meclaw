//! Fix round 1 of bundle repl (review A C1, I5, I7; review B C1) -- a REPL
//! session belongs to its curator, its conversation session and its audience,
//! and the sheet of a code target is that target's.
//!
//! WHY this file exists: the REPL directory is one per colony, and every
//! curator's `./policy` named its files after a fixed name and the session
//! id alone. talky and cogny, which serve the same conversation session,
//! shared one dump, one key and one file of open calls: cogny's script read
//! what talky's had bound, and the last writer won. A session is now the
//! curator's own (named after the cell's own address), one per conversation
//! session and audience -- a name a round of one audience bound is not there
//! in a round of another -- and the functions a script may call are the
//! sheet of the target whose call it is, not the sheet of the target whose
//! window was built last.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;
use meclaw_core::serde_json::{Value, json};

const ASSEMBLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../templates/collector/assemble/config.json"
);

/// The two code targets of these tests.
const CODER: &str = "coder";
const READER: &str = "reader";
/// A second audience beside `ROUND_E`.
const ROUND_F: &str = "[\"member:f\"]";

fn decl(name: &str) -> Value {
    json!({"type": "function", "function": {"name": name, "description": format!("The {name} tool."),
           "parameters": {"type": "object",
                          "properties": {"query": {"type": "string", "description": "the query"}},
                          "required": ["query"]}}})
}

/// The whole menu of `names` as the collector writes it (menu-merge phase).
fn menu(names: &[&str]) -> Value {
    let menu: Vec<Value> = names.iter().map(|n| decl(n)).collect();
    let rows = json!([{"answerer": "tools",
                       "tools": meclaw_core::serde_json::to_string(&menu).unwrap(),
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

/// A curator at `root` (its cells under that address) with the REPL
/// directory `dir` and the code targets `targets`.
fn curator(dir: &std::path::Path, root: &str, targets: &[&str]) -> Hive {
    let mut h = Hive::with(&[
        (
            "policy",
            "sandbox",
            json!({"trust": "restricted", "network": "deny",
               "filesystem": {"runtime": true, "write": [dir.to_string_lossy()]}}),
        ),
        ("policy", "repl_dir", json!(dir.to_string_lossy())),
    ]);
    h.root = root.to_string();
    h.name_main_target();
    for t in targets {
        h.lane(
            "in_catalog",
            json!({}),
            json!({"package_of": format!("/comp/{t}")}),
            json!({"messages": [], "package": {"model": format!("test/{t}"), "tool_form": "code"},
                   "window_profile": {}, "system_order": []}),
        );
    }
    h
}

/// One window of round `turn` (audience `round`) for `target` with the
/// tools `tools`; returns the call that left.
fn window(h: &mut Hive, target: &str, turn: &str, round: &str, tools: &[&str]) -> Msg {
    let before = h.routed(target).len();
    let hop = json!({"session_id": "s1", "turn_id": turn, "iter": "0",
                     "phase": "", "target": target});
    let ctx = json!({"session_id": "s1", "turn_id": turn, "iter": "0",
                     "channel": "test", "audience_set": round});
    h.lane(
        "in_curate",
        ctx,
        hop,
        json!({"messages": [user("when is high tide at Harwich")],
               "system": {"tools": menu(tools)}}),
    );
    let calls = h.routed(target);
    assert_eq!(
        calls.len(),
        before + 1,
        "one window for {target}: {:?} {:?}",
        h.out,
        h.stderr
    );
    calls[before].clone()
}

/// A `code` call of `target` in round `turn` (audience `round`), as the
/// dispatcher hands it on: the target rides the context
/// (`curator_target`, set at the model call). The messages it sent.
fn code_in(
    h: &mut Hive,
    target: &str,
    turn: &str,
    round: &str,
    id: &str,
    source: &str,
) -> Vec<Msg> {
    let before = h.out.len();
    h.lane(
        "in_code_call",
        json!({"session_id": "s1", "turn_id": turn, "iter": "1", "channel": "test",
               "audience_set": round, "curator_target": target}),
        json!({"tool_call_id": id, "tool_name": "code"}),
        json!({"messages": [{"origin": "assistant", "type": "tool_call", "id": id,
                             "text": json!({"source": source}).to_string()}]}),
    );
    h.out[before..].to_vec()
}

/// The one answer of a `code` call: `(error_code, payload)`.
fn answer(out: &[Msg]) -> (String, Value) {
    let results: Vec<&Msg> = out.iter().filter(|m| m.route() == "tool_result").collect();
    assert_eq!(results.len(), 1, "one answer: {out:#?}");
    let code = results[0]
        .hop
        .get("error_code")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let text = results[0].body["messages"][0]["text"]
        .as_str()
        .unwrap_or("{}")
        .to_string();
    (
        code,
        meclaw_core::serde_json::from_str(&text).unwrap_or(Value::Null),
    )
}

/// The text of the leaf `variables` of a call.
fn leaf(call: &Msg) -> String {
    system_leaves(&call.body["system"])
        .into_iter()
        .find(|(p, _)| p == "variables")
        .map(|(_, t)| t)
        .unwrap_or_default()
}

#[test]
fn talky_and_cogny_never_share_a_session() {
    if !shipped() {
        return;
    }
    // One REPL directory for the colony, one conversation session, two
    // curators (talky's and cogny's), each a code target.
    let dir = tempfile::tempdir().expect("tempdir");
    let mut talky = curator(dir.path(), "/main/talky", &[CODER]);
    let mut cogny = curator(dir.path(), "/main/cogny", &[CODER]);
    window(&mut talky, CODER, "t1", ROUND_E, &["web_search"]);
    window(&mut cogny, CODER, "t1", ROUND_E, &["web_search"]);
    let (code, p) = answer(&code_in(
        &mut talky,
        CODER,
        "t1",
        ROUND_E,
        "c1",
        "secret = 'talky only'\nsecret",
    ));
    assert_eq!(code, "", "talky's script runs: {p}");
    // cogny's script does not see what talky's bound ...
    let (code, p) = answer(&code_in(&mut cogny, CODER, "t1", ROUND_E, "c2", "secret"));
    assert_eq!(code, "code_failed", "cogny read talky's name: {p}");
    assert_eq!(p["kind"], "NameError", "{p}");
    // ... nor does its leaf name it ...
    let text = leaf(&window(&mut cogny, CODER, "t2", ROUND_E, &["web_search"]));
    assert!(
        !text.contains("secret"),
        "cogny's leaf names talky's name: {text}"
    );
    // ... and cogny's writes leave talky's session as it was: a new child
    // of talky's policy loads it from talky's own file.
    talky.restart("policy");
    let (code, p) = answer(&code_in(&mut talky, CODER, "t1", ROUND_E, "c3", "secret"));
    assert_eq!(code, "", "talky's session after cogny wrote: {p}");
    assert_eq!(p["value"], "talky only", "{p}");
}

#[test]
fn a_name_bound_for_one_audience_is_not_there_for_another() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = curator(dir.path(), "/main/talky", &[CODER]);
    window(&mut h, CODER, "t1", ROUND_E, &["web_search"]);
    let (code, p) = answer(&code_in(&mut h, CODER, "t1", ROUND_E, "c1", "x = 3\nx"));
    assert_eq!(code, "", "{p}");
    // A round of another audience in the same session: no such name, and
    // its leaf does not show it.
    let other = window(&mut h, CODER, "t2", ROUND_F, &["web_search"]);
    assert!(!leaf(&other).contains("- x:"), "{}", leaf(&other));
    let (code, p) = answer(&code_in(&mut h, CODER, "t2", ROUND_F, "c2", "x"));
    assert_eq!(
        code, "code_failed",
        "the name reached another audience: {p}"
    );
    assert_eq!(p["kind"], "NameError", "{p}");
    // The audience that bound it still has it.
    let own = window(&mut h, CODER, "t3", ROUND_E, &["web_search"]);
    assert!(leaf(&own).contains("- x: int"), "{}", leaf(&own));
    let (code, p) = answer(&code_in(&mut h, CODER, "t3", ROUND_E, "c3", "x"));
    assert_eq!(code, "", "{p}");
    assert_eq!(p["value"], "3", "{p}");
}

/// Delta N2 (fix round 1 of the stack): the end of a round ends the waiting
/// scripts of every audience of the conversation session, also after a new
/// child -- a late inner result of the round before finds no script, though
/// the next round has another audience (before: only the REPL session of the
/// new round's audience was ended).
#[test]
fn a_round_end_ends_the_scripts_of_every_audience() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = curator(dir.path(), "/main/talky", &[CODER]);
    window(&mut h, CODER, "t1", ROUND_E, &["web_search"]);
    let out = code_in(
        &mut h,
        CODER,
        "t1",
        ROUND_E,
        "c1",
        "r = web_search('tide')\nw = web_search('again')\nr + w",
    );
    let late = out
        .iter()
        .find(|m| m.route() == "tool")
        .expect("the inner call")
        .clone();
    h.restart("policy");
    window(&mut h, CODER, "t2", ROUND_F, &["web_search"]);
    assert!(
        h.stderr
            .iter()
            .any(|l| l.contains("code call c1 ended with its round")),
        "the window of t2 (another audience) ended the script of t1: {:?}",
        h.stderr
    );
    let before = h.out.len();
    h.lane(
        "in_code_result",
        json!({"session_id": "s1", "turn_id": "t1", "iter": "1", "channel": "test",
               "audience_set": ROUND_E, "code_mark": late.hop["code_mark"]}),
        json!({"tool_call_id": late.hop["tool_call_id"], "tool_name": "web_search",
               "error_code": ""}),
        json!({"messages": [{"origin": "tool", "type": "tool_result",
                             "id": late.hop["tool_call_id"], "text": "\"06:12\""}]}),
    );
    let after = &h.out[before..];
    assert!(
        !after
            .iter()
            .any(|m| m.route() == "tool" || m.route() == "tool_result"),
        "the late result ran the ended script on: {after:#?}"
    );
}

/// Delta N3 (fix round 1 of the stack): a round that declares no audience
/// keys the REPL session its wall rows name (`[]` or `["*"]`), so the plan
/// reads that session's table for them, not an empty one.
#[test]
fn a_round_without_an_audience_keys_the_session_its_rows_name() {
    if !shipped() {
        return;
    }
    let probe = "[globals().update(ctx={'session_id': 's1'}, hop={}), \
                 [code_key_here(), code_key('s1', '[]'), code_key('s1', '[\"*\"]')]][1]";
    let (got, err) = policy_scope(json!({}), probe, Value::Null);
    assert!(!err.contains("Traceback"), "{err}");
    let keys = got.as_array().cloned().unwrap_or_default();
    assert_eq!(keys.len(), 3, "{got}");
    assert!(
        keys.iter().all(|k| k == &keys[0]),
        "one session for a round without an audience and its rows: {got}"
    );
}

#[test]
fn the_sheet_is_per_target() {
    if !shipped() {
        return;
    }
    // Two code targets of one curator in one round, each with its own tools;
    // the window of the second is built after the first's.
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = curator(dir.path(), "/main/talky", &[CODER, READER]);
    window(&mut h, CODER, "t1", ROUND_E, &["web_search"]);
    window(&mut h, READER, "t1", ROUND_E, &["file_read"]);
    // The coder's script calls the coder's tool: it leaves as an inner call.
    let out = code_in(
        &mut h,
        CODER,
        "t1",
        ROUND_E,
        "c1",
        "r = web_search('tide')\nr",
    );
    assert!(
        out.iter()
            .any(|m| m.route() == "tool" && m.hop.get("tool_name") == Some(&json!("web_search"))),
        "the coder's tool is not on the coder's sheet: {out:#?}"
    );
    // Its answer comes back; the script ends (the next one runs after it).
    let inner = out
        .iter()
        .find(|m| m.route() == "tool")
        .expect("the inner call")
        .clone();
    h.lane(
        "in_code_result",
        json!({"session_id": "s1", "turn_id": "t1", "iter": "1", "channel": "test",
               "audience_set": ROUND_E, "code_mark": inner.hop["code_mark"]}),
        json!({"tool_call_id": inner.hop["tool_call_id"], "tool_name": "web_search",
               "error_code": ""}),
        json!({"messages": [{"origin": "tool", "type": "tool_result",
                             "id": inner.hop["tool_call_id"], "text": "\"06:12\""}]}),
    );
    // The reader's script has the reader's sheet, not the coder's.
    let out = code_in(
        &mut h,
        READER,
        "t1",
        ROUND_E,
        "c2",
        "r = file_read('notes')\nr",
    );
    let inner = out.iter().find(|m| m.route() == "tool").cloned();
    assert!(
        out.iter()
            .any(|m| m.route() == "tool" && m.hop.get("tool_name") == Some(&json!("file_read"))),
        "the reader's tool is not on the reader's sheet: {out:#?}"
    );
    let inner = inner.expect("the inner call");
    h.lane(
        "in_code_result",
        json!({"session_id": "s1", "turn_id": "t1", "iter": "1", "channel": "test",
               "audience_set": ROUND_E, "code_mark": inner.hop["code_mark"]}),
        json!({"tool_call_id": inner.hop["tool_call_id"], "tool_name": "file_read",
               "error_code": ""}),
        json!({"messages": [{"origin": "tool", "type": "tool_result",
                             "id": inner.hop["tool_call_id"], "text": "\"notes\""}]}),
    );
    let (code, p) = answer(&code_in(
        &mut h,
        READER,
        "t1",
        ROUND_E,
        "c3",
        "web_search('tide')",
    ));
    assert_eq!(
        code, "code_failed",
        "the reader called the coder's tool: {p}"
    );
    assert_eq!(p["kind"], "NameError", "{p}");
}
