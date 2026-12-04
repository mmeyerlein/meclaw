//! GH #1720 -- a key without history keeps one row, and the receipt says why
//! the others stayed behind.
//!
//! WHY: only `entities` and `subscribers` hold several rows under one key; in
//! every other keyed table a key names exactly one row. A part that carries
//! such a key twice keeps the current row (not `superseded`, not `inactive`)
//! and counts every other one in `dropped`, with its reason in
//! `dropped_reasons`: `superseded_history` for a row the source had already
//! replaced, so the hand-over says what it left behind instead of keeping
//! whichever row came first. `entities` keeps its history under the key, but a
//! second ACTIVE row of one key (a broken source) is still one too many: it is
//! counted as `duplicate_key`, and its old-form names are not entered twice.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

const FORMAT: &str = "meclaw-affinity-export/1";

fn proposal_row(id: &str, status: &str, text: &str) -> Value {
    json!({"id": id, "source_ref": "turn:t-7", "entity_ref": "entity:wren",
           "field_path": "", "audience": "", "origin_round": "",
           "value": {"text": text}, "status": status, "decided_by": "", "decided_at": "",
           "recorded_at": "2026-03-01T00:00:00Z", "supersedes": "", "class": "core",
           "origin": "said", "quote_ref": {}, "quote": "", "told_by": "",
           "purpose": ["conduct"], "release": "companion", "reason": ""})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1720_a_duplicate_key_is_dropped_with_its_reason() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let pid = "prop:wren-1";
    let proposals = json!({"format": FORMAT, "table": "proposals",
        "schema": {"id": "text", "source_ref": "text", "entity_ref": "text",
                   "field_path": "text", "audience": "text", "origin_round": "text",
                   "value": "json", "status": "text", "decided_by": "text",
                   "decided_at": "text", "recorded_at": "text", "supersedes": "text",
                   "class": "text", "origin": "text", "quote_ref": "json", "quote": "text",
                   "told_by": "text", "purpose": "json", "release": "text", "reason": "text"},
        "rows": [proposal_row(pid, "superseded", "Wren keeps bees"),
                 proposal_row(pid, "open", "Wren keeps bees and goats")]});
    let (route, receipt) = import_part(&h, &mut rx, proposals).await;
    assert_eq!(route, "dump", "{}", turn_text(&receipt));
    let r = turn_json(&receipt);
    assert_eq!(r["rows_written"].as_i64(), Some(1), "{r}");
    assert_eq!(r["dropped"].as_i64(), Some(1), "{r}");
    assert_eq!(
        r["dropped_reasons"],
        json!({"superseded_history": 1}),
        "the receipt names why the row stayed behind: {r}"
    );
    let rows = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "proposals", "columns": ["id", "status"],
               "where": {"id": pid}, "limit": 5}),
    )
    .await;
    let statuses: Vec<&str> = rows
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["status"].as_str())
        .collect();
    assert_eq!(
        statuses,
        ["open"],
        "the current row is the one kept: {rows}"
    );
    h.shutdown().await;
}

fn quinn_row(name: &str, first: &str) -> Value {
    json!({"entity_id": "entity:quinn", "kind": "person", "display_name": name,
           "owner_member": "member:quinn", "aieos_version": "1.1.0",
           "aieos": {"identity": {"names": {"first": first}}},
           "mx": {}, "status": "active", "supersedes": "", "source": "curated",
           "confidence": 100, "recorded_at": "2026-01-01T00:00:00Z"})
}

/// A broken source with two ACTIVE rows under one entity key: `entities` keeps
/// its history, but a key has one current row, so the second active row is a
/// `duplicate_key` -- and its old-form names do not become a second name entry.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1720_a_second_active_row_is_a_duplicate_key() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let eid = "entity:quinn";
    let entities = json!({"format": FORMAT, "table": "entities",
        "schema": {"entity_id": "text", "kind": "text", "display_name": "text",
                   "canonical_name": "text", "owner_member": "text", "aieos": "json",
                   "aieos_version": "text", "mx": "json", "status": "text",
                   "supersedes": "text", "source": "text", "confidence": "int",
                   "recorded_at": "text"},
        "rows": [quinn_row("Quinn Hale", "Quinn"), quinn_row("Quinn H.", "Quinny")]});
    let (route, receipt) = import_part(&h, &mut rx, entities).await;
    assert_eq!(route, "dump", "{}", turn_text(&receipt));
    let r = turn_json(&receipt);
    assert_eq!(r["rows_written"].as_i64(), Some(1), "{r}");
    assert_eq!(r["dropped"].as_i64(), Some(1), "{r}");
    assert_eq!(
        r["dropped_reasons"],
        json!({"duplicate_key": 1}),
        "the second active row is named as a duplicate key: {r}"
    );
    let rows = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "entities",
               "columns": ["entity_id", "display_name", "status"],
               "where": {"entity_id": eid}, "limit": 5}),
    )
    .await;
    let names: Vec<&str> = rows
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["display_name"].as_str())
        .collect();
    assert_eq!(
        names,
        ["Quinn Hale"],
        "the first active row is kept: {rows}"
    );
    let entries = entries_of(&h, &mut rx, "entries", eid).await;
    let firsts: Vec<String> = entries
        .iter()
        .filter(|r| r["class"] == "name")
        .map(|r| {
            json_col(r, "value")["text"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    assert_eq!(
        firsts,
        ["Quinn"],
        "exactly one name entry, from the kept row: {entries:?}"
    );
    h.shutdown().await;
}
