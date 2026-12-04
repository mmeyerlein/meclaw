//! GH #1728 (affinity 4.0.x) -- a verdict claims its proposal.
//!
//! WHY: two verdicts on one proposal that overlap at the gate (a wake on
//! `entry_proposed` and a sweep of `open_proposals`) both read it `open`, and
//! only the update of the proposal carried the condition -- the insert of the
//! entry went out beside it unconditionally, so both wrote an entry and both
//! were told `accepted`. Now the verdict claims the proposal first and waits
//! for the store's answer: the store runs one write at a time, so only the
//! verdict whose update moved the proposal (`rows_affected` 1) writes the entry;
//! the other is told `proposal_not_open`.
//!
//! A colony does not let two lanes overlap on demand, so the pin drives the
//! shipped gate script itself with the store answers an overlap produces.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

/// One run of the shipped gate script on `doc`; its outputs.
fn run_gate(doc: &Value) -> Vec<Value> {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("gate.py");
    std::fs::write(&path, script_of("gate")).unwrap();
    let mut child = Command::new("python3")
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("python3");
    let mut sink = child.stdin.take().expect("stdin");
    sink.write_all(doc.to_string().as_bytes()).unwrap();
    drop(sink);
    let out = child.wait_with_output().expect("wait");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    meclaw_core::serde_json::from_slice(&out.stdout).expect("a JSON list")
}

/// A store answer on the lane of `carry` in `phase`.
fn store_answer(phase: &str, carry: &str, hop: Value, rows: Value) -> Value {
    json!({"params": {"judge": JUDGE},
           "body": {"messages": [{"origin": "tool", "type": "tool_result",
                                  "text": rows.to_string()}]},
           "envelope": {"header": {"hop": hop,
                                   "context": {"aff_phase": phase, "aff_carry": carry}}}})
}

/// The store ops among `out`, as `(operation, table, phase)`.
fn store_ops(out: &[Value]) -> Vec<(String, String, String)> {
    out.iter()
        .filter(|m| m["header"]["route"] == "astore")
        .map(|m| {
            let op: Value =
                meclaw_core::serde_json::from_str(m["messages"][0]["text"].as_str().unwrap())
                    .unwrap();
            (
                op["operation"].as_str().unwrap_or_default().to_string(),
                op["table"].as_str().unwrap_or_default().to_string(),
                m["header"]["phase"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
            )
        })
        .collect()
}

/// The acknowledgement among `out`.
fn ack_in(out: &[Value]) -> Value {
    let m = out
        .iter()
        .find(|m| m["header"]["route"] == "ack")
        .unwrap_or_else(|| panic!("no ack: {out:?}"));
    meclaw_core::serde_json::from_str(m["messages"][0]["text"].as_str().unwrap()).unwrap()
}

#[tokio::test]
async fn gh1728_a_verdict_writes_its_entry_only_after_the_claim() {
    if shipped_affinity().is_none() {
        return;
    }
    // The lane of an `accept` after the read of an OPEN proposal: both
    // overlapping verdicts are here.
    let lane = json!({"op": "decide_entry", "call_id": "c1", "actor": JUDGE,
        "a": {"op": "decide_entry", "proposal_id": "prop:p1", "verdict": "accept"},
        "origin_round": ROUND, "round_raw": ROUND, "pid": "prop:p1",
        "p": {"id": "prop:p1", "status": "open", "entity_ref": PERSON, "class": "hint",
              "value": "{\"text\": \"ONCE-WORD\"}", "origin": "said",
              "quote_ref": "{\"turn_id\": \"t-1\"}", "told_by": "", "source_ref": "turn:t-1",
              "purpose": "[]", "origin_round": ROUND}});
    let class = json!([{"name": "hint", "protected": 0, "purpose_default": "[\"conduct\"]",
                        "speaker_only": 0, "internal": 0, "direct": 0}]);
    let out = tokio::task::spawn_blocking(move || {
        run_gate(&store_answer(
            "class",
            &lane.to_string(),
            json!({"operation": "select"}),
            class,
        ))
    })
    .await
    .unwrap();
    let ops = store_ops(&out);
    assert_eq!(
        ops,
        [(
            "update".to_string(),
            "proposals".to_string(),
            "claim".to_string()
        )],
        "the claim goes alone, no entry beside it: {out:?}"
    );
    assert!(
        !out.iter().any(|m| m["header"]["route"] == "ack"),
        "nobody is told before the claim: {out:?}"
    );
    let carry = out
        .iter()
        .find(|m| m["header"]["route"] == "astore")
        .unwrap()["header"]["carry"]
        .as_str()
        .unwrap()
        .to_string();

    // The verdict that lost: the update moved nothing.
    let lost_carry = carry.clone();
    let lost = tokio::task::spawn_blocking(move || {
        run_gate(&store_answer(
            "claim",
            &lost_carry,
            json!({"operation": "update", "rows_affected": 0}),
            json!([]),
        ))
    })
    .await
    .unwrap();
    assert!(
        !store_ops(&lost)
            .iter()
            .any(|(op, table, _)| op == "insert" && table == "entries"),
        "no entry: {lost:?}"
    );
    let a = ack_in(&lost);
    assert_eq!(a["outcome"].as_str(), Some("rejected"), "{a}");
    assert_eq!(a["reason_code"].as_str(), Some("proposal_not_open"), "{a}");

    // The verdict that won: one entry, and the ack once it landed.
    let won = tokio::task::spawn_blocking(move || {
        run_gate(&store_answer(
            "claim",
            &carry,
            json!({"operation": "update", "rows_affected": 1}),
            json!([]),
        ))
    })
    .await
    .unwrap();
    let ops = store_ops(&won);
    assert!(
        ops.iter()
            .any(|(op, table, _)| op == "insert" && table == "entries"),
        "{won:?}"
    );
    assert!(
        !won.iter().any(|m| m["header"]["route"] == "ack"),
        "nobody is told before the entry landed: {won:?}"
    );
    let carry = won
        .iter()
        .find(|m| m["header"]["route"] == "astore")
        .unwrap()["header"]["carry"]
        .as_str()
        .unwrap()
        .to_string();
    let landed = tokio::task::spawn_blocking(move || {
        run_gate(&store_answer(
            "commit",
            &carry,
            json!({"operation": "insert", "rows_affected": 1}),
            json!([]),
        ))
    })
    .await
    .unwrap();
    assert_eq!(
        ack_in(&landed)["outcome"].as_str(),
        Some("accepted"),
        "{landed:?}"
    );
}
