//! GH #1552 (affinity 4.0.0, w4 akte, contract 4, OR-D51-18) -- forget leaves a
//! tombstone and an audit row.
//!
//! WHY: a person may ask that a fact be forgotten. The value goes -- not a
//! word of it stays in the row or in the audit -- but the id stays as a
//! tombstone with status `forgotten`, and an audit row names the id, so the
//! record can still say THAT something was forgotten and when.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_forget_leaves_a_tombstone_and_an_audit_row() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry",
               "entry": judged_entry("biography", "SECRET-WORD worked as a pilot", "t-1"),
               "status": "valid"}),
    )
    .await;
    let id = ack["id"].as_str().expect("entry id").to_string();
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "forget_entry", "id": id, "reason": "asked to forget"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");

    let rows = entries_of(&h, &mut rx, "entries", PERSON).await;
    let mine: Vec<&Value> = rows.iter().filter(|r| r["id"] == id.as_str()).collect();
    assert_eq!(mine.len(), 1, "the id stays as a tombstone: {rows:?}");
    assert_eq!(mine[0]["status"].as_str(), Some("forgotten"));
    let audit = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "audit",
               "columns": ["action", "subject", "outcome", "detail"],
               "where": {"subject": id.clone()}, "limit": 20}),
    )
    .await;
    assert!(
        audit
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["action"] == "forget_entry" && r["outcome"] == "ok"),
        "an audit row names the forgotten id: {audit}"
    );
    let all = format!("{rows:?} {audit}");
    assert!(
        !all.contains("SECRET-WORD"),
        "the value is gone everywhere: {all}"
    );

    h.shutdown().await;
}
