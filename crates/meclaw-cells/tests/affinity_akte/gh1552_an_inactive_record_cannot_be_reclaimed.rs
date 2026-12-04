//! GH #1552 (affinity 4.0.0, w4 akte, review fix round 2) -- an inactive
//! record cannot be reclaimed.
//!
//! WHY: who owns an entity, the NEWEST row of it says, whatever its status.
//! Until fix round 2 the gate read the owner from the ACTIVE row alone, and
//! anybody with a door could set `status: inactive`: a stranger retired the
//! record, named itself the owner of the "new" entity in a second upsert and
//! replaced the judge's entries with its own in a third (`replace_entries`,
//! origin `set`). Now only the owner, the judge and the operator retire a
//! record (`not_allowed`), the owner of a retired record stays who it was
//! (`identity_from_body`), and the judge's entry is read back unchanged.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

fn upsert(owner: Option<&str>, status: &str) -> Value {
    let mut body = json!({"op": "upsert_entity", "entity_id": PERSON, "kind": "person",
                          "display_name": "Alex Kern", "status": status});
    if let Some(o) = owner {
        body["owner_member"] = json!(o);
    }
    body
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_an_inactive_record_cannot_be_reclaimed() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    // The judge's fact about the person.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": judged_entry("taboo", "JUDGE-WORD", "t-1"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");

    // 1. A stranger cannot retire somebody's record.
    let (ack, _) = write_as(&h, &mut rx, STRANGER, upsert(None, "inactive")).await;
    assert_eq!(ack["reason_code"].as_str(), Some("not_allowed"), "{ack}");

    // 2. The owner can -- and stays the owner of the retired record.
    let (ack, _) = write_as(&h, &mut rx, OWNER, upsert(None, "inactive")).await;
    assert_eq!(
        ack["outcome"].as_str(),
        Some("accepted"),
        "the owner retires: {ack}"
    );

    // 3. The takeover of the retired record: the stranger names itself ...
    let (ack, _) = write_as(&h, &mut rx, STRANGER, upsert(Some(STRANGER), "active")).await;
    assert_eq!(
        ack["reason_code"].as_str(),
        Some("identity_from_body"),
        "{ack}"
    );
    // ... and replaces the judge's entries past the judge.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        STRANGER,
        json!({"op": "replace_entries", "entity_ref": PERSON, "class": "taboo",
               "entries": [{"value": {"text": "STRANGE-WORD"}, "purpose": ["conduct"],
                            "release": "companion", "audience_set": ["member:alex"]}]}),
    )
    .await;
    assert_eq!(ack["reason_code"].as_str(), Some("not_allowed"), "{ack}");

    // The judge's entry is read back unchanged, nothing of the stranger's.
    let rows = entries_of(&h, &mut rx, "entries", PERSON).await;
    let judged: Vec<&Value> = rows
        .iter()
        .filter(|r| r.to_string().contains("JUDGE-WORD"))
        .collect();
    assert_eq!(judged.len(), 1, "{rows:?}");
    assert_eq!(judged[0]["status"].as_str(), Some("valid"), "{rows:?}");
    assert!(
        rows.iter().all(|r| !r.to_string().contains("STRANGE-WORD")),
        "no entry past the judge: {rows:?}"
    );
    // Every row of the record names the owner it always named.
    let records = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "entities",
               "columns": ["owner_member", "status"],
               "where": {"entity_id": PERSON}, "limit": 20}),
    )
    .await;
    let records = records.as_array().cloned().unwrap_or_default();
    assert!(!records.is_empty(), "the record is there");
    assert!(
        records.iter().all(|r| r["owner_member"] == OWNER),
        "the owner stays: {records:?}"
    );

    // 4. The owner of a retired record is still its owner: an entry of origin
    //    `set` goes through for it.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        json!({"op": "set_entry", "entry": set_entry_of("address_form", "OWNER-WORD"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(
        ack["outcome"].as_str(),
        Some("accepted"),
        "the owner on the newest row: {ack}"
    );
    h.shutdown().await;
}
