//! GH #1725 -- an episode names where a fact was said.
//!
//! WHY: a reader that knows a conversation only by its episode (a counselor
//! with the `episode_id` of the memory hive) holds no turn id. Until now
//! `quote_ref` was refused without a `turn_id` (`quote_ref_invalid`), so such
//! a proposal never reached the judge. A reference names the turn OR the
//! episode: a proposal with only an `episode_id` is accepted, the entry the
//! verdict writes keeps that `episode_id` and `entries_query` hands it out;
//! `set_entry` takes the same reference. A reference that names neither stays
//! refused with the reason it had before.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

/// A proposal said in the episode `episode`, without any turn id.
fn episode_proposal(text: &str, episode: &str) -> Value {
    let mut p = proposal("hint", text, "I walk the dog at six", "unused");
    p["source_ref"] = json!(format!("episode:{episode}"));
    p["quote_ref"] = json!({"episode_id": episode});
    p
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1725_an_episode_alone_is_a_reference() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let (ack, _) = write_as(&h, &mut rx, OWNER, episode_proposal("walks at six", "ep-7")).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "ack: {ack}");
    let pid = ack["id"].as_str().expect("the proposal id").to_string();
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "decide_entry", "proposal_id": pid, "verdict": "accept",
               "reason": "judged", "run": "night-1"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "verdict: {ack}");

    // The entry the verdict wrote carries the episode, and no turn.
    let entries = entries_of(&h, &mut rx, "entries", PERSON).await;
    let kept: Vec<&Value> = entries
        .iter()
        .filter(|r| r["class"] == "hint" && r["status"] == "valid")
        .collect();
    assert_eq!(kept.len(), 1, "entries: {entries:?}");
    let qref = json_col(kept[0], "quote_ref");
    assert_eq!(qref["episode_id"].as_str(), Some("ep-7"), "{qref}");
    assert!(qref.get("turn_id").is_none(), "no turn was named: {qref}");

    // `entries_query` hands the episode out with the reference.
    let (route, answer) = ask_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "entries_query", "entity_ref": PERSON, "class": ["hint"]}),
    )
    .await;
    assert_eq!(route, "entries_result", "{answer}");
    let found: Vec<&Value> = answer["entries"]
        .as_array()
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    assert_eq!(found.len(), 1, "{answer}");
    assert_eq!(
        found[0]["quote_ref"]["episode_id"].as_str(),
        Some("ep-7"),
        "{answer}"
    );

    // `set_entry` takes the same reference.
    let mut entry = judged_entry("hint", "SET-BY-EPISODE", "unused");
    entry["quote_ref"] = json!({"episode_id": "ep-8", "session_id": "s-1"});
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": entry, "status": "valid"}),
    )
    .await;
    assert_eq!(
        ack["outcome"].as_str(),
        Some("accepted"),
        "set_entry: {ack}"
    );
    let id = ack["id"].as_str().expect("the entry id").to_string();
    let rows = entries_of(&h, &mut rx, "entries", PERSON).await;
    let set: Vec<&Value> = rows.iter().filter(|r| r["id"] == id.as_str()).collect();
    assert_eq!(set.len(), 1, "rows: {rows:?}");
    assert_eq!(
        json_col(set[0], "quote_ref")["episode_id"].as_str(),
        Some("ep-8")
    );
    h.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1725_a_reference_without_turn_and_episode_is_refused() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    for (qref, reason) in [
        (
            json!({"turn_id": "", "episode_id": ""}),
            "quote_ref_invalid",
        ),
        (json!({"session_id": "s-1"}), "quote_ref_invalid"),
        (json!({"episode_id": "   "}), "quote_ref_invalid"),
    ] {
        let mut p = episode_proposal("never kept", "ep-9");
        p["quote_ref"] = qref.clone();
        let (ack, _) = write_as(&h, &mut rx, OWNER, p).await;
        assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{qref}: {ack}");
        assert_eq!(ack["reason_code"].as_str(), Some(reason), "{qref}: {ack}");
    }
    let mut bare = episode_proposal("never kept", "ep-9");
    bare.as_object_mut().unwrap().remove("quote_ref");
    let (ack, _) = write_as(&h, &mut rx, OWNER, bare).await;
    assert_eq!(
        ack["reason_code"].as_str(),
        Some("missing_quote_ref"),
        "{ack}"
    );

    let rows = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "proposals", "columns": ["id"], "limit": 10}),
    )
    .await;
    assert_eq!(
        rows.as_array().map(|a| a.len()),
        Some(0),
        "nothing kept: {rows}"
    );
    h.shutdown().await;
}
