//! GH #1552 (affinity 4.0.0, w4 akte, contract 4, R-67-1) -- the quote is emptied after
//! the verdict.
//!
//! WHY: the words a person said lie in affinity only until the judge has read
//! them; afterwards only the reference to the turn stays. After any verdict --
//! accept, hypothesis or reject -- the quote text stands in no row of
//! `proposals`, `entries` or `audit`, and the entry keeps its `quote_ref`.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_the_quote_is_gone_after_the_verdict() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let cases = [
        ("accept", "QUOTE-ACCEPT my daughter visits on sundays"),
        (
            "hypothesis",
            "QUOTE-HYPOTHESIS maybe I am tired of the radio",
        ),
        ("reject", "QUOTE-REJECT the moon is made of cheese"),
    ];
    for (i, (verdict, quote)) in cases.iter().enumerate() {
        let turn = format!("t-{i}");
        let (ack, _) = write_as(
            &h,
            &mut rx,
            OWNER,
            proposal("hint", &format!("fact {i}"), quote, &turn),
        )
        .await;
        let pid = ack["id"].as_str().expect("proposal id").to_string();
        let (ack, _) = write_as(
            &h,
            &mut rx,
            JUDGE,
            json!({"op": "decide_entry", "proposal_id": pid, "verdict": verdict,
                   "reason": "judged", "run": "night-1"}),
        )
        .await;
        assert_eq!(
            ack["outcome"].as_str(),
            Some("accepted"),
            "{verdict}: {ack}"
        );
    }

    let proposals = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "proposals",
               "columns": ["id", "status", "quote", "quote_ref"], "limit": 100}),
    )
    .await;
    let entries = entries_of(&h, &mut rx, "entries", PERSON).await;
    let audit = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "audit",
               "columns": ["action", "subject", "detail"], "limit": 200}),
    )
    .await;
    let all = format!("{proposals} {entries:?} {audit}");
    assert!(
        !all.contains("QUOTE-"),
        "no quote text survives a verdict, in any table: {all}"
    );
    // The reference to the turn stays on the accepted entry.
    let kept: Vec<&Value> = entries
        .iter()
        .filter(|r| r["class"] == "hint" && r["status"] == "valid")
        .collect();
    assert_eq!(kept.len(), 1, "entries: {entries:?}");
    assert_eq!(
        json_col(kept[0], "quote_ref")["turn_id"].as_str(),
        Some("t-0")
    );

    h.shutdown().await;
}
