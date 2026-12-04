//! GH #1552 (affinity 4.0.0, w4 akte) -- an empty judge lets nobody decide.
//!
//! WHY: the param `judge` names the one actor whose verdict counts; the satz
//! sets it to the actor of `character`. Left empty it means NOBODY (fail-closed),
//! never everybody: a proposal stays open, and every verdict and every read of
//! what waits is refused `not_judge`, the would-be judge and the owner alike.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_an_empty_judge_lets_nobody_decide() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some("")).await;
    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        proposal(
            "taboo",
            "never mention the war",
            "please do not bring up the war",
            "t-1",
        ),
    )
    .await;
    assert_eq!(ack["status"].as_str(), Some("open"), "{ack}");
    let pid = ack["id"].as_str().expect("proposal id").to_string();
    for actor in [JUDGE, OWNER] {
        let (ack, _) = write_as(
            &h,
            &mut rx,
            actor,
            json!({"op": "decide_entry", "proposal_id": pid, "verdict": "accept",
                   "reason": "said plainly", "run": "night-1"}),
        )
        .await;
        assert_eq!(
            ack["reason_code"].as_str(),
            Some("not_judge"),
            "{actor}: {ack}"
        );
        let (route, answer) = ask_as(
            &h,
            &mut rx,
            actor,
            json!({"op": "open_proposals", "limit": 10}),
        )
        .await;
        assert_eq!(route, "ack", "{actor}: {answer}");
        assert_eq!(
            answer["reason_code"].as_str(),
            Some("not_judge"),
            "{actor}: {answer}"
        );
    }
    assert!(
        entries_of(&h, &mut rx, "entries", PERSON)
            .await
            .iter()
            .all(|r| r["class"] != "taboo"),
        "nobody decided, nothing was written"
    );
    h.shutdown().await;
}
