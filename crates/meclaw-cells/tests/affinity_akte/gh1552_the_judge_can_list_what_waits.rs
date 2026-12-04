//! GH #1552 (affinity 4.0.0, w4 akte) -- the judge can list what waits.
//!
//! WHY: `entry_proposed` only wakes the judge; a message can be lost and a
//! rebirth drops whatever was in flight. The source of what waits is the record
//! itself: `open_proposals` answers the judge on `entries_result` with every
//! proposal that has no verdict yet, its quote included, the oldest first. A
//! decided proposal is not in it, and nobody but the judge may ask.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_the_judge_can_list_what_waits() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let mut ids = Vec::new();
    for (i, (text, quote)) in [
        ("likes the radio", "the radio keeps me company"),
        ("walks at noon", "I walk every day at noon"),
        ("reads the paper", "I read the paper first thing"),
    ]
    .iter()
    .enumerate()
    {
        let (ack, _) = write_as(
            &h,
            &mut rx,
            OWNER,
            proposal("hint", text, quote, &format!("t-{i}")),
        )
        .await;
        ids.push(ack["id"].as_str().expect("proposal id").to_string());
    }
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "decide_entry", "proposal_id": ids[1], "verdict": "accept",
               "reason": "said plainly", "run": "night-1"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");

    let (route, answer) = ask_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "open_proposals", "limit": 10}),
    )
    .await;
    assert_eq!(route, "entries_result", "{answer}");
    let waiting: Vec<String> = answer["proposals"]
        .as_array()
        .unwrap_or_else(|| panic!("a list of proposals: {answer}"))
        .iter()
        .map(|p| p["id"].as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(
        waiting,
        [ids[0].clone(), ids[2].clone()],
        "the oldest first, the decided one gone"
    );
    assert_eq!(
        answer["proposals"][0]["quote"].as_str(),
        Some("the radio keeps me company"),
        "the judge reads the quote: {answer}"
    );

    let (route, answer) = ask_as(
        &h,
        &mut rx,
        OWNER,
        json!({"op": "open_proposals", "limit": 10}),
    )
    .await;
    assert_eq!(route, "ack", "{answer}");
    assert_eq!(answer["reason_code"].as_str(), Some("not_judge"));
    h.shutdown().await;
}
