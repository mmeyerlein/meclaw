//! GH #1552 (affinity 4.0.0, w4 akte, contract 4) -- only the judge decides.
//!
//! WHY: a verdict turns a proposal into a fact about a person. The judge is the
//! actor the instance writes into the gate's param `judge`; the actor is edge
//! truth, never body text. A verdict from anybody else -- the owner of the
//! record included -- is refused `not_judge`, and a body that names an actor
//! of its own is refused `identity_from_body`. The empty param is the pin
//! `gh1552_an_empty_judge_lets_nobody_decide`.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

async fn open_proposal(
    h: &meclaw_testing::ColonyHandle,
    rx: &mut tokio::sync::mpsc::Receiver<meclaw_core::Message>,
) -> String {
    let (ack, _) = write_as(
        h,
        rx,
        OWNER,
        proposal(
            "taboo",
            "never mention the war",
            "please do not bring up the war",
            "t-1",
        ),
    )
    .await;
    assert_eq!(ack["status"].as_str(), Some("open"), "ack: {ack}");
    ack["id"].as_str().unwrap().to_string()
}

fn verdict(pid: &str) -> Value {
    json!({"op": "decide_entry", "proposal_id": pid, "verdict": "accept",
           "reason": "said plainly", "run": "night-1"})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_only_the_judge_decides() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    // 1. A judge is named: the owner and a stranger are refused, the judge decides.
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let pid = open_proposal(&h, &mut rx).await;
    for actor in [OWNER, STRANGER] {
        let (ack, _) = write_as(&h, &mut rx, actor, verdict(&pid)).await;
        assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{actor}: {ack}");
        assert_eq!(
            ack["reason_code"].as_str(),
            Some("not_judge"),
            "{actor}: {ack}"
        );
    }
    let mut forged = verdict(&pid);
    forged["actor"] = json!(JUDGE);
    let (ack, _) = write_as(&h, &mut rx, OWNER, forged).await;
    assert_eq!(
        ack["reason_code"].as_str(),
        Some("identity_from_body"),
        "{ack}"
    );
    assert!(
        entries_of(&h, &mut rx, "entries", PERSON)
            .await
            .iter()
            .all(|r| r["class"].as_str() != Some("taboo")),
        "a refused verdict writes no entry"
    );
    let (ack, _) = write_as(&h, &mut rx, JUDGE, verdict(&pid)).await;
    assert_eq!(
        ack["outcome"].as_str(),
        Some("accepted"),
        "the judge decides: {ack}"
    );
    let rows = entries_of(&h, &mut rx, "entries", PERSON).await;
    let taboo: Vec<&Value> = rows.iter().filter(|r| r["class"] == "taboo").collect();
    assert_eq!(taboo.len(), 1, "rows: {rows:?}");
    assert_eq!(taboo[0]["status"].as_str(), Some("valid"));
    assert_eq!(taboo[0]["decided_by"].as_str(), Some(JUDGE));
    assert_eq!(taboo[0]["proposal_id"].as_str(), Some(pid.as_str()));
    h.shutdown().await;
}
