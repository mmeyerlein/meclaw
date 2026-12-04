//! GH #1553 (wave w4, strand `brief`, the simple-agent major) -- a simple-agent
//! enrols and proposes ENTRIES, never an AIeOS document.
//!
//! - `enrol` takes `identity_entries` (a list of `{class: name|core, value}`)
//!   instead of an AIeOS `identity`: it upserts the agent's entity without a
//!   document, writes one `replace_entries` per class with origin `set` as the
//!   agent itself (the hop names `agent_id`, the embedder's edge stamps the
//!   actor `agent:<id>`), releases `entry:name` and `entry:core` to the agent
//!   and subscribes `identity` as before.
//! - the door's `affinity_propose` tool proposes one entry (`class`, `value`,
//!   `origin`, `quote_ref`, `quote`), and its schema text names no document.
//!
//! Both through the SHIPPED scripts over stdin (akte contract § 3,
//! `replace_entries`: `entity_ref`, `class`, `entries`).

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::{config_of, repo, run_cell};
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

const ENROL: &str = "templates/simple-agent/enrol/config.json";
const DOOR: &str = "templates/simple-agent/door/config.json";

const STORE: &str = "templates/affinity/store/config.json";

/// The columns of `entries` the gate writes itself; a caller never names one.
const GATE_OWNED: &[&str] = &[
    "id",
    "status",
    "supersedes",
    "superseded_by",
    "proposal_id",
    "decided_by",
    "recorded_at",
];

/// The columns the SHIPPED store declares for `entries` (affinity 4.0.0).
fn shipped_entry_columns() -> Vec<String> {
    let store: Value =
        serde_json::from_str(&std::fs::read_to_string(repo(STORE)).expect("the store ships"))
            .expect("the store config is JSON");
    store["params"]["schema"]["entries"]
        .as_object()
        .expect("the shipped store has the table `entries`")
        .keys()
        .cloned()
        .collect()
}

fn op_of(m: &Value) -> Value {
    serde_json::from_str(m["messages"][0]["text"].as_str().unwrap()).unwrap()
}

/// Every write of one enrolment, in the order it left, with the message that
/// carried it: the boot receipt, then an accepting ack for each proposal until
/// nothing more leaves.
fn enrol_writes(over: &[(&str, Value)]) -> Vec<(Value, Value)> {
    let boot = json!({"header": {"hop": {"route": "mutation_committed", "form": "boot"},
                                 "context": {}},
                      "messages": []});
    let (mut pending, _) = run_cell(ENROL, over, boot);
    let mut out = Vec::new();
    for _ in 0..64 {
        if pending.is_empty() {
            return out;
        }
        let msg = pending.remove(0);
        if msg["header"]["route"] == "error"
            && msg["error"]["reason_code"] == "identity_entry_invalid"
        {
            // GH #1728: a dropped entry is said on the rim; its pin reads it.
            // Any other error stops here, on the route assert below.
            continue;
        }
        assert_eq!(msg["header"]["route"], "affinity_propose", "{msg}");
        let step = msg["header"]["sa_enrol"]
            .as_str()
            .expect("sa_enrol")
            .to_string();
        out.push((op_of(&msg), msg));
        let ack = json!({"header": {"hop": {"route": "in_propose_ack", "outcome": "accepted"},
                                    "context": {"sa_enrol": step}},
                         "messages": []});
        let (next, _) = run_cell(ENROL, over, ack);
        pending.extend(next);
    }
    panic!("the enrolment never ended: {out:?}");
}

#[test]
fn enrol_writes_identity_entries_as_the_agent() {
    if !repo(ENROL).is_file() {
        return;
    }
    let entries = json!([
        {"class": "name", "value": {"part": "first", "text": "Aiden"}},
        {"class": "core", "value": {"text": "Answer in two sentences."}},
        {"class": "name", "value": {"part": "last", "text": "Quill"}},
        {"class": "core", "value": {"text": "Ask before you guess."}},
        {"class": "hint", "value": {"text": "not an identity class"}}
    ]);
    let writes = enrol_writes(&[("agent_id", json!("aiden")), ("identity_entries", entries)]);
    let ops: Vec<&Value> = writes.iter().map(|(op, _)| op).collect();
    assert!(
        !json!(ops).to_string().to_lowercase().contains("aieos"),
        "no write of the enrolment carries a document: {ops:?}"
    );
    for (op, msg) in &writes {
        assert_eq!(
            msg["header"]["agent_id"], "aiden",
            "every write leaves as the agent itself: {op}"
        );
    }

    let upsert: Vec<&&Value> = ops.iter().filter(|o| o["op"] == "upsert_entity").collect();
    assert_eq!(upsert.len(), 1, "{ops:?}");
    assert_eq!(upsert[0]["entity_id"], "entity:aiden", "{ops:?}");
    assert_eq!(upsert[0]["kind"], "agent", "{ops:?}");
    assert_eq!(upsert[0]["display_name"], "Aiden Quill", "{ops:?}");

    let replaced: Vec<&&Value> = ops
        .iter()
        .filter(|o| o["op"] == "replace_entries")
        .collect();
    let classes: Vec<&str> = replaced
        .iter()
        .map(|o| o["class"].as_str().unwrap())
        .collect();
    assert_eq!(
        classes,
        vec!["name", "core"],
        "one write per class: {ops:?}"
    );
    assert!(
        !ops.iter().any(|o| o["op"] == "set_entry"),
        "no entry is written alone: {ops:?}"
    );
    let at_upsert = ops.iter().position(|o| o["op"] == "upsert_entity").unwrap();
    let first_replace = ops
        .iter()
        .position(|o| o["op"] == "replace_entries")
        .unwrap();
    assert!(
        at_upsert < first_replace,
        "the entity exists before its entries: {ops:?}"
    );
    let settable: Vec<String> = shipped_entry_columns();
    let want = [
        json!([{"part": "first", "text": "Aiden"}, {"part": "last", "text": "Quill"}]),
        json!([{"text": "Answer in two sentences."}, {"text": "Ask before you guess."}]),
    ];
    for (op, values) in replaced.iter().zip(want.iter()) {
        assert_eq!(op["entity_ref"], "entity:aiden", "{op}");
        let rows = op["entries"].as_array().expect("entries");
        let got: Vec<&Value> = rows.iter().map(|e| &e["value"]).collect();
        assert_eq!(
            json!(got),
            *values,
            "the list order is the seed order: {op}"
        );
        for e in rows {
            assert_eq!(e["origin"], "set", "{op}");
            assert_eq!(e["audience_set"], json!(["agent:aiden"]), "{op}");
            // What the affinity gate takes from a caller: a value with a text
            // and only columns of the shipped `entries` schema the caller may
            // set -- id, status, chain and verdict columns are the gate's.
            assert!(
                e["value"]["text"]
                    .as_str()
                    .is_some_and(|t| !t.trim().is_empty()),
                "{op}"
            );
            for key in e.as_object().expect("an entry is an object").keys() {
                assert!(
                    settable.contains(key) && !GATE_OWNED.contains(&key.as_str()),
                    "`{key}` is no column a caller sets on `entries`: {op}"
                );
            }
        }
    }

    let released: Vec<&&Value> = ops.iter().filter(|o| o["op"] == "set_disclosure").collect();
    let paths: Vec<&str> = released
        .iter()
        .map(|o| o["field_path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, vec!["entry:name", "entry:core"], "{ops:?}");
    for d in &released {
        assert_eq!(d["entity_id"], "entity:aiden", "{d}");
        assert_eq!(d["audience"], "agent:aiden", "{d}");
        assert_eq!(d["audience_set"], json!(["agent:aiden"]), "{d}");
    }
    let last_replace = ops
        .iter()
        .rposition(|o| o["op"] == "replace_entries")
        .unwrap();
    let first_release = ops
        .iter()
        .position(|o| o["op"] == "set_disclosure")
        .unwrap();
    assert!(last_replace < first_release, "{ops:?}");

    let subs: Vec<&&Value> = ops.iter().filter(|o| o["op"] == "subscribe").collect();
    assert_eq!(subs.len(), 1, "{ops:?}");
    assert_eq!(subs[0]["slots"], json!(["identity"]), "{ops:?}");

    // A manifest with names only still writes the class `core`, empty: an
    // entry the manifest dropped is dropped at the affinity too.
    let names_only = enrol_writes(&[
        ("agent_id", json!("aiden")),
        (
            "identity_entries",
            json!([{"class": "name", "value": {"part": "nickname", "text": "Ade"}}]),
        ),
    ]);
    let core: Vec<&Value> = names_only
        .iter()
        .map(|(op, _)| op)
        .filter(|o| o["op"] == "replace_entries" && o["class"] == "core")
        .collect();
    assert_eq!(core.len(), 1, "{names_only:?}");
    assert_eq!(core[0]["entries"], json!([]), "{names_only:?}");
    let upsert = names_only
        .iter()
        .map(|(op, _)| op)
        .find(|o| o["op"] == "upsert_entity")
        .expect("upsert");
    assert_eq!(upsert["display_name"], "Ade", "{upsert}");

    // A name part nobody knows holds the name back (GH #1728): no record and no
    // name class leave, so the name the affinity holds stays; the rest enrols.
    let held = enrol_writes(&[
        ("agent_id", json!("aiden")),
        (
            "identity_entries",
            json!([
                {"class": "name", "value": {"part": "first", "text": "Aiden"}},
                {"class": "name", "value": {"part": "title", "text": "no such part"}},
                {"class": "core", "value": {"text": "Answer in two sentences."}}
            ]),
        ),
    ]);
    let held: Vec<&Value> = held.iter().map(|(op, _)| op).collect();
    assert!(!held.iter().any(|o| o["op"] == "upsert_entity"), "{held:?}");
    let classes: Vec<&str> = held
        .iter()
        .filter(|o| o["op"] == "replace_entries")
        .map(|o| o["class"].as_str().unwrap())
        .collect();
    assert_eq!(classes, vec!["core"], "{held:?}");
    assert!(held.iter().any(|o| o["op"] == "subscribe"), "{held:?}");

    // No entries, no enrolment.
    let none = enrol_writes(&[("agent_id", json!("aiden"))]);
    assert!(none.is_empty(), "{none:?}");
}

/// `AFFINITY_OPS` and `AFFINITY_TOOL` of the shipped door script, evaluated
/// alone (the module's other statements need a live store).
fn door_tool() -> Value {
    let script = config_of(DOOR)["params"]["script_inline"]
        .as_str()
        .expect("script_inline")
        .to_string();
    let probe = concat!(
        "import ast, json, sys\n",
        "tree = ast.parse(sys.stdin.read())\n",
        "ns = {}\n",
        "for n in tree.body:\n",
        "    if isinstance(n, ast.Assign) and any(isinstance(t, ast.Name) and t.id in ",
        "('AFFINITY_OPS', 'AFFINITY_TOOL') for t in n.targets):\n",
        "        exec(compile(ast.Module([n], []), 'door', 'exec'), ns)\n",
        "print(json.dumps({'ops': list(ns['AFFINITY_OPS']), 'tool': ns['AFFINITY_TOOL']}))\n"
    );
    let mut child = Command::new("python3")
        .args(["-I", "-c", probe])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("python3");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(script.as_bytes())
        .expect("write script");
    let out = child.wait_with_output().expect("wait");
    assert!(
        out.status.success(),
        "probe: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("probe JSON")
}

#[test]
fn the_door_proposes_an_entry_not_a_document() {
    if !repo(DOOR).is_file() {
        return;
    }
    let got = door_tool();
    assert_eq!(got["tool"]["name"], "affinity_propose", "{got}");
    assert!(
        got["ops"].as_array().unwrap().contains(&json!("propose")),
        "{got}"
    );
    let text = got["tool"].to_string().to_lowercase();
    for gone in ["aieos", "document", "field_path"] {
        assert!(
            !text.contains(gone),
            "the tool proposes entries, it names no `{gone}`: {text}"
        );
    }
    let description = got["tool"]["description"].as_str().unwrap();
    for field in ["class", "value", "origin", "quote_ref", "quote", "told_by"] {
        assert!(
            description.contains(field),
            "the schema text names the entry field `{field}`: {description}"
        );
    }
    // The vocabulary is the contract's, in English (akte contract § 1).
    for word in ["said", "reported", "interpreted", "clarification"] {
        assert!(description.contains(word), "{word}: {description}");
    }
}

/// Review fix round 1 (GH #1553): the tool offers the model only the origins a
/// model in a conversation can have. `set` means the manifest set it and
/// nobody said it, `measured` is a count no turn carries; offered, `set` also
/// skipped the turn reference a proposal needs (the gate refuses it from a
/// proposer that may not set a fact, `not_allowed`).
#[test]
fn the_door_offers_only_origins_a_model_has() {
    if !repo(DOOR).is_file() {
        return;
    }
    let got = door_tool();
    let description = got["tool"]["description"].as_str().unwrap();
    for origin in ["said", "reported", "interpreted"] {
        assert!(description.contains(origin), "{origin}: {description}");
    }
    for origin in ["measured", " set", "or set"] {
        assert!(
            !description.contains(origin),
            "the tool offers {origin:?}: {description}"
        );
    }
}

/// The affinity write of one model call through the shipped door: its
/// `on_tool` evaluated over the call `args`, as the agent `aiden`. Returns the
/// slot that leaves on `affinity_propose` and the arguments the tool-call turn
/// beside it carries.
fn door_writes(args: Value) -> (Value, Value) {
    let script = config_of(DOOR)["params"]["script_inline"]
        .as_str()
        .expect("script_inline")
        .to_string();
    let probe = concat!(
        "import json, sys\n",
        "args = json.loads(sys.argv[1])\n",
        "ns = {'__name__': 'door'}\n",
        "exec(compile(sys.stdin.read(), 'door', 'exec'), ns)\n",
        "hop = {'route': 'tool', 'tool_name': 'affinity_propose', 'tool_call_id': 'c1',\n",
        "       'turn_id': 't1', 'session_id': 's1', 'iter': '0'}\n",
        "body = {'messages': [{'origin': 'assistant', 'type': 'tool_call', 'id': 'c1',\n",
        "                      'text': json.dumps(args)}]}\n",
        "print(json.dumps(ns['on_tool']({}, {'agent_id': 'aiden'}, hop, dict(hop), body)))\n"
    );
    let mut child = Command::new("python3")
        .args(["-I", "-c", probe, &args.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("python3");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(script.as_bytes())
        .expect("write script");
    let out = child.wait_with_output().expect("wait");
    assert!(
        out.status.success(),
        "probe: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let emitted: Value = serde_json::from_slice(&out.stdout).expect("probe JSON");
    let msg = emitted
        .as_array()
        .and_then(|a| {
            a.iter()
                .find(|m| m["header"]["route"] == "affinity_propose")
        })
        .unwrap_or_else(|| panic!("nothing leaves on affinity_propose: {emitted}"))
        .clone();
    let turn: Value =
        serde_json::from_str(msg["messages"][0]["text"].as_str().expect("tool_call text"))
            .expect("tool_call JSON");
    (msg["affinity_propose"].clone(), turn)
}

/// Review fix round 3 (Minor, GH #1553): a model never names the owner or the
/// status of an entity it creates. The door hands `upsert_entity` on without
/// `owner_member` and `status`, so the affinity takes the caller from the
/// embedder's edge and an entity the model creates is never claimed for it.
#[test]
fn the_door_never_passes_an_owner_from_the_model() {
    if !repo(DOOR).is_file() {
        return;
    }
    let (slot, turn) = door_writes(json!({
        "op": "upsert_entity", "entity_id": "entity:quinn", "kind": "person",
        "display_name": "Quinn", "owner_member": "agent:aiden", "status": "inactive"
    }));
    for got in [&slot, &turn] {
        assert_eq!(got["op"], "upsert_entity", "{got}");
        assert_eq!(got["entity_id"], "entity:quinn", "{got}");
        assert_eq!(got["kind"], "person", "{got}");
        assert_eq!(got["display_name"], "Quinn", "{got}");
        for key in ["owner_member", "status"] {
            assert!(
                got.get(key).is_none(),
                "the door passes `{key}` from the model: {got}"
            );
        }
    }
}
