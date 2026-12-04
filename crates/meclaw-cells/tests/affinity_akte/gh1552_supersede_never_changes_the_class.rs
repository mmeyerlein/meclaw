//! GH #1552 (affinity 4.0.0, w4 akte) -- supersede never changes the class.
//!
//! WHY: a class decides where an entry lives (`entries` or `protected_entries`),
//! who may see it and how far it may be released. A new state of an entry that
//! names another class would move a fact past every one of those rules at once,
//! so `supersede_entry` refuses it (`class_change`) and both rows stay as they
//! were.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_supersede_never_changes_the_class() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": judged_entry("address_form", "formal address", "t-1"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let old = ack["id"].as_str().expect("entry id").to_string();
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "supersede_entry", "id": old,
               "entry": judged_entry("taboo", "formal address", "t-2"),
               "reason": "moved"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(ack["reason_code"].as_str(), Some("class_change"));
    let rows = entries_of(&h, &mut rx, "entries", PERSON).await;
    let mine: Vec<&Value> = rows.iter().filter(|r| r["id"] == old.as_str()).collect();
    assert_eq!(mine.len(), 1, "{rows:?}");
    assert_eq!(mine[0]["status"].as_str(), Some("valid"));
    assert_eq!(mine[0]["superseded_by"].as_str(), Some(""));
    assert!(rows.iter().all(|r| r["class"] != "taboo"), "{rows:?}");
    h.shutdown().await;
}
