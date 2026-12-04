//! GH #1552 (affinity 4.0.0, w4 akte, contract 2) -- an unknown class is refused.
//!
//! WHY: the classes are a closed vocabulary held in the `classes` table. A
//! class nobody seeded is refused `unknown_class` on every way in -- a
//! proposal and a judge's own entry alike -- and nothing is written.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_an_unknown_class_is_refused() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        proposal("horoscope", "is a lion", "I am a leo", "t-1"),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(ack["reason_code"].as_str(), Some("unknown_class"));
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": judged_entry("horoscope", "is a lion", "t-1"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(ack["reason_code"].as_str(), Some("unknown_class"), "{ack}");

    let props = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "proposals", "columns": ["id"],
               "where": {"class": "horoscope"}, "limit": 5}),
    )
    .await;
    assert_eq!(props.as_array().map(|a| a.len()), Some(0), "{props}");
    assert!(
        entries_of(&h, &mut rx, "entries", PERSON)
            .await
            .iter()
            .all(|r| r["class"] != "horoscope")
    );
    h.shutdown().await;
}
