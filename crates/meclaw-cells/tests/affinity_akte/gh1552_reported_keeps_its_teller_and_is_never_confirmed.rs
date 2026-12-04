//! GH #1552 (affinity 4.0.0, OR-D51-17) -- a reported fact keeps its narrator
//! and never becomes `confirmed`.
//!
//! WHY: what somebody tells about a third person stays that somebody's word.
//! An entry of origin `reported` keeps `told_by` through the verdict, and no
//! way -- `assert_entry`, `set_entry` -- turns it into `confirmed`: only the
//! person a fact is about can confirm it (`reported_never_confirmed`).

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_reported_keeps_its_teller_and_is_never_confirmed() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let mut op = proposal("hint", "is hard of hearing", "my mother hears badly", "t-1");
    op["origin"] = json!("reported");
    op["told_by"] = json!("member:robin");
    let (ack, _) = write_as(&h, &mut rx, OWNER, op).await;
    let pid = ack["id"].as_str().expect("proposal id").to_string();
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "decide_entry", "proposal_id": pid, "verdict": "accept",
               "reason": "reported", "run": "night-1"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = entries_of(&h, &mut rx, "entries", PERSON).await;
    let rep: Vec<&Value> = rows.iter().filter(|r| r["origin"] == "reported").collect();
    assert_eq!(rep.len(), 1, "{rows:?}");
    assert_eq!(rep[0]["told_by"].as_str(), Some("member:robin"));
    assert_ne!(rep[0]["status"].as_str(), Some("confirmed"));

    let mut reported = judged_entry("hint", "is hard of hearing", "t-1");
    reported["origin"] = json!("reported");
    reported["told_by"] = json!("member:robin");
    for op in ["assert_entry", "set_entry"] {
        let (ack, _) = write_as(
            &h,
            &mut rx,
            JUDGE,
            json!({"op": op, "entry": reported.clone(), "status": "confirmed",
                   "consent": {"wording": "is that right?", "at": "2026-11-16T08:00:00Z"}}),
        )
        .await;
        assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{op}: {ack}");
        assert_eq!(
            ack["reason_code"].as_str(),
            Some("reported_never_confirmed"),
            "{op}: {ack}"
        );
    }
    assert!(
        entries_of(&h, &mut rx, "entries", PERSON)
            .await
            .iter()
            .all(|r| r["status"] != "confirmed")
    );
    h.shutdown().await;
}
