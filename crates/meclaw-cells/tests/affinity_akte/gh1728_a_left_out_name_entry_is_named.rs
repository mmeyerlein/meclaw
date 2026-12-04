//! GH #1728 (affinity 4.0.x) -- a name entry left out is named.
//!
//! WHY: `upsert_entity` writes a `name` entry for a new record. When the class
//! refused it, the record was written and the ack said `accepted` without a word,
//! so nobody learnt why the name never showed. The ack and the audit row now carry
//! `name_entry` with the reason.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_a_name_entry_left_out_is_named_in_the_ack() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    build_tree(&td, &root, Some(JUDGE), &[]);
    // A colony whose seed makes `name` a speaker-only class: the record's name
    // entry (origin `set`) cannot be written.
    let seed = td.path().join("main/affinity/store/seed/classes.jsonl");
    let text = std::fs::read_to_string(&seed).unwrap();
    let rows: Vec<String> = text
        .lines()
        .map(|l| {
            let mut v: Value = meclaw_core::serde_json::from_str(l).unwrap();
            if v["name"] == "name" {
                v["speaker_only"] = json!(1);
            }
            meclaw_core::serde_json::to_string(&v).unwrap()
        })
        .collect();
    std::fs::write(&seed, rows.join("\n") + "\n").unwrap();
    let (h, mut rx) = boot(&td).await;
    let (ack, _) = write_as(
        &h,
        &mut rx,
        "operator",
        json!({"op": "upsert_entity", "entity_id": "entity:dana", "kind": "person",
               "display_name": "Dana Reyes"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    assert_eq!(
        ack["name_entry"].as_str(),
        Some("protected_only_by_the_person"),
        "{ack}"
    );
    let audit = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "audit", "columns": ["detail"],
               "where": {"action": "upsert_entity", "subject": "entity:dana"}, "limit": 5}),
    )
    .await;
    assert!(
        audit.to_string().contains("protected_only_by_the_person"),
        "the audit row names it too: {audit}"
    );
    h.shutdown().await;
}
