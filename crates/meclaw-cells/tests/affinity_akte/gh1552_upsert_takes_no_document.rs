//! GH #1552 (affinity 4.0.0, w4 akte, contract 5) -- `upsert_entity` without a document.
//!
//! WHY: the person record is no AIeOS document any more. The store declares
//! neither `aieos` nor `aieos_version`, the gate carries no document check,
//! and `upsert_entity` takes `kind`, `display_name`, `mx`, `owner_member` and
//! `status`. A caller still sending the old form (`aieos`) is refused
//! `unknown_field` instead of being told `accepted` while every fact in the
//! document silently vanished. A release under the retired root `aieos.` is
//! refused; `mx.*` and `entry:<class>` are the roots that remain.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_upsert_takes_no_document() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let store = read_json(&root.join("store/config.json"));
    let entities = &store["params"]["schema"]["entities"];
    for gone in ["aieos", "aieos_version"] {
        assert!(
            entities.get(gone).is_none(),
            "entities still declares {gone}"
        );
    }
    let gate = script_of("gate");
    for gone in ["check_aieos", "SECTIONS", "AIEOS_MAJOR", "\"aieos.\""] {
        assert!(!gate.contains(gone), "the gate still carries {gone}");
    }
    assert!(
        !root.join("aieos.schema.json").exists(),
        "the vendored document schema left with the document"
    );

    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        json!({"op": "upsert_entity", "kind": "person", "display_name": "Kim Vale",
               "owner_member": OWNER, "mx": {"provenance": "test"}, "status": "active"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let eid = ack["entity_id"].as_str().expect("entity id").to_string();
    let rows = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "entities",
               "columns": ["entity_id", "kind", "display_name", "owner_member", "mx", "status"],
               "where": {"entity_id": eid.clone()}, "limit": 5}),
    )
    .await;
    assert_eq!(rows.as_array().map(|a| a.len()), Some(1), "{rows}");
    assert_eq!(rows[0]["display_name"].as_str(), Some("Kim Vale"));
    assert_eq!(rows[0]["status"].as_str(), Some("active"));
    assert_eq!(
        json_col(&rows[0], "mx")["provenance"].as_str(),
        Some("test")
    );

    let (ack, _) = write_as(
        &h,
        &mut rx,
        OWNER,
        json!({"op": "upsert_entity", "kind": "person", "display_name": "Lee Vale",
               "aieos": {"standard": {"protocol": "AIEOS", "version": "1.1.0"},
                         "metadata": {"instance_id": "x-1"},
                         "identity": {"names": {"first": "Lee"}}}}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(ack["reason_code"].as_str(), Some("unknown_field"));
    let lee = probe(
        &h,
        &mut rx,
        json!({"operation": "select", "table": "entities", "columns": ["entity_id"],
               "where": {"display_name": "Lee Vale"}, "limit": 5}),
    )
    .await;
    assert_eq!(lee.as_array().map(|a| a.len()), Some(0), "{lee}");

    for (path, want) in [
        ("aieos.identity.names", "rejected"),
        ("entry:name", "accepted"),
        ("mx.relations", "accepted"),
    ] {
        let (ack, _) = write_as(
            &h,
            &mut rx,
            OWNER,
            json!({"op": "set_disclosure", "entity_id": PERSON, "field_path": path,
                   "audience": "agent:aiden", "mode": "share"}),
        )
        .await;
        assert_eq!(ack["outcome"].as_str(), Some(want), "{path}: {ack}");
        if want == "rejected" {
            assert_eq!(
                ack["reason_code"].as_str(),
                Some("disclosure_field_unrooted")
            );
        }
    }
    h.shutdown().await;
}
