//! GH #1728 (affinity 4.0.x) -- a release of a name part is not a
//! release of the name.
//!
//! WHY: affinity 3.x released name parts one by one ("only the first name to the
//! directory"); 4.0.0 knows one release of the whole class, `entry:name`. The
//! import lifted a release of a part to the class, so the last name, the
//! nickname and the middle name became free for the same audience after a
//! rebirth. Only a release of the whole names maps to `entry:name`; a release
//! of a part is dropped (fail-closed) and counted under its own reason.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_a_release_of_a_name_part_is_dropped_and_counted() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let old = "entity:quinn";
    let disclosure = json!({"format": "meclaw-affinity-export/1", "table": "disclosure",
        "schema": {"id": "text", "entity_id": "text", "field_path": "text", "audience": "text",
                   "mode": "text", "decided_at": "text", "audience_set": "json"},
        "rows": [
            {"id": "disc:q-first", "entity_id": old, "field_path": "aieos.identity.names.first",
             "audience": "peer:rowan", "mode": "share", "decided_at": "2026-01-01T00:00:00Z",
             "audience_set": ["peer:rowan"]},
            {"id": "disc:q-names", "entity_id": old, "field_path": "aieos.identity.names",
             "audience": "agent:aiden", "mode": "share", "decided_at": "2026-01-01T00:00:00Z",
             "audience_set": ["agent:aiden"]}]});
    let (route, receipt) = import_part(&h, &mut rx, disclosure).await;
    assert_eq!(route, "dump", "{}", turn_text(&receipt));
    let r = turn_json(&receipt);
    assert_eq!(r["dropped"].as_i64(), Some(1), "{r}");
    assert_eq!(
        r["dropped_reasons"],
        json!({"partial_name_release": 1}),
        "{r}"
    );
    let rows = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "disclosure",
               "columns": ["id", "field_path", "audience"],
               "where": {"entity_id": old}, "limit": 10}),
    )
    .await;
    let got: Vec<(String, String)> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["field_path"].as_str().unwrap_or_default().to_string(),
                r["audience"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [("entry:name".to_string(), "agent:aiden".to_string())],
        "the whole names map, the first name alone releases nothing: {rows}"
    );
    h.shutdown().await;
}
