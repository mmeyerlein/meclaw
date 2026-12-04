//! The shipped `affinity` hive in a colony, for the GH #1552 pins (affinity
//! 4.0.0: entries instead of a person document, intake decided by a judge).
//!
//! One file instead of one copy per pin, the precedent `support/assemble_cell.rs`
//! set. What it builds is the topology `misc_1/affinity_template.rs` draws
//! around the hive, cut down to the write side, the probe, one brief asker and
//! one importer, with three choices the entry pins need:
//!
//! - the WRITER takes the actor and the round from the request (`as`, `round`)
//!   and strips both keys before the body reaches the hive, so a pin can speak
//!   as the judge, as the owner or as a stranger without the body naming
//!   anybody -- the hive must take both from the edge;
//! - every exit of the hive (`ack`, `error`, `entry_proposed`,
//!   `entry_changed`, `entries_result`, `answer`, `dump`, `reject`) is
//!   drained into the same sink, so a pin sees what goes out to the judge --
//!   the sink is a wired consumer of the two entry lanes, so the gate's knobs
//!   for them are on (OR-W4-39); [`hive_without_entry_consumer`] is the
//!   colony that wires none;
//! - the vocabulary is the English one of the affinity README (entries, classes, ops).
//!
//! R2b guard (GH #49 form): `affinity` is private; where the template does not
//! ship, [`shipped_affinity`] is `None` and the pin skips.
#![allow(dead_code)]

use meclaw_cells::code::CodeCellFactory;
use meclaw_cells::store::StoreCellFactory;
use meclaw_cells::timer::TimerCellFactory;
use meclaw_colony::{CellFactory, CellFactoryRegistry, bootstrap_from_filesystem};
use meclaw_core::serde_json::{Value, json};
use meclaw_core::{Body, Message, MessageBuilder, Path};
use meclaw_testing::ColonyHandle;
use meclaw_testing::topologies::phase_3a::CaptureCell;
use std::sync::Arc;
use tokio::sync::mpsc;

/// The actor the judge param names in every pin that needs a judge.
pub const JUDGE: &str = "agent:judge";
/// The owner of the seeded person, and the stranger beside it.
pub const OWNER: &str = "member:alex";
pub const STRANGER: &str = "member:mallory";
/// The seeded person every pin writes about.
pub const PERSON: &str = "entity:alex";
/// The round a proposal is made in.
pub const ROUND: &str = "[\"member:alex\",\"agent:aiden\"]";

pub fn repo(rel: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

/// The template root, or `None` where it does not ship.
pub fn shipped_affinity() -> Option<std::path::PathBuf> {
    let root = repo("templates/affinity");
    for rel in [
        "config.json",
        "store/config.json",
        "gate/config.json",
        "brief/config.json",
        "push/config.json",
        "clock/config.json",
        "porter/config.json",
    ] {
        if !root.join(rel).exists() {
            return None;
        }
    }
    Some(root)
}

pub fn read_json(p: &std::path::Path) -> Value {
    meclaw_core::serde_json::from_str(&std::fs::read_to_string(p).unwrap())
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// The SCRIPT of a shipped code cell of the hive (`gate`, `porter`, ...).
pub fn script_of(cell: &str) -> String {
    let p = repo(&format!("templates/affinity/{cell}/config.json"));
    read_json(&p)["params"]["script_inline"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

fn write(root: &std::path::Path, rel: &str, v: &Value) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, meclaw_core::serde_json::to_string_pretty(v).unwrap()).unwrap();
}

/// The shipped template, copied cell by cell: `config.json` files and the seeds
/// next to them travel, which is what instantiation copies.
fn copy_cells(src: &std::path::Path, dst: &std::path::Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let from = entry.path();
        let name = entry.file_name();
        if from.is_dir() {
            copy_cells(&from, &dst.join(name));
        } else if name == "config.json"
            || src.file_name().is_some_and(|d| d == "seed")
                && std::path::Path::new(&name)
                    .extension()
                    .is_some_and(|e| e == "jsonl")
        {
            std::fs::copy(&from, dst.join(name)).unwrap();
        }
    }
}

/// The writing side. The actor and the round ride on the hop (the port edge
/// makes them edge truth); the test-only keys `as` and `round` choose them and
/// never reach the hive.
const WRITER: &str = r#"
import sys, json
d = json.load(sys.stdin)["body"]
msgs = d.get("messages", [])
a = json.loads(str(msgs[-1].get("text", "{}")) if msgs else "{}")
actor = str(a.pop("as", "member:alex"))
round_ = str(a.pop("round", ""))
sys.stdout.write(json.dumps({
    "header": {"route": "propose", "actor": actor, "round": round_},
    "messages": [{"origin": "assistant", "type": "tool_call", "id": "w1",
                  "text": json.dumps(a)}]}))
"#;

/// The probe: straight into `./store`, the one legitimate reach past the
/// doors -- reading what the ports wrote.
const PROBE: &str = r#"
import sys, json
d = json.load(sys.stdin)["body"]
msgs = d.get("messages", [])
raw = str(msgs[-1].get("text", "{}")) if msgs else "{}"
sys.stdout.write(json.dumps({
    "header": {"route": "pstore"},
    "messages": [{"origin": "assistant", "type": "tool_call", "id": "p1",
                  "text": raw}]}))
"#;

/// The brief asker: a read of the hive as `asker` in the round `round`, both
/// promoted by the edge, never by the body.
const ASKER_CELL: &str = r#"
import sys, json
d = json.load(sys.stdin)["body"]
msgs = d.get("messages", [])
a = json.loads(str(msgs[-1].get("text", "{}")) if msgs else "{}")
asker = str(a.pop("as", ""))
round_ = str(a.pop("round", ""))
sys.stdout.write(json.dumps({
    "header": {"route": "brief", "asker": asker, "round": round_},
    "messages": [{"origin": "assistant", "type": "tool_call", "id": "b1",
                  "text": json.dumps(a)}]}))
"#;

/// The importer: one export part into the transfer lane of the hive.
const IMPORTER: &str = r#"
import sys, json
d = json.load(sys.stdin)["body"]
msgs = d.get("messages", [])
raw = str(msgs[-1].get("text", "{}")) if msgs else "{}"
sys.stdout.write(json.dumps({
    "header": {"route": "import"},
    "messages": [{"origin": "assistant", "type": "text", "text": raw}]}))
"#;

fn code_cell(script: &str, routes: &[&str], extra_hop: Value) -> Value {
    let mut hop = json!({});
    if !routes.is_empty() {
        hop["route"] = json!({"type": "string", "values": routes, "required": false});
    }
    if let Some(extra) = extra_hop.as_object() {
        for (k, v) in extra {
            hop[k] = v.clone();
        }
    }
    json!({
        "cell": {"type": "code"},
        "params": {"runner": "python3", "script_inline": script, "external_timeout_ms": 15000},
        "contract": {
            "version": "1.0.0",
            "settings": {},
            "multi_send_capable": true,
            "emits": {
                "body": {"messages": {"type": "array", "required": true}},
                "hop": hop
            },
            "consumes": {"body": {"messages": {"type": "array", "required": true}}},
            "capabilities": ["shell:exec"]
        },
        "description": {
            "purpose": "Test stand-in around the shipped affinity template.",
            "use_when": "Test fixture only.",
            "not_in_scope": "Not a template."
        }
    })
}

/// The ports around the hive: the write door (actor and round promoted from
/// the hop), the brief door, the import door, every exit into `/sink`, and
/// the probe pair.
fn main_config() -> Value {
    let mut edges = vec![
        json!({"from": "./writer", "to": "./affinity",
         "condition": "has(hop.route) && hop.route == 'propose'",
         "modifier": {"set_hop": {"route": "'in_propose'"},
                      "set_context": {
                          "actor": "hop.actor",
                          "subscriber": "''",
                          "audience_set": "has(hop.round) ? hop.round : ''"}}}),
        json!({"from": "./asker", "to": "./affinity",
         "condition": "has(hop.route) && hop.route == 'brief'",
         "modifier": {"set_hop": {"route": "'in_brief'"},
                      "set_context": {
                          "asker": "hop.asker",
                          "channel_node": "''",
                          "audience_set": "has(hop.round) ? hop.round : ''"}}}),
        json!({"from": "./importer", "to": "./affinity",
         "condition": "has(hop.route) && hop.route == 'import'",
         "modifier": {"set_hop": {"route": "'in_import'"}}}),
        json!({"from": "./probe", "to": "./affinity/store",
         "condition": "has(hop.route) && hop.route == 'pstore'",
         "modifier": {"set_context": {"affinity_origin": "'probe'"}}}),
        json!({"from": "./affinity/store", "to": "/sink",
         "condition": "context.affinity_origin == 'probe'"}),
    ];
    for route in EXITS {
        edges.push(json!({"from": "./affinity", "to": "/sink",
            "condition": format!("has(hop.route) && hop.route == '{route}'")}));
    }
    json!({"cell": {"type": "hive"}, "params": {"graph": {"edges": edges}}})
}

/// Every lane the hive answers on, drained into the sink.
pub const EXITS: &[&str] = &[
    "ack",
    "error",
    "entry_proposed",
    "entry_changed",
    "entries_result",
    "answer",
    "dump",
    "reject",
];

/// The tree of one colony. `judge` is the value the instance writes into the
/// gate's `judge` param (`None` leaves the shipped value); `extra_classes` are
/// seed rows appended to the copied `classes` seed before birth.
pub fn build_tree(
    td: &tempfile::TempDir,
    template: &std::path::Path,
    judge: Option<&str>,
    extra_classes: &[Value],
) {
    let root = td.path();
    std::fs::write(root.join(".env"), "").unwrap();
    write(root, "main/config.json", &main_config());
    write(
        root,
        "main/writer/config.json",
        &code_cell(
            WRITER,
            &["propose"],
            json!({"actor": {"type": "string", "required": false},
                   "round": {"type": "string", "required": false}}),
        ),
    );
    write(
        root,
        "main/probe/config.json",
        &code_cell(PROBE, &["pstore"], json!({})),
    );
    write(
        root,
        "main/asker/config.json",
        &code_cell(
            ASKER_CELL,
            &["brief"],
            json!({"asker": {"type": "string", "required": false},
                   "round": {"type": "string", "required": false}}),
        ),
    );
    write(
        root,
        "main/importer/config.json",
        &code_cell(IMPORTER, &["import"], json!({})),
    );
    let hive = root.join("main/affinity");
    copy_cells(template, &hive);
    patch_gate(&hive, |gate| {
        if let Some(j) = judge {
            gate["params"]["judge"] = json!(j);
        }
        // OR-W4-39: the sink drains both entry lanes, so this colony is their
        // consumer and turns them on where it draws the edge.
        for knob in ENTRY_KNOBS {
            gate["params"][*knob] = json!("1");
        }
    });
    if !extra_classes.is_empty() {
        let p = hive.join("store/seed/classes.jsonl");
        let mut text = std::fs::read_to_string(&p)
            .unwrap_or_else(|e| panic!("{}: the classes seed ships: {e}", p.display()));
        if !text.ends_with('\n') {
            text.push('\n');
        }
        for row in extra_classes {
            text.push_str(&meclaw_core::serde_json::to_string(row).unwrap());
            text.push('\n');
        }
        std::fs::write(&p, text).unwrap();
    }
}

pub async fn boot(td: &tempfile::TempDir) -> (ColonyHandle, mpsc::Receiver<Message>) {
    let factories = || -> Vec<(String, Arc<dyn CellFactory>)> {
        vec![
            (
                "code".to_string(),
                Arc::new(CodeCellFactory) as Arc<dyn CellFactory>,
            ),
            ("store".to_string(), Arc::new(StoreCellFactory)),
            ("timer".to_string(), Arc::new(TimerCellFactory)),
        ]
    };
    let h = ColonyHandle::new_with_factories_at(td, factories());
    let (sink_tx, sink_rx) = mpsc::channel::<Message>(64);
    h.spawn(Path::new("/sink"), move || {
        CaptureCell::new(sink_tx.clone())
    })
    .await;
    let mut registry = CellFactoryRegistry::new();
    for (name, f) in factories() {
        registry.insert(name, f);
    }
    bootstrap_from_filesystem(td.path(), &registry, &h.runtime())
        .await
        .expect("bootstrap_from_filesystem must succeed");
    (h, sink_rx)
}

/// A booted hive with `judge` as the gate's judge.
pub async fn hive(
    td: &tempfile::TempDir,
    template: &std::path::Path,
    judge: Option<&str>,
) -> (ColonyHandle, mpsc::Receiver<Message>) {
    build_tree(td, template, judge, &[]);
    boot(td).await
}

/// A booted hive whose gate carries `params` beside the judge -- a knob a pin
/// turns, such as `entries_query_rows` (GH #1728).
pub async fn hive_with_gate_params(
    td: &tempfile::TempDir,
    template: &std::path::Path,
    judge: Option<&str>,
    params: Value,
) -> (ColonyHandle, mpsc::Receiver<Message>) {
    build_tree(td, template, judge, &[]);
    patch_gate(&td.path().join("main/affinity"), |gate| {
        if let Some(knobs) = params.as_object() {
            for (k, v) in knobs {
                gate["params"][k.as_str()] = v.clone();
            }
        }
    });
    boot(td).await
}

/// The gate's two rim knobs (OR-W4-39): `proposals_out` sends
/// `entry_proposed`, `changes_out` sends `entry_changed`.
pub const ENTRY_KNOBS: &[&str] = &["proposals_out", "changes_out"];
/// The two lanes only a wired consumer takes (OR-W4-39).
pub const ENTRY_LANES: &[&str] = &["entry_proposed", "entry_changed"];

/// Rewrite the gate's `config.json` of the hive at `hive` in place.
fn patch_gate(hive: &std::path::Path, f: impl FnOnce(&mut Value)) {
    let p = hive.join("gate/config.json");
    let mut gate = read_json(&p);
    f(&mut gate);
    std::fs::write(
        &p,
        meclaw_core::serde_json::to_string_pretty(&gate).unwrap(),
    )
    .unwrap();
}

/// A booted hive whose colony wires NO consumer of the two entry lanes: their
/// drains into the sink are not drawn and the gate keeps the knobs the
/// template ships -- a colony without a judge and without a reader, the orga
/// lab's shape (OR-W4-39). Every other exit is drained as in [`hive`].
pub async fn hive_without_entry_consumer(
    td: &tempfile::TempDir,
    template: &std::path::Path,
    judge: Option<&str>,
) -> (ColonyHandle, mpsc::Receiver<Message>) {
    build_tree(td, template, judge, &[]);
    let shipped = read_json(&template.join("gate/config.json"));
    patch_gate(&td.path().join("main/affinity"), |gate| {
        for knob in ENTRY_KNOBS {
            gate["params"][*knob] = shipped["params"][*knob].clone();
        }
    });
    let p = td.path().join("main/config.json");
    let mut main = read_json(&p);
    let drains: Vec<String> = ENTRY_LANES
        .iter()
        .map(|route| format!("has(hop.route) && hop.route == '{route}'"))
        .collect();
    main["params"]["graph"]["edges"]
        .as_array_mut()
        .expect("the main hive's edges")
        .retain(|e| {
            !(e["from"] == "./affinity"
                && e["to"] == "/sink"
                && drains.iter().any(|c| e["condition"] == c.as_str()))
        });
    write(td.path(), "main/config.json", &main);
    boot(td).await
}

fn to(cell: &str, text: &str) -> Message {
    MessageBuilder::new(Path::new(cell))
        .body(Body::Inline(
            json!({"messages": [{"origin": "user", "type": "text", "text": text}]}),
        ))
        .ttl(400)
        .build()
}

pub fn body_of(m: &Message) -> &Value {
    match &m.body {
        Body::Inline(v) => v,
        Body::Blob(_) => panic!("inline expected"),
    }
}

pub fn hop_of(m: &Message, key: &str) -> String {
    m.headers
        .hop
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

pub fn turn_text(m: &Message) -> String {
    body_of(m)["messages"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

pub fn turn_json(m: &Message) -> Value {
    meclaw_core::serde_json::from_str(&turn_text(m)).unwrap_or(Value::Null)
}

async fn recv_bounded(rx: &mut mpsc::Receiver<Message>) -> Option<Message> {
    tokio::time::timeout(meclaw_testing::deadline::HANG, rx.recv())
        .await
        .ok()
        .flatten()
}

/// The next message on `route`, skipping whatever else the sink collects;
/// the skipped ones are handed back so a pin can look at them too.
pub async fn recv_route_seen(
    rx: &mut mpsc::Receiver<Message>,
    route: &str,
    seen: &mut Vec<Message>,
) -> Message {
    for _ in 0..16 {
        let m = recv_bounded(rx).await.unwrap_or_else(|| {
            let names: Vec<String> = seen
                .iter()
                .map(|m| format!("{}: {}", hop_of(m, "route"), turn_text(m)))
                .collect();
            panic!("nothing more arrived while waiting for route {route}; saw {names:?}");
        });
        if hop_of(&m, "route") == route {
            return m;
        }
        seen.push(m);
    }
    panic!("route {route} never arrived");
}

pub async fn recv_route(rx: &mut mpsc::Receiver<Message>, route: &str) -> Message {
    let mut seen = Vec::new();
    recv_route_seen(rx, route, &mut seen).await
}

/// One write through the door, as `actor`, in the round [`ROUND`]. Returns the
/// ack payload and every message that arrived before the ack.
pub async fn write_as(
    h: &ColonyHandle,
    rx: &mut mpsc::Receiver<Message>,
    actor: &str,
    op: Value,
) -> (Value, Vec<Message>) {
    write_in(h, rx, actor, ROUND, op).await
}

/// One write through the door, as `actor`, in the round `round` (a JSON list
/// as text, the form `context.audience_set` carries).
pub async fn write_in(
    h: &ColonyHandle,
    rx: &mut mpsc::Receiver<Message>,
    actor: &str,
    round: &str,
    op: Value,
) -> (Value, Vec<Message>) {
    let mut req = op;
    req["as"] = json!(actor);
    req["round"] = json!(round);
    h.send(to(
        "/writer",
        &meclaw_core::serde_json::to_string(&req).unwrap(),
    ))
    .await;
    let mut seen = Vec::new();
    let ack = recv_route_seen(rx, "ack", &mut seen).await;
    (turn_json(&ack), seen)
}

/// One request as `actor` whose answer comes on `route` (a read such as
/// `open_proposals` answers on `entries_result`, a refusal on `ack`):
/// returns the route it came on and its payload.
pub async fn ask_as(
    h: &ColonyHandle,
    rx: &mut mpsc::Receiver<Message>,
    actor: &str,
    op: Value,
) -> (String, Value) {
    let mut req = op;
    req["as"] = json!(actor);
    req["round"] = json!(ROUND);
    h.send(to(
        "/writer",
        &meclaw_core::serde_json::to_string(&req).unwrap(),
    ))
    .await;
    for _ in 0..16 {
        let m = recv_bounded(rx)
            .await
            .unwrap_or_else(|| panic!("no answer to {req}"));
        let route = hop_of(&m, "route");
        if route == "ack" || route == "entries_result" {
            return (route, turn_json(&m));
        }
    }
    panic!("no answer to {req}");
}

/// A brief of `subject` with `slots`, asked by `asker` in [`ROUND`]; the
/// whole answer body (`system`, `who`, the body list `hints` and the
/// `tool_result`). The answer text is a receipt line followed by JSON, so
/// parsing it as JSON gave `null` -- the body is what a pin asserts on.
pub async fn brief_as(
    h: &ColonyHandle,
    rx: &mut mpsc::Receiver<Message>,
    asker: &str,
    subject: &str,
    slots: Value,
) -> Value {
    let req = json!({"as": asker, "round": ROUND, "subject": subject, "slots": slots});
    h.send(to(
        "/asker",
        &meclaw_core::serde_json::to_string(&req).unwrap(),
    ))
    .await;
    let m = recv_route(rx, "answer").await;
    body_of(&m).clone()
}

/// One export part through the import lane; the receipt (`dump`) or the
/// refusal (`reject`), with its route.
pub async fn import_part(
    h: &ColonyHandle,
    rx: &mut mpsc::Receiver<Message>,
    part: Value,
) -> (String, Message) {
    h.send(to(
        "/importer",
        &meclaw_core::serde_json::to_string(&part).unwrap(),
    ))
    .await;
    for _ in 0..32 {
        let m = recv_bounded(rx)
            .await
            .unwrap_or_else(|| panic!("no receipt for the part {part}"));
        let route = hop_of(&m, "route");
        if route == "dump" || route == "reject" {
            return (route, m);
        }
    }
    panic!("no receipt for the part {part}");
}

/// A store read through the probe, returned as its rows.
pub async fn probe(h: &ColonyHandle, rx: &mut mpsc::Receiver<Message>, op: Value) -> Value {
    h.send(to(
        "/probe",
        &meclaw_core::serde_json::to_string(&op).unwrap(),
    ))
    .await;
    let m = recv_route(rx, "").await;
    turn_json(&m)
}

/// Every column of an `entries`/`protected_entries` row.
pub const ENTRY_COLUMNS: &[&str] = &[
    "id",
    "entity_ref",
    "class",
    "value",
    "origin",
    "status",
    "quote_ref",
    "told_by",
    "source_ref",
    "purpose",
    "release",
    "audience_set",
    "consent",
    "valid_from",
    "valid_until",
    "expires_at",
    "supersedes",
    "superseded_by",
    "proposal_id",
    "decided_by",
    "recorded_at",
];

/// The rows of `table` (`entries` or `protected_entries`) about `entity`.
pub async fn entries_of(
    h: &ColonyHandle,
    rx: &mut mpsc::Receiver<Message>,
    table: &str,
    entity: &str,
) -> Vec<Value> {
    let rows = probe(
        h,
        rx,
        json!({"operation": "select", "table": table, "columns": ENTRY_COLUMNS,
               "where": {"entity_ref": entity}, "limit": 100}),
    )
    .await;
    rows.as_array().cloned().unwrap_or_default()
}

/// A `json` column comes back as the TEXT the store kept; this parses it.
pub fn json_col(row: &Value, col: &str) -> Value {
    match &row[col] {
        Value::String(s) => {
            meclaw_core::serde_json::from_str(s).unwrap_or(Value::String(s.clone()))
        }
        other => other.clone(),
    }
}

/// A turn reference the way a proposal carries it: never the words.
pub fn quote_ref(turn: &str) -> Value {
    json!({"turn_id": turn, "session_id": "s-1", "episode_id": "ep-1"})
}

/// A proposal of one entry about [`PERSON`], said in the turn `turn`.
pub fn proposal(class: &str, text: &str, quote: &str, turn: &str) -> Value {
    json!({"op": "propose", "source_ref": format!("turn:{turn}"),
           "entity_ref": PERSON, "class": class, "value": {"text": text},
           "origin": "said", "quote_ref": quote_ref(turn), "quote": quote})
}

/// An entry the judge sets directly (`set_entry`), said in the turn `turn`.
pub fn judged_entry(class: &str, text: &str, turn: &str) -> Value {
    json!({"entity_ref": PERSON, "class": class, "value": {"text": text},
           "origin": "said", "quote_ref": quote_ref(turn),
           "purpose": ["conduct"], "release": "companion",
           "audience_set": ["member:alex"]})
}
/// An entry set by its owner or an operator (origin `set`), no turn behind it.
pub fn set_entry_of(class: &str, text: &str) -> Value {
    json!({"entity_ref": PERSON, "class": class, "value": {"text": text},
           "origin": "set", "purpose": ["conduct"], "release": "companion",
           "audience_set": ["member:alex"]})
}

/// A seed row of `classes` with every flag off but the ones named.
pub fn class_row(name: &str, protected: i64, internal: i64, direct: i64) -> Value {
    json!({"name": name, "protected": protected, "purpose_default": ["conduct"],
           "speaker_only": 0, "internal": internal, "direct": direct})
}

/// Every `entry_changed` among `msgs`, as its payload.
pub fn changes_in(msgs: &[Message]) -> Vec<Value> {
    msgs.iter()
        .filter(|m| hop_of(m, "route") == "entry_changed")
        .map(turn_json)
        .collect()
}
