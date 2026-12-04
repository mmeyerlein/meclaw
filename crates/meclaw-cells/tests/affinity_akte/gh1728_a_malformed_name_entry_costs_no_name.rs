//! GH #1728 -- a malformed name entry costs the agent no name.
//!
//! WHY: `enrol` said a dropped identity entry, but still enrolled what was
//! left of its class. With the one name entry malformed, the `upsert_entity`
//! carried the agent id as `display_name`: the gate retired the record that
//! held the name and wrote the agent id as the agent's name. With one part of
//! the name malformed, `replace_entries name` with the parts left retired the
//! part the manifest still meant. A mistake never costs what is held: a class
//! with a dropped entry is not replaced, and with a dropped name entry no
//! `upsert_entity` leaves. The error stays loud; the well-formed rest of the
//! class waits for the corrected manifest.
//!
//! The enrolment runs as the shipped `enrol` cell runs it, against a booted
//! affinity hive: every op goes through the gate's door as the agent itself,
//! and the gate's own acknowledgement drives the next step.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;
// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use affinity_hive::*;
use assemble_cell::run_cell;
use meclaw_core::serde_json::{Value, json};

const ENROL: &str = "templates/simple-agent/enrol/config.json";
const AGENT: &str = "agent:aiden";
const ENTITY: &str = "entity:aiden";

/// One run of the shipped `enrol` cell, off the runtime's workers.
async fn enrol_run(entries: &Value, doc: Value) -> Vec<Value> {
    let over = [
        ("agent_id".to_string(), json!("aiden")),
        ("identity_entries".to_string(), entries.clone()),
    ];
    tokio::task::spawn_blocking(move || {
        let over: Vec<(&str, Value)> = over.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        run_cell(ENROL, &over, doc).0
    })
    .await
    .expect("the enrol run")
}

/// One enrolment from the boot receipt on: every entity and entry op goes to
/// the gate as the agent, the gate's ack goes back to `enrol`. The chain is
/// followed up to the releases (they name no name). Returns the ops that
/// reached the gate and the errors `enrol` said on the rim.
async fn enrol_into(
    h: &meclaw_testing::ColonyHandle,
    rx: &mut tokio::sync::mpsc::Receiver<meclaw_core::Message>,
    entries: Value,
) -> (Vec<Value>, Vec<Value>) {
    let boot = json!({"header": {"hop": {"route": "mutation_committed", "form": "boot"},
                                 "context": {}},
                      "messages": []});
    let mut pending = enrol_run(&entries, boot).await;
    let (mut ops, mut errors) = (Vec::new(), Vec::new());
    for _ in 0..16 {
        if pending.is_empty() {
            return (ops, errors);
        }
        let msg = pending.remove(0);
        if msg["header"]["route"] == "error" {
            errors.push(msg);
            continue;
        }
        assert_eq!(msg["header"]["route"], "affinity_propose", "{msg}");
        let op: Value =
            meclaw_core::serde_json::from_str(msg["messages"][0]["text"].as_str().unwrap())
                .unwrap();
        if !matches!(op["op"].as_str(), Some("upsert_entity" | "replace_entries")) {
            continue;
        }
        let (ack, _) = write_as(h, rx, AGENT, op.clone()).await;
        assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{op}: {ack}");
        ops.push(op);
        let step = msg["header"]["sa_enrol"].clone();
        let back = json!({"header": {"hop": {"route": "in_propose_ack",
                                             "outcome": ack["outcome"],
                                             "reason_code": ack["reason_code"]},
                                     "context": {"sa_enrol": step}},
                          "messages": []});
        pending.extend(enrol_run(&entries, back).await);
    }
    panic!("the enrolment never ended: {ops:?}");
}

/// The `name` rows of the agent that are current, as (id, part, text).
async fn current_names(
    h: &meclaw_testing::ColonyHandle,
    rx: &mut tokio::sync::mpsc::Receiver<meclaw_core::Message>,
) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = entries_of(h, rx, "entries", ENTITY)
        .await
        .iter()
        .filter(|r| r["class"].as_str() == Some("name") && r["status"].as_str() == Some("valid"))
        .map(|r| {
            let v = json_col(r, "value");
            (
                r["id"].as_str().unwrap_or("").to_string(),
                v["part"].as_str().unwrap_or("").to_string(),
                v["text"].as_str().unwrap_or("").to_string(),
            )
        })
        .collect();
    out.sort();
    out
}

/// The `display_name` of every active record of the agent.
async fn records(
    h: &meclaw_testing::ColonyHandle,
    rx: &mut tokio::sync::mpsc::Receiver<meclaw_core::Message>,
) -> Vec<String> {
    let rows = probe(
        h,
        rx,
        json!({"operation": "select", "table": "entities",
               "columns": ["display_name", "status"],
               "where": {"entity_id": ENTITY, "status": "active"}, "limit": 50}),
    )
    .await;
    rows.as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|r| r["display_name"].as_str().unwrap_or("").to_string())
        .collect()
}

fn said_once(errors: &[Value]) {
    assert_eq!(errors.len(), 1, "one error on the rim: {errors:?}");
    assert_eq!(
        errors[0]["error"]["reason_code"], "identity_entry_invalid",
        "{errors:?}"
    );
}

fn first_last() -> Value {
    json!([
        {"class": "name", "value": {"part": "first", "text": "Aiden"}},
        {"class": "name", "value": {"part": "last", "text": "Quill"}},
        {"class": "core", "value": {"text": "Answer in two sentences."}}
    ])
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_a_name_entry_without_its_part_keeps_record_and_name() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    if !repo(ENROL).is_file() {
        return;
    }
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let (_, errors) = enrol_into(&h, &mut rx, first_last()).await;
    assert!(errors.is_empty(), "{errors:?}");
    let names = current_names(&h, &mut rx).await;
    assert!(
        names.iter().any(|(_, p, t)| p == "last" && t == "Quill"),
        "the first enrolment names the agent: {names:?}"
    );
    assert_eq!(records(&h, &mut rx).await, vec!["Aiden Quill".to_string()]);

    // The one name entry names no part; the core entry is well-formed.
    let (ops, errors) = enrol_into(
        &h,
        &mut rx,
        json!([
            {"class": "name", "value": {"text": "Aiden"}},
            {"class": "core", "value": {"text": "Answer in three sentences."}}
        ]),
    )
    .await;
    said_once(&errors);
    assert!(
        !ops.iter().any(|o| o["op"] == "upsert_entity"),
        "no record without its name leaves: {ops:?}"
    );
    assert!(
        !ops.iter()
            .any(|o| o["op"] == "replace_entries" && o["class"] == "name"),
        "{ops:?}"
    );
    assert!(
        ops.iter()
            .any(|o| o["op"] == "replace_entries" && o["class"] == "core"),
        "the well-formed class enrols: {ops:?}"
    );
    // Read back: the record and every name row stand as they were.
    assert_eq!(
        records(&h, &mut rx).await,
        vec!["Aiden Quill".to_string()],
        "the record keeps its name"
    );
    assert_eq!(current_names(&h, &mut rx).await, names);
    h.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_a_malformed_last_name_keeps_the_name_class() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    if !repo(ENROL).is_file() {
        return;
    }
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let (_, errors) = enrol_into(&h, &mut rx, first_last()).await;
    assert!(errors.is_empty(), "{errors:?}");
    let names = current_names(&h, &mut rx).await;

    // The first name is well-formed, the last one has no text.
    let (ops, errors) = enrol_into(
        &h,
        &mut rx,
        json!([
            {"class": "name", "value": {"part": "first", "text": "Aiden"}},
            {"class": "name", "value": {"part": "last", "text": "  "}},
            {"class": "core", "value": {"text": "Answer in two sentences."}}
        ]),
    )
    .await;
    said_once(&errors);
    assert!(
        !ops.iter()
            .any(|o| o["op"] == "replace_entries" && o["class"] == "name"),
        "a class with a dropped entry is not replaced: {ops:?}"
    );
    // Read back: the last name is still current, the record still says it.
    let now = current_names(&h, &mut rx).await;
    assert!(
        now.iter().any(|(_, p, t)| p == "last" && t == "Quill"),
        "the last name stays valid: {now:?}"
    );
    assert_eq!(now, names);
    assert_eq!(records(&h, &mut rx).await, vec!["Aiden Quill".to_string()]);
    h.shutdown().await;
}
