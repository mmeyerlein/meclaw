//! GH #1552 (affinity 4.0.0, w4 akte) -- a clarification is valid on arrival and shows as a hint.
//!
//! WHY: when the person clears up who a name meant, the curator proposes it as
//! `mx.hints.clarify` (#1279), and the next turn needs it -- no judge run may sit
//! between the two. The class `clarification` is `direct`: the curator's
//! proposal becomes a valid entry the moment it arrives, with no judge at all
//! (the param is empty here), and the `hints` view of the brief shows it as it
//! did before 4.0.0. The curator does not change.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_clarification_is_valid_on_arrival_and_shows_as_a_hint() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some("")).await;
    let (ack, _) = write_as(
        &h,
        &mut rx,
        "agent:curator",
        json!({"op": "propose", "source_ref": "curator:clarify", "entity_ref": PERSON,
               "field_path": "mx.hints.clarify",
               "value": {"question": "The choir or the club?", "answer": "the choir",
                         "class": "name", "session_id": "s-1", "asked_turn": "t-1",
                         "answered_turn": "t-2"}}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = entries_of(&h, &mut rx, "entries", PERSON).await;
    let clar: Vec<&Value> = rows
        .iter()
        .filter(|r| r["class"] == "clarification")
        .collect();
    assert_eq!(clar.len(), 1, "{rows:?}");
    assert_eq!(clar[0]["status"].as_str(), Some("valid"));
    assert_eq!(clar[0]["origin"].as_str(), Some("said"));
    assert_eq!(
        json_col(clar[0], "quote_ref")["turn_id"].as_str(),
        Some("t-2"),
        "the turn the answer was said in"
    );

    let brief = brief_as(&h, &mut rx, "agent:aiden", PERSON, json!(["hints"])).await;
    assert_eq!(
        brief["hints"],
        json!([{"question": "The choir or the club?", "answer": "the choir",
                "class": "name"}]),
        "the hints view shows the clarification: {brief}"
    );
    h.shutdown().await;
}
