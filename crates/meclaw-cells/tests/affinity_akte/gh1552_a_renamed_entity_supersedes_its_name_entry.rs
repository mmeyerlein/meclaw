//! GH #1552 (affinity 4.0.0, w4 akte, OR-W4-26) -- a renamed entity
//! supersedes its `name` entry.
//!
//! WHY: a new state is a new row, never an overwrite (contract 1). A change of
//! `display_name` writes a new `name` entry; the entry that carried the old
//! display name keeps its value and only moves to `superseded`, naming its
//! successor. Name parts the record never carried as a whole (the seeded
//! first, last and nickname of a person) stay as they are.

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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_renamed_entity_supersedes_its_name_entry() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let upsert = |name: &str| {
        json!({"op": "upsert_entity", "entity_id": "entity:dana", "kind": "person",
               "display_name": name, "owner_member": OWNER})
    };
    let (ack, _) = write_as(&h, &mut rx, OWNER, upsert("Dana Moss")).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let (ack, _) = write_as(&h, &mut rx, OWNER, upsert("Dana Berg")).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");

    let rows = names_of(&h, &mut rx, "entity:dana").await;
    assert_eq!(rows.len(), 2, "{rows:?}");
    let text = |r: &Value| {
        json_col(r, "value")["text"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    let old = rows
        .iter()
        .find(|r| text(r) == "Dana Moss")
        .expect("old row kept");
    let new = rows
        .iter()
        .find(|r| text(r) == "Dana Berg")
        .expect("new row");
    assert_eq!(old["status"].as_str(), Some("superseded"), "{old}");
    assert_eq!(old["superseded_by"], new["id"], "{old} -> {new}");
    assert_eq!(new["status"].as_str(), Some("valid"), "{new}");
    assert_eq!(new["supersedes"], old["id"], "{new}");
    assert_eq!(
        json_col(new, "value")["part"].as_str(),
        Some("nickname"),
        "{new}"
    );

    // A seeded person: its name parts stay, the new display name is added.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        json!({"op": "upsert_entity", "entity_id": PERSON, "kind": "person",
               "display_name": "Alex Kern-Berg"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = names_of(&h, &mut rx, PERSON).await;
    assert_eq!(
        rows.len(),
        4,
        "three seeded parts and the new one: {rows:?}"
    );
    assert!(
        rows.iter().all(|r| r["status"].as_str() == Some("valid")),
        "{rows:?}"
    );
    assert!(rows.iter().any(|r| text(r) == "Alex Kern-Berg"), "{rows:?}");
    h.shutdown().await;
}
