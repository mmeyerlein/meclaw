//! GH #1552 (affinity 4.0.0, w4 akte, review fix round 1) -- `upsert_entity`
//! cannot make the caller the owner.
//!
//! WHY: the owner of a record may set entries of origin `set` beside the
//! judge, and who the owner is, the record says (`entities.owner_member`).
//! `upsert_entity` writes that record, so before this fix a caller named
//! itself in `owner_member` in one call and wrote a valid entry past the judge
//! in the next. Now the owner carries over from the newest row of the entity,
//! whatever its status; only the judge and the operator name another one,
//! anybody else is refused `identity_from_body` -- except for an entity that
//! never had a row, an entry or a proposal, which a caller may create as its
//! own (fix round 2: `gh1552_an_inactive_record_cannot_be_reclaimed`,
//! `gh1552_an_entity_with_entries_but_no_record_cannot_be_claimed`).

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

async fn owner_of(
    h: &meclaw_testing::ColonyHandle,
    rx: &mut tokio::sync::mpsc::Receiver<meclaw_core::Message>,
    entity: &str,
) -> Value {
    probe(
        h,
        rx,
        json!({"operation": "select", "table": "entities",
               "columns": ["entity_id", "owner_member", "display_name"],
               "where": {"entity_id": entity, "status": "active"}, "limit": 5}),
    )
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_upsert_cannot_make_the_caller_the_owner() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    // 1. The takeover: the stranger names itself the owner of the seeded person.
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
    let rows = owner_of(&h, &mut rx, PERSON).await;
    assert_eq!(rows[0]["owner_member"].as_str(), Some(OWNER), "{rows}");

    // 2. ... and the second step of it: past the judge with origin `set`.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        STRANGER,
        json!({"op": "set_entry", "entry": set_entry_of("taboo", "TAKEOVER-WORD"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(ack["reason_code"].as_str(), Some("not_allowed"), "{ack}");
    assert!(
        entries_of(&h, &mut rx, "entries", PERSON)
            .await
            .iter()
            .all(|r| !r.to_string().contains("TAKEOVER-WORD")),
        "no entry past the judge"
    );

    // 3. An upsert that names no owner keeps the one on record -- a row of the
    //    same entity is not an empty owner.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        json!({"op": "upsert_entity", "entity_id": PERSON, "kind": "person",
               "display_name": "Alex Kern"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = owner_of(&h, &mut rx, PERSON).await;
    assert_eq!(rows.as_array().map(|a| a.len()), Some(1), "{rows}");
    assert_eq!(
        rows[0]["owner_member"].as_str(),
        Some(OWNER),
        "the owner carries over: {rows}"
    );

    // 4. An entity nobody has heard of -- never a row, no entry, no proposal:
    //    the caller may name itself, nobody else. An entity that had a row of
    //    any status, or has entries without one, is not new (fix round 2).
    let (ack, _) = write_as(
        &h,
        &mut rx,
        STRANGER,
        json!({"op": "upsert_entity", "entity_id": "entity:dana", "kind": "person",
               "display_name": "Dana Moss", "owner_member": OWNER}),
    )
    .await;
    assert_eq!(
        ack["reason_code"].as_str(),
        Some("identity_from_body"),
        "{ack}"
    );
    let (ack, _) = write_as(
        &h,
        &mut rx,
        STRANGER,
        json!({"op": "upsert_entity", "entity_id": "entity:dana", "kind": "person",
               "display_name": "Dana Moss", "owner_member": STRANGER}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = owner_of(&h, &mut rx, "entity:dana").await;
    assert_eq!(rows[0]["owner_member"].as_str(), Some(STRANGER), "{rows}");

    // 5. The operator names another owner.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        "operator",
        json!({"op": "upsert_entity", "entity_id": PERSON, "kind": "person",
               "display_name": "Alex Kern", "owner_member": "member:robin"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = owner_of(&h, &mut rx, PERSON).await;
    assert_eq!(
        rows[0]["owner_member"].as_str(),
        Some("member:robin"),
        "{rows}"
    );
    h.shutdown().await;
}
