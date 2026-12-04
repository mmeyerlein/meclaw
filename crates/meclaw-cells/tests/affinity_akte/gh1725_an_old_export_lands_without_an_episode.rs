//! GH #1725 -- an export from before the episode reference imports again.
//!
//! WHY: since a reference may name an episode instead of a turn, an entry can
//! carry `quote_ref.episode_id`. An export written before that carries none:
//! its entries row must still land, keep its turn, and read back with an empty
//! episode, both from the store and through `entries_query`.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Map, Value, json};

const FORMAT: &str = "meclaw-affinity-export/1";

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1725_an_old_export_lands_without_an_episode() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let store = read_json(&root.join("store/config.json"));
    let mut schema = Map::new();
    for (col, decl) in store["params"]["schema"]["entries"].as_object().unwrap() {
        let ty = decl.as_str().or_else(|| decl["type"].as_str()).unwrap();
        schema.insert(col.clone(), json!(ty));
    }
    let row = json!({"id": "en-old-1", "entity_ref": PERSON, "class": "hint",
        "value": {"text": "OLD-EXPORT-WORD"}, "origin": "said", "status": "valid",
        "quote_ref": {"turn_id": "t-old", "session_id": "s-old"}, "told_by": "",
        "source_ref": "turn:t-old", "purpose": ["conduct"], "release": "companion",
        "audience_set": ["member:alex"], "consent": {}, "valid_from": "",
        "valid_until": "", "expires_at": "", "supersedes": "", "superseded_by": "",
        "proposal_id": "", "decided_by": "agent:judge",
        "recorded_at": "2026-10-01T00:00:00Z"});
    let part = json!({"format": FORMAT, "table": "entries", "schema": schema, "rows": [row]});
    let (route, receipt) = import_part(&h, &mut rx, part).await;
    assert_eq!(route, "dump", "{}", turn_text(&receipt));
    assert_eq!(
        turn_json(&receipt)["rows_written"].as_i64(),
        Some(1),
        "{}",
        turn_text(&receipt)
    );

    let rows = entries_of(&h, &mut rx, "entries", PERSON).await;
    let old: Vec<&Value> = rows.iter().filter(|r| r["id"] == "en-old-1").collect();
    assert_eq!(old.len(), 1, "the old row arrived: {rows:?}");
    let qref = json_col(old[0], "quote_ref");
    assert_eq!(qref["turn_id"].as_str(), Some("t-old"), "{qref}");
    assert_eq!(qref["episode_id"].as_str().unwrap_or(""), "", "{qref}");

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
        .map(|a| a.iter().filter(|e| e["id"] == "en-old-1").collect())
        .unwrap_or_default();
    assert_eq!(found.len(), 1, "{answer}");
    assert_eq!(found[0]["quote_ref"]["turn_id"].as_str(), Some("t-old"));
    assert_eq!(
        found[0]["quote_ref"]["episode_id"].as_str().unwrap_or(""),
        "",
        "{answer}"
    );
    h.shutdown().await;
}
