//! GH #1673 (GH #1672, fix round 1, review A I3, I4) -- the rebuild
//! takes the way the script took live, and the plan reads a session once.
//!
//! WHY this file exists: the wall is the source a REPL session is rebuilt
//! from. The review of the bundle repl found three ways the rebuild left the
//! live run: (a) an inner result that failed stood on the wall as a plain
//! element and came back as a value (live: an exception); (b) the answer of
//! `window_rows()` stood nowhere, so the rebuilt script raised; (c) a script
//! its round ended has no answer on the wall and was skipped, though its
//! names lived. And (I3) the plan read the session's file once per row.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;
use meclaw_core::serde_json::{self as sj, Value, json};

/// The code target of these tests: its catalogue row names the code form.
const CODER: &str = "coder";

const ASSEMBLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../templates/collector/assemble/config.json"
);

fn decl(name: &str, description: &str, props: &[&str]) -> Value {
    let mut p = meclaw_core::serde_json::Map::new();
    for k in props {
        p.insert(
            (*k).to_string(),
            json!({"type": "string", "description": format!("the {k}")}),
        );
    }
    json!({"type": "function", "function": {"name": name, "description": description,
           "parameters": {"type": "object", "properties": p, "required": [props[0]]}}})
}

/// The menu as the collector writes it (menu-merge phase) out of `menu`.
fn menu_of(menu: Vec<Value>) -> Value {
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

fn whole_menu() -> Value {
    menu_of(vec![
        decl("history_search", "Search the wall.", &["query"]),
        decl("weather", "The weather at a place.", &["place", "when"]),
        decl("web_search", "Search the web.", &["query"]),
    ])
}

fn hive_with_repl(dir: &std::path::Path) -> Hive {
    Hive::with(&[
        (
            "policy",
            "sandbox",
            json!({"trust": "restricted", "network": "deny",
               "filesystem": {"runtime": true, "write": [dir.to_string_lossy()]}}),
        ),
        ("policy", "repl_dir", json!(dir.to_string_lossy())),
    ])
}

fn round_ctx(turn: &str) -> Value {
    json!({"session_id": "s1", "turn_id": turn, "iter": "1", "channel": "test",
           "audience_set": ROUND_E})
}

/// One window of round `turn` for `coder`, `messages` after the person's words.
fn window_with(h: &mut Hive, turn: &str, iter: u32, messages: Vec<Value>) -> Msg {
    let before = h.routed(CODER).len();
    let hop = json!({"session_id": "s1", "turn_id": turn, "iter": iter.to_string(),
                     "phase": "", "target": CODER});
    let mut ctx = round_ctx(turn);
    ctx["iter"] = json!(iter.to_string());
    let mut all = vec![user("when is high tide at Harwich")];
    all.extend(messages);
    h.lane(
        "in_curate",
        ctx,
        hop,
        json!({"messages": all, "system": {"tools": whole_menu()}}),
    );
    let calls = h.routed(CODER);
    assert_eq!(
        calls.len(),
        before + 1,
        "one window for {CODER}: {:?} {:?}",
        h.out,
        h.stderr
    );
    calls[before].clone()
}

/// A curator with a REPL directory whose target `coder` writes code, one
/// window of round `turn` built.
fn code_round(dir: &std::path::Path, turn: &str) -> Hive {
    let mut h = hive_with_repl(dir);
    h.name_main_target();
    h.lane(
        "in_catalog",
        json!({}),
        json!({"package_of": "/comp/coder"}),
        json!({"messages": [], "package": {"model": "test/coder", "tool_form": "code"},
               "window_profile": {}, "system_order": []}),
    );
    window_with(&mut h, turn, 0, vec![]);
    h
}

/// A `code` call of round `turn`: the messages it sent out of the curator.
fn code_in(h: &mut Hive, turn: &str, id: &str, source: &str) -> Vec<Msg> {
    let before = h.out.len();
    h.lane(
        "in_code_call",
        round_ctx(turn),
        json!({"tool_call_id": id, "tool_name": "code"}),
        json!({"messages": [{"origin": "assistant", "type": "tool_call", "id": id,
                             "text": json!({"source": source}).to_string()}]}),
    );
    h.out[before..].to_vec()
}

/// The answer of an inner call as it comes back to the curator.
fn inner_answer(h: &mut Hive, turn: &str, call: &Msg, text: &str, error: &str) -> Vec<Msg> {
    let before = h.out.len();
    let mut ctx = round_ctx(turn);
    ctx["code_mark"] = call.hop["code_mark"].clone();
    let id = call.hop["tool_call_id"].clone();
    h.lane(
        "in_code_result",
        ctx,
        json!({"tool_call_id": id, "tool_name": call.hop["tool_name"], "error_code": error}),
        json!({"messages": [{"origin": "tool", "type": "tool_result", "id": id,
                             "text": text}]}),
    );
    h.out[before..].to_vec()
}

fn of_route(msgs: &[Msg], route: &str) -> Vec<Msg> {
    msgs.iter()
        .filter(|m| m.route() == route)
        .cloned()
        .collect()
}

/// The payload and the error code of the one `tool_result` for `id`.
fn answer_of(msgs: &[Msg], id: &str) -> (Value, String) {
    let results = of_route(msgs, "tool_result");
    assert_eq!(results.len(), 1, "one tool_result: {msgs:#?}");
    let msg = &results[0];
    assert_eq!(
        msg.hop.get("tool_call_id"),
        Some(&json!(id)),
        "{:?}",
        msg.hop
    );
    let text = msg.messages()[0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let payload: Value = meclaw_core::serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("the result is one JSON object ({e}): {text}"));
    let code = msg.hop["error_code"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    (payload, code)
}

/// The one inner call among `msgs`, named `name`, of code call `code_id`.
fn inner_of(msgs: &[Msg], code_id: &str, name: &str) -> Msg {
    let calls = of_route(msgs, "tool");
    assert_eq!(calls.len(), 1, "one inner call: {msgs:#?}");
    let c = calls[0].clone();
    assert_eq!(c.hop["tool_name"], name, "{:?}", c.hop);
    assert_eq!(c.hop["code_mark"], code_id, "{:?}", c.hop);
    c
}

/// The `code` pair of `id` as the collector hands it in, on the wall of round
/// `turn` (one more window of it).
fn pair_on_wall(h: &mut Hive, turn: &str, iter: u32, id: &str, src: &str, text: Option<&str>) {
    let call = json!({"name": "code", "arguments": {"source": src}}).to_string();
    let mut msgs =
        vec![json!({"origin": "assistant", "type": "tool_call", "id": id, "text": call})];
    if let Some(t) = text {
        msgs.push(json!({"origin": "tool", "type": "tool_result", "id": id, "text": t}));
    }
    window_with(h, turn, iter, msgs);
}

/// The REPL's files gone and the child with them: only the wall is left.
fn wipe(h: &mut Hive, dir: &std::path::Path) {
    for e in std::fs::read_dir(dir).expect("the dir") {
        std::fs::remove_file(e.expect("an entry").path()).expect("removed");
    }
    h.restart("policy");
}

fn result_text(msgs: &[Msg]) -> String {
    let results = of_route(msgs, "tool_result");
    assert_eq!(results.len(), 1, "one tool_result: {msgs:#?}");
    results[0].messages()[0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

/// The value of `name` after a rebuild in round `turn`, no tool called again.
fn rebuilt_value(h: &mut Hive, turn: &str, name: &str) -> Value {
    let out = code_in(h, turn, "c-after", name);
    assert!(
        of_route(&out, "tool").is_empty(),
        "no tool is called again: {out:#?}"
    );
    let got: Value = sj::from_str(&result_text(&out)).expect("one JSON object");
    assert!(
        h.stderr.iter().any(|l| l.contains("rebuilt from the wall")),
        "the rebuild ran: {:?}",
        h.stderr
    );
    got
}

#[test]
fn a_failed_inner_result_is_rebuilt_as_its_exception() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let src = "try:\n    x = web_search('tide')\nexcept RuntimeError as e:\n    x = 'failed: ' + str(e)\nx";
    let out = code_in(&mut h, "t1", "c1", src);
    let call = inner_of(&out, "c1", "web_search");
    let text = result_text(&inner_answer(
        &mut h,
        "t1",
        &call,
        "backend down",
        "tool_failed",
    ));
    let live: Value = sj::from_str(&text).expect("json");
    let live_value = live["value"].as_str().unwrap_or_default().to_string();
    assert!(live_value.starts_with("failed: "), "{live:#}");
    pair_on_wall(&mut h, "t1", 1, "c1", src, Some(&text));
    wipe(&mut h, dir.path());
    let got = rebuilt_value(&mut h, "t2", "x");
    assert_eq!(
        got["value"],
        json!(live_value),
        "the same way as live: {got:#}"
    );
}

#[test]
fn a_script_that_read_its_window_rows_is_rebuilt_with_them() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let src = "rows = window_rows()\nn = len(rows)\nfirst = rows[0]['text']\nn";
    let text = result_text(&code_in(&mut h, "t1", "c1", src));
    let live: Value = sj::from_str(&text).expect("json");
    assert_eq!(live["error"], Value::Null, "{live:#}");
    pair_on_wall(&mut h, "t1", 1, "c1", src, Some(&text));
    wipe(&mut h, dir.path());
    let got = rebuilt_value(&mut h, "t2", "str(n) + ' ' + str(first)");
    assert_eq!(got["error"], Value::Null, "{got:#}");
    let value = got["value"].as_str().unwrap_or_default();
    assert!(
        value.starts_with(&format!("{} ", live["value"].as_str().unwrap_or_default())),
        "the rows the script got live: {got:#} (live {live:#})"
    );
}

#[test]
fn a_script_its_round_ended_is_rebuilt() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let src = "try:\n    r = web_search('tide')\nexcept RuntimeError as e:\n    r = 'ended: ' + str(e)\nr";
    let out = code_in(&mut h, "t1", "c1", src);
    inner_of(&out, "c1", "web_search");
    // The model's call stands on the wall; its round ends before an answer.
    pair_on_wall(&mut h, "t1", 1, "c1", src, None);
    let (live, code) = answer_of(&code_in(&mut h, "t2", "c2", "r"), "c2");
    assert_eq!(code, "", "{live:#}");
    assert!(
        live["value"]
            .as_str()
            .unwrap_or_default()
            .starts_with("ended: "),
        "{live:#}"
    );
    wipe(&mut h, dir.path());
    let got = rebuilt_value(&mut h, "t3", "r");
    assert_eq!(
        got["value"], live["value"],
        "the ended script's names came back: {got:#}"
    );
}

#[test]
fn the_plan_reads_a_session_once() {
    if !shipped() {
        return;
    }
    // A REPL block that counts its reads; five code rows of one session and
    // two of another: one read of each session, not one per row.
    let probe = "[exec(\"class R:\\n    n = 0\\n    caps = {'max_memory': 1024}\\n    sessions = {}\\n    \
                 def table(self, sid):\\n        R.n += 1\\n        return {'names': []}\\n    \
                 def _read(self, sid):\\n        R.n += 1\\n        return None\\n\", globals()), \
                 globals().update(code_dir=lambda: '/', CODE_REPL=R()), \
                 [code_row_shrinks(r) for r in ARGS], R.n][-1]";
    let rows: Vec<Value> = (0..7)
        .map(|i| json!({"session_id": if i < 5 { "s1" } else { "s2" }, "code": ["y"]}))
        .collect();
    let (got, err) = policy_scope(json!({}), probe, json!(rows));
    assert!(!err.contains("Traceback"), "{err}");
    assert_eq!(
        got,
        json!(4),
        "two reads (table, dump size) per session: {got}"
    );
}
