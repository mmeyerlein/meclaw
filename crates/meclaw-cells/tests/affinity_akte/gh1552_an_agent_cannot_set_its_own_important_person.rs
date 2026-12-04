//! GH #1552 (affinity 4.0.0, w4 akte, OR-W4-29 b) -- an agent cannot set its
//! own important person.
//!
//! WHY: the door of contract change 3 is for the owner and the operator only.
//! An agent writing about itself may set entries of origin `set` beside the
//! judge, but a speaker-only class stays closed to it
//! (`protected_only_by_the_person`).

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_an_agent_cannot_set_its_own_important_person() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let mut e = set_entry_of("important_person", "SEED-PERSON daughter Mia");
    e["entity_ref"] = json!("entity:aiden");
    e["source_ref"] = json!("operator-seed");
    let set = json!({"op": "set_entry", "entry": e, "status": "valid"});
    let (ack, _) = write_as(&h, &mut rx, "agent:aiden", set).await;
    assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{ack}");
    assert_eq!(
        ack["reason_code"].as_str(),
        Some("protected_only_by_the_person"),
        "{ack}"
    );
    let rows = entries_of(&h, &mut rx, "entries", "entity:aiden").await;
    assert!(
        rows.iter()
            .all(|r: &Value| !r.to_string().contains("SEED-PERSON")),
        "{rows:?}"
    );
    // Positive control: the same agent sets a class that is not speaker-only.
    let mut core = set_entry_of("core", "AGENT-CORE");
    core["entity_ref"] = json!("entity:aiden");
    let (ack, _) = write_as(
        &h,
        &mut rx,
        "agent:aiden",
        json!({"op": "set_entry", "entry": core, "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    h.shutdown().await;
}
