//! GH #1552 (affinity 4.0.0, w4 akte) -- a rename without a round heals on
//! the next upsert with one.
//!
//! WHY: an `upsert_entity` without a round writes the record but no `name`
//! entry. When it renamed the entity, the entry of the old name stayed
//! current, and the next call with a round and the same new name saw a
//! current `name` entry and wrote nothing: the judge and brief kept reading
//! the old name. The entry of a name the record carried before is superseded
//! by the next call with a round, the same name included.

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
async fn gh1552_a_rename_without_a_round_heals_on_the_next_upsert() {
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
    let rows = names_of(&h, &mut rx, "entity:dana").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    let moss = rows[0]["id"].as_str().unwrap_or("").to_string();

    // The rename without a round: the record moves, no entry is written.
    let (ack, _) = write_in(&h, &mut rx, OWNER, "", upsert("Dana Berg")).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    assert_eq!(names_of(&h, &mut rx, "entity:dana").await.len(), 1);

    // The same new name with a round: the entry of the new name, valid, and the
    // old one superseded by it.
    let (ack, _) = write_as(&h, &mut rx, OWNER, upsert("Dana Berg")).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = names_of(&h, &mut rx, "entity:dana").await;
    let current: Vec<String> = rows
        .iter()
        .filter(|r| r["status"].as_str() == Some("valid"))
        .map(text)
        .collect();
    assert_eq!(current, vec!["Dana Berg".to_string()], "{rows:?}");
    let berg = rows
        .iter()
        .find(|r| text(r) == "Dana Berg")
        .expect("the entry of the new name");
    let old = rows
        .iter()
        .find(|r| r["id"].as_str() == Some(moss.as_str()))
        .expect("the entry of the old name");
    assert_eq!(old["status"].as_str(), Some("superseded"), "{rows:?}");
    assert_eq!(old["superseded_by"], berg["id"], "{rows:?}");

    // Healed once: the same name again writes nothing more.
    let (ack, _) = write_as(&h, &mut rx, OWNER, upsert("Dana Berg")).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    assert_eq!(names_of(&h, &mut rx, "entity:dana").await.len(), 2);
    h.shutdown().await;
}
