//! GH #1728 (affinity 4.0.x) -- a replace takes only what was set.
//!
//! WHY: `replace_entries` is the second door of the origin `set` (contract 3): the
//! operator, the owner and an agent about itself replace what THEY set. Before, the
//! read behind it took every current row of the class -- a confirmed entry with its
//! consent, a fact the judge wrote from a turn, the judge's own rows -- and moved
//! them all to `superseded`, past the judge. Now a replace supersedes the rows of
//! origin `set` the judge did not write, and never a confirmed one. A protected
//! class stays the judge's even when the call names no new entry at all:
//! `entries: []` used to skip every class check and empty the class.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

/// The row of `rows` whose value says `word`.
fn row_saying<'a>(rows: &'a [Value], word: &str) -> &'a Value {
    rows.iter()
        .find(|r| json_col(r, "value")["text"].as_str() == Some(word))
        .unwrap_or_else(|| panic!("no row says {word}: {rows:?}"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_a_replace_supersedes_only_the_rows_somebody_set() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let consent = json!({"wording": "Shall I call you that?", "at": "2026-12-01T10:00:00Z"});
    let mut said = judged_entry("address_form", "SAID-WORD", "t-2");
    said["source_ref"] = json!("counselor");
    for (actor, body) in [
        (
            JUDGE,
            json!({"op": "assert_entry", "status": "confirmed", "consent": consent,
                   "entry": judged_entry("address_form", "CONFIRMED-WORD", "t-1")}),
        ),
        (
            JUDGE,
            json!({"op": "set_entry", "status": "valid", "entry": said}),
        ),
        (
            JUDGE,
            json!({"op": "set_entry", "status": "valid",
                   "entry": set_entry_of("address_form", "JUDGE-SET-WORD")}),
        ),
        (
            "operator",
            json!({"op": "set_entry", "status": "valid",
                   "entry": set_entry_of("address_form", "OLD-SEED-WORD")}),
        ),
    ] {
        let (ack, _) = write_as(&h, &mut rx, actor, body.clone()).await;
        assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{body}: {ack}");
    }

    let (ack, _) = write_as(
        &h,
        &mut rx,
        "operator",
        json!({"op": "replace_entries", "entity_ref": PERSON, "class": "address_form",
               "entries": [{"value": {"text": "NEW-SEED-WORD"}, "origin": "set"}]}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    assert_eq!(
        ack["replaced"].as_i64(),
        Some(1),
        "only the seed row: {ack}"
    );

    let rows = entries_of(&h, &mut rx, "entries", PERSON).await;
    for (word, status) in [
        ("CONFIRMED-WORD", "confirmed"),
        ("SAID-WORD", "valid"),
        ("JUDGE-SET-WORD", "valid"),
        ("OLD-SEED-WORD", "superseded"),
        ("NEW-SEED-WORD", "valid"),
    ] {
        let r = row_saying(&rows, word);
        assert_eq!(r["status"].as_str(), Some(status), "{word}: {rows:?}");
    }
    let confirmed = row_saying(&rows, "CONFIRMED-WORD");
    assert_eq!(
        json_col(confirmed, "consent")["wording"].as_str(),
        Some("Shall I call you that?"),
        "the consent stays with its entry: {rows:?}"
    );
    let new_id = row_saying(&rows, "NEW-SEED-WORD")["id"].clone();
    assert_eq!(
        row_saying(&rows, "OLD-SEED-WORD")["superseded_by"],
        new_id,
        "{rows:?}"
    );
    h.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_an_empty_replace_of_a_protected_class_is_refused() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    let (ack, _) = write_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "assert_entry", "status": "confirmed",
               "consent": {"wording": "Do you take MED-WORD every morning?"},
               "entry": judged_entry("medication", "MED-WORD", "t-1")}),
    )
    .await;
    assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");

    for actor in ["operator", OWNER] {
        let (ack, _) = write_as(
            &h,
            &mut rx,
            actor,
            json!({"op": "replace_entries", "entity_ref": PERSON, "class": "medication",
                   "entries": []}),
        )
        .await;
        assert_eq!(ack["outcome"].as_str(), Some("rejected"), "{actor}: {ack}");
        assert_eq!(
            ack["reason_code"].as_str(),
            Some("not_allowed"),
            "{actor}: {ack}"
        );
    }
    let rows = entries_of(&h, &mut rx, "protected_entries", PERSON).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        rows[0]["status"].as_str(),
        Some("confirmed"),
        "the confirmed fact stands: {rows:?}"
    );
    h.shutdown().await;
}
