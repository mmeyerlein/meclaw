//! GH #1672 (fix round 1, review A I1, I2, I6) -- a round and
//! a message keep their bounds.
//!
//! WHY this file exists: the review of the bundle repl found three holes in
//! `./policy`. (I1) The end of a round was only seen at the next `code` call of
//! the session: an inner result that came back after the next round's window
//! was built went on the script of the ended round, which called on. (I2) The
//! compute of ONE message had no cap -- every answer the cell gives itself
//! (`help`, `window_rows`) is another piece of up to `max_turn_secs`, and
//! `./policy` is killed after 10 s without an answer; a message keeps the
//! steps of a piece of a rebuild, the script goes on in the next message of
//! the cell to itself, and `time_cap` is the budget of the whole script. (I6) The question to the
//! lead named the folded families off a seam nobody writes since the fold is
//! the policy's (GH #1671).

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;
use meclaw_core::serde_json::{Value, json};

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

#[test]
fn the_window_of_the_next_round_ends_the_waiting_script() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let src = "r = web_search('tide')\nw = weather('Harwich')\nr + w";
    let out = code_in(&mut h, "t1", "c1", src);
    let late = inner_of(&out, "c1", "web_search");
    // The next round's window is built: the script of round t1 ends there.
    window_with(&mut h, "t2", 0, vec![]);
    assert!(
        h.stderr
            .iter()
            .any(|l| l.contains("code call c1 ended with its round")),
        "the window of t2 ended the script of t1: {:?}",
        h.stderr
    );
    // Its late inner result goes on no script: nothing leaves after it.
    let after = inner_answer(&mut h, "t1", &late, "high tide 06:12", "");
    assert!(
        of_route(&after, "tool").is_empty(),
        "no inner call after the round ended: {after:#?}"
    );
    assert!(
        of_route(&after, "tool_result").is_empty(),
        "no answer of the ended call in a later round: {after:#?}"
    );
}

/// Review A I2, rest (fix round 1 of the stack): the compute of ONE message
/// stays bounded -- a message takes at most the steps of a piece of a
/// rebuild -- but a script whose cheap steps (`help`, `window_rows`) need
/// more goes on in a message of `./policy` to itself (`code_more`), as often
/// as its whole budget allows. Five `help` calls: two continuations.
#[test]
fn a_script_with_many_cheap_steps_continues_in_the_next_message() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let src = "a = help('web_search')\nb = help('weather')\nc = help('web_search')\n\
               d = help('weather')\ne = help('web_search')\nlen(a + b + c + d + e) > 0";
    let (payload, code) = answer_of(&code_in(&mut h, "t1", "c1", src), "c1");
    assert_eq!(code, "", "the script ran to its end: {payload:#}");
    assert_eq!(payload["value"], "True", "{payload:#}");
    let goes_on: Vec<&String> = h
        .stderr
        .iter()
        .filter(|l| l.contains("code call c1 goes on in the next message"))
        .collect();
    assert_eq!(goes_on.len(), 2, "two continuations: {:?}", h.stderr);
}

/// Review A I2 (fix round 1 of the stack, rewritten from
/// `a_message_over_its_compute_budget_answers_with_the_cap`): the cap
/// `time_cap` is the budget of one SCRIPT (`repl_caps.max_script_secs`, the
/// steps of all its messages together), no longer the one of a message.
#[test]
fn a_script_over_its_compute_budget_answers_with_the_cap() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    // Twenty answers of the cell itself: twenty-one steps, over the budget of
    // one script (the shipped 30 s of steps of at most 2 s: fifteen).
    let src = (0..20)
        .map(|i| format!("v{i} = help('web_search')"))
        .chain(std::iter::once("1".to_string()))
        .collect::<Vec<_>>()
        .join("\n");
    let (payload, code) = answer_of(&code_in(&mut h, "t1", "c1", &src), "c1");
    assert_eq!(code, "code_failed", "{payload:#}");
    assert_eq!(payload["kind"], "time_cap", "the cap is named: {payload:#}");
    assert!(
        payload["detail"]
            .as_str()
            .unwrap_or_default()
            .contains("budget of one script"),
        "{payload:#}"
    );
    assert!(
        h.stderr
            .iter()
            .any(|l| l.contains("code call c1 goes on in the next message")),
        "it went on before the cap: {:?}",
        h.stderr
    );
    assert!(
        h.stderr.iter().any(|l| l.contains("repl_limit time_cap")),
        "the mark D78 counts: {:?}",
        h.stderr
    );
    // The cell lives, the session stands on its last end: `v0` was never bound.
    let (payload, code) = answer_of(
        &code_in(
            &mut h,
            "t1",
            "c2",
            "try:\n    v0\n    x = 'bound'\nexcept NameError:\n    x = 'free'\nx",
        ),
        "c2",
    );
    assert_eq!(code, "", "{payload:#}");
    assert_eq!(payload["value"], "free", "{payload:#}");
}

/// Delta N1 (fix round 1 of the stack): a script whose round ended and that
/// catches the exception and calls on is ended all the same -- it is not run
/// on, and the next `code` call of the session gets its answer (before: the
/// continuation `code_more` of the ended script was dropped, the script
/// waited in the REPL and the next feed queued behind it without an answer).
#[test]
fn a_script_that_catches_its_rounds_end_still_ends() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let src = "got = []\nfor i in range(40):\n    try:\n        got.append(web_search('tide'))\n    \
               except RuntimeError:\n        got.append('ended')\nlen(got)";
    let out = code_in(&mut h, "t1", "c1", src);
    inner_of(&out, "c1", "web_search");
    // The next round's call: the script of t1 ends before it runs.
    let next = code_in(&mut h, "t2", "c2", "1 + 1");
    assert!(
        !of_route(&next, "tool_result").is_empty(),
        "the call of t2 got no answer: {:?}",
        h.stderr
    );
    let (payload, code) = answer_of(&next, "c2");
    assert_eq!(code, "", "the call of t2 ran: {payload:#}");
    assert_eq!(payload["value"], "2", "{payload:#}");
    assert!(
        of_route(&next, "tool").is_empty() && of_route(&next, "code_more").is_empty(),
        "the ended script ran on: {next:#?}"
    );
    assert!(
        h.stderr
            .iter()
            .any(|l| l.contains("code call c1 ended with its round")),
        "the script of t1 ended: {:?}",
        h.stderr
    );
}

/// The question to the lead goes out before this call's menu is read, and
/// inside the curator hive (no message of the harness's `out` carries it): the
/// pin reads it off `lead_ask` with the families the session's last form
/// folded held as the form leaves them.
#[test]
fn the_lead_is_asked_with_the_families_the_policy_folded() {
    if !shipped() {
        return;
    }
    let probe = "[globals().update(ctx={}, hop={}, FORM_LAST={'s1': ['web']}), \
                 lead_ask({'session': 's1', 'turn': 't2', 'iter': '0', 'hop': {}}, 'cc-1', set(), \
                 '', '')['ask']['tools_folded']][1]";
    let (got, err) = policy_scope(json!({"fold_tools": "1"}), probe, Value::Null);
    assert!(!err.contains("Traceback"), "{err}");
    assert_eq!(got, json!(["web"]), "the families the policy folded: {got}");
}
