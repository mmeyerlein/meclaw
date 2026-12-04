//! GH #1728 (affinity 4.0.x) -- a grown record reads whole under the shipped cap.
//!
//! WHY: the cap on the lane state (`carry_max_bytes`) is there for the
//! pathological act, not for a person whose record grew. A read of entries
//! carries what it found on its hop, and with the first default (64 KiB) a
//! plain `entries_query` over about seventy visible entries was refused
//! `carry_too_large`: the companion would have lost the record of exactly the
//! people it knows best. The reads are bounded by `entries_query_rows` (500)
//! already; the shipped cap lets such a read through.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

const GROWN: usize = 100;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_a_grown_record_reads_whole_under_the_shipped_cap() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) = hive(&td, &root, Some(JUDGE)).await;
    for i in 0..GROWN {
        // A fact the way a turn says it: one sentence, not a keyword.
        let text = format!(
            "GROWN-{i:03} walks by the lake on sunday mornings with her sister Ingrid, \
             and afterwards the two have coffee at the bakery beside the old church"
        );
        let (ack, _) = write_as(
            &h,
            &mut rx,
            JUDGE,
            json!({"op": "set_entry", "entry": judged_entry("hint", &text, "t-1"),
                   "status": "valid"}),
        )
        .await;
        assert_eq!(ack["outcome"].as_str(), Some("accepted"), "{ack}");
    }
    let (route, answer) = ask_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "entries_query", "entity_ref": PERSON, "class": ["hint"]}),
    )
    .await;
    assert_eq!(route, "entries_result", "{answer}");
    let entries = answer["entries"].as_array().cloned().unwrap_or_default();
    assert_eq!(entries.len(), GROWN, "{answer}");
    assert!(answer.get("truncated").is_none(), "an uncut read: {answer}");
    // The size of what the read carried, for the record of the cap.
    let bytes = meclaw_core::serde_json::to_string(&answer["entries"])
        .unwrap()
        .len();
    eprintln!("gh1728 grown read: {GROWN} entries, {bytes} bytes");
    h.shutdown().await;
}
