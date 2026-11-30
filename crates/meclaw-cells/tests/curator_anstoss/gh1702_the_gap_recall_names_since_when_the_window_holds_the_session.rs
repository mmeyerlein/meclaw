//! GH #1702 -- the gap's own recall names since when the window holds the
//! session, as the round's recall does.
//!
//! WHY this file exists: the w3 run (aufnahme 20261128T085903) showed the gap
//! branch of `./push` (`push_gap` -> phase `gap-m`, GH #895) asking the
//! memory WITHOUT `recall_held_since`, while the ask of a round that opens
//! carries it (GH #1658/#1662). In a text chat the GH #1600 filter of
//! `in_gap_bundle` does not hold (no `live`), so the memory handed the held
//! turn back to the gap and it landed in the ledger as an addendum "said".
//! The memory drops the held turns only on that key, so the gap's ask must
//! carry it on both roads: the chat (no `live`) and the phone (`live` set).

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;
use meclaw_colony::config::{EdgeSpec, HiveParams};
use meclaw_colony::edge_table::{Edge, EdgeTable, apply_edges};
use meclaw_core::serde_json::{self as sj, Map, Value, json};
use meclaw_core::{Headers, Path, Uuid};
use std::collections::BTreeSet;

const TALKY: &str = "/t";

fn push_shipped() -> bool {
    repo("templates/curator/push/config.json").is_file()
}

/// A talky's curator that asks: its `memory_tier` set.
fn asking() -> Hive {
    Hive::with(&[("push", "memory_tier", json!("1"))]).reporting_composite("talky")
}

/// The round of `turn` opens (`in_round_open`); every `recall` that left.
fn open(h: &mut Hive, session: &str, turn: &str, text: &str) -> Vec<Msg> {
    h.out.clear();
    h.lane(
        "in_round_open",
        json!({"session_id": session, "channel": "test", "audience_set": ROUND_E,
               "turn_id": turn}),
        json!({"phase": "", "channel": "test", "session_id": session, "turn_id": turn}),
        json!({"messages": [user(text)]}),
    );
    h.routed("recall")
}

/// The section `gap` of the answer of `turn`, as the parent hands it in;
/// `live` "" is the chat, a call id the phone. Every `recall` that left.
fn gap(h: &mut Hive, session: &str, turn: &str, text: &str, live: &str) -> Vec<Msg> {
    h.out.clear();
    h.lane(
        "in_section",
        json!({"session_id": session, "turn_id": turn, "iter": "0",
               "curator_call": "c-1", "channel": "test", "live": live,
               "audience_set": ROUND_E}),
        json!({"section": "gap"}),
        json!({"messages": [], "section": "gap", "payload": {"payload": text}}),
    );
    h.routed("recall")
}

/// The colony's edge table of talky mounted at [`TALKY`].
fn talky_table() -> EdgeTable {
    let raw = std::fs::read_to_string(repo("templates/talky/config.json")).expect("talky");
    let cfg: Value = sj::from_str(&raw).expect("talky json");
    let params: HiveParams = sj::from_value(cfg["params"].clone()).expect("talky params");
    let abs = |e: &str| match e {
        "." => TALKY.to_string(),
        other => format!("{TALKY}/{}", other.trim_start_matches("./")),
    };
    let mut t = EdgeTable::new();
    for spec in params.graph.edges {
        let spec: EdgeSpec = spec;
        let condition = spec.condition.as_ref().map(|src| {
            meclaw_colony::cel_eval::parse_condition(src)
                .unwrap_or_else(|e| panic!("condition {src:?}: {e}"))
        });
        let modifier = spec.modifier.as_ref().map(|m| {
            meclaw_colony::cel_eval::parse_modifier(m)
                .unwrap_or_else(|(k, e)| panic!("modifier {k}: {e}"))
        });
        t.insert(Edge {
            id: Uuid::now_v7(),
            from: Path::new(&abs(&spec.from)),
            to: Path::new(&abs(&spec.to)),
            condition,
            modifier,
            is_default: spec.is_default,
            lane: spec.lane.clone(),
            tap: spec.tap,
        });
    }
    t
}

/// What talky's exit edge hands on for one `recall` of its curator: the hop
/// the memory reads, for the one delivery to the composite's own path.
fn leaves_talky(ask: &Msg) -> Map<String, Value> {
    let hs = Headers::from_parts(ask.context.clone(), ask.hop.clone());
    let out: Vec<_> = apply_edges(&talky_table(), &Path::new(&format!("{TALKY}/curator")), &hs)
        .into_iter()
        .filter(|d| d.target.as_str() == TALKY)
        .collect();
    assert_eq!(out.len(), 1, "the ask leaves talky once: {:?}", ask.hop);
    out[0].headers_out.hop.clone()
}

/// The time of the oldest raw turn row of `session` on the wall.
fn oldest_turn(h: &Hive, session: &str) -> String {
    let rows = h.rows(&format!(
        "SELECT CASE WHEN COALESCE(turn_at, '') <> '' THEN turn_at ELSE at END FROM wall \
         WHERE session_id = '{session}' AND kind IN ('user', 'peer', 'assistant') \
         ORDER BY seq LIMIT 1"
    ));
    rows[0][0].as_str().expect("a turn row").to_string()
}

/// Chat and phone: after a round, the gap's own ask carries
/// `recall_held_since` -- the oldest raw turn of the session in the window the
/// policy built last, the same value the next round's ask names -- with the
/// round's keys and `gap_ask`, and talky's exit hands it on to the memory.
#[test]
fn the_gap_recall_names_since_when_the_window_holds_the_session() {
    if !push_shipped() {
        return;
    }
    for (road, live) in [("chat", ""), ("phone", "call-9")] {
        let mut h = asking();
        assert_eq!(
            open(&mut h, "s1", "s1#1", "Is the car ready?").len(),
            1,
            "{:?}",
            h.stderr
        );
        let call = h.curate(
            "s1",
            "s1#1",
            0,
            json!([user("Is the car ready?")]),
            mode(""),
        );
        h.tap(
            &call,
            "stop",
            json!({}),
            json!([said("I asked the garage.")]),
        );
        let want = oldest_turn(&h, "s1");
        assert!(!want.is_empty(), "{road}: the window holds the session");

        let asks = gap(&mut h, "s1", "s1#1", "the garage's answer", live);
        assert_eq!(
            asks.len(),
            1,
            "{road}: one gap ask: {:?} {:?}",
            h.out,
            h.stderr
        );
        let g = &asks[0];
        assert!(
            g.hop["gap_ask"].as_str().is_some_and(|s| !s.is_empty()),
            "{road}: the gap's own ask: {:?}",
            g.hop
        );
        assert_eq!(
            g.hop["recall_held_since"],
            want.as_str(),
            "{road}: the gap's ask names since when the window holds the session: {:?} {:?}",
            g.hop,
            h.stderr
        );

        let main = open(&mut h, "s1", "s1#2", "And the tyres?");
        assert_eq!(main.len(), 1, "{road}: {:?}", h.stderr);
        let m = &main[0];
        assert_eq!(
            g.hop["recall_held_since"], m.hop["recall_held_since"],
            "{road}: the gap's ask names it as the round's ask does"
        );
        let keys = |hop: &Map<String, Value>| -> BTreeSet<String> {
            hop.keys()
                .filter(|k| k.as_str() != "gap_ask")
                .cloned()
                .collect()
        };
        assert_eq!(
            keys(&g.hop),
            keys(&m.hop),
            "{road}: the gap's ask carries the round's keys"
        );

        let at_memory = leaves_talky(g);
        assert_eq!(
            at_memory.get("recall_held_since").and_then(Value::as_str),
            Some(want.as_str()),
            "{road}: the memory reads it: {at_memory:?}"
        );
        assert!(!at_memory.contains_key("gap_ask"), "{road}: {at_memory:?}");
    }
}
