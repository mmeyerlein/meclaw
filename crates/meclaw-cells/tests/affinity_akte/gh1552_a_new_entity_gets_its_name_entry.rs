//! GH #1552 (affinity 4.0.0, w4 akte, OR-W4-26) -- a new entity gets its
//! `name` entry.
//!
//! WHY: the class `name` carries the names of ALL entities (contract 2), and the
//! judge knows a person only through `entries_query`. Before this fix
//! `upsert_entity` wrote the record and no entry, so a person created later
//! (not seeded) stayed nameless for the judge. Now the record and one `name`
//! entry are written together: origin `set`, status `valid`, value
//! `{part: "nickname", text: <display_name>}`, in the round of the call, decided
//! by the actor of the edge. The same name again writes nothing new.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

/// The `name` rows of `entity` (every status).
async fn names_of(
    h: &meclaw_testing::ColonyHandle,
    rx: &mut tokio::sync::mpsc::Receiver<meclaw_core::Message>,
    entity: &str,
) -> Vec<Value> {
    entries_of(h, rx, "entries", entity)
        .await
        .into_iter()
        .filter(|r| r["class"].as_str() == Some("name"))
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_new_entity_gets_its_name_entry() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let (ack, seen) = write_as(
        &h,
        &mut rx,
        OWNER,
        json!({"op": "upsert_entity", "entity_id": "entity:dana", "kind": "person",
               "display_name": "Dana Moss", "owner_member": OWNER}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = names_of(&h, &mut rx, "entity:dana").await;
    assert_eq!(rows.len(), 1, "one name entry: {rows:?}");
    let row = &rows[0];
    assert_eq!(
        json_col(row, "value"),
        json!({"part": "nickname", "text": "Dana Moss"}),
        "{row}"
    );
    assert_eq!(row["origin"].as_str(), Some("set"), "{row}");
    assert_eq!(row["status"].as_str(), Some("valid"), "{row}");
    assert_eq!(row["release"].as_str(), Some("companion"), "{row}");
    assert_eq!(row["decided_by"].as_str(), Some(OWNER), "{row}");
    assert_eq!(row["source_ref"].as_str(), Some(OWNER), "{row}");
    assert_eq!(
        json_col(row, "audience_set"),
        json!(["agent:aiden", "member:alex"]),
        "the round of the call: {row}"
    );
    assert!(
        changes_in(&seen)
            .iter()
            .any(|c| c == &json!({"entity_ref": "entity:dana", "class": "name"})),
        "the new name is announced"
    );

    // The judge finds the person by name.
    let (route, answer) = ask_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "entries_query", "entity_ref": "entity:dana", "class": ["name"]}),
    )
    .await;
    assert_eq!(route, "entries_result", "{answer}");
    assert!(answer.to_string().contains("Dana Moss"), "{answer}");

    // The same name again: a new record row, no new name entry.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        json!({"op": "upsert_entity", "entity_id": "entity:dana", "kind": "person",
               "display_name": "Dana  Moss", "mx": {"provenance": "again"}}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = names_of(&h, &mut rx, "entity:dana").await;
    assert_eq!(rows.len(), 1, "an unchanged name writes no row: {rows:?}");
    h.shutdown().await;
}
