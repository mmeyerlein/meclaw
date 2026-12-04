//! GH #1728 (affinity 4.0.x) -- a lane state over its cap is refused, in the open.
//!
//! WHY: a lane that reads before it writes carries its state on the hop
//! (`carry`), and nothing bounded it: a read of 500 entries put about half a
//! megabyte into a header the substrate never moves out as a blob and no
//! mailbox cap counts. The gate now measures the carry it writes against
//! `carry_max_bytes`; an act whose state does not fit is refused
//! (`carry_too_large`) with an audit row, and nothing of it is written. An act
//! that fits runs as before.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_a_carry_over_its_cap_is_refused() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) =
        hive_with_gate_params(&td, &root, Some(JUDGE), json!({"carry_max_bytes": 4096})).await;

    // The words of the person ride in the carry of the propose lane.
    let long = format!("LONG-QUOTE {}", "she said a lot ".repeat(400));
    let (ack, _) = write_as(&h, &mut rx, OWNER, proposal("hint", "long", &long, "t-1")).await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(
        ack["reason_code"].as_str(),
        Some("carry_too_large"),
        "{ack}"
    );
    assert_eq!(ack["limit"].as_u64(), Some(4096), "{ack}");
    assert!(ack["bytes"].as_u64().is_some_and(|b| b > 4096), "{ack}");

    // An act that fits runs as before.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        proposal("hint", "short", "SHORT-QUOTE she said one thing", "t-2"),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");

    // The refusal stands in the audit; of the refused act nothing was written.
    let audit = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "audit",
               "columns": ["action", "outcome", "reason_code", "detail"],
               "where": {"reason_code": "carry_too_large"}, "limit": 10}),
    )
    .await;
    let rows = audit.as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 1, "{audit}");
    assert_eq!(rows[0]["action"].as_str(), Some("propose"), "{audit}");
    assert_eq!(rows[0]["outcome"].as_str(), Some("invalid"), "{audit}");
    let proposals = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "proposals",
               "columns": ["id", "quote"], "limit": 100}),
    )
    .await;
    let rows = proposals.as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 1, "{proposals}");
    assert!(
        rows[0]["quote"]
            .as_str()
            .is_some_and(|q| q.starts_with("SHORT-QUOTE")),
        "{proposals}"
    );
    h.shutdown().await;
}
