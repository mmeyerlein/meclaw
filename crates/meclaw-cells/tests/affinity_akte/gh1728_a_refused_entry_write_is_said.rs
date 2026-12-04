//! GH #1728 (affinity 4.0.x) -- a refused entry write is said.
//!
//! WHY: the gate used to answer `accepted` in the same pass that sent its
//! writes to the store, before any write had landed. When the store refused
//! the entry a verdict writes, the judge held `accepted`, the proposal was
//! decided and the entry was missing. The writes of an act now go to the store
//! first, as one message; only its confirmation brings the audit row and the
//! `accepted`. A refusal answers `rejected` with `store_error`, the audit row
//! names the store's code, nothing is announced, and a verdict hands its
//! proposal back: `open` again, with its words, so the judge can decide anew.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_a_refused_entry_write_is_rejected_and_the_proposal_stays_open() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    build_tree(&td, &root, Some(JUDGE), &[]);
    // A store that keeps one entry per entity and class refuses the second.
    let p = td.path().join("main/affinity/store/config.json");
    let mut store: Value =
        meclaw_core::serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    store["params"]["indexes"] = json!({"one_entry_per_class": {
        "table": "entries", "on": ["entity_ref", "class"], "unique": true}});
    std::fs::write(
        &p,
        meclaw_core::serde_json::to_string_pretty(&store).unwrap(),
    )
    .unwrap();
    let (h, mut rx) = boot(&td).await;

    // The first verdict lands its entry.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        proposal("hint", "KEPT-WORD", "she said KEPT-WORD", "t-1"),
    )
    .await;
    let first = ack["id"]
        .as_str()
        .expect("the first proposal id")
        .to_string();
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "decide_entry", "proposal_id": first, "verdict": "accept"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");

    // The second one is refused by the store: the judge hears it, and never
    // `accepted` before it.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        proposal("hint", "LOST-WORD", "she said LOST-WORD", "t-2"),
    )
    .await;
    let pid = ack["id"].as_str().expect("the proposal id").to_string();
    let (ack, mut seen) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "decide_entry", "proposal_id": pid, "verdict": "accept"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(ack["reason_code"].as_str(), Some("store_error"), "{ack}");
    // The `error` route says it as well: the store's code and the refused write.
    let err = match seen.iter().position(|m| hop_of(m, "route") == "error") {
        Some(i) => seen.remove(i),
        None => recv_route(&mut rx, "error").await,
    };
    assert_eq!(hop_of(&err, "outcome"), "invalid", "{}", turn_text(&err));
    assert_eq!(
        hop_of(&err, "reason_code"),
        "unique_violation",
        "the store's code travels: {}",
        turn_text(&err)
    );
    assert!(
        turn_text(&err).contains("insert"),
        "the error names the refused write: {}",
        turn_text(&err)
    );
    assert!(
        changes_in(&seen).is_empty(),
        "a refused entry is announced nowhere: {:?}",
        changes_in(&seen)
    );

    // The proposal is open again and keeps its words.
    let rows = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "proposals",
               "columns": ["id", "status", "decided_by", "quote"],
               "where": {"id": pid}, "limit": 1}),
    )
    .await;
    assert_eq!(rows[0]["status"].as_str(), Some("open"), "{rows}");
    assert_eq!(rows[0]["decided_by"].as_str(), Some(""), "{rows}");
    assert_eq!(
        rows[0]["quote"].as_str(),
        Some("she said LOST-WORD"),
        "{rows}"
    );

    // One entry, the first verdict's; none came of the refused one.
    let entries = entries_of(&h, &mut rx, "entries", PERSON).await;
    let hints: Vec<&Value> = entries.iter().filter(|r| r["class"] == "hint").collect();
    assert_eq!(hints.len(), 1, "{entries:?}");
    assert_eq!(hints[0]["proposal_id"].as_str(), Some(first.as_str()));

    // The audit row says what the store said.
    let audit = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "audit",
               "columns": ["action", "subject", "outcome", "reason_code", "detail"],
               "where": {"action": "decide_entry", "outcome": "invalid"}, "limit": 10}),
    )
    .await;
    let rows = audit.as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 1, "{audit}");
    assert_eq!(
        rows[0]["reason_code"].as_str(),
        Some("store_error"),
        "{audit}"
    );
    assert_eq!(
        json_col(&rows[0], "detail")["error_code"].as_str(),
        Some("unique_violation"),
        "{audit}"
    );

    // Handed back, the proposal can be judged again.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "decide_entry", "proposal_id": pid, "verdict": "reject"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    h.shutdown().await;
}
