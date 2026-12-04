//! GH #1552 (affinity 4.0.0, w4 akte) -- a stranger's rename writes no
//! `name` entry.
//!
//! WHY: the `name` entry an `upsert_entity` writes is a fact of origin `set`,
//! valid on arrival and read by the judge and by brief. Only who may write it
//! that way writes it: the owner of the entity (the record after this write),
//! the operator and the judge. Anybody else -- a role, another member, a model
//! through the agent's door -- may still create a record, but writes no
//! `name` entry, and a change of the name of an existing record is refused
//! `not_allowed`: the old entry stays valid and current.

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

fn text(r: &Value) -> String {
    json_col(r, "value")["text"]
        .as_str()
        .unwrap_or("")
        .to_string()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_strangers_rename_writes_no_name_entry() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let upsert = |name: &str| {
        json!({"op": "upsert_entity", "entity_id": "entity:dana", "kind": "person",
               "display_name": name})
    };
    let mut first = upsert("Dana Moss");
    first["owner_member"] = json!(OWNER);
    let (ack, _) = write_as(&h, &mut rx, OWNER, first).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");

    for stranger in ["agent:counselor", STRANGER] {
        let (ack, _) = write_as(&h, &mut rx, stranger, upsert("STRANGE-NAME")).await;
        assert_eq!(
            ack["outcome"].as_str(),
            Some("rejected"),
            "{stranger}: {ack}"
        );
        assert_eq!(
            ack["reason_code"].as_str(),
            Some("not_allowed"),
            "{stranger}: {ack}"
        );
    }
    let rows = names_of(&h, &mut rx, "entity:dana").await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(text(&rows[0]), "Dana Moss", "{rows:?}");
    assert_eq!(rows[0]["status"].as_str(), Some("valid"), "{rows:?}");
    assert_eq!(rows[0]["superseded_by"].as_str(), Some(""), "{rows:?}");
    assert_eq!(rows[0]["decided_by"].as_str(), Some(OWNER), "{rows:?}");
    // The record keeps its name too.
    let recs = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "entities",
               "columns": ["display_name"], "where": {"entity_id": "entity:dana"},
               "limit": 50}),
    )
    .await;
    assert!(!recs.to_string().contains("STRANGE-NAME"), "{recs}");
    assert!(recs.to_string().contains("Dana Moss"), "{recs}");

    // The seeded person: its parts stay untouched.
    let before = names_of(&h, &mut rx, PERSON).await;
    let (ack, _) = write_as(
        &h,
        &mut rx,
        "agent:counselor",
        json!({"op": "upsert_entity", "entity_id": PERSON, "kind": "person",
               "display_name": "STRANGE-NAME"}),
    )
    .await;
    assert_eq!(ack["reason_code"].as_str(), Some("not_allowed"), "{ack}");
    assert_eq!(names_of(&h, &mut rx, PERSON).await, before);

    // A stranger may still create a record nobody owns -- without a name entry.
    let (ack, _) = write_as(
        &h,
        &mut rx,
        "agent:counselor",
        json!({"op": "upsert_entity", "entity_id": "entity:zoe", "kind": "person",
               "display_name": "Zoe Hart"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = names_of(&h, &mut rx, "entity:zoe").await;
    assert!(rows.is_empty(), "{rows:?}");

    // Positive control: the judge and the operator rename.
    let (ack, _) = write_as(&h, &mut rx, JUDGE, upsert("Dana Berg")).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let (ack, _) = write_as(&h, &mut rx, "operator", upsert("Dana Kern")).await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let rows = names_of(&h, &mut rx, "entity:dana").await;
    let current: Vec<String> = rows
        .iter()
        .filter(|r| r["status"].as_str() == Some("valid"))
        .map(text)
        .collect();
    assert_eq!(current, vec!["Dana Kern".to_string()], "{rows:?}");
    let judged = rows
        .iter()
        .find(|r| text(r) == "Dana Berg")
        .expect("the judge's name");
    assert_eq!(judged["decided_by"].as_str(), Some(JUDGE), "{judged}");
    h.shutdown().await;
}
