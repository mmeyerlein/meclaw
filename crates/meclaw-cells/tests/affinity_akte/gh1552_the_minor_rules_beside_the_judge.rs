//! GH #1552 (affinity 4.0.0, w4 akte, review fix round 1) -- the minor rules of
//! the entry ops beside the judge.
//!
//! WHY: contract 1 gives the expiry of an entry to the judge alone, contract 5
//! says `confirmed` comes from the immediate path alone -- so the owner, the
//! operator or an agent about itself sets a fact of origin `set` as `valid`,
//! never `confirmed` and never with an expiry (`not_allowed`). A new state
//! of an entry keeps the round the fact surfaced in unless the judge names
//! one: the round of the judge's call is not that round. And `forget` takes
//! the judge's reason with the fact, since the reason would restate it. A
//! proposal of origin `set` comes only from those who may set a fact (the
//! judge, the operator, an agent about itself): from anybody else it would be
//! a fact nobody said, without a turn behind it (`not_allowed`).

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_beside_the_judge_a_set_fact_is_valid_and_open_ended() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let mut timed = set_entry_of("address_form", "TIMED-WORD");
    timed["expires_at"] = json!("2030-01-01T00:00:00Z");
    for body in [
        json!({"op": "set_entry", "entry": set_entry_of("address_form", "CONFIRMED-WORD"),
               "status": "confirmed", "consent": {"wording": "Is that right?"}}),
        json!({"op": "set_entry", "entry": timed, "status": "valid"}),
        json!({"op": "replace_entries", "entity_ref": PERSON, "class": "address_form",
               "entries": [{"value": {"text": "TIMED-WORD"}, "origin": "set",
                            "expires_at": "2030-01-01T00:00:00Z"}]}),
    ] {
        let (ack, _) = write_as(&h, &mut rx, OWNER, body.clone()).await;
        assert_eq!(
            ack["reason_code"].as_str(),
            Some("not_allowed"),
            "{body}: {ack}"
        );
    }
    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        json!({"op": "set_entry", "entry": set_entry_of("address_form", "VALID-WORD"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(
        ack["outcome"].as_str(),
        Some("accepted"),
        "the owner sets a valid fact: {ack}"
    );
    h.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_new_state_keeps_the_round_of_the_entry() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": judged_entry("hint", "OLD-WORD", "t-1"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let id = ack["id"].as_str().expect("the entry id").to_string();
    let mut next = judged_entry("hint", "NEW-WORD", "t-2");
    next.as_object_mut().unwrap().remove("audience_set");
    // The judge's call rides in ROUND (member:alex + agent:aiden); the entry
    // surfaced before member:alex alone.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "supersede_entry", "id": id, "entry": next}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = entries_of(&h, &mut rx, "entries", PERSON).await;
    let new: Vec<&Value> = rows
        .iter()
        .filter(|r| r.to_string().contains("NEW-WORD"))
        .collect();
    assert_eq!(new.len(), 1, "{rows:?}");
    assert_eq!(
        json_col(new[0], "audience_set"),
        json!(["member:alex"]),
        "{rows:?}"
    );
    h.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_forget_takes_the_reason_of_the_verdict() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let (ack, _) = write_as(
        &h,
        &mut rx,
        "agent:aiden",
        proposal("hint", "FACT-WORD", "she said FACT-WORD", "t-1"),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let pid = ack["id"].as_str().expect("the proposal id").to_string();
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "decide_entry", "proposal_id": pid, "verdict": "accept",
               "reason": "REASON-WORD restates FACT-WORD"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let reason = |rows: &Value| rows[0]["reason"].as_str().unwrap_or_default().to_string();
    let select = json!({"operation": "select", "table": "proposals",
                        "columns": ["id", "reason"], "where": {"id": pid}, "limit": 5});
    let before = probe(&h, &mut rx, select.clone()).await;
    assert!(
        reason(&before).contains("REASON-WORD"),
        "the verdict kept its reason: {before}"
    );
    let entry = entries_of(&h, &mut rx, "entries", PERSON)
        .await
        .into_iter()
        .find(|r| r.to_string().contains("FACT-WORD"))
        .expect("the accepted entry");
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "forget_entry", "id": entry["id"]}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let after = probe(&h, &mut rx, select).await;
    assert_eq!(reason(&after), "", "the reason went with the fact: {after}");
    h.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_proposal_of_origin_set_needs_somebody_who_may_set() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let mut set = proposal("hint", "SET-WORD", "", "t-1");
    set["origin"] = json!("set");
    set.as_object_mut().unwrap().remove("quote_ref");
    set.as_object_mut().unwrap().remove("quote");
    let (ack, _) = write_as(&h, &mut rx, "agent:aiden", set.clone()).await;
    assert_eq!(ack["reason_code"].as_str(), Some("not_allowed"), "{ack}");
    let (ack, _) = write_as(&h, &mut rx, "operator", set.clone()).await;
    assert_eq!(
        ack["outcome"].as_str(),
        Some("accepted"),
        "the operator may: {ack}"
    );
    // The owner on the record may set a fact, so it may propose one (contract 3).
    let (ack, _) = write_as(&h, &mut rx, OWNER, set.clone()).await;
    assert_eq!(
        ack["outcome"].as_str(),
        Some("accepted"),
        "the owner may: {ack}"
    );
    let (ack, _) = write_as(&h, &mut rx, STRANGER, set).await;
    assert_eq!(ack["reason_code"].as_str(), Some("not_allowed"), "{ack}");
    h.shutdown().await;
}
