//! GH #1672 (R-78-5, R-W3-2, step 1) -- a `code` call is
//! one feed of the REPL the window builder holds.
//!
//! WHY this file exists: a code target writes its tool calls as one Python
//! script (GH #1671). The dispatcher hands that `code` call to `./policy`
//! (`in_code_call`, GH #1670), whose script carries the REPL core of GH #1668
//! verbatim as a marked section; the call becomes a feed in the REPL session
//! of its conversation session, and the model gets ONE `tool_result`: the
//! value and what the script printed, up to the read budget, and the rows of
//! the name table that changed (the system part is frozen inside a turn,
//! GH #1298, so a name the script left is said in the result). What a script
//! computes on its way stays in the session; only what it returns or prints
//! enters the window, and a value over the budget stays whole in `_`.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;
use meclaw_core::serde_json::{Value, json};

/// The marks of the REPL section in `./policy` (GH #1668's block).
const BLOCK_HEAD: &str = "# ---- repl block (GH #1668) ";
const BLOCK_END: &str = "# ---- end repl block ";

/// A curator whose `./policy` has a REPL directory (the first write path of
/// its sandbox, as a colony gives it).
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

/// One `code` call of session `s1` as the dispatcher hands it over; returns
/// the payload of the one `tool_result` that answers it, with its hop.
fn code(h: &mut Hive, id: &str, source: &str, hop_extra: Value) -> (Value, Msg) {
    let before = h.routed("tool_result").len();
    let mut hop = json!({"tool_call_id": id, "tool_name": "code"});
    merge_into(&mut hop, &hop_extra);
    h.lane(
        "in_code_call",
        json!({"session_id": "s1", "turn_id": "t1", "iter": "1", "channel": "test",
               "audience_set": ROUND_E}),
        hop,
        json!({"messages": [{"origin": "assistant", "type": "tool_call", "id": id,
                             "text": json!({"source": source}).to_string()}]}),
    );
    let results = h.routed("tool_result");
    assert_eq!(
        results.len(),
        before + 1,
        "one tool_result for {id}: {results:#?}"
    );
    let msg = results[before].clone();
    assert_eq!(
        msg.hop.get("tool_call_id"),
        Some(&json!(id)),
        "{:?}",
        msg.hop
    );
    assert_eq!(
        msg.hop.get("tool_name"),
        Some(&json!("code")),
        "{:?}",
        msg.hop
    );
    let text = msg.messages()[0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let payload: Value = meclaw_core::serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("the result is one JSON object ({e}): {text}"));
    (payload, msg)
}

fn strings(v: &Value) -> Vec<String> {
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
fn the_block_in_the_policy_is_the_probes_block() {
    if !shipped() {
        return;
    }
    let script = script_of("policy");
    let probe = std::fs::read_to_string(repo(
        "crates/meclaw-cells/tests/fixtures/repl_probe/repl_block.py",
    ))
    .expect("the probe's block");
    assert_eq!(
        script.matches(BLOCK_HEAD).count(),
        1,
        "one marked REPL section in ./policy"
    );
    let at = script.find(BLOCK_HEAD).unwrap();
    let end = at
        + script[at..]
            .find(BLOCK_END)
            .expect("the section ends with its mark");
    let close = end
        + script[end..]
            .find('\n')
            .map_or(script.len() - end, |n| n + 1);
    assert!(
        script[at..close] == probe[..],
        "the section of ./policy differs from tests/fixtures/repl_probe/repl_block.py \
         ({} against {} bytes): the probe's block goes in verbatim, marker to marker",
        close - at,
        probe.len()
    );
    assert!(
        probe.starts_with(BLOCK_HEAD)
            && probe
                .trim_end()
                .lines()
                .last()
                .unwrap_or("")
                .starts_with(BLOCK_END),
        "the probe's block is marked at both ends"
    );
}

#[test]
fn a_result_names_the_variables_it_left() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = hive_with_repl(dir.path());
    let (first, msg) = code(
        &mut h,
        "c1",
        "x = 3\ndef f(a, b=2):\n    return a + b\nprint('hi')\nf(x)",
        json!({}),
    );
    assert_eq!(msg.hop.get("error_code"), Some(&json!("")), "{first:#}");
    assert_eq!(
        first["value"], "5",
        "the value of the last expression: {first:#}"
    );
    assert_eq!(
        first["output"], "hi\n",
        "what the script printed: {first:#}"
    );
    assert_eq!(
        strings(&first["names"]),
        vec![
            "f(a, b=2): function".to_string(),
            "x: int, 1 chars".to_string()
        ],
        "the result names what the script bound, a function by its signature: {first:#}"
    );
    // The next feed of the same session sees the names; the result lists
    // only what moved, a name set to None as released.
    let (second, _) = code(&mut h, "c2", "y = f(x, 10)\nx = None\ny", json!({}));
    assert_eq!(
        second["value"], "13",
        "the names outlived their feed: {second:#}"
    );
    assert_eq!(
        strings(&second["names"]),
        vec!["y: int, 2 chars".to_string()],
        "{second:#}"
    );
    assert_eq!(
        strings(&second["released"]),
        vec!["x".to_string()],
        "{second:#}"
    );
}

#[test]
fn an_intermediate_result_never_enters_the_window() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = hive_with_repl(dir.path());
    let marker = "INTERMEDIATE-7f3a";
    // A script that computes on its way and returns a small value: only the
    // value leaves, the intermediate stays in the session.
    let (small, _) = code(
        &mut h,
        "c1",
        &format!("rows = ['{marker}' + str(i) for i in range(200)]\nlen(rows)"),
        json!({}),
    );
    assert_eq!(small["value"], "200", "{small:#}");
    let everything: String = h
        .out
        .iter()
        .map(|m| format!("{:?}{:?}", m.hop, m.body))
        .collect();
    assert!(
        !everything.contains(marker),
        "an intermediate value left the curator: {everything}"
    );
    // A value over the read budget (a tenth of the window the call names)
    // is cut, and the whole of it stays in `_` for the next script.
    let (big, _) = code(&mut h, "c2", "'ab' * 5000", json!({"input_soft": 1000}));
    let value = big["value"].as_str().unwrap_or_default();
    assert!(
        value.len() < 1000 && value.contains("stays in `_`"),
        "cut at the budget: {big:#}"
    );
    assert!(
        big["kept"]
            .as_str()
            .unwrap_or_default()
            .contains("10000 chars"),
        "{big:#}"
    );
    let (len, _) = code(&mut h, "c3", "len(_)", json!({}));
    assert_eq!(
        len["value"], "10000",
        "the whole value stayed in `_`: {len:#}"
    );
    // With an inner result (step 2): what a tool answered a script stays
    // in the session unless the script returns or prints it -- not in the
    // `code` call's answer, not in any message of the curator, not in the
    // window of the next round.
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let marker = "INNER-INTERMEDIATE-9d2b";
    let out = code_in(
        &mut h,
        "t1",
        "c1",
        "rows = web_search('tide').split(';')\nlen(rows)",
    );
    let call = inner_of(&out, "c1", "web_search");
    let words = format!("{marker} 06:12;{marker} 18:40;{marker} 07:01");
    let back = inner_answer(&mut h, "t1", &call, &words, "");
    let (payload, _) = answer_of(&back, "c1");
    assert_eq!(payload["value"], "3", "{payload:#}");
    let everything: String = h
        .out
        .iter()
        .map(|m| format!("{:?}{:?}", m.hop, m.body))
        .collect();
    assert!(
        !everything.contains(marker),
        "an inner result left the curator: {everything}"
    );
    let next = window(&mut h, "t2", 0);
    let sent = meclaw_core::serde_json::to_string(&next.body["messages"]).expect("json");
    assert!(
        !sent.contains(marker),
        "an inner result entered the window: {sent}"
    );
    // GH #1674: the one place the system part shows what a name
    // holds is the leaf `variables` -- one line of preview of a bound name, never
    // the value whole; no other leaf carries it.
    for (path, text) in system_leaves(&next.body["system"]) {
        if path != "variables" {
            assert!(!text.contains(marker), "an inner result in {path}: {text}");
            continue;
        }
        let lines: Vec<&str> = text.lines().filter(|l| l.contains(marker)).collect();
        assert!(
            lines.len() == 1 && lines[0].starts_with("- rows: list, ") && lines[0].len() < 120,
            "only the preview line of the bound name: {text}"
        );
    }
}

/// The orchestrator's addition (GH #1673): the inner calls
/// and results of a script stand raw on the wall as kinds of their own,
/// `inner_call` and `inner_result`. They are the script's, not the model's:
/// no window, rebuild or judge of `./policy` reads them as messages.
#[test]
fn an_inner_row_on_the_wall_never_enters_the_window() {
    if !shipped() {
        return;
    }
    let mut h = Hive::new();
    h.curate(
        "s1",
        "t-0",
        0,
        json!([user("When is high tide?")]),
        Value::Null,
    );
    let at = chrono::Utc::now();
    let words = "INNER-RESULT-5c1e high tide at 06:12";
    h.row(
        at + chrono::Duration::milliseconds(1),
        "s1",
        "t-0",
        "inner_call",
        &json!({"origin": "assistant", "type": "tool_call", "id": "code-1:0.1",
                "text": "{\"query\":\"tide\"}"}),
        0,
    );
    h.row(
        at + chrono::Duration::milliseconds(2),
        "s1",
        "t-0",
        "inner_result",
        &json!({"origin": "tool", "type": "tool_result", "id": "code-1:0.1", "text": words}),
        0,
    );
    let call = h.curate(
        "s1",
        "t-1",
        0,
        json!([user("And the day after?")]),
        Value::Null,
    );
    let sent = meclaw_core::serde_json::to_string(&call.body).expect("json");
    assert!(
        sent.contains("When is high tide?"),
        "the wall reaches the window: {sent}"
    );
    assert!(
        !sent.contains("code-1:0.1"),
        "no inner call in the window: {sent}"
    );
    assert!(
        !sent.contains(words),
        "no inner result in the window: {sent}"
    );
}

// ---- Step 2: inner calls, going on, the queue, the error shapes -------------

const ASSEMBLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../templates/collector/assemble/config.json"
);

/// The code target of these tests: its catalogue row names the code form.
const CODER: &str = "coder";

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

/// The whole menu as the collector writes it (menu-merge phase): two tools
/// of the tools hive and the wall's own search.
fn whole_menu() -> Value {
    let menu = vec![
        decl("history_search", "Search the wall.", &["query"]),
        decl("weather", "The weather at a place.", &["place", "when"]),
        decl("web_search", "Search the web.", &["query"]),
    ];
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

/// A curator with a REPL directory whose target `coder` writes code, and
/// one window of round `turn` built for it: the round's sheet.
fn code_round(dir: &std::path::Path, turn: &str) -> Hive {
    code_round_sheet(dir, turn).0
}

/// [`code_round`] and the sheet its window carried (the system part goes
/// whole on the first call only).
fn code_round_sheet(dir: &std::path::Path, turn: &str) -> (Hive, String) {
    let mut h = hive_with_repl(dir);
    h.name_main_target();
    h.lane(
        "in_catalog",
        json!({}),
        json!({"package_of": "/comp/coder"}),
        json!({"messages": [], "package": {"model": "test/coder", "tool_form": "code"},
               "window_profile": {}, "system_order": []}),
    );
    let call = window(&mut h, turn, 0);
    let sheet = meclaw_core::serde_json::to_string(&call.body).unwrap_or_default();
    assert!(
        sheet.contains("code.functions") && sheet.contains("web_search("),
        "the round's sheet: {sheet}"
    );
    (h, sheet)
}

/// One window of the round for `coder`; returns the call that left.
fn window(h: &mut Hive, turn: &str, iter: u32) -> Msg {
    let before = h.routed(CODER).len();
    let hop = json!({"session_id": "s1", "turn_id": turn, "iter": iter.to_string(),
                     "phase": "", "target": CODER});
    let ctx = json!({"session_id": "s1", "turn_id": turn, "iter": iter.to_string(),
                     "channel": "test", "audience_set": ROUND_E});
    h.lane(
        "in_curate",
        ctx,
        hop,
        json!({"messages": [user("when is high tide at Harwich")],
               "system": {"tools": whole_menu()}}),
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

/// A `code` call of round `turn` that may wait: the messages it sent out
/// of the curator (inner calls and answers), in order.
fn code_in(h: &mut Hive, turn: &str, id: &str, source: &str) -> Vec<Msg> {
    let before = h.out.len();
    h.lane(
        "in_code_call",
        json!({"session_id": "s1", "turn_id": turn, "iter": "1", "channel": "test",
               "audience_set": ROUND_E}),
        json!({"tool_call_id": id, "tool_name": "code"}),
        json!({"messages": [{"origin": "assistant", "type": "tool_call", "id": id,
                             "text": json!({"source": source}).to_string()}]}),
    );
    h.out[before..].to_vec()
}

/// The answer of an inner call as it comes back to the curator
/// (`in_code_result`, the mark in the context, GH #1670).
fn inner_answer(h: &mut Hive, turn: &str, call: &Msg, text: &str, error: &str) -> Vec<Msg> {
    let before = h.out.len();
    let mark = call.hop["code_mark"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let id = call.hop["tool_call_id"].clone();
    h.lane(
        "in_code_result",
        json!({"session_id": "s1", "turn_id": turn, "iter": "1", "channel": "test",
               "audience_set": ROUND_E, "code_mark": mark}),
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

/// The payload of the one `tool_result` among `msgs`, for call `id`.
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

/// The one inner call among `msgs`, checked against its form (GH #1670).
fn inner_of(msgs: &[Msg], code_id: &str, name: &str) -> Msg {
    let calls = of_route(msgs, "tool");
    assert_eq!(calls.len(), 1, "one inner call: {msgs:#?}");
    let c = calls[0].clone();
    assert_eq!(c.hop["tool_name"], name, "{:?}", c.hop);
    assert_eq!(
        c.hop["code_mark"], code_id,
        "the mark is the code call's id: {:?}",
        c.hop
    );
    let id = c.hop["tool_call_id"].as_str().unwrap_or_default();
    assert!(
        id.starts_with(&format!("{code_id}:")),
        "an id of its own: {id}"
    );
    c
}

#[test]
fn a_script_calls_two_tools_and_answers_once() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let src = "a = web_search('tide Harwich')\nw = weather('Harwich', when='Sunday')\n\
               h = history_search(query='tide')\nprint(type(h).__name__)\na.upper() + ' / ' + w";
    let first = code_in(&mut h, "t1", "c1", src);
    assert!(
        of_route(&first, "tool_result").is_empty(),
        "no answer while it waits: {first:#?}"
    );
    let search = inner_of(&first, "c1", "web_search");
    let args: Value =
        meclaw_core::serde_json::from_str(search.messages()[0]["text"].as_str().unwrap_or(""))
            .unwrap();
    assert_eq!(
        args,
        json!({"query": "tide Harwich"}),
        "by position, by the declared order"
    );
    let second = inner_answer(&mut h, "t1", &search, "high tide 06:12", "");
    assert!(of_route(&second, "tool_result").is_empty(), "{second:#?}");
    let weather = inner_of(&second, "c1", "weather");
    let args: Value =
        meclaw_core::serde_json::from_str(weather.messages()[0]["text"].as_str().unwrap_or(""))
            .unwrap();
    assert_eq!(
        args,
        json!({"place": "Harwich", "when": "Sunday"}),
        "by position and by name"
    );
    // The third call is the wall's own search: it goes to ./history inside the
    // curator and comes back there, so nothing leaves for it.
    let last = inner_answer(&mut h, "t1", &weather, "sunny", "");
    assert!(
        of_route(&last, "tool").is_empty(),
        "history_search stays inside: {last:#?}"
    );
    let (payload, code) = answer_of(&last, "c1");
    assert_eq!(code, "", "{payload:#}");
    assert_eq!(payload["value"], "HIGH TIDE 06:12 / sunny", "{payload:#}");
    assert_eq!(
        payload["output"], "dict\n",
        "the wall's answer is its JSON value: {payload:#}"
    );
    let all = h.routed("tool_result");
    assert_eq!(all.len(), 1, "two tools and the wall, one answer: {all:#?}");
}

#[test]
fn the_window_builder_is_free_while_a_script_waits() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let out = code_in(&mut h, "t1", "c1", "r = web_search('tide')\nlen(r)");
    let search = inner_of(&out, "c1", "web_search");
    // The script waits; the next window of the round is built all the same.
    window(&mut h, "t1", 1);
    let back = inner_answer(&mut h, "t1", &search, "four", "");
    let (payload, _) = answer_of(&back, "c1");
    assert_eq!(
        payload["value"], "4",
        "the script went on where it waited: {payload:#}"
    );
}

#[test]
fn a_script_error_is_a_result_with_its_line() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let (payload, code) = answer_of(&code_in(&mut h, "t1", "c1", "x = 1\ny = x / 0\ny"), "c1");
    assert_eq!(code, "code_failed", "{payload:#}");
    assert_eq!(payload["kind"], "ZeroDivisionError", "{payload:#}");
    assert_eq!(payload["line"], 2, "the line it failed at: {payload:#}");
    // A failed inner call is an exception in the script: caught, the script goes on ...
    let src =
        "try:\n    r = web_search('q')\nexcept RuntimeError as e:\n    r = 'caught: ' + str(e)\nr";
    let out = code_in(&mut h, "t1", "c2", src);
    let call = inner_of(&out, "c2", "web_search");
    let (payload, code) = answer_of(
        &inner_answer(&mut h, "t1", &call, "no network", "tool_failed"),
        "c2",
    );
    assert_eq!(code, "", "{payload:#}");
    let value = payload["value"].as_str().unwrap_or_default();
    assert!(
        value.starts_with("caught: ")
            && value.contains("tool_failed")
            && value.contains("no network"),
        "{payload:#}"
    );
    // ... not caught, it is the script's error at the line of the call.
    let out = code_in(&mut h, "t1", "c3", "n = 1\nr = web_search('q')\nr");
    let call = inner_of(&out, "c3", "web_search");
    let (payload, code) = answer_of(
        &inner_answer(&mut h, "t1", &call, "no network", "tool_failed"),
        "c3",
    );
    assert_eq!(code, "code_failed", "{payload:#}");
    assert_eq!(payload["kind"], "RuntimeError", "{payload:#}");
    assert_eq!(payload["line"], 2, "{payload:#}");
    // A name that is no function of the round never leaves: NameError, line 1.
    let (payload, code) = answer_of(&code_in(&mut h, "t1", "c4", "bash('ls')"), "c4");
    assert_eq!(
        (code.as_str(), &payload["kind"]),
        ("code_failed", &json!("NameError")),
        "{payload:#}"
    );
    assert_eq!(payload["line"], 1, "{payload:#}");
}

#[test]
fn unsupported_python_is_said_in_one_sentence() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let (payload, code) = answer_of(
        &code_in(&mut h, "t1", "c1", "def g():\n    yield 1\nlist(g())"),
        "c1",
    );
    assert_eq!(code, "code_failed", "{payload:#}");
    assert_eq!(payload["kind"], "unsupported", "{payload:#}");
    let detail = payload["detail"].as_str().unwrap_or_default();
    assert!(detail.contains("yield"), "what is missing: {detail}");
    assert!(
        detail.ends_with('.') && detail.trim_end_matches('.').matches(". ").count() == 0,
        "one sentence: {detail}"
    );
    // D78 § 3 counts the scripts that fail at the subset or the time budget:
    // each leaves its mark in the log.
    let (payload, _) = answer_of(&code_in(&mut h, "t1", "c2", "while True:\n    pass"), "c2");
    assert_eq!(payload["kind"], "time_cap", "{payload:#}");
    let marks: Vec<&String> = h
        .stderr
        .iter()
        .filter(|l| l.contains("repl_limit"))
        .collect();
    assert_eq!(marks.len(), 2, "{:?}", h.stderr);
    assert!(
        marks[0].contains("unsupported") && marks[1].contains("time_cap"),
        "{marks:?}"
    );
}

#[test]
fn a_round_that_ends_ends_its_waiting_script() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let src = "try:\n    r = web_search('tide')\nexcept RuntimeError as e:\n    r = 'ended: ' + str(e)\nr";
    let out = code_in(&mut h, "t1", "c1", src);
    let late = inner_of(&out, "c1", "web_search");
    // The next round: its first script runs at once, after the waiting one ended
    // with an exception -- the name it bound says so.
    window(&mut h, "t2", 0);
    let (payload, code) = answer_of(&code_in(&mut h, "t2", "c2", "r"), "c2");
    assert_eq!(code, "", "{payload:#}");
    let value = payload["value"].as_str().unwrap_or_default();
    assert!(
        value.starts_with("ended: ") && value.contains("round ended"),
        "{payload:#}"
    );
    // The answer that comes too late goes nowhere, and the ended call got none.
    let after = inner_answer(&mut h, "t1", &late, "high tide 06:12", "");
    assert!(after.is_empty(), "{after:#?}");
    let c1: Vec<Msg> = h
        .routed("tool_result")
        .into_iter()
        .filter(|m| m.hop.get("tool_call_id") == Some(&json!("c1")))
        .collect();
    assert!(c1.is_empty(), "{c1:#?}");
}

#[test]
fn two_code_calls_of_one_answer_run_one_after_the_other() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let out = code_in(&mut h, "t1", "c1", "a = web_search('one')\na");
    let first = inner_of(&out, "c1", "web_search");
    let queued = code_in(&mut h, "t1", "c2", "b = a + ' two'\nb");
    assert!(
        queued.is_empty(),
        "the second waits behind the first: {queued:#?}"
    );
    let back = inner_answer(&mut h, "t1", &first, "one", "");
    let results = of_route(&back, "tool_result");
    let ids: Vec<&Value> = results.iter().map(|m| &m.hop["tool_call_id"]).collect();
    assert_eq!(
        ids,
        vec![&json!("c1"), &json!("c2")],
        "in their order: {back:#?}"
    );
    let text = results[1].messages()[0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(
        text.contains("one two"),
        "the second saw what the first bound: {text}"
    );
}

// ---- Step 3: the sandbox, the caps, a kill in the middle, the window rows ------

/// The sandbox of ./policy that lets it write `dir`, as a set renders it.
fn repl_box(dir: &str) -> Value {
    json!({"trust": "restricted", "network": "deny",
           "filesystem": {"runtime": true, "write": [dir]}})
}

fn registry() -> meclaw_colony::CellFactoryRegistry {
    let mut r = meclaw_colony::CellFactoryRegistry::new();
    r.insert(
        "code".to_string(),
        std::sync::Arc::new(meclaw_cells::code::CodeCellFactory)
            as std::sync::Arc<dyn meclaw_colony::CellFactory>,
    );
    r
}

/// The sandbox ./policy is planned with in a colony whose .env is `env`.
fn planned_sandbox(env: &str) -> Value {
    let td = tempfile::TempDir::new().expect("tempdir");
    let main = td.path().join("main");
    std::fs::create_dir_all(main.join("policy")).expect("dirs");
    std::fs::write(
        main.join("config.json"),
        r#"{"cell":{"type":"hive"},"params":{"graph":{"edges":[]}}}"#,
    )
    .expect("hive");
    std::fs::write(
        main.join("policy/config.json"),
        cell_config("policy").to_string(),
    )
    .expect("policy");
    std::fs::write(td.path().join(".env"), env).expect("env");
    let plan = meclaw_colony::plan_bootstrap(td.path(), &registry(), &Default::default())
        .unwrap_or_else(|e| panic!("the colony boots ({env:?}): {e:?}"));
    let cell = plan
        .cells
        .iter()
        .find(|c| c.path.as_str() == "/policy")
        .expect("./policy is planned");
    cell.params["sandbox"].clone()
}

#[test]
fn without_a_write_path_code_is_refused_and_the_cell_boots() {
    if !shipped() {
        return;
    }
    let params = cell_config("policy")["params"].clone();
    let shipped_box = params["sandbox"].clone();
    assert_eq!(
        shipped_box,
        json!({"trust": "restricted", "network": "deny", "filesystem": {"runtime": true}}),
        "./policy's own sandbox: no network, the runtime read, no write path"
    );
    assert_eq!(
        params["repl_dir"],
        json!(""),
        "the REPL directory is a param, shipped empty (R6, GH #136)"
    );
    let planned = planned_sandbox("");
    assert_eq!(
        planned, shipped_box,
        "the colony boots without any variable: {planned}"
    );
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().to_string_lossy().to_string();
    for mut h in [
        Hive::new(),
        // A directory the sandbox does not let the cell write.
        Hive::with(&[("policy", "repl_dir", json!(path))]),
        // A path the sandbox grants that is no directory.
        Hive::with(&[
            ("policy", "repl_dir", json!("/dev/null")),
            ("policy", "sandbox", repl_box("/dev/null")),
        ]),
    ] {
        let (payload, msg) = code(&mut h, "c1", "1 + 1", json!({}));
        assert_eq!(msg.hop["error_code"], "no_repl_dir", "{payload:#}");
        assert!(
            payload["detail"]
                .as_str()
                .unwrap_or_default()
                .contains("no REPL directory"),
            "the reason: {payload:#}"
        );
        let call = h.curate(
            "s1",
            "t-2",
            0,
            json!([user("When is high tide?")]),
            Value::Null,
        );
        let sent = meclaw_core::serde_json::to_string(&call.body).expect("json");
        assert!(
            sent.contains("When is high tide?"),
            "the cell runs on: {sent}"
        );
    }
}

/// The shipped templates, as a set's door reads them.
fn shipped_registry() -> meclaw_colony::templates::TemplatesRegistry {
    use meclaw_colony::templates::{TemplateEntry, TemplatesRegistry, scan_templates_dir};
    let scanned = scan_templates_dir(&repo("templates")).unwrap_or_default();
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
fn a_set_override_of_the_repl_dir_is_taken() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().to_string_lossy().to_string();
    let over = json!({"repl_dir": path, "sandbox": repl_box(&path)});
    // The door of a set: both keys are params of ./policy.
    let parsed = meclaw_colony::mutation::subtree::parse_subtree(
        &repo("templates/curator"),
        &shipped_registry(),
    )
    .expect("the shipped curator parses");
    let node = parsed
        .cells
        .into_iter()
        .find(|c| c.rel_path == "policy")
        .expect("curator has a policy cell");
    if let Err(why) = meclaw_colony::mutation::subtree::check_override_params(
        &node,
        Some("policy"),
        "curator",
        &over,
    ) {
        panic!("a set's {over} on curator/policy must pass the door: {why:?}");
    }
    // And the cell takes it: the script runs in the set's directory.
    let mut h = Hive::with(&[
        ("policy", "repl_dir", over["repl_dir"].clone()),
        ("policy", "sandbox", over["sandbox"].clone()),
    ]);
    let (payload, msg) = code(&mut h, "c1", "1 + 1", json!({}));
    assert_eq!(
        msg.hop
            .get("error_code")
            .and_then(Value::as_str)
            .unwrap_or(""),
        "",
        "{payload:#}"
    );
    assert_eq!(payload["value"], "2", "{payload:#}");
    let files = std::fs::read_dir(dir.path())
        .map(|d| d.count())
        .unwrap_or(0);
    assert!(files > 0, "the session lives in the set's directory");
}

/// Two tools, the policy's child killed while the script waits on each
/// when `kill`; the answer.
fn two_tools(kill: bool) -> (Value, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let src = "a = web_search('tide')\nw = weather('Harwich')\nn = 7\na + ' / ' + w";
    let first = code_in(&mut h, "t1", "c1", src);
    let search = inner_of(&first, "c1", "web_search");
    if kill {
        h.restart("policy");
    }
    let second = inner_answer(&mut h, "t1", &search, "high tide 06:12", "");
    let weather = inner_of(&second, "c1", "weather");
    if kill {
        h.restart("policy");
    }
    let last = inner_answer(&mut h, "t1", &weather, "sunny", "");
    answer_of(&last, "c1")
}

#[test]
fn a_kill_in_the_middle_of_a_script_changes_no_answer() {
    if !shipped() {
        return;
    }
    let calm = two_tools(false);
    assert_eq!(calm.0["value"], "high tide 06:12 / sunny", "{:#}", calm.0);
    let killed = two_tools(true);
    assert_eq!(killed, calm, "the same answer with the child killed twice");
}

#[test]
fn the_script_reads_the_rounds_window_rows_without_a_message() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut h, sheet) = code_round_sheet(dir.path(), "t1");
    assert!(
        sheet.contains("window_rows("),
        "the function stands on the sheet beside the tools: {sheet}"
    );
    let out = code_in(
        &mut h,
        "t1",
        "c1",
        "rows = window_rows()\n' | '.join(r['text'] for r in rows if r['origin'] == 'user')",
    );
    assert!(
        of_route(&out, "tool").is_empty(),
        "no message for the window: {out:#?}"
    );
    let (payload, code) = answer_of(&out, "c1");
    assert_eq!(code, "", "{payload:#}");
    assert!(
        payload["value"]
            .as_str()
            .unwrap_or_default()
            .contains("when is high tide at Harwich"),
        "the rows the window of the round was built from: {payload:#}"
    );
    // A new child in the middle of the turn holds no window of the round,
    // and the function says so.
    h.restart("policy");
    let out = code_in(&mut h, "t1", "c2", "window_rows()");
    let (payload, code) = answer_of(&out, "c2");
    assert_eq!(code, "code_failed", "{payload:#}");
    assert_eq!(payload["kind"], "RuntimeError", "{payload:#}");
    assert!(
        payload["detail"]
            .as_str()
            .unwrap_or_default()
            .contains("not held"),
        "{payload:#}"
    );
}

#[test]
fn the_window_rows_are_those_the_round_may_see() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let at = chrono::Utc::now() - chrono::Duration::minutes(5);
    h.row_under(
        Some("[\"member:x\"]"),
        at,
        "s1",
        "t-0",
        "user",
        &user("FOREIGN-ROUND-7a2 a word for another round"),
        1,
    );
    h.row(
        at + chrono::Duration::milliseconds(1),
        "s1",
        "t-0",
        "user",
        &user("OWN-ROUND-3b1 a word of this round"),
        1,
    );
    window(&mut h, "t1", 1);
    let out = code_in(
        &mut h,
        "t1",
        "c1",
        "' | '.join(str(r['text']) for r in window_rows())",
    );
    let (payload, code) = answer_of(&out, "c1");
    assert_eq!(code, "", "{payload:#}");
    let seen = payload["value"].as_str().unwrap_or_default();
    assert!(seen.contains("OWN-ROUND-3b1"), "{payload:#}");
    assert!(
        !seen.contains("FOREIGN-ROUND-7a2"),
        "a row of another audience never reaches the script: {payload:#}"
    );
}

#[test]
fn a_set_override_of_the_repl_caps_is_taken() {
    if !shipped() {
        return;
    }
    let shipped_caps = cell_config("policy")["params"]["repl_caps"].clone();
    assert_eq!(
        shipped_caps,
        json!({"max_memory": 16777216, "max_turn_secs": 2.0, "max_calls": 64,
               "max_output_bytes": 65536, "workers": 4, "stale_secs": 600.0,
               "max_script_secs": 30.0}),
        "the caps of the probe (GH #1667 Q8, Q9; GH #1668) and the budget of one \
         script over its messages (review A I2, fix round 1 of the stack)"
    );
    let timeout = cell_config("policy")["params"]["external_timeout_ms"]
        .as_f64()
        .unwrap_or(0.0);
    assert!(
        shipped_caps["max_turn_secs"].as_f64().unwrap_or(f64::MAX) * 1000.0 * 4.0 <= timeout,
        "a piece of a script stays far below the kill of ./policy ({timeout} ms)"
    );
    let dir = tempfile::tempdir().expect("tempdir");
    let mut caps = shipped_caps.clone();
    caps["max_output_bytes"] = json!(8);
    let mut h = Hive::with(&[
        (
            "policy",
            "sandbox",
            json!({"trust": "restricted", "network": "deny",
                   "filesystem": {"runtime": true, "write": [dir.path().to_string_lossy()]}}),
        ),
        ("policy", "repl_dir", json!(dir.path().to_string_lossy())),
        ("policy", "repl_caps", caps),
    ]);
    let (payload, msg) = code(&mut h, "c1", "print('x' * 64)\n1", json!({}));
    assert_eq!(msg.hop["error_code"], "code_failed", "{payload:#}");
    assert_eq!(
        payload["kind"], "output_cap",
        "the set's cap holds: {payload:#}"
    );
}

/// The bytes one script of [`a_script_over_the_memory_cap_is_a_result_not_a_crash`]
/// binds, and how many scripts it feeds at most: the 16 MiB of `repl_caps` hold
/// about 23 such names before the dump at a feed's end runs out of the worker's
/// memory (GH #1673, step 2: at 256 KiB a script `./policy` died there).
const BIG: usize = 256 * 1024;
const BIG_MAX: usize = 40;

#[test]
fn a_script_over_the_memory_cap_is_a_result_not_a_crash() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let mut over = None;
    for i in 0..BIG_MAX {
        let id = format!("m{i:02}");
        let out = code_in(
            &mut h,
            "t1",
            &id,
            &format!("v{i:02} = 'x' * {BIG}\nlen(v{i:02})"),
        );
        let (payload, code) = answer_of(&out, &id);
        if !code.is_empty() {
            over = Some((i, payload, code));
            break;
        }
    }
    let (i, payload, code) = over.expect("the memory cap holds within the scripts fed");
    assert!(i > 0, "the first script fits: {payload:#}");
    assert_eq!(code, "code_failed", "{payload:#}");
    assert_eq!(
        payload["kind"], "memory_cap",
        "the cap is named: {payload:#}"
    );
    assert!(
        !h.stderr.iter().any(|l| l.contains("Traceback")),
        "./policy did not die: {:?}",
        h.stderr
    );
    // The cell lives and the session stands on the end of its last script.
    let (payload, code) = answer_of(&code_in(&mut h, "t1", "after", "len(v00)"), "after");
    assert_eq!(code, "", "{payload:#}");
    assert_eq!(payload["value"], BIG.to_string(), "{payload:#}");
}

/// GH #1704 (w3 finding B16): a tool that hands a value beside its text
/// (the body slot `values` of GH #1669, keyed by the id of the
/// `tool_result` turn) gives the script that value as an object -- not the
/// text, which for the `orga_*` tools is prose with a JSON block at its end
/// and arrived as a `str` (`TypeError: string indices must be integers`).
/// A result without a key still gives its text.
#[test]
fn gh1704_a_tool_value_reaches_the_script_as_an_object() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path(), "t1");
    let out = code_in(
        &mut h,
        "t1",
        "c1",
        "r = web_search('watering can')\ntype(r).__name__ + ' ' + r['items'][0]['title']",
    );
    let call = inner_of(&out, "c1", "web_search");
    let value = json!({"ok": true, "more": false,
                       "items": [{"key": "T-1", "title": "Fetch the watering can"}]});
    let text =
        format!("1 item: \"Fetch the watering can\"\nbookkeeping, not for the person:\n\n{value}");
    let id = call.hop["tool_call_id"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let back = inner_answer_with(&mut h, "t1", &call, &text, json!({ id: value }));
    let (payload, code) = answer_of(&back, "c1");
    assert_eq!(code, "", "{payload:#}");
    assert_eq!(
        payload["value"], "dict Fetch the watering can",
        "the script got the tool's value as an object: {payload:#}"
    );
    // Without a key the script gets the text, as before.
    let out = code_in(
        &mut h,
        "t1",
        "c2",
        "s = web_search('tide')\ntype(s).__name__",
    );
    let call = inner_of(&out, "c2", "web_search");
    let back = inner_answer(&mut h, "t1", &call, &text, "");
    let (payload, _) = answer_of(&back, "c2");
    assert_eq!(payload["value"], "str", "no key, the text: {payload:#}");
}

/// [`inner_answer`] with the body slot `values` beside the text (GH #1669).
fn inner_answer_with(h: &mut Hive, turn: &str, call: &Msg, text: &str, values: Value) -> Vec<Msg> {
    let before = h.out.len();
    let mark = call.hop["code_mark"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let id = call.hop["tool_call_id"].clone();
    h.lane(
        "in_code_result",
        json!({"session_id": "s1", "turn_id": turn, "iter": "1", "channel": "test",
               "audience_set": ROUND_E, "code_mark": mark}),
        json!({"tool_call_id": id, "tool_name": call.hop["tool_name"], "error_code": ""}),
        json!({"messages": [{"origin": "tool", "type": "tool_result", "id": id,
                             "text": text}],
               "values": values}),
    );
    h.out[before..].to_vec()
}
