//! GH #1552 (affinity 4.0.0, w4 akte, OR-W4-29 b) -- a protected class needs
//! the judge and a consent.
//!
//! WHY: contract change 3 opens `set_entry` of the owner and the operator for
//! a speaker-only class that is NOT protected. A protected class (allergy,
//! medication, condition, limitation) stays the person's own: owner and
//! operator are refused `protected_only_by_the_person`, and only the judge's
//! `assert_entry` with the question asked (`consent`) creates it.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_protected_class_needs_the_judge_and_a_consent() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let consent = json!({"wording": "may I keep that in mind?", "at": "2026-11-16T08:00:00Z"});
    for class in ["allergy", "medication", "condition", "limitation"] {
        for actor in [OWNER, "operator"] {
            let mut e = set_entry_of(class, "SET-HEALTH");
            e["source_ref"] = json!("operator-seed");
            let (ack, _) = write_as(
                &h,
                &mut rx,
                actor,
                json!({"op": "set_entry", "entry": e, "status": "valid"}),
            )
            .await;
            assert_eq!(
                ack["outcome"].as_str(),
                Some("rejected"),
                "{class} {actor}: {ack}"
            );
            assert_eq!(
                ack["reason_code"].as_str(),
                Some("protected_only_by_the_person"),
                "{class} {actor}: {ack}"
            );
        }
        let (ack, _) = write_as(
            &h,
            &mut rx,
            JUDGE,
            json!({"op": "assert_entry", "entry": judged_entry(class, "JUDGE-HEALTH", "t-1"),
                   "status": "valid", "consent": consent}),
        )
        .await;
        assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{class}: {ack}");
    }
    let rows = entries_of(&h, &mut rx, "protected_entries", PERSON).await;
    assert!(
        rows.iter().all(|r| !r.to_string().contains("SET-HEALTH")),
        "{rows:?}"
    );
    assert_eq!(
        rows.iter()
            .filter(
                |r| r.to_string().contains("JUDGE-HEALTH") && r["status"].as_str() == Some("valid")
            )
            .count(),
        4,
        "{rows:?}"
    );
    h.shutdown().await;
}
