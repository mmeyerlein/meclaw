//! GH #1728 (affinity 4.0.x) -- the same identity again writes nothing.
//!
//! WHY: an agent enrols on every boot with one `replace_entries` per class. Each
//! one superseded the rows of the boot before and wrote the same values again, so
//! the history grew by every boot and every reader was woken (`entry_changed`).
//! The same values in the same rounds now write nothing and answer
//! `{"replaced": 0, "unchanged": true}`. Only the same row in every column a
//! replace sets: a new release, purpose, validity or consent, or a current row
//! that is only a hypothesis, is a change and is written.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_the_same_identity_again_writes_nothing() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let replace = json!({"op": "replace_entries", "entity_ref": PERSON, "class": "address_form",
                         "entries": [{"value": {"text": "SAME-WORD"}, "origin": "set"}]});
    let (first, seen) = write_as(&h, &mut rx, "operator", replace.clone()).await;
    assert_eq!(first["outcome"].as_str(), Some("accepted"), "{first}");
    assert_eq!(changes_in(&seen).len(), 1, "the first one is announced");
    let (again, seen) = write_as(&h, &mut rx, "operator", replace).await;
    assert_eq!(again["outcome"].as_str(), Some("accepted"), "{again}");
    assert_eq!(again["replaced"].as_i64(), Some(0), "{again}");
    assert_eq!(again["unchanged"].as_bool(), Some(true), "{again}");
    assert!(
        changes_in(&seen).is_empty(),
        "nothing changed, nobody woken"
    );
    let rows: Vec<Value> = entries_of(&h, &mut rx, "entries", PERSON)
        .await
        .into_iter()
        .filter(|r| r["class"].as_str() == Some("address_form"))
        .collect();
    assert_eq!(rows.len(), 1, "no second row: {rows:?}");
    assert_eq!(rows[0]["status"].as_str(), Some("valid"), "{rows:?}");
    h.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_the_same_value_with_a_new_release_is_written() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let replace = |release: &str| {
        json!({"op": "replace_entries", "entity_ref": PERSON, "class": "address_form",
               "entries": [{"value": {"text": "SAME-WORD"}, "origin": "set",
                            "release": release}]})
    };
    let (first, _) = write_as(&h, &mut rx, "operator", replace("companion")).await;
    assert_eq!(first["outcome"].as_str(), Some("accepted"), "{first}");
    let (again, _) = write_as(&h, &mut rx, "operator", replace("matching")).await;
    assert_eq!(again["outcome"].as_str(), Some("accepted"), "{again}");
    assert_eq!(
        again["replaced"].as_i64(),
        Some(1),
        "a new release is a change: {again}"
    );
    assert!(again.get("unchanged").is_none(), "{again}");
    let rows: Vec<Value> = entries_of(&h, &mut rx, "entries", PERSON)
        .await
        .into_iter()
        .filter(|r| r["class"].as_str() == Some("address_form"))
        .collect();
    let valid: Vec<&Value> = rows
        .iter()
        .filter(|r| r["status"].as_str() == Some("valid"))
        .collect();
    assert_eq!(valid.len(), 1, "{rows:?}");
    assert_eq!(
        valid[0]["release"].as_str(),
        Some("matching"),
        "the new row carries the new release: {rows:?}"
    );
    h.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_the_same_value_over_a_hypothesis_is_written_valid() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let (ack, _) = write_as(
        &h,
        &mut rx,
        "operator",
        json!({"op": "set_entry", "status": "hypothesis",
               "entry": set_entry_of("address_form", "SAME-WORD")}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let (again, _) = write_as(
        &h,
        &mut rx,
        "operator",
        json!({"op": "replace_entries", "entity_ref": PERSON, "class": "address_form",
               "entries": [{"value": {"text": "SAME-WORD"}, "origin": "set",
                            "purpose": ["conduct"], "release": "companion",
                            "audience_set": ["member:alex"]}]}),
    )
    .await;
    assert_eq!(again["outcome"].as_str(), Some("accepted"), "{again}");
    assert_eq!(
        again["replaced"].as_i64(),
        Some(1),
        "a hypothesis is not valid: {again}"
    );
    let rows: Vec<Value> = entries_of(&h, &mut rx, "entries", PERSON)
        .await
        .into_iter()
        .filter(|r| r["class"].as_str() == Some("address_form"))
        .collect();
    let current: Vec<&str> = rows
        .iter()
        .filter_map(|r| r["status"].as_str())
        .filter(|s| *s != "superseded")
        .collect();
    assert_eq!(current, ["valid"], "{rows:?}");
    h.shutdown().await;
}
