//! GH #1728 (affinity 4.0.x) -- an entry op names who asks.
//!
//! WHY: the asker of an entry op is edge truth (`context.actor`), and the door
//! says the proposing edge MUST promote it. An `entries_query` that arrived
//! without one was read as an audience nobody holds and answered `accepted`
//! with an empty list -- "nothing is released" and "nobody said who asks" looked
//! the same, and an edge that forgot the promotion read nothing in silence. Now
//! every entry op without an actor is refused in the open, `actor_missing`.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_an_entry_op_without_an_actor_is_refused() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": judged_entry("hint", "HINT-WORD", "t-1"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");

    for op in [
        json!({"op": "entries_query", "entity_ref": PERSON}),
        json!({"op": "open_proposals"}),
        json!({"op": "set_entry", "entry": set_entry_of("hint", "SET-WORD"), "status": "valid"}),
    ] {
        let (route, answer) = ask_as(&h, &mut rx, "", op.clone()).await;
        assert_eq!(route, "ack", "{op}: {answer}");
        assert_eq!(
            answer["outcome"].as_str(),
            Some("rejected"),
            "{op}: {answer}"
        );
        assert_eq!(
            answer["reason_code"].as_str(),
            Some("actor_missing"),
            "{op}: {answer}"
        );
    }
    // The judge with an actor still reads the entry.
    let (route, answer) = ask_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "entries_query", "entity_ref": PERSON, "class": ["hint"]}),
    )
    .await;
    assert_eq!(route, "entries_result", "{answer}");
    assert_eq!(
        answer["entries"].as_array().map(|a| a.len()),
        Some(1),
        "{answer}"
    );
    h.shutdown().await;
}
