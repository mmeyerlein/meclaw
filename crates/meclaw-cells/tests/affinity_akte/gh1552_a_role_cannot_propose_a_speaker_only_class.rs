//! GH #1552 (affinity 4.0.0, w4 akte) -- a role cannot propose a speaker-only class.
//!
//! WHY: the safety facts (R-51-13) enter the record only the immediate way: the
//! person says it and confirms it audibly, and the judge asserts it
//! (`assert_entry`). A role that heard about an allergy or an important person
//! may not put it in the queue -- the proposal is refused
//! (`protected_only_by_the_person`) and no proposal row is written. The
//! operator's `set_entry` of a speaker-only class that is not protected
//! (OR-W4-29) opens no proposal door: an operator's proposal is refused too.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_role_cannot_propose_a_speaker_only_class() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    for class in [
        "allergy",
        "medication",
        "condition",
        "limitation",
        "important_person",
    ] {
        let (ack, _) = write_as(
            &h,
            &mut rx,
            "agent:counselor",
            proposal(class, "a safety fact", "it came up in a talk", "t-1"),
        )
        .await;
        assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{class}: {ack}");
        assert_eq!(
            ack["reason_code"].as_str(),
            Some("protected_only_by_the_person"),
            "{class}: {ack}"
        );
        let rows = probe(
            &h,
            &mut rx,
            json!({"operation": "select", "table": "proposals", "columns": ["id"],
                   "where": {"class": class}, "limit": 5}),
        )
        .await;
        assert_eq!(rows.as_array().map(|a| a.len()), Some(0), "{class}: {rows}");
    }
    // OR-W4-29: the operator's door for a speaker-only class that is not
    // protected is `set_entry` alone -- a proposal of it, even of origin
    // `set`, stays refused.
    let mut p = proposal("important_person", "a person", "it came up", "t-2");
    p["origin"] = json!("set");
    let (ack, _) = write_as(&h, &mut rx, "operator", p).await;
    assert_eq!(
        ack["reason_code"].as_str(),
        Some("protected_only_by_the_person"),
        "{ack}"
    );
    h.shutdown().await;
}
