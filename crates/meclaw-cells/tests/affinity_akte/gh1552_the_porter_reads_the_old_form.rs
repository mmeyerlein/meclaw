//! GH #1552 (affinity 4.0.0, w4 akte) -- the porter reads the old form.
//!
//! WHY: a member reborn under affinity 4.0.0 brings an export written by 3.x,
//! whose entity rows carry the whole document in `aieos`. The import must not
//! refuse it (the data hand-over of the rebirth would break) and must not keep
//! it: the row is written without the document, its name parts become entries of
//! the class `name` (origin `set`), a release of `aieos.identity.names` becomes
//! `entry:name`, and every other `aieos.*` release and every old proposal is
//! dropped -- counted in the receipt, so the hand-over says what it left behind
//! (OR-W45-P-7).

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_the_porter_reads_the_old_form() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    const FORMAT: &str = "meclaw-affinity-export/1";
    let old = "entity:quinn";

    let entities = json!({"format": FORMAT, "table": "entities",
        "schema": {"entity_id": "text", "kind": "text", "display_name": "text",
                   "canonical_name": "text", "owner_member": "text", "aieos": "json",
                   "aieos_version": "text", "mx": "json", "status": "text",
                   "supersedes": "text", "source": "text", "confidence": "int",
                   "recorded_at": "text"},
        "rows": [{"entity_id": old, "kind": "person", "display_name": "Quinn Hale",
                  "owner_member": "member:quinn", "aieos_version": "1.1.0",
                  "aieos": {"standard": {"protocol": "AIEOS", "version": "1.1.0"},
                            "metadata": {"instance_id": "q-1"},
                            "identity": {"names": {"first": "Quinn", "last": "Hale",
                                                   "middle": "", "nickname": "Q"}},
                            "interests": {"hobbies": ["chess"]}},
                  "mx": {"provenance": "seed"}, "status": "active", "supersedes": "",
                  "source": "curated", "confidence": 100,
                  "recorded_at": "2026-01-01T00:00:00Z"}]});
    let (route, receipt) = import_part(&h, &mut rx, entities).await;
    assert_eq!(
        route,
        "dump",
        "the old form is read, not refused: {}",
        turn_text(&receipt)
    );

    let rows = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "entities",
               "columns": ["entity_id", "display_name", "mx"],
               "where": {"entity_id": old}, "limit": 5}),
    )
    .await;
    assert_eq!(rows.as_array().map(|a| a.len()), Some(1), "{rows}");
    let names = entries_of(&h, &mut rx, "entries", old).await;
    let mut parts: Vec<(String, String)> = names
        .iter()
        .filter(|r| r["class"] == "name")
        .map(|r| {
            let v = json_col(r, "value");
            assert_eq!(r["origin"].as_str(), Some("set"), "{r}");
            assert_eq!(r["status"].as_str(), Some("valid"), "{r}");
            (
                v["part"].as_str().unwrap_or_default().to_string(),
                v["text"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect();
    parts.sort();
    assert_eq!(
        parts,
        [
            ("first".to_string(), "Quinn".to_string()),
            ("last".to_string(), "Hale".to_string()),
            ("nickname".to_string(), "Q".to_string()),
        ],
        "the name parts became entries, the empty one did not: {names:?}"
    );
    assert!(
        !format!("{names:?}").contains("chess"),
        "nothing but the names survives the document"
    );

    let disclosure = json!({"format": FORMAT, "table": "disclosure",
        "schema": {"id": "text", "entity_id": "text", "field_path": "text", "audience": "text",
                   "mode": "text", "decided_at": "text", "audience_set": "json"},
        "rows": [
            {"id": "disc:q-names", "entity_id": old, "field_path": "aieos.identity.names",
             "audience": "agent:aiden", "mode": "share", "decided_at": "2026-01-01T00:00:00Z",
             "audience_set": ["agent:aiden"]},
            {"id": "disc:q-hobbies", "entity_id": old, "field_path": "aieos.interests",
             "audience": "agent:aiden", "mode": "share", "decided_at": "2026-01-01T00:00:00Z",
             "audience_set": ["agent:aiden"]},
            {"id": "disc:q-brain", "entity_id": old, "field_path": "mx.brain",
             "audience": "agent:aiden", "mode": "share", "decided_at": "2026-01-01T00:00:00Z",
             "audience_set": ["agent:aiden"]}]});
    let (route, receipt) = import_part(&h, &mut rx, disclosure).await;
    assert_eq!(route, "dump", "{}", turn_text(&receipt));
    assert_eq!(
        turn_json(&receipt)["dropped"].as_i64(),
        Some(1),
        "{}",
        turn_text(&receipt)
    );
    let paths = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "disclosure", "columns": ["id", "field_path"],
               "where": {"entity_id": old}, "limit": 10}),
    )
    .await;
    let mut got: Vec<String> = paths
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["field_path"].as_str().unwrap_or_default().to_string())
        .collect();
    got.sort();
    assert_eq!(got, ["entry:name", "mx.brain"], "{paths}");

    let proposals = json!({"format": FORMAT, "table": "proposals",
        "schema": {"id": "text", "source_ref": "text", "entity_ref": "text", "field_path": "text",
                   "audience": "text", "origin_round": "text", "value": "json", "status": "text",
                   "decided_by": "text", "decided_at": "text", "recorded_at": "text",
                   "supersedes": "text"},
        "rows": [{"id": "prop:q-1", "source_ref": "turn:t-1", "entity_ref": old,
                  "field_path": "aieos.interests.hobbies", "audience": "", "origin_round": "",
                  "value": ["chess"], "status": "accepted", "decided_by": "", "decided_at": "",
                  "recorded_at": "2026-01-01T00:00:00Z", "supersedes": ""}]});
    let (route, receipt) = import_part(&h, &mut rx, proposals).await;
    assert_eq!(route, "dump", "{}", turn_text(&receipt));
    assert_eq!(
        turn_json(&receipt)["dropped"].as_i64(),
        Some(1),
        "{}",
        turn_text(&receipt)
    );
    let left = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "proposals", "columns": ["id"],
               "where": {"entity_ref": old}, "limit": 5}),
    )
    .await;
    assert_eq!(left.as_array().map(|a| a.len()), Some(0), "{left}");
    h.shutdown().await;
}
