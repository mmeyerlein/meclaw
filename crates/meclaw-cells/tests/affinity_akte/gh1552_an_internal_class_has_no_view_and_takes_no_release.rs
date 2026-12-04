//! GH #1552 (affinity 4.0.0, w4 akte) -- an internal class has no view and takes no release.
//!
//! WHY: the bond marker (`marker`, OR-W45-P-6) is the judge's working note, not
//! a fact anybody else is told. A release `entry:marker` is refused
//! (`internal_class`) where a release of an ordinary class is written; a read of
//! its entries by anybody but the judge is refused `not_judge`, and no brief
//! shows it, not even the one of the person it is about.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_an_internal_class_has_no_view_and_takes_no_release() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    for (path, want) in [("entry:marker", "rejected"), ("entry:hint", "accepted")] {
        let (ack, _) = write_as(
            &h,
            &mut rx,
            OWNER,
            json!({"op": "set_disclosure", "entity_id": PERSON, "field_path": path,
                   "audience": "agent:aiden", "mode": "share"}),
        )
        .await;
        assert_eq!(ack["outcome"].as_str(), Some(want), "{path}: {ack}");
        if want == "rejected" {
            assert_eq!(ack["reason_code"].as_str(), Some("internal_class"), "{ack}");
        }
    }

    let mut marker = judged_entry("marker", "MARKER-WORD three late calls", "t-1");
    marker["origin"] = json!("measured");
    marker["value"] = json!({"text": "MARKER-WORD three late calls", "kind": "late_calls",
                             "count": 3, "observed_at": "2026-11-16"});
    // The round of the brief below: an entry of a narrower round would be
    // hidden by R-AF-3 already, and the pin would prove nothing about the class.
    marker["audience_set"] = json!(["member:alex", "agent:aiden"]);
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": marker, "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");

    let query = json!({"op": "entries_query", "entity_ref": PERSON, "status": ["valid"],
                       "class": ["marker"]});
    let (route, answer) = ask_as(&h, &mut rx, OWNER, query.clone()).await;
    assert_eq!(route, "ack", "{answer}");
    assert_eq!(
        answer["reason_code"].as_str(),
        Some("not_judge"),
        "{answer}"
    );
    let (route, answer) = ask_as(&h, &mut rx, JUDGE, query).await;
    assert_eq!(route, "entries_result", "the judge reads it: {answer}");
    assert!(answer.to_string().contains("MARKER-WORD"), "{answer}");

    // Beside it, in the same round, an entry of a class that HAS a view: the
    // positive receipt that the brief below reads this person's entries.
    let mut clar = judged_entry("clarification", "CLARIFY-WORD", "t-2");
    clar["value"] = json!({"text": "CLARIFY-WORD", "question": "Which Robin?",
                           "answer": "CLARIFY-WORD", "class": "name"});
    clar["audience_set"] = json!(["member:alex", "agent:aiden"]);
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": clar, "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");

    let brief = brief_as(&h, &mut rx, OWNER, PERSON, json!(["hints"])).await;
    assert_eq!(
        brief["hints"][0]["answer"].as_str(),
        Some("CLARIFY-WORD"),
        "the brief reads the entries of the round: {brief}"
    );
    assert!(
        !brief.to_string().contains("MARKER-WORD"),
        "no view shows an internal class: {brief}"
    );
    let brief = brief_as(
        &h,
        &mut rx,
        OWNER,
        PERSON,
        json!(["identity", "peer", "relationship", "channel", "hints"]),
    )
    .await;
    assert!(
        !brief.to_string().contains("MARKER-WORD"),
        "no view shows an internal class: {brief}"
    );
    h.shutdown().await;
}
