//! GH #1552 (affinity 4.0.0, w4 akte) -- an internal class announces nothing.
//!
//! WHY: an internal class has no view, so a change of it has nobody to tell --
//! and an announcement would tell the edge THAT the judge keeps a note about the
//! person. A marker that becomes valid sends no `entry_changed`; an ordinary
//! class written right after it does, so the silence is the marker's own.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_an_internal_class_announces_nothing() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let mut marker = judged_entry("marker", "three late calls", "t-1");
    marker["origin"] = json!("measured");
    marker["value"] = json!({"text": "three late calls", "kind": "late_calls", "count": 3,
                             "observed_at": "2026-11-16"});
    let (ack, mut seen) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": marker, "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let (ack, more) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": judged_entry("hint", "likes tea", "t-2"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    seen.extend(more);
    if changes_in(&seen).is_empty() {
        seen.push(recv_route(&mut rx, "entry_changed").await);
    }
    let classes: Vec<String> = changes_in(&seen)
        .iter()
        .map(|c| c["class"].as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(classes, ["hint"], "the marker is silent, the hint is not");
    h.shutdown().await;
}
