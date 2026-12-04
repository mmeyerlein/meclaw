//! GH #1552 (affinity 4.0.0, w4 akte, OR-W4-29 b) -- a role cannot set an
//! important person.
//!
//! WHY: the door of contract change 3 is for the owner and the operator only.
//! A role is neither: `set_entry` with origin `set` is refused `not_allowed`
//! (contract 3, the code of `set_entry` for somebody who may not set), and a
//! body that names an actor is refused before anything is read. A role that
//! claimed a new entity is its owner on record, but not a member: the seed
//! door stays shut (`protected_only_by_the_person`).

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_role_cannot_set_an_important_person() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let mut e = set_entry_of("important_person", "SEED-PERSON daughter Mia");
    e["entity_ref"] = json!("entity:alex");
    e["source_ref"] = json!("operator-seed");
    let set = json!({"op": "set_entry", "entry": e, "status": "valid"});
    let (ack, _) = write_as(&h, &mut rx, "agent:counselor", set.clone()).await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(ack["reason_code"].as_str(), Some("not_allowed"), "{ack}");
    // The actor is edge truth: naming the owner in the body does not help.
    let mut forged = set;
    forged["actor"] = json!(OWNER);
    let (ack, _) = write_as(&h, &mut rx, "agent:counselor", forged).await;
    assert_eq!(
        ack["reason_code"].as_str(),
        Some("identity_from_body"),
        "{ack}"
    );
    let rows = entries_of(&h, &mut rx, "entries", "entity:alex").await;
    assert!(
        rows.iter()
            .all(|r: &Value| !r.to_string().contains("SEED-PERSON")),
        "{rows:?}"
    );

    // The role claims a new entity: it is the owner on record now.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        "agent:counselor",
        json!({"op": "upsert_entity", "entity_id": "entity:mia", "kind": "person",
               "display_name": "Mia", "owner_member": "agent:counselor"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let mut e = set_entry_of("important_person", "SEED-CLAIM daughter Mia");
    e["entity_ref"] = json!("entity:mia");
    let (ack, _) = write_as(
        &h,
        &mut rx,
        "agent:counselor",
        json!({"op": "set_entry", "entry": e, "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(
        ack["reason_code"].as_str(),
        Some("protected_only_by_the_person"),
        "{ack}"
    );
    let rows = entries_of(&h, &mut rx, "entries", "entity:mia").await;
    assert!(
        rows.iter()
            .all(|r: &Value| !r.to_string().contains("SEED-CLAIM")),
        "{rows:?}"
    );
    h.shutdown().await;
}
