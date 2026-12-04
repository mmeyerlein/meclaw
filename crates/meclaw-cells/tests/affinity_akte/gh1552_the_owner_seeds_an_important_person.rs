//! GH #1552 (affinity 4.0.0, w4 akte, OR-W4-29 b) -- the owner seeds an
//! important person.
//!
//! WHY: contract change 3. A speaker-only class that is NOT protected (today
//! `important_person`) may be set with origin `set` by the owner of the entity
//! -- the seed writes through the member's door as `member:<m>` -- and by the
//! operator. Who the owner is, the record says; the actor comes from the edge.
//! The entry is valid and keeps the `source_ref` the seed gave it.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_the_owner_seeds_an_important_person() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let mut e = set_entry_of("important_person", "SEED-PERSON daughter Mia");
    e["entity_ref"] = json!("entity:alex");
    e["source_ref"] = json!("operator-seed");
    let set = json!({"op": "set_entry", "entry": e, "status": "valid"});
    let (ack, _) = write_as(&h, &mut rx, OWNER, set).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows: Vec<Value> = entries_of(&h, &mut rx, "entries", PERSON)
        .await
        .into_iter()
        .filter(|r| r["class"].as_str() == Some("important_person"))
        .collect();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["status"].as_str(), Some("valid"), "{rows:?}");
    assert_eq!(rows[0]["origin"].as_str(), Some("set"), "{rows:?}");
    assert_eq!(rows[0]["decided_by"].as_str(), Some(OWNER), "{rows:?}");
    assert_eq!(
        rows[0]["source_ref"].as_str(),
        Some("operator-seed"),
        "{rows:?}"
    );
    h.shutdown().await;
}
