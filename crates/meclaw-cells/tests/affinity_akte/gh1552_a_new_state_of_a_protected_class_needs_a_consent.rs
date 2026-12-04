//! GH #1552 (affinity 4.0.0, w4 akte, OR-W4-35) -- a new state of a protected
//! class needs a consent.
//!
//! WHY: a protected fact enters the record the immediate way only with the
//! question the person answered (R-51-3, `assert_entry` -> `missing_consent`).
//! `supersede_entry` with a new entry writes a new row of the same class; before
//! this fix it took a protected class without any consent wording, a way past
//! the rule of `assert_entry`. Now it is refused the same way, and the old row
//! is left as it was; with the consent the new state is written and carries it.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_new_state_of_a_protected_class_needs_a_consent() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let consent = json!({"wording": "may I keep that in mind?", "at": "2026-11-16T08:00:00Z"});
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "assert_entry", "entry": judged_entry("allergy", "OLD-ALLERGY", "t-1"),
               "status": "valid", "consent": consent}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let old = ack["id"].as_str().expect("entry id").to_string();

    // (a) Without a consent: refused, the old row untouched.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "supersede_entry", "id": old,
               "entry": judged_entry("allergy", "NO-CONSENT", "t-2"),
               "reason": "a new state"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(
        ack["reason_code"].as_str(),
        Some("missing_consent"),
        "{ack}"
    );
    let rows = entries_of(&h, &mut rx, "protected_entries", PERSON).await;
    assert!(
        rows.iter()
            .all(|r: &Value| !r.to_string().contains("NO-CONSENT")),
        "{rows:?}"
    );
    let o = rows
        .iter()
        .find(|r| r["id"] == old.as_str())
        .expect("old row");
    assert_eq!(o["status"].as_str(), Some("valid"), "{o}");
    assert_eq!(o["superseded_by"].as_str(), Some(""), "{o}");
    assert_eq!(
        json_col(o, "value")["text"].as_str(),
        Some("OLD-ALLERGY"),
        "{o}"
    );

    // (b) With the consent: the new state is valid and carries it.
    let mut entry = judged_entry("allergy", "WITH-CONSENT", "t-3");
    entry["consent"] = consent.clone();
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "supersede_entry", "id": old, "entry": entry, "reason": "a new state"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let new = ack["id"].as_str().expect("new id").to_string();
    let rows = entries_of(&h, &mut rx, "protected_entries", PERSON).await;
    let n = rows
        .iter()
        .find(|r| r["id"] == new.as_str())
        .expect("new row");
    assert_eq!(n["status"].as_str(), Some("valid"), "{n}");
    assert_eq!(n["supersedes"].as_str(), Some(old.as_str()), "{n}");
    assert_eq!(json_col(n, "consent")["wording"], consent["wording"], "{n}");
    let o = rows
        .iter()
        .find(|r| r["id"] == old.as_str())
        .expect("old row");
    assert_eq!(o["status"].as_str(), Some("superseded"), "{o}");
    assert_eq!(o["superseded_by"].as_str(), Some(new.as_str()), "{o}");
    h.shutdown().await;
}
