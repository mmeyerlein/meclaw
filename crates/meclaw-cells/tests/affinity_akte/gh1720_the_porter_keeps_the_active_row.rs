//! GH #1720 -- the porter keeps every row of a key with history.
//!
//! WHY: `entities` and `subscribers` keep their history under the same key: a
//! curated correction marks the active entity row `superseded` and appends the
//! new one, a new subscription marks the old row `inactive` and appends the
//! new one. An export carries all of them. The import used to write only the
//! FIRST row of a key it did not hold yet, so a history row exported before the
//! active one left the hive without its current name or subscription. The
//! active row must arrive, read back positively by its name and its status, and
//! the history row must arrive beside it (No-Delete): the receipt counts every
//! row written, and a select without a status filter reads both back. Both
//! orders are pinned -- history before the active row and the active row first.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

const FORMAT: &str = "meclaw-affinity-export/1";

fn entity_row(eid: &str, name: &str, status: &str, at: &str) -> Value {
    json!({"entity_id": eid, "kind": "person", "display_name": name,
           "canonical_name": name.to_lowercase(), "owner_member": "member:rowan",
           "mx": {}, "status": status, "supersedes": "", "source": "curated",
           "confidence": 100, "recorded_at": at})
}

fn subscriber_row(id: &str, channel: &str, status: &str) -> Value {
    json!({"id": id, "cell_path": "/colony/rowan/push_sink", "subject": "entity:rowan",
           "audience": "agent:aiden", "channel": channel, "slots": ["name"],
           "pack_hash": "", "status": status, "sent_at": "", "retry": {}})
}

/// The `(col, status)` pairs of a select, sorted, so the order rows come back in
/// does not matter.
fn pairs(rows: &Value, col: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r[col].as_str().unwrap_or_default().to_string(),
                r["status"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect();
    out.sort();
    out
}

fn owned(p: &[(&str, &str)]) -> Vec<(String, String)> {
    p.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// The receipt counts every row of both keys as written and none as dropped.
fn assert_all_written(r: &Value, rows: i64) {
    assert_eq!(r["rows_written"].as_i64(), Some(rows), "{r}");
    assert_eq!(r["dropped"].as_i64(), Some(0), "{r}");
    assert_eq!(r["dropped_reasons"], json!({}), "{r}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1720_the_porter_keeps_the_active_row() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    // entity:rowan carries its history first, entity:wren its active row first.
    let eid = "entity:rowan";
    let wren = "entity:wren";
    let entities = json!({"format": FORMAT, "table": "entities",
        "schema": {"entity_id": "text", "kind": "text", "display_name": "text",
                   "canonical_name": "text", "owner_member": "text", "mx": "json",
                   "status": "text", "supersedes": "text", "source": "text",
                   "confidence": "int", "recorded_at": "text"},
        "rows": [entity_row(eid, "Ro", "superseded", "2026-01-01T00:00:00Z"),
                 entity_row(eid, "Rowan Pike", "active", "2026-02-01T00:00:00Z"),
                 entity_row(wren, "Wren Hale", "active", "2026-02-01T00:00:00Z"),
                 entity_row(wren, "Wr", "superseded", "2026-01-01T00:00:00Z")]});
    let (route, receipt) = import_part(&h, &mut rx, entities).await;
    assert_eq!(route, "dump", "{}", turn_text(&receipt));
    assert_all_written(&turn_json(&receipt), 4);
    let rows = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "entities",
               "columns": ["entity_id", "display_name", "status"],
               "where": {"entity_id": eid, "status": "active"}, "limit": 5}),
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
        ["Rowan Pike"],
        "the active entity row arrived: {rows}"
    );
    for (key, want) in [
        (eid, [("Ro", "superseded"), ("Rowan Pike", "active")]),
        (wren, [("Wr", "superseded"), ("Wren Hale", "active")]),
    ] {
        let rows = probe(
            &h,
            &mut rx,
            json!({"operation": "select", "table": "entities",
                   "columns": ["entity_id", "display_name", "status"],
                   "where": {"entity_id": key}, "limit": 5}),
        )
        .await;
        assert_eq!(
            pairs(&rows, "display_name"),
            owned(&want),
            "the entity history of {key} arrived beside the active row: {rows}"
        );
    }

    // The first subscription carries its history first, the second its active row first.
    let sid = "sub:/colony/rowan/push_sink|entity:rowan";
    let sid2 = "sub:/colony/rowan/push_sink|entity:wren";
    let subscribers = json!({"format": FORMAT, "table": "subscribers",
        "schema": {"id": "text", "cell_path": "text", "subject": "text", "audience": "text",
                   "channel": "text", "slots": "json", "pack_hash": "text", "status": "text",
                   "sent_at": "text", "retry": "json"},
        "rows": [subscriber_row(sid, "telegram", "inactive"),
                 subscriber_row(sid, "phone", "active"),
                 subscriber_row(sid2, "phone", "active"),
                 subscriber_row(sid2, "telegram", "inactive")]});
    let (route, receipt) = import_part(&h, &mut rx, subscribers).await;
    assert_eq!(route, "dump", "{}", turn_text(&receipt));
    assert_all_written(&turn_json(&receipt), 4);
    let subs = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "subscribers",
               "columns": ["id", "channel", "status"],
               "where": {"id": sid, "status": "active"}, "limit": 5}),
    )
    .await;
    let channels: Vec<&str> = subs
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["channel"].as_str())
        .collect();
    assert_eq!(
        channels,
        ["phone"],
        "the active subscription arrived: {subs}"
    );
    for key in [sid, sid2] {
        let subs = probe(
            &h,
            &mut rx,
            json!({"operation": "select", "table": "subscribers",
                   "columns": ["id", "channel", "status"],
                   "where": {"id": key}, "limit": 5}),
        )
        .await;
        assert_eq!(
            pairs(&subs, "channel"),
            owned(&[("phone", "active"), ("telegram", "inactive")]),
            "the inactive subscription of {key} arrived beside the active one: {subs}"
        );
    }
    h.shutdown().await;
}
