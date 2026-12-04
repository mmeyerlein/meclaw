//! GH #1728 (affinity 4.0.x) -- a cut read is newest first and says so.
//!
//! WHY: a read of entries stopped at `entries_query_rows` without an order and
//! without a mark, so a reader got an arbitrary part of a long record and a
//! `replace_entries` left the rest current. Now every read of entries is newest
//! first, asks for one row more than it keeps, and says `truncated`.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gh1728_a_cut_read_is_newest_first_and_says_so() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let td = tempfile::TempDir::new().unwrap();
    let (h, mut rx) =
        hive_with_gate_params(&td, &root, Some(JUDGE), json!({"entries_query_rows": "2"})).await;
    for word in ["FIRST-WORD", "SECOND-WORD", "THIRD-WORD"] {
        let (ack, _) = write_as(
            &h,
            &mut rx,
            JUDGE,
            json!({"op": "set_entry", "entry": judged_entry("hint", word, "t-1"),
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
    assert_eq!(answer["truncated"].as_bool(), Some(true), "{answer}");
    let words: Vec<String> = answer["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["value"]["text"].as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(words, ["THIRD-WORD", "SECOND-WORD"], "{answer}");

    let (route, answer) = ask_as(
        &h,
        &mut rx,
        JUDGE,
        json!({"op": "entries_query", "entity_ref": PERSON, "class": ["taboo"]}),
    )
    .await;
    assert_eq!(route, "entries_result", "{answer}");
    assert!(answer.get("truncated").is_none(), "an uncut read: {answer}");
    h.shutdown().await;
}
