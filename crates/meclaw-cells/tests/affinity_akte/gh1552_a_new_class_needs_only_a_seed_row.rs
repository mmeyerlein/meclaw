//! GH #1552 (affinity 4.0.0, w4 akte, contract 2, R-51-16 no. 11) -- a new class needs
//! only a seed row.
//!
//! WHY: a class is data, not code. The same tree with one more row in
//! `store/seed/classes.jsonl` takes an entry of that class that the shipped
//! tree refuses `unknown_class` -- no script, no schema and no param moved.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_new_class_needs_only_a_seed_row() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let op = || {
        proposal(
            "hobby",
            "builds model ships",
            "I build ships in bottles",
            "t-1",
        )
    };

    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let (ack, _) = write_as(&h, &mut rx, OWNER, op()).await;
    assert_eq!(ack["reason_code"].as_str(), Some("unknown_class"), "{ack}");
    h.shutdown().await;

    let td = tempfile::TempDir::new().unwrap();
    build_tree(&td, &root, Some(JUDGE), &[class_row("hobby", 0, 0, 0)]);
    let (h, mut rx) = boot(&td).await;
    let seeded = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "classes", "columns": ["name", "protected"],
               "where": {"name": "hobby"}, "limit": 5}),
    )
    .await;
    assert_eq!(seeded.as_array().map(|a| a.len()), Some(1), "{seeded}");
    let (ack, _) = write_as(&h, &mut rx, OWNER, op()).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let pid = ack["id"].as_str().unwrap().to_string();
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "decide_entry", "proposal_id": pid, "verdict": "accept",
               "reason": "said plainly", "run": "night-1"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    assert!(
        entries_of(&h, &mut rx, "entries", PERSON)
            .await
            .iter()
            .any(|r| r["class"] == "hobby" && r["status"] == "valid")
    );
    h.shutdown().await;
}
