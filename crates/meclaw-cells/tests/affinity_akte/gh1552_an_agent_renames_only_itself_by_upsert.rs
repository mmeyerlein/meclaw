//! GH #1552 (affinity 4.0.0, w4 akte) -- an agent renames itself by
//! `upsert_entity`, and no other entity.
//!
//! WHY: the `name` entry of an `upsert_entity` is a fact of origin `set`,
//! valid on arrival and read by the judge and by brief. Beside the owner of the
//! entity, the operator and the judge, an agent writes it about its own entity
//! (`agent:<id>` -> `entity:<id>`, the actor from the edge): its enrolment
//! sends a changed name as an `upsert_entity`, and a refusal there stopped the
//! whole enrolment. A record of somebody else keeps its name.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

/// The `name` rows of `entity` (every status).
async fn names_of(
    h: &meclaw_testing::ColonyHandle,
    rx: &mut tokio::sync::mpsc::Receiver<meclaw_core::Message>,
    entity: &str,
) -> Vec<Value> {
    entries_of(h, rx, "entries", entity)
        .await
        .into_iter()
        .filter(|r| r["class"].as_str() == Some("name"))
        .collect()
}

fn text(r: &Value) -> String {
    json_col(r, "value")["text"]
        .as_str()
        .unwrap_or("")
        .to_string()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_an_agent_renames_only_itself_by_upsert() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let upsert = |name: &str| {
        json!({"op": "upsert_entity", "entity_id": "entity:wren", "kind": "agent",
               "display_name": name})
    };

    // A new agent about itself: the record and its name entry.
    let (ack, _) = write_as(&h, &mut rx, "agent:wren", upsert("Wren")).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = names_of(&h, &mut rx, "entity:wren").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(text(&rows[0]), "Wren", "{rows:?}");
    let first = rows[0]["id"].as_str().unwrap_or("").to_string();

    // It renames itself: the new entry is valid, the old one superseded by it.
    let (ack, _) = write_as(&h, &mut rx, "agent:wren", upsert("Wren Vale")).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = names_of(&h, &mut rx, "entity:wren").await;
    let new = rows
        .iter()
        .find(|r| text(r) == "Wren Vale")
        .unwrap_or_else(|| panic!("the new name entry: {rows:?}"));
    assert_eq!(new["status"].as_str(), Some("valid"), "{rows:?}");
    assert_eq!(new["decided_by"].as_str(), Some("agent:wren"), "{rows:?}");
    let old = rows
        .iter()
        .find(|r| r["id"].as_str() == Some(first.as_str()))
        .expect("the old name entry");
    assert_eq!(old["status"].as_str(), Some("superseded"), "{rows:?}");
    assert_eq!(old["superseded_by"], new["id"], "{rows:?}");
    let recs = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "entities",
               "columns": ["display_name"], "where": {"entity_id": "entity:wren"},
               "limit": 50}),
    )
    .await;
    assert!(
        recs.to_string().contains("Wren Vale"),
        "the record is renamed: {recs}"
    );

    // Another entity -- the seeded agent its member owns -- keeps its name.
    let before = names_of(&h, &mut rx, "entity:aiden").await;
    let (ack, _) = write_as(
        &h,
        &mut rx,
        "agent:wren",
        json!({"op": "upsert_entity", "entity_id": "entity:aiden", "kind": "agent",
               "display_name": "STRANGE-NAME"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(ack["reason_code"].as_str(), Some("not_allowed"), "{ack}");
    assert_eq!(names_of(&h, &mut rx, "entity:aiden").await, before);

    // The enrolment's door stays: `replace_entries` of the agent about itself.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        "agent:wren",
        json!({"op": "replace_entries", "entity_ref": "entity:wren", "class": "name",
               "entries": [{"value": {"part": "first", "text": "Wren"}, "origin": "set",
                            "audience_set": ["agent:wren"]}]}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = names_of(&h, &mut rx, "entity:wren").await;
    let current: Vec<String> = rows
        .iter()
        .filter(|r| r["status"].as_str() == Some("valid"))
        .map(text)
        .collect();
    assert_eq!(current, vec!["Wren".to_string()], "{rows:?}");
    h.shutdown().await;
}
