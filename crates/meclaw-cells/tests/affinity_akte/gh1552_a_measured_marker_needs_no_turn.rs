//! GH #1552 (affinity 4.0.0, w4 akte) -- a measured marker needs no turn.
//!
//! WHY: a proposal needs a reference to the turn it was heard in, or nobody can
//! check it (`missing_quote_ref`). A counted marker (`marker`, origin
//! `measured`: three late calls this week) was never said in any turn; it is
//! the one proposal that is taken without a reference. The same marker as a
//! quote (`said`), and any other class counted, still needs one.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_measured_marker_needs_no_turn() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let counted = |class: &str, origin: &str| {
        json!({"op": "propose", "source_ref": "counter:week", "entity_ref": PERSON,
               "class": class, "origin": origin,
               "value": {"text": "three late calls", "kind": "late_calls", "count": 3,
                         "observed_at": "2026-11-16"}})
    };
    let (ack, _) = write_as(
        &h,
        &mut rx,
        "agent:counselor",
        counted("marker", "measured"),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    assert_eq!(ack["status"].as_str(), Some("open"), "{ack}");
    for (class, origin) in [("marker", "said"), ("hint", "measured")] {
        let (ack, _) = write_as(&h, &mut rx, "agent:counselor", counted(class, origin)).await;
        assert_eq!(
            ack["outcome"].as_str(),
            Some("rejected"),
            "{class}/{origin}: {ack}"
        );
        assert_eq!(
            ack["reason_code"].as_str(),
            Some("missing_quote_ref"),
            "{class}/{origin}: {ack}"
        );
    }
    h.shutdown().await;
}
