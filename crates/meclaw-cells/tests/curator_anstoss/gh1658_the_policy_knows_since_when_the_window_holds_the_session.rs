//! GH #1658 (R-39-5, A5) -- `./policy` knows since when the window it built
//! last holds the running session raw, and hands it on with the round's
//! opening ask as `recall_held_since`.
//!
//! WHY this file exists: the memory hive returns finds of the running session
//! the window already shows word for word (R-39-4). Only `./policy` knows which
//! rows its window holds raw; the oldest turn row of the session above the
//! plan's cover dates that hold. The pure half is pinned here; the road through
//! `./push` is `gh1658_the_curator_opens_the_recall.rs`.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;
use meclaw_core::serde_json::json;

fn held(rows: meclaw_core::serde_json::Value, session: &str, cover: i64) -> String {
    let (got, err) = policy_scope(
        json!({}),
        "held_since(ARGS['rows'], ARGS['session'], ARGS['cover'])",
        json!({"rows": rows, "session": session, "cover": cover}),
    );
    got.as_str()
        .unwrap_or_else(|| panic!("not a string: {got} ({err})"))
        .to_string()
}

#[test]
fn the_policy_dates_the_oldest_raw_turn_of_the_session() {
    if !shipped() {
        return;
    }
    let rows = json!([
        {"seq": 2, "session_id": "s1", "kind": "user", "at": "2026-11-26T10:00:00.000000Z", "turn_at": ""},
        {"seq": 4, "session_id": "s2", "kind": "user", "at": "2026-11-26T10:01:00.000000Z", "turn_at": ""},
        {"seq": 5, "session_id": "s1", "kind": "tool", "at": "2026-11-26T10:02:00.000000Z", "turn_at": ""},
        {"seq": 6, "session_id": "s1", "kind": "user", "at": "2026-11-26T10:03:00.000000Z", "turn_at": ""},
        {"seq": 7, "session_id": "s1", "kind": "assistant", "at": "2026-11-26T10:04:00.000000Z", "turn_at": ""}
    ]);
    // Above the cover 2: the tool row is no turn, s2 is another session.
    assert_eq!(held(rows.clone(), "s1", 2), "2026-11-26T10:03:00.000000Z");
    // Cover 0: the whole session is raw.
    assert_eq!(held(rows.clone(), "s1", 0), "2026-11-26T10:00:00.000000Z");
    // Nothing of the session above the cover: no hold.
    assert_eq!(held(rows.clone(), "s1", 7), "");
    assert_eq!(held(rows, "s3", 0), "");
    // A replayed wall dates by its turn time (`row_time`).
    let replay = json!([{"seq": 3, "session_id": "s1", "kind": "peer",
                          "at": "2026-11-26T12:00:00.000000Z",
                          "turn_at": "2026-01-02T08:00:00.000000Z"}]);
    assert_eq!(held(replay, "s1", 0), "2026-01-02T08:00:00.000000Z");
}
