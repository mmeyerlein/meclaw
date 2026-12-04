//! GH #1728 (affinity 4.0.x) -- a proposal has a key.
//!
//! WHY: the same proposal sent twice (a retry, a second closing pass) was two
//! open proposals and two verdicts. An optional `id` is now the key of a
//! proposal: sent again, it is answered with the proposal that holds it, and an
//! id another entity or class holds is refused (`proposal_id_taken`).

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_the_same_proposal_sent_again_is_the_same_proposal() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let mut p = proposal("hint", "AGAIN-WORD", "she said AGAIN-WORD", "t-1");
    p["id"] = json!("prop:close-pass-1");
    let (first, _) = write_as(&h, &mut rx, "agent:aiden", p.clone()).await;
    assert_eq!(first["outcome"].as_str(), Some("accepted"), "{first}");
    assert_eq!(first["id"].as_str(), Some("prop:close-pass-1"), "{first}");
    let (again, seen) = write_as(&h, &mut rx, "agent:aiden", p).await;
    assert_eq!(again["outcome"].as_str(), Some("accepted"), "{again}");
    assert_eq!(again["id"].as_str(), Some("prop:close-pass-1"), "{again}");
    assert_eq!(again["status"].as_str(), Some("open"), "{again}");
    assert!(
        !seen.iter().any(|m| hop_of(m, "route") == "entry_proposed"),
        "a repeat wakes no judge"
    );
    let rows = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "proposals", "columns": ["id"],
               "where": {"entity_ref": PERSON, "class": "hint"}, "limit": 10}),
    )
    .await;
    assert_eq!(rows.as_array().map(|a| a.len()), Some(1), "{rows}");
    let mut other = proposal("taboo", "OTHER-WORD", "she said OTHER-WORD", "t-2");
    other["id"] = json!("prop:close-pass-1");
    let (taken, _) = write_as(&h, &mut rx, "agent:aiden", other).await;
    assert_eq!(
        taken["reason_code"].as_str(),
        Some("proposal_id_taken"),
        "{taken}"
    );
    h.shutdown().await;
}
