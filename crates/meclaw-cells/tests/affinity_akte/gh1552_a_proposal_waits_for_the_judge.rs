//! GH #1552 (affinity 4.0.0, w4 akte, contract 3) -- a proposal waits for the judge.
//!
//! WHY: until 3.x a `propose` was accepted as it arrived (R-AF-1, `auto_accept`
//! defaulted to true), so a fact a model believed it heard became part of the
//! record without anybody judging it. R-AF-1 falls (OR-D51-3): every proposal
//! of an entry stays `open`, a body that still asks for `auto_accept` is not
//! read, no entry is written, and the proposal goes out to the edge on the
//! route `entry_proposed`, stamped with the round it was made in, so the judge
//! hears about it. A proposal with neither a turn reference nor the origin
//! `set` is refused (`missing_quote_ref`).

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_proposal_waits_for_the_judge() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let mut op = proposal("hint", "prefers mornings", "I am best before noon", "t-1");
    op["auto_accept"] = json!(true);
    let (ack, seen) = write_as(&h, &mut rx, OWNER, op).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "ack: {ack}");
    assert_eq!(
        ack["status"].as_str(),
        Some("open"),
        "a proposal waits for the judge, auto_accept or not: {ack}"
    );
    let pid = ack["id"].as_str().expect("the proposal id").to_string();

    // The proposal went out on `entry_proposed`, in the round it was made in.
    let mut out = seen
        .into_iter()
        .find(|m| hop_of(m, "route") == "entry_proposed");
    if out.is_none() {
        out = Some(recv_route(&mut rx, "entry_proposed").await);
    }
    let out = out.unwrap();
    let payload = turn_json(&out);
    assert_eq!(
        payload["proposal"]["id"].as_str(),
        Some(pid.as_str()),
        "entry_proposed carries the proposal: {payload}"
    );
    assert_eq!(payload["proposal"]["class"].as_str(), Some("hint"));
    assert_eq!(
        hop_of(&out, "audience_set"),
        ROUND,
        "entry_proposed rides in the round of the proposal"
    );

    // The row is open, and nothing reached the entries.
    let rows = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "proposals",
               "columns": ["id", "status", "class", "origin", "decided_by"],
               "where": {"id": pid.clone()}, "limit": 5}),
    )
    .await;
    assert_eq!(rows.as_array().map(|a| a.len()), Some(1), "rows: {rows}");
    assert_eq!(rows[0]["status"].as_str(), Some("open"));
    assert_eq!(rows[0]["decided_by"].as_str(), Some(""));
    assert!(
        entries_of(&h, &mut rx, "entries", PERSON)
            .await
            .iter()
            .all(|r| r["class"].as_str() != Some("hint")),
        "no entry before a verdict"
    );

    // Without a turn reference and not `set`: refused.
    let mut bare = proposal("hint", "likes tea", "I like tea", "t-2");
    bare.as_object_mut().unwrap().remove("quote_ref");
    let (ack, _) = write_as(&h, &mut rx, OWNER, bare).await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "ack: {ack}");
    assert_eq!(ack["reason_code"].as_str(), Some("missing_quote_ref"));

    h.shutdown().await;
}
