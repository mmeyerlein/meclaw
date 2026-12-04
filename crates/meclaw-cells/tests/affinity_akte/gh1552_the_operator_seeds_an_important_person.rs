//! GH #1552 (affinity 4.0.0, w4 akte, OR-W4-29) -- the operator seeds an
//! important person.
//!
//! WHY: contract change 3. A class that is `speaker_only` but NOT protected
//! (today `important_person`) may be set by the operator with origin `set` --
//! the seed of a colony names the people around a member before anybody spoke.
//! The criterion is read from the class row (`speaker_only` and not
//! `protected`), never from a list of names. The entry is valid and keeps the
//! `source_ref` the operator gave it.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_the_operator_seeds_an_important_person() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let mut e = set_entry_of("important_person", "SEED-PERSON daughter Mia");
    e["source_ref"] = json!("operator-seed");
    let (ack, _) = write_as(
        &h,
        &mut rx,
        "operator",
        json!({"op": "set_entry", "entry": e, "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows: Vec<Value> = entries_of(&h, &mut rx, "entries", PERSON)
        .await
        .into_iter()
        .filter(|r| r["class"].as_str() == Some("important_person"))
        .collect();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["status"].as_str(), Some("valid"), "{rows:?}");
    assert_eq!(rows[0]["origin"].as_str(), Some("set"), "{rows:?}");
    assert_eq!(
        rows[0]["source_ref"].as_str(),
        Some("operator-seed"),
        "{rows:?}"
    );
    assert!(
        json_col(&rows[0], "value")
            .to_string()
            .contains("SEED-PERSON"),
        "{rows:?}"
    );
    h.shutdown().await;
}
