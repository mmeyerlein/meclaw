//! GH #1673 (R-67-1, R-78-5 reasons 1 to 3), step 2 -- the wall
//! is the source of a REPL session, and a `code` pair shrinks by its own rule.
//!
//! WHY this file exists: the `code` pairs and the inner rows of a session stand
//! raw on the wall (step 1). They are the source a session is rebuilt from when the
//! REPL's own file is gone: every answered script is fed again in wall order and each
//! inner call is answered from its row, so no tool is called again. And a script's
//! values outlive its pair: later code refers to them. So the pair's result shrinks
//! (class `code` of the plan) only when every name it bound lives in the leaf
//! `variables` or was released; the shrunk form names what it bound and called,
//! and `history_read` gives the original back whole.
//!
//! The pins:
//! - a session is rebuilt from the wall (REPL directory wiped, child restarted);
//! - a code pair shrinks only when its names live in the leaf;
//! - a shrunk code pair is read back whole;
//! - a code pair falls under the cover only when its names live in the leaf
//!   (the same rule for the cut as for the shrink);
//! - a long rebuild runs in pieces, each far below the 10 s after which
//!   `./policy` is killed: the pieces are counted, no clock is read.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;
// harness_fold: #[path = "support/curator_profiles.rs"]
#[allow(unused_imports)]
use crate::curator_profiles; // harness_fold: mod curator_profiles;
use curator_hive::*;

use meclaw_core::serde_json::{self as sj, Value, json};

/// The code target of these tests: its catalogue row names the code form.
const CODER: &str = "coder";

const ASSEMBLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../templates/collector/assemble/config.json"
);

/// The script of the first `code` call: it binds `x` from one tool.
const FIRST: &str = "x = web_search('tide Harwich')\nlen(x)";

/// What the tool answered.
const TIDE: &str = "high tide 06:12";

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

fn decl(name: &str, description: &str, props: &[&str]) -> Value {
    let mut p = sj::Map::new();
    for k in props {
        p.insert(
            (*k).to_string(),
            json!({"type": "string", "description": format!("the {k}")}),
        );
    }
    json!({"type": "function", "function": {"name": name, "description": description,
           "parameters": {"type": "object", "properties": p, "required": [props[0]]}}})
}

/// The whole menu as the collector writes it (menu-merge phase).
fn whole_menu() -> Value {
    let menu = vec![
        decl("history_search", "Search the wall.", &["query"]),
        decl("web_search", "Search the web.", &["query"]),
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

fn round_ctx(turn: &str) -> Value {
    json!({"session_id": "s1", "turn_id": turn, "iter": "1", "channel": "test",
           "audience_set": ROUND_E})
}

/// One curate of round `turn` for the code target with `messages` after the
/// person's words -- the round's window is built, its sheet held.
fn curate(h: &mut Hive, turn: &str, iter: u32, messages: Vec<Value>) {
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
    assert_eq!(
        h.routed(CODER).len(),
        before + 1,
        "one window: {:?} {:?}",
        h.out,
        h.stderr
    );
}

/// A curator with a REPL directory whose target `coder` writes code, one window of
/// round t1 built.
fn code_round(dir: &std::path::Path) -> Hive {
    let mut h = hive_with_repl(dir);
    h.name_main_target();
    h.lane(
        "in_catalog",
        json!({}),
        json!({"package_of": "/comp/coder"}),
        json!({"messages": [], "package": {"model": "test/coder", "tool_form": "code"},
               "window_profile": {}, "system_order": []}),
    );
    curate(&mut h, "t1", 0, vec![]);
    h
}

/// A `code` call; the messages it sent out of the curator, in order.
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

fn of_route(msgs: &[Msg], route: &str) -> Vec<Msg> {
    msgs.iter()
        .filter(|m| m.route() == route)
        .cloned()
        .collect()
}

/// The text of the one `tool_result` among `msgs`.
fn result_text(msgs: &[Msg]) -> String {
    let results = of_route(msgs, "tool_result");
    assert_eq!(results.len(), 1, "one tool_result: {msgs:#?}");
    results[0].messages()[0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

/// The first script run to its end: its one inner call answered with TIDE; the
/// text of the answer of `c1`. The pair then stands on the wall as the
/// collector hands it in (the model's call and the result, one curate).
fn first_script(h: &mut Hive) -> String {
    let out = code_in(h, "t1", "c1", FIRST);
    let calls = of_route(&out, "tool");
    assert_eq!(calls.len(), 1, "one inner call: {out:#?}");
    let c = &calls[0];
    let mut ctx = round_ctx("t1");
    ctx["code_mark"] = json!("c1");
    let before = h.out.len();
    h.lane(
        "in_code_result",
        ctx,
        json!({"tool_call_id": c.hop["tool_call_id"], "tool_name": "web_search", "error_code": ""}),
        json!({"messages": [{"origin": "tool", "type": "tool_result",
                             "id": c.hop["tool_call_id"], "text": TIDE}]}),
    );
    let text = result_text(&h.out[before..]);
    let call = json!({"name": "code", "arguments": {"source": FIRST}}).to_string();
    curate(
        h,
        "t1",
        1,
        vec![
            json!({"origin": "assistant", "type": "tool_call", "id": "c1", "text": call}),
            json!({"origin": "tool", "type": "tool_result", "id": "c1", "text": text}),
        ],
    );
    text
}

#[test]
fn a_session_is_rebuilt_from_the_wall() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path());
    let first: Value = sj::from_str(&first_script(&mut h)).expect("one JSON object");
    assert_eq!(first["value"], "15", "{first:#}");
    let kinds = h.rows(
        "SELECT kind FROM wall WHERE session_id = 's1' \
         AND kind IN ('tool_call', 'tool_result', 'inner_call', 'inner_result') ORDER BY seq",
    );
    assert_eq!(
        kinds.len(),
        4,
        "the pair and the inner pair stand on the wall: {kinds:?}"
    );
    // The REPL's files are gone and the child with them: a new host, a wiped
    // directory. Only the wall is left.
    for e in std::fs::read_dir(dir.path()).expect("the dir") {
        std::fs::remove_file(e.expect("an entry").path()).expect("removed");
    }
    h.restart("policy");
    let out = code_in(&mut h, "t2", "c2", "x.upper()");
    assert!(
        of_route(&out, "tool").is_empty(),
        "no tool is called again: {out:#?}"
    );
    let second: Value = sj::from_str(&result_text(&out)).expect("one JSON object");
    assert_eq!(second["error"], Value::Null, "{second:#}");
    assert_eq!(
        second["value"], "HIGH TIDE 06:12",
        "x came back from the wall: {second:#}"
    );
    assert!(
        h.stderr
            .iter()
            .any(|l| l.contains("rebuilt from the wall (1 scripts)")),
        "the rebuild is said: {:?}",
        h.stderr
    );
}

#[test]
fn a_code_pair_shrinks_only_when_its_names_live_in_the_leaf() {
    if !shipped() {
        return;
    }
    let row = |n: &str, size: u64| {
        json!({"name": n, "kind": "str", "size": size,
                                         "preview": "'...'"})
    };
    // Forty names, the leaf cut to 900 bytes: the smallest are not shown.
    let names: Vec<Value> = (0..40).map(|i| row(&format!("n{i:02}"), 100 + i)).collect();
    let probe = "[code_pair_shrinks(b, ARGS['table'], code_vars_text(ARGS['table'], 0, 16 * 1024 * 1024, 900)) \
                 for b in ARGS['bound']] + [GC_CLASSES[-1]]";
    let (got, _) = policy_scope(
        json!({}),
        probe,
        json!({"table": {"names": names},
               "bound": [["n39"], ["n39", "n00"], ["gone"], [], ["n00"]]}),
    );
    assert_eq!(
        got,
        json!([true, false, true, true, false, "code"]),
        "shown or released: it shrinks; one name the leaf does not show: it stays"
    );
}

#[test]
fn a_shrunk_code_pair_is_read_back_whole() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path());
    let text = first_script(&mut h);
    let rows = h.rows(
        "SELECT w.hash FROM wall w JOIN blocks b ON b.hash = w.hash \
         WHERE w.kind = 'tool_result' AND w.session_id = 's1' ORDER BY w.seq",
    );
    let hash = rows
        .last()
        .and_then(|r| r[0].as_str())
        .expect("the result stands on the wall")
        .to_string();
    let wid = hash[..12].to_string();
    let (form, _) = policy_scope(
        json!({}),
        "code_shrunk_form(ARGS['wid'], ARGS['text'])",
        json!({"wid": wid, "text": text}),
    );
    let form = form.as_str().unwrap_or_default().to_string();
    assert!(form.contains("bound x;"), "it names what it bound: {form}");
    assert!(
        form.contains("called web_search"),
        "and what it called: {form}"
    );
    assert!(
        form.contains(&format!("history_read(\"#{wid}\")")),
        "and the way back: {form}"
    );
    h.out.clear();
    h.lane(
        "in_history_call",
        json!({"session_id": "s1", "turn_id": "t3", "iter": "1", "curator_call": "cc-1673",
               "audience_set": ROUND_E}),
        json!({"tool_name": "history_read", "tool_call_id": "call-1673-read"}),
        json!({"messages": [{"origin": "assistant", "type": "tool_call", "id": "call-1673-read",
                             "text": json!({"id": format!("#{wid}")}).to_string()}]}),
    );
    let answer = result_text(&h.out);
    assert!(
        answer.contains(&sj::to_string(&text).unwrap()[1..text.len()]) || answer.contains(&text),
        "history_read gives the original whole: {answer}"
    );
}

/// 2026-10-12T09:00:00Z: the ingest minute every row of the plan probe is written in.
const BASE_S: i64 = 1_791_795_600;

/// Six rounds of two rows, said on 10, 11 and 12 October (`turn_at`); round t1
/// is a `code` pair whose result bound `y`.
fn day_rows() -> Vec<Value> {
    let days = [
        "2026-10-10T12:00:00Z",
        "2026-10-11T12:00:00Z",
        "2026-10-12T08:00:00Z",
    ];
    let mut out = Vec::new();
    for i in 0..6i64 {
        for j in 0..2i64 {
            let at = chrono::DateTime::from_timestamp(BASE_S + 10 * i + j, 0).unwrap();
            let mut r = json!({
                "seq": (BASE_S + 10 * i + j) * 1_000_000, "session_id": "s",
                "turn_id": format!("t{i}"), "iter": 0,
                "kind": if j == 0 { "user" } else { "assistant" },
                "hash": format!("{:064x}", 2 * i + j + 1), "nth": 0, "final": j,
                "at": at.format("%Y-%m-%dT%H:%M:%S.000000Z").to_string(),
                "turn_at": days[(i / 2) as usize],
                "audience_set": ROUND_E, "chars": 100, "type": "text"});
            if i == 1 {
                if j == 0 {
                    r["kind"] = json!("tool_call");
                    r["type"] = json!("tool_call");
                    r["name"] = json!("code");
                } else {
                    r["kind"] = json!("tool_result");
                    r["type"] = json!("tool_result");
                    r["code"] = json!(["y"]);
                }
            }
            out.push(r);
        }
    }
    out
}

/// The cover of the plan over `day_rows` when `y` lives (or was released):
/// `lives` is the verdict of the leaf (`code_row_shrinks`, pinned above by
/// `code_pair_shrinks`).
fn cover_when(lives: bool) -> i64 {
    let probe = "[globals().update(code_row_shrinks=lambda r: ARGS['lives']), \
                 window_plan(ARGS['rows'], [], [], [], {}, ARGS['as_of'], [], [], 0, \
                 '[\"member:e\"]')][1]";
    let (got, err) = policy_scope(
        curator_profiles::set_knobs("talky", json!({"keep_recent": 1, "keep_recent_tokens": 0})),
        probe,
        json!({"rows": day_rows(), "as_of": BASE_S * 1000 + 120_000, "lives": lives}),
    );
    assert!(!err.contains("Traceback"), "{err}");
    got["plan"]["cover"].as_i64().expect("a cover")
}

#[test]
fn a_code_pair_falls_under_the_cover_only_when_its_names_live_in_the_leaf() {
    if !shipped() {
        return;
    }
    let rows = day_rows();
    let seq = |k: usize| rows[k]["seq"].as_i64().unwrap();
    // Its names live: the day rule covers the days before, the code round too.
    let cut = cover_when(true);
    assert!(cut >= seq(7), "t0 to t3 are under the cover: {cut}");
    // `y` lives nowhere else: the round stays above the cover, its pair whole.
    let held = cover_when(false);
    assert!(held < seq(2), "the code round t1 stays raw: {held}");
    assert!(
        held >= seq(1),
        "the round before it is still covered: {held}"
    );
}

/// How many scripts the long rebuild replays, and the bytes each binds:
/// together 1.5 MiB. The worker of a session holds its namespace more than
/// once while it dumps; at 256 KiB a script the 16 MiB memory cap of
/// `repl_caps` stopped the session before the 24th script.
const MANY: usize = 48;
const EACH: usize = 32 * 1024;

#[test]
fn a_long_rebuild_runs_in_pieces() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path());
    let mut pairs = Vec::new();
    for i in 0..MANY {
        let id = format!("m{i:02}");
        let src = format!("v{i:02} = 'x' * {EACH}");
        let text = result_text(&code_in(&mut h, "t1", &id, &src));
        let call = json!({"name": "code", "arguments": {"source": src}}).to_string();
        pairs.push(json!({"origin": "assistant", "type": "tool_call", "id": id, "text": call}));
        pairs.push(json!({"origin": "tool", "type": "tool_result", "id": id, "text": text}));
    }
    curate(&mut h, "t1", 1, pairs);
    for e in std::fs::read_dir(dir.path()).expect("the dir") {
        std::fs::remove_file(e.expect("an entry").path()).expect("removed");
    }
    h.restart("policy");
    h.stderr.clear();
    let out = code_in(&mut h, "t2", "c-last", "len(v00) + len(v47)");
    let last: Value = sj::from_str(&result_text(&out)).expect("one JSON object");
    assert_eq!(
        last["value"],
        json!((2 * EACH).to_string()),
        "the names came back: {last:#}"
    );
    // The pieces: each says its scripts and steps; together they are all.
    let pieces: Vec<(usize, usize)> = h
        .stderr
        .iter()
        .filter_map(|l| {
            let rest = l.split("rebuild piece from script ").nth(1)?;
            let (_, tail) = rest.split_once(": ")?;
            let mut n = tail.split(' ');
            let scripts = n.next()?.parse().ok()?;
            let steps = n.nth(1)?.parse().ok()?;
            Some((scripts, steps))
        })
        .collect();
    assert!(
        pieces.len() > 1,
        "the rebuild ran in more than one piece: {:?}",
        h.stderr
    );
    assert_eq!(
        pieces.iter().map(|p| p.0).sum::<usize>(),
        MANY,
        "{pieces:?}"
    );
    // `max_turn_secs` 2: two steps of compute per piece, 4 s of the 10 s at most.
    assert!(pieces.iter().all(|p| p.1 <= 2 && p.0 >= 1), "{pieces:?}");
    assert!(
        h.stderr
            .iter()
            .any(|l| l.contains(&format!("rebuilt from the wall ({MANY} scripts)"))),
        "the whole rebuild is said once: {:?}",
        h.stderr
    );
}

/// GH #1705 (follow-up of GH #1704): a tool's value (the body slot `values`
/// of GH #1669) stands on the wall with its inner result, so a session
/// rebuilt from the wall gives the script the same object it got live -- not
/// the text, a `str`. A result without a value is rebuilt from its text.
#[test]
fn gh1705_a_rebuilt_session_gets_the_tools_value_as_live() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = code_round(dir.path());
    let source = "x = web_search('watering can')\ntype(x).__name__";
    let out = code_in(&mut h, "t1", "c1", source);
    let calls = of_route(&out, "tool");
    assert_eq!(calls.len(), 1, "one inner call: {out:#?}");
    let id = calls[0].hop["tool_call_id"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let value = json!({"ok": true, "items": [{"key": "T-1", "title": "Fetch the watering can"}]});
    let words = format!("1 item: \"Fetch the watering can\"\n\n{value}");
    let mut ctx = round_ctx("t1");
    ctx["code_mark"] = json!("c1");
    let before = h.out.len();
    h.lane(
        "in_code_result",
        ctx,
        json!({"tool_call_id": id, "tool_name": "web_search", "error_code": ""}),
        json!({"messages": [{"origin": "tool", "type": "tool_result", "id": id, "text": words}],
               "values": { id.clone(): value }}),
    );
    let text = result_text(&h.out[before..]);
    let live: Value = sj::from_str(&text).expect("one JSON object");
    assert_eq!(
        live["value"], "dict",
        "live, the script got the value: {live:#}"
    );
    let call = json!({"name": "code", "arguments": {"source": source}}).to_string();
    curate(
        &mut h,
        "t1",
        1,
        vec![
            json!({"origin": "assistant", "type": "tool_call", "id": "c1", "text": call}),
            json!({"origin": "tool", "type": "tool_result", "id": "c1", "text": text}),
        ],
    );
    // The REPL's files are gone: only the wall is left.
    for e in std::fs::read_dir(dir.path()).expect("the dir") {
        std::fs::remove_file(e.expect("an entry").path()).expect("removed");
    }
    h.restart("policy");
    let out = code_in(
        &mut h,
        "t2",
        "c2",
        "type(x).__name__ + ' ' + x['items'][0]['title']",
    );
    assert!(
        of_route(&out, "tool").is_empty(),
        "no tool is called again: {out:#?}"
    );
    let second: Value = sj::from_str(&result_text(&out)).expect("one JSON object");
    assert_eq!(
        second["value"], "dict Fetch the watering can",
        "the rebuild gave the script the value it got live: {second:#}"
    );
    assert!(
        h.stderr
            .iter()
            .any(|l| l.contains("rebuilt from the wall (1 scripts)")),
        "the rebuild is said: {:?}",
        h.stderr
    );
}
