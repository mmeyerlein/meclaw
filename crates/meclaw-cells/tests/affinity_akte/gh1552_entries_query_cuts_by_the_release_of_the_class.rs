//! GH #1552 (affinity 4.0.0, w4 akte, review fix round 1) -- `entries_query`
//! cuts by the release of the class.
//!
//! WHY: `entries_query` is open to every caller with a round (OR-w4.akte.8),
//! and contract 4 says what it hands such a caller: per entry first the round
//! rule, then the release of the class (`entry:<class>`). A hypothesis and an
//! interpretation are the judge's working state and nobody else's. Before
//! this fix a caller in the right round read every class of a person with
//! its value. The judge reads all of it.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_entries_query_cuts_by_the_release_of_the_class() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let round = json!(["member:alex", "agent:aiden"]);

    let mut hint = judged_entry("hint", "HINT-WORD", "t-1");
    hint["audience_set"] = round.clone();
    let mut hypo = judged_entry("hint", "HYPO-WORD", "t-2");
    hypo["audience_set"] = round.clone();
    let mut interp = judged_entry("hint", "INTERP-WORD", "t-3");
    interp["audience_set"] = round.clone();
    interp["origin"] = json!("interpreted");
    let mut bio = judged_entry("biography", "BIO-WORD", "t-4");
    bio["audience_set"] = round.clone();
    for (entry, status) in [
        (hint, "valid"),
        (hypo, "hypothesis"),
        (interp, "valid"),
        (bio, "valid"),
    ] {
        let (ack, _) = write_as(
            &h,
            &mut rx,
            JUDGE,
            json!({"op": "set_entry", "entry": entry, "status": status}),
        )
        .await;
        assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    }
    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        json!({"op": "set_disclosure", "entity_id": PERSON, "field_path": "entry:hint",
               "audience": "agent:aiden", "audience_set": round, "mode": "share"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");

    let query = json!({"op": "entries_query", "entity_ref": PERSON});
    let (route, answer) = ask_as(&h, &mut rx, "agent:aiden", query.clone()).await;
    assert_eq!(route, "entries_result", "{answer}");
    let text = answer.to_string();
    assert!(
        text.contains("HINT-WORD"),
        "a released class is read: {answer}"
    );
    for hidden in ["HYPO-WORD", "INTERP-WORD", "BIO-WORD"] {
        assert!(
            !text.contains(hidden),
            "{hidden} reached a caller who is not the judge: {answer}"
        );
    }

    let (route, answer) = ask_as(&h, &mut rx, JUDGE, query).await;
    assert_eq!(route, "entries_result", "{answer}");
    let text = answer.to_string();
    for word in ["HINT-WORD", "HYPO-WORD", "INTERP-WORD", "BIO-WORD"] {
        assert!(text.contains(word), "the judge reads {word}: {answer}");
    }
    h.shutdown().await;
}
