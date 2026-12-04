//! GH #1552 (affinity 4.0.0, w4 akte, review fix round 2) -- an entity with
//! entries but no record cannot be claimed.
//!
//! WHY: `propose` and the judge's ops need no `entities` row, so a third
//! person the member told about has entries and no record. Until fix round 2
//! anybody could name itself the owner of such an entity as if it were new,
//! and then replace the judge's entries with its own (`replace_entries`,
//! origin `set`). A caller names itself the owner only of an entity that
//! never had a row, no entry and no proposal; anything else is refused
//! `identity_from_body`, and the judge's entry is read back unchanged.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

const QUINN: &str = "entity:quinn";
const PAT: &str = "entity:pat";

fn claim(entity: &str, name: &str) -> Value {
    json!({"op": "upsert_entity", "entity_id": entity, "kind": "person",
           "display_name": name, "owner_member": STRANGER})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_an_entity_with_entries_but_no_record_cannot_be_claimed() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    // A third person the member told about: the judge's entry, no record.
    let mut told = judged_entry("hint", "QUINN-WORD", "t-1");
    told["entity_ref"] = json!(QUINN);
    told["origin"] = json!("reported");
    told["told_by"] = json!(OWNER);
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": told, "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let records = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "entities", "columns": ["entity_id"],
               "where": {"entity_id": QUINN}, "limit": 5}),
    )
    .await;
    assert_eq!(
        records.as_array().map(Vec::len),
        Some(0),
        "no record: {records}"
    );

    // 1. The claim and the write past the judge are both refused.
    let (ack, _) = write_as(&h, &mut rx, STRANGER, claim(QUINN, "Quinn Reed")).await;
    assert_eq!(
        ack["reason_code"].as_str(),
        Some("identity_from_body"),
        "{ack}"
    );
    let (ack, _) = write_as(
        &h,
        &mut rx,
        STRANGER,
        json!({"op": "replace_entries", "entity_ref": QUINN, "class": "hint",
               "entries": [{"value": {"text": "STRANGE-WORD"}, "purpose": ["conduct"],
                            "release": "companion", "audience_set": ["member:alex"]}]}),
    )
    .await;
    assert_eq!(ack["reason_code"].as_str(), Some("not_allowed"), "{ack}");
    let rows = entries_of(&h, &mut rx, "entries", QUINN).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["status"].as_str(), Some("valid"), "{rows:?}");
    assert!(
        rows[0].to_string().contains("QUINN-WORD"),
        "the judge's entry stays: {rows:?}"
    );

    // 2. A fact still waiting for the judge counts as well.
    let mut waiting = proposal("hint", "PAT-WORD", "Pat likes tea", "t-2");
    waiting["entity_ref"] = json!(PAT);
    let (ack, _) = write_as(&h, &mut rx, OWNER, waiting).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let (ack, _) = write_as(&h, &mut rx, STRANGER, claim(PAT, "Pat Lane")).await;
    assert_eq!(
        ack["reason_code"].as_str(),
        Some("identity_from_body"),
        "{ack}"
    );

    // 3. An entity nobody has heard of is the caller's to create as its own.
    let (ack, _) = write_as(&h, &mut rx, STRANGER, claim("entity:dana", "Dana Moss")).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let owner = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "entities", "columns": ["owner_member"],
               "where": {"entity_id": "entity:dana"}, "limit": 5}),
    )
    .await;
    assert_eq!(owner[0]["owner_member"].as_str(), Some(STRANGER), "{owner}");
    h.shutdown().await;
}
