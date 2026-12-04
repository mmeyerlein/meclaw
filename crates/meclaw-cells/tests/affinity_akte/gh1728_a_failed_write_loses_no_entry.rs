//! GH #1728 (affinity 4.0.x) -- a write that fails loses no entry.
//!
//! WHY: the writes of an act went to the store as one bundle, and a bundle is no
//! transaction: when the new row of a `supersede_entry`, a `replace_entries` or
//! an `upsert_entity` was refused, the update that retired the old row still
//! ran, and the fact (or the record) had no current row left. The gate now
//! writes the new rows first and retires the old ones only once they landed.
//! A refused new row leaves the old one current; a refused retirement leaves
//! both standing. Either way the sender is told `rejected` with `store_error`.
//! The refusals come from unique indexes a pin puts on the store.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

/// A booted hive whose store keeps `indexes`, the seeded entries left out.
async fn hive_with_indexes(
    td: &tempfile::TempDir,
    root: &std::path::Path,
    indexes: Value,
) -> (
    meclaw_testing::ColonyHandle,
    tokio::sync::mpsc::Receiver<meclaw_core::Message>,
) {
    build_tree(td, root, Some(JUDGE), &[]);
    let store = td.path().join("main/affinity/store");
    let p = store.join("config.json");
    let mut cfg = read_json(&p);
    cfg["params"]["indexes"] = indexes;
    std::fs::write(&p, meclaw_core::serde_json::to_string_pretty(&cfg).unwrap()).unwrap();
    // The seeded name parts would break an index over the class; only the
    // schema line of the entries seed stays.
    let seed = store.join("seed/entries.jsonl");
    let text = std::fs::read_to_string(&seed).unwrap();
    let schema = text.lines().next().unwrap().to_string();
    std::fs::write(&seed, format!("{schema}\n")).unwrap();
    boot(td).await
}

fn rows_of_class<'a>(rows: &'a [Value], class: &str) -> Vec<&'a Value> {
    rows.iter().filter(|r| r["class"] == class).collect()
}

fn text_of(row: &Value) -> String {
    json_col(row, "value")["text"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_a_refused_new_row_leaves_the_old_one_current() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    // One row per entity, class and status: a second current row is refused.
    let (h, mut rx) = hive_with_indexes(
        &td,
        &root,
        json!({"one_per_status": {"table": "entries",
                                  "on": ["entity_ref", "class", "status"], "unique": true}}),
    )
    .await;

    // supersede_entry: the new state is refused, the old one stays valid.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": judged_entry("address_form", "OLD-FORM", "t-1"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let old = ack["id"].as_str().expect("entry id").to_string();
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "supersede_entry", "id": old,
               "entry": judged_entry("address_form", "NEW-FORM", "t-2"), "reason": "asked"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(ack["reason_code"].as_str(), Some("store_error"), "{ack}");

    // replace_entries: the new set is refused, the old row stays valid.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": set_entry_of("taboo", "OLD-TABOO"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "replace_entries", "entity_ref": PERSON, "class": "taboo",
               "entries": [{"value": {"text": "NEW-TABOO"}, "origin": "set",
                            "audience_set": ["member:alex"]}]}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(ack["reason_code"].as_str(), Some("store_error"), "{ack}");

    let rows = entries_of(&h, &mut rx, "entries", PERSON).await;
    for (class, word) in [("address_form", "OLD-FORM"), ("taboo", "OLD-TABOO")] {
        let kept = rows_of_class(&rows, class);
        assert_eq!(kept.len(), 1, "{class}: {rows:?}");
        assert_eq!(text_of(kept[0]), word, "{class}: {rows:?}");
        assert_eq!(
            kept[0]["status"].as_str(),
            Some("valid"),
            "{class}: {rows:?}"
        );
        assert_eq!(
            kept[0]["superseded_by"].as_str(),
            Some(""),
            "{class}: {rows:?}"
        );
    }
    h.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_a_refused_retirement_leaves_both_rows_standing() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    // One row per entity, class, status and value: retiring a state whose
    // value an earlier retired row already says is refused.
    let (h, mut rx) = hive_with_indexes(
        &td,
        &root,
        json!({"one_per_value": {"table": "entries",
                                 "on": ["entity_ref", "class", "status", "value"],
                                 "unique": true}}),
    )
    .await;
    let mut id = {
        let (ack, _) = write_as(
            &h,
            &mut rx,
            JUDGE,
            json!({"op": "set_entry", "entry": judged_entry("address_form", "FORM-A", "t-1"),
                   "status": "valid"}),
        )
        .await;
        assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
        ack["id"].as_str().expect("entry id").to_string()
    };
    for word in ["FORM-B", "FORM-A"] {
        let (ack, _) = write_as(
            &h,
            &mut rx,
            JUDGE,
            json!({"op": "supersede_entry", "id": id,
                   "entry": judged_entry("address_form", word, "t-2"), "reason": "asked"}),
        )
        .await;
        assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{word}: {ack}");
        id = ack["id"].as_str().expect("entry id").to_string();
    }
    // FORM-A is current again; retiring it collides with the first FORM-A.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "supersede_entry", "id": id,
               "entry": judged_entry("address_form", "FORM-C", "t-3"), "reason": "asked"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(ack["reason_code"].as_str(), Some("store_error"), "{ack}");

    let rows = entries_of(&h, &mut rx, "entries", PERSON).await;
    let current: Vec<String> = rows_of_class(&rows, "address_form")
        .into_iter()
        .filter(|r| r["status"] == "valid")
        .map(text_of)
        .collect();
    let mut current = current;
    current.sort();
    assert_eq!(current, ["FORM-A", "FORM-C"], "both stand: {rows:?}");
    h.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_a_refused_record_row_leaves_the_record_active() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    // One row per entity and kind: the new row of a rename is refused.
    let (h, mut rx) = hive_with_indexes(
        &td,
        &root,
        json!({"one_row": {"table": "entities", "on": ["entity_id", "kind"], "unique": true}}),
    )
    .await;
    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        json!({"op": "upsert_entity", "entity_id": PERSON, "kind": "person",
               "display_name": "Alex Renamed"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(ack["reason_code"].as_str(), Some("store_error"), "{ack}");
    let rows = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "entities",
               "columns": ["entity_id", "display_name", "status"],
               "where": {"entity_id": PERSON}, "limit": 10}),
    )
    .await;
    let rows = rows.as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["status"].as_str(), Some("active"), "{rows:?}");
    assert_eq!(
        rows[0]["display_name"].as_str(),
        Some("Alex Kern"),
        "{rows:?}"
    );
    h.shutdown().await;
}
