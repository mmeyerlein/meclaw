//! GH #1552 (affinity 4.0.0, w4 akte, contract 1 and 4) -- a new state supersedes, it
//! never overwrites.
//!
//! WHY: "what did we think, and when did that change" must stay a read. A new
//! state of an entry is a new row with `supersedes`; the old row keeps its
//! value and moves only its lifecycle -- status `superseded` and `superseded_by`
//! the new id (OR-D51-1-oc1-1: the `entities.status` form).

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1552_a_new_state_supersedes_and_never_overwrites() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;

    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "set_entry", "entry": judged_entry("address_form", "formal address", "t-1"),
               "status": "valid"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let old = ack["id"].as_str().expect("entry id").to_string();
    assert!(
        old.len() == 15
            && old.starts_with("en-")
            && old[3..].chars().all(|c| c.is_ascii_hexdigit()),
        "an entry id is `en-` + 12 hex: {old}"
    );

    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "supersede_entry", "id": old,
               "entry": judged_entry("address_form", "first name basis", "t-2"),
               "reason": "asked to be called by the first name"}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    let new = ack["id"].as_str().expect("new entry id").to_string();
    assert_ne!(new, old);

    let rows = entries_of(&h, &mut rx, "entries", PERSON).await;
    let form: Vec<&Value> = rows
        .iter()
        .filter(|r| r["class"] == "address_form")
        .collect();
    assert_eq!(form.len(), 2, "two rows, none overwritten: {rows:?}");
    let o = form
        .iter()
        .find(|r| r["id"] == old.as_str())
        .expect("old row");
    let n = form
        .iter()
        .find(|r| r["id"] == new.as_str())
        .expect("new row");
    assert_eq!(
        json_col(o, "value")["text"].as_str(),
        Some("formal address")
    );
    assert_eq!(o["status"].as_str(), Some("superseded"));
    assert_eq!(o["superseded_by"].as_str(), Some(new.as_str()));
    assert_eq!(
        json_col(n, "value")["text"].as_str(),
        Some("first name basis")
    );
    assert_eq!(n["supersedes"].as_str(), Some(old.as_str()));
    assert_eq!(n["status"].as_str(), Some("valid"));
    // OR-D51-1-oc1-1: an entry row is stamped to the microsecond, the order
    // `./brief` reads the entries of one class in.
    for row in [o, n] {
        let at = row["recorded_at"].as_str().unwrap_or_default();
        let frac = at.split('.').nth(1).unwrap_or_default();
        assert!(
            frac.len() == 7 && frac.ends_with('Z') && frac[..6].chars().all(|c| c.is_ascii_digit()),
            "recorded_at to the microsecond: {at}"
        );
    }

    h.shutdown().await;
}
