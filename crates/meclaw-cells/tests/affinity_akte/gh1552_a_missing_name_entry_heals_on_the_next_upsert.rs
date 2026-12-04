//! GH #1552 (affinity 4.0.0, w4 akte) -- a missing `name` entry heals on the
//! next upsert.
//!
//! WHY: an `upsert_entity` without a round writes the record but no `name`
//! entry (an entry's round is never read as everybody). A later upsert with a
//! round writes the entry, even with the same name: what decides is whether
//! the entity holds a current `name` entry, not whether the record already
//! said the name. Otherwise the person stayed nameless for the judge until a
//! rename.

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
async fn gh1552_a_missing_name_entry_heals_on_the_next_upsert() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let upsert = json!({"op": "upsert_entity", "entity_id": "entity:dana", "kind": "person",
                        "display_name": "Dana Moss", "owner_member": OWNER});
    let (ack, _) = write_in(&h, &mut rx, OWNER, "", upsert.clone()).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    assert!(names_of(&h, &mut rx, "entity:dana").await.is_empty());

    let (ack, _) = write_as(&h, &mut rx, OWNER, upsert.clone()).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = names_of(&h, &mut rx, "entity:dana").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(text(&rows[0]), "Dana Moss", "{rows:?}");
    assert_eq!(rows[0]["status"].as_str(), Some("valid"), "{rows:?}");
    assert_eq!(
        json_col(&rows[0], "audience_set"),
        json!(["agent:aiden", "member:alex"]),
        "{rows:?}"
    );

    // Healed once: the same name again writes nothing more.
    let (ack, _) = write_as(&h, &mut rx, OWNER, upsert).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    assert_eq!(names_of(&h, &mut rx, "entity:dana").await.len(), 1);
    h.shutdown().await;
}
