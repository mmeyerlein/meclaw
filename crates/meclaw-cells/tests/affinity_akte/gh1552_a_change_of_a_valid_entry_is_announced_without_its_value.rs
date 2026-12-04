//! GH #1552 (affinity 4.0.0, w4 akte) -- a change of a valid entry is announced without its value.
//!
//! WHY: whoever holds a view of the record (the brief of a subscriber, the
//! judge's next run) must learn that it moved, and must not learn it by being
//! sent the fact. When an entry of a class that is not internal becomes `valid`
//! or `confirmed`, or leaves that state, `entry_changed` goes out with the
//! entity and the class only, in the round of the entry; the receiver reads again
//! with `entries_query`.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::Message;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_change_of_a_valid_entry_is_announced_without_its_value() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let (ack, mut seen) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": judged_entry("hint", "SECRET-VALUE likes tea", "t-1"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let id = ack["id"].as_str().expect("entry id").to_string();
    if changes_in(&seen).is_empty() {
        seen.push(recv_route(&mut rx, "entry_changed").await);
    }
    let became: Vec<&Message> = seen
        .iter()
        .filter(|m| hop_of(m, "route") == "entry_changed")
        .collect();
    assert_eq!(became.len(), 1, "one announcement");
    let said = turn_json(became[0]);
    assert_eq!(said["entity_ref"].as_str(), Some(PERSON), "{said}");
    assert_eq!(said["class"].as_str(), Some("hint"), "{said}");
    assert!(
        !turn_text(became[0]).contains("SECRET-VALUE"),
        "no value: {said}"
    );
    assert_eq!(
        hop_of(became[0], "audience_set"),
        "[\"member:alex\"]",
        "in the round of the entry"
    );

    let (ack, mut seen) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "revoke_entry", "id": id, "reason": "taken back"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    if changes_in(&seen).is_empty() {
        seen.push(recv_route(&mut rx, "entry_changed").await);
    }
    let left = changes_in(&seen);
    assert_eq!(left.len(), 1, "leaving the valid state is announced too");
    assert_eq!(left[0]["class"].as_str(), Some("hint"));
    h.shutdown().await;
}
