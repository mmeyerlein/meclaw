//! GH #1552 (affinity 4.0.0, w4 akte) -- the owner never comes from the body.
//!
//! WHY: besides the judge, the owner of a record may set an entry of origin
//! `set` (a name, a form of address). WHO the owner is, the record says
//! (`entities.owner_member`), and who is asking, the edge says; a body is
//! model-writable, so an `owner_member` or an `actor` in it is never read as
//! either. A stranger is refused `not_allowed` whatever its body claims, and the
//! owner of the seeded person is let through. The record is body-writable
//! through `upsert_entity`, so the pin covers that door too: a stranger that
//! names itself `owner_member` there is refused `identity_from_body`
//! (contract 3), and the owner on the record stays who it was.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_the_owner_never_comes_from_the_body() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let mut forged = set_entry_of("address_form", "first name basis");
    forged["owner_member"] = json!(STRANGER);
    for body in [
        json!({"op": "set_entry", "entry": forged, "status": "valid"}),
        json!({"op": "set_entry", "entry": set_entry_of("address_form", "first name basis"),
               "status": "valid", "owner_member": STRANGER}),
    ] {
        let (ack, _) = write_as(&h, &mut rx, STRANGER, body.clone()).await;
        assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{body}: {ack}");
        assert_eq!(
            ack["reason_code"].as_str(),
            Some("not_allowed"),
            "{body}: {ack}"
        );
    }
    let (ack, _) = write_as(
        &h,
        &mut rx,
        STRANGER,
        json!({"op": "upsert_entity", "entity_id": PERSON, "kind": "person",
               "display_name": "Alex Kern", "owner_member": STRANGER}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(
        ack["reason_code"].as_str(),
        Some("identity_from_body"),
        "{ack}"
    );
    let owner = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "entities", "columns": ["owner_member"],
               "where": {"entity_id": PERSON, "status": "active"}, "limit": 5}),
    )
    .await;
    assert_eq!(owner[0]["owner_member"].as_str(), Some(OWNER), "{owner}");
    assert!(
        entries_of(&h, &mut rx, "entries", PERSON)
            .await
            .iter()
            .all(|r| r["class"] != "address_form"),
        "a refused write leaves nothing"
    );

    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        json!({"op": "set_entry", "entry": set_entry_of("address_form", "first name basis"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(
        ack["outcome"].as_str(),
        Some("accepted"),
        "the owner on the record: {ack}"
    );
    h.shutdown().await;
}
