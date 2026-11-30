//! GH #1674 (R-78-5 form) -- the leaf `variables` of a code
//! target lists what lives in its REPL session.
//!
//! WHY this file exists: a code target keeps its values in the REPL session of
//! `./policy` (GH #1672), and the code that made them may fall out of the
//! window. So the system part of a code target carries the leaf `variables`:
//! per name its kind, its size and a one-line preview, a function by its
//! signature, and the memory the session holds against its cap. The leaf shows
//! the session as its dump holds it (after a restart it names nothing the
//! loaded session lacks), it does not move inside a turn, and it stands behind
//! the stable families of the system part, so a change moves only the part
//! behind them. A classic target has no such leaf.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;
use meclaw_core::serde_json::{Value, json};

const ASSEMBLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../templates/collector/assemble/config.json"
);

/// The target of these tests.
const CODER: &str = "coder";
/// The leaf this strand adds, and the sheet it stands beside (GH #1671).
const LEAF: &str = "variables";
const SHEET: &str = "code.functions";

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

/// The whole menu as the collector writes it (menu-merge phase).
fn whole_menu() -> Value {
    let menu = vec![
        decl("history_search", "Search the wall.", &["query"]),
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

/// A curator with a REPL directory and the target `coder`, whose catalogue
/// row names `form` (`"code"` or null) and `order` (its `system_order`).
fn hive(dir: &std::path::Path, form: Value, order: Value) -> Hive {
    let mut h = hive_with_repl(dir);
    h.name_main_target();
    h.lane(
        "in_catalog",
        json!({}),
        json!({"package_of": "/comp/coder"}),
        json!({"messages": [], "package": {"model": "test/coder", "tool_form": form},
               "window_profile": {}, "system_order": order}),
    );
    h
}

/// One window of round `turn` for `coder`; returns the call that left.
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

/// A `code` call of round `turn`: the messages it sent out of the curator.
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

/// A `code` call that ends at once; its one answer has no error code.
fn code_ok(h: &mut Hive, turn: &str, id: &str, source: &str) {
    let out = code_in(h, turn, id, source);
    let results: Vec<&Msg> = out.iter().filter(|m| m.route() == "tool_result").collect();
    assert_eq!(results.len(), 1, "one answer for {id}: {out:#?}");
    assert_eq!(
        results[0].hop.get("error_code"),
        Some(&json!("")),
        "{:?}",
        results[0].body
    );
}

/// The leaves of the call's system part, `(path, text)`.
fn leaves(call: &Msg) -> Vec<(String, String)> {
    system_leaves(&call.body["system"])
}

/// The text of the leaf `variables` of a call, if it carries one.
fn leaf(call: &Msg) -> Option<String> {
    leaves(call)
        .into_iter()
        .find(|(p, _)| p == LEAF)
        .map(|(_, t)| t)
}

/// The order of the target's cell as `./policy` mirrors it (`system_ordered`).
fn ordered(leaves: &[(String, String)], order: &Value) -> Vec<String> {
    let args = json!({"leaves": leaves.iter().map(|(p, t)| json!([p, t])).collect::<Vec<_>>(),
                      "order": order});
    let (got, _) = policy_scope(
        json!({}),
        "[x[0] for x in system_ordered(ARGS['leaves'], ARGS['order'])]",
        args,
    );
    got.as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn the_leaf_lists_what_lives() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = hive(dir.path(), json!("code"), json!([]));
    let first = window(&mut h, "t1", 0);
    let empty = leaf(&first).expect("a code target carries the leaf from its first window");
    assert!(!empty.contains("x: int"), "nothing lives yet: {empty}");
    code_ok(
        &mut h,
        "t1",
        "c1",
        "x = 3\ndef f(a, b=2):\n    return a + b\nnote = 'tide at 06:12'\nf(x)",
    );
    // Inside the turn the leaf does not move: the system part is frozen
    // within a turn (GH #1298); the names reach it with the next turn.
    let again = window(&mut h, "t1", 1);
    assert_eq!(
        leaf(&again).unwrap_or_else(|| empty.clone()),
        empty,
        "the leaf moved inside its turn"
    );
    let next = window(&mut h, "t2", 0);
    let text = leaf(&next).expect("the leaf of the next turn");
    for line in [
        "- x: int, 1 chars: 3",
        "- f(a, b=2): function",
        "- note: str, 15 chars: 'tide at 06:12'",
    ] {
        assert!(text.contains(line), "{line:?} not in the leaf: {text}");
    }
    assert!(
        text.contains("KiB of 16384 KiB"),
        "the memory the session holds against its cap: {text}"
    );
}

#[test]
fn the_leaf_follows_the_dump_after_a_restart() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = hive(dir.path(), json!("code"), json!([]));
    window(&mut h, "t1", 0);
    code_ok(
        &mut h,
        "t1",
        "c1",
        "x = 3\ndef f(a, b=2):\n    return a + b\nf(x)",
    );
    // A script that waits on a tool has not ended: what it bound is in no
    // dump of an end yet.
    let out = code_in(&mut h, "t1", "c2", "y = 41\nr = web_search('tide')\nr");
    assert!(
        out.iter().any(|m| m.route() == "tool"),
        "the script waits on its call: {out:#?}"
    );
    h.restart("policy");
    // Review A I1 (GH #1672 fix round 1): the window of round t2 ends the
    // waiting script of t1 first -- an exception at its call; what it bound
    // before the call stands in the dump of that end, what it would have
    // bound after does not.
    let call = window(&mut h, "t2", 0);
    assert!(
        h.stderr
            .iter()
            .any(|l| l.contains("code call c2 ended with its round")),
        "{:?}",
        h.stderr
    );
    let text = leaf(&call).expect("the leaf after the restart");
    assert!(
        text.contains("- x: int, 1 chars: 3")
            && text.contains("- f(a, b=2): function")
            && text.contains("- y: int, 2 chars: 41"),
        "the names of the loaded session: {text}"
    );
    assert!(
        !text.contains("- r:"),
        "a name the loaded session does not have: {text}"
    );
}

#[test]
fn the_leaf_stands_behind_the_stable_families() {
    if !shipped() {
        return;
    }
    // The order the shipped brains lay the system part in.
    for brain in ["talky/brain", "cogny/brain"] {
        let cfg = read_json(&repo(&format!("templates/{brain}/config.json")));
        let order = cfg["params"]["system_order"].clone();
        assert!(order.is_array(), "{brain} names its order");
        let dir = tempfile::tempdir().expect("tempdir");
        let mut h = hive(dir.path(), json!("code"), order.clone());
        let before = window(&mut h, "t1", 0);
        code_ok(&mut h, "t1", "c1", "x = 3\nx");
        let after = window(&mut h, "t2", 0);
        let a = leaves(&before);
        let b = leaves(&after);
        assert!(a.iter().any(|(p, _)| p == SHEET), "{a:?}");
        assert_ne!(leaf(&before), leaf(&after), "{brain}: the leaf moved");
        // A change of the leaf moves only the part behind the stable ones:
        // every other leaf the next call sends is the one it was.
        for (p, t) in b.iter().filter(|(p, _)| p != LEAF) {
            assert!(
                a.iter().any(|(q, u)| q == p && u == t),
                "{brain}: the leaf {p} moved with it"
            );
        }
        // The system part as the target's cell lays it, the moved leaf in.
        let mut now: Vec<(String, String)> = a.iter().filter(|(p, _)| p != LEAF).cloned().collect();
        now.extend(b.iter().filter(|(p, _)| p == LEAF).cloned());
        for set in [&a, &now] {
            let paths = ordered(set, &order);
            assert_eq!(
                paths.last().map(String::as_str),
                Some(LEAF),
                "{brain}: the leaf stands last: {paths:?}"
            );
        }
    }
}

#[test]
fn a_released_name_leaves_the_leaf() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = hive(dir.path(), json!("code"), json!([]));
    window(&mut h, "t1", 0);
    code_ok(&mut h, "t1", "c1", "x = 3\ny = 'kept'\ny");
    let text = leaf(&window(&mut h, "t2", 0)).expect("the leaf");
    assert!(
        text.contains("- x: int") && text.contains("- y: str"),
        "{text}"
    );
    // Monty has no del: a name set to None is released.
    code_ok(&mut h, "t2", "c2", "x = None\ny");
    let text = leaf(&window(&mut h, "t3", 0)).expect("the leaf");
    assert!(!text.contains("- x:"), "a released name stays: {text}");
    assert!(text.contains("- y: str"), "{text}");
}

#[test]
fn a_classic_target_has_no_such_leaf() {
    if !shipped() {
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let mut h = hive(dir.path(), Value::Null, json!([]));
    window(&mut h, "t1", 0);
    // The session has names all the same; a classic target is not shown them.
    code_ok(&mut h, "t1", "c1", "x = 3\nx");
    let call = window(&mut h, "t2", 0);
    let all = leaves(&call);
    assert!(
        all.iter().all(|(p, _)| p != LEAF && p != SHEET),
        "a classic target got a leaf of the code form: {all:?}"
    );
}

#[test]
fn the_leaf_cuts_by_size_and_says_how_many_it_hides() {
    if !shipped() {
        return;
    }
    let names: Vec<Value> = (0..40)
        .map(|i| {
            json!({"name": format!("n{i:02}"), "kind": "str", "size": 100 + i,
                        "preview": "'...'"})
        })
        .collect();
    let (got, _) = policy_scope(
        json!({}),
        "code_vars_text(ARGS['table'], 2048, 16 * 1024 * 1024, 900)",
        json!({"table": {"names": names}}),
    );
    let text = got.as_str().unwrap_or_default();
    assert!(
        text.len() <= 900,
        "the leaf keeps its limit: {} bytes",
        text.len()
    );
    assert!(
        text.contains("- n39: str, 139 chars"),
        "the largest stays: {text}"
    );
    assert!(!text.contains("- n00:"), "the smallest goes first: {text}");
    let shown = text.lines().filter(|l| l.starts_with("- n")).count();
    assert!(
        text.contains(&format!("{} more names not shown", 40 - shown)),
        "it says how many it hides: {text}"
    );
}
