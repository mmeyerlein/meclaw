//! GH #1552 (affinity 4.0.0, w4 akte, OR-W4-39) -- an entry lane goes only to a
//! wired consumer.
//!
//! WHY: `entry_proposed` wakes the judge and `entry_changed` tells a reader that
//! the record moved. Both used to leave the gate on every proposal and every
//! change, wired or not, and a colony with no judge and no reader (the orga lab:
//! no `character`) dead-lettered one message per change -- six red rounds of
//! `hive_no_route .../member/affinity/gate -> member route=entry_changed`. The
//! pattern of talky's `stamp_out`: the gate sends a lane only while its knob is
//! on (`proposals_out`, `changes_out`, shipped `"0"`), and whoever draws the
//! edge to a consumer sets it. Without a consumer nothing is sent and nothing
//! dead-letters; with one, the lane arrives with its contract unchanged.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

/// The dead letters of the colony on one of the two entry lanes.
async fn entry_dead_letters(h: &meclaw_testing::ColonyHandle) -> Vec<String> {
    h.drain_dead_letters()
        .await
        .iter()
        .filter_map(|d| {
            let route = d
                .message
                .headers
                .hop
                .get("route")
                .and_then(Value::as_str)
                .unwrap_or_default();
            ENTRY_LANES.contains(&route).then(|| {
                format!(
                    "{} -> {} [{}] route={route}",
                    d.sender_path.as_str(),
                    d.resolved_target.as_str(),
                    d.reason.as_code()
                )
            })
        })
        .collect()
}

/// (a) No consumer wired, the knobs as shipped: a valid entry that changes and
/// a new proposal are accepted, nothing leaves on either entry lane and the
/// dead-letter queue holds none of them. Red before OR-W4-39: the gate sent
/// both unconditionally and the hive's rim had no edge for them
/// (`hive_no_route`, sender `/main/affinity/gate`).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_without_a_consumer_no_entry_lane_is_sent_or_dead_lettered() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive_without_entry_consumer(&td, &root, Some(JUDGE)).await;

    let (ack, mut seen) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": judged_entry("hint", "likes tea", "t-1"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let id = ack["id"].as_str().expect("entry id").to_string();
    let (ack, more) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "revoke_entry", "id": id.clone(), "reason": "taken back"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    seen.extend(more);
    let (ack, more) = write_as(
        &h,
        &mut rx,
        OWNER,
        proposal("hint", "prefers mornings", "I am best before noon", "t-2"),
    )
    .await;
    assert_eq!(ack["status"].as_str(), Some("open"), "{ack}");
    seen.extend(more);

    // The entry and the proposal stand: the knobs cut the message, not the write.
    let rows = entries_of(&h, &mut rx, "entries", PERSON).await;
    assert!(
        rows.iter().any(|r| r["id"].as_str() == Some(id.as_str())),
        "the entry was written: {rows:?}"
    );
    let sent: Vec<String> = seen
        .iter()
        .map(|m| hop_of(m, "route"))
        .filter(|r| ENTRY_LANES.contains(&r.as_str()))
        .collect();
    assert!(sent.is_empty(), "nothing goes to an unwired lane: {sent:?}");
    let dead = entry_dead_letters(&h).await;
    assert!(
        dead.is_empty(),
        "no consumer, no dead letter on an entry lane: {dead:#?}"
    );
    h.shutdown().await;
}

/// (b) A consumer wired (the sink drains both lanes) and the knobs on: the
/// change of a valid entry arrives on `entry_changed` without its value, the
/// proposal on `entry_proposed` with its id, and neither dead-letters.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_with_a_consumer_the_entry_lanes_arrive() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let (ack, mut seen) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": judged_entry("hint", "SECRET-VALUE likes tea", "t-1"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    if changes_in(&seen).is_empty() {
        seen.push(recv_route(&mut rx, "entry_changed").await);
    }
    assert_eq!(
        changes_in(&seen),
        [json!({"entity_ref": PERSON, "class": "hint"})],
        "the change arrives, entity and class only"
    );

    let (ack, seen) = write_as(
        &h,
        &mut rx,
        OWNER,
        proposal("hint", "prefers mornings", "I am best before noon", "t-2"),
    )
    .await;
    let pid = ack["id"].as_str().expect("the proposal id").to_string();
    let out = match seen
        .into_iter()
        .find(|m| hop_of(m, "route") == "entry_proposed")
    {
        Some(m) => m,
        None => recv_route(&mut rx, "entry_proposed").await,
    };
    assert_eq!(
        turn_json(&out)["proposal"]["id"].as_str(),
        Some(pid.as_str()),
        "the proposal arrives"
    );
    let dead = entry_dead_letters(&h).await;
    assert!(
        dead.is_empty(),
        "a wired lane dead-letters nothing: {dead:#?}"
    );
    h.shutdown().await;
}
