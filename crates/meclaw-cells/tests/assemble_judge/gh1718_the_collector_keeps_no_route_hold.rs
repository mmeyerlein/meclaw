//! GH #1718 (wave w4, strand zweitrichter, fix round 1, OR-W4-14) -- the
//! collector keeps no route hold.
//!
//! WHY this file exists: the route hold of `collector/assemble` (GH #1506: a
//! notice on `in_route` WITHOUT a stamp, `hop.wait_ms` from `hop.wait_from`,
//! parked as one `route-hold` row that kept the turn waiting for its stamp past
//! `route_wait_ms`) had one sender, the route's wait for its second judge. That
//! sender went with GH #1718 (`./route -> ./collector` with `wait_from`), so the
//! hold was a dead way (R-54-8: removed, not switched off). `route_wait_ms` is
//! again the one bound of the wait for the stamp, kept by the clock (GH #1564).
//!
//! 1. The collector declares no notice keys and names no hold row.
//! 2. A message on `in_route` without a stamp parks the turn's route leg, as
//!    every message on that lane -- never a hold.
//! 3. A `route-hold` row a round still holds from before holds nothing: the
//!    aged turn fires, the wake strikes at the window leg + `route_wait_ms`,
//!    and the strike's read-back claims the turn.
//!
//! Runs the shipped `collector/assemble` script (`support/assemble_cell.rs`);
//! no model and no clock: every moment is fixed data in the round rows.

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::*;
use serde_json::{Value, json};

const TURN: &str = "hold-channel#0001";
/// Ahead of any clock, and its window leg + 150 ms.
const REC: &str = "2999-01-01T00:00:00.000400Z";
/// Behind any bound.
const AGED: &str = "2000-01-01T00:00:00.000000Z";
/// The end a hold row asks for: 2999-01-01T00:00:05Z, later than the bound.
const HOLD_END: i64 = 32_472_144_000_000 + 5_000;

fn knob() -> Vec<(&'static str, Value)> {
    vec![("route_wait_ms", json!(150))]
}

fn row(role: &str, payload: Value, rec: &str) -> Value {
    json!({"turn_id": TURN, "iter": 0, "role": role, "turn": payload.to_string(),
           "fired": 0, "recorded_at": rec})
}

fn window(rec: &str) -> Value {
    row(
        "leg-window",
        json!({"turns": [{"role": "user", "text": "what is the weather", "consult_id": ""}],
               "deferred": 0, "deferred_turns": []}),
        rec,
    )
}

fn memory() -> Value {
    row("leg-memory", json!({"system": {}, "messages": []}), REC)
}

fn hold() -> Value {
    row("route-hold", json!({"until_ms": HOLD_END}), REC)
}

fn collect(rows: Value) -> Vec<Value> {
    let out = assemble(
        &knob(),
        bundle_reply("collect", TURN, &[("c-collect-read", rows.clone())]),
    );
    then_age_claim(&knob(), out, rows)
}

fn routed<'a>(out: &'a [Value], route: &str) -> Vec<&'a Value> {
    out.iter()
        .filter(|m| m["header"]["route"] == route)
        .collect()
}

#[test]
fn gh1718_the_collector_declares_no_route_hold() {
    let cfg = config_of(ASSEMBLE);
    let hop = &cfg["contract"]["consumes"]["hop"];
    assert!(hop.get("path").is_some(), "check of the setup: {hop}");
    for key in ["wait_ms", "wait_from"] {
        assert!(hop.get(key).is_none(), "the collector reads no `{key}`");
    }
    let script = cfg["params"]["script_inline"].as_str().expect("script");
    assert!(script.contains("leg-route"), "check of the setup");
    assert!(
        !script.contains("route-hold"),
        "the script names no hold row"
    );
}

#[test]
fn gh1718_a_notice_without_a_stamp_parks_the_route_leg() {
    let notice = lane(
        "in_route",
        json!({"turn_id": TURN, "wait_ms": "5000", "wait_from": "946684800000"}),
        json!({"turn_id": TURN}),
        json!([]),
    );
    let out = assemble(&knob(), notice);
    let parked = call(in_phase(&out, "collect"), "c-collect-row")["row"].clone();
    assert_eq!(parked["role"], json!("leg-route"), "{out:?}");
    assert_eq!(parked["turn_id"], json!(TURN), "{out:?}");
}

#[test]
fn gh1718_a_hold_row_from_before_holds_nothing() {
    // The aged turn fires on its bound, the hold row beside it.
    let out = collect(json!([window(AGED), memory(), hold()]));
    assert_eq!(routed(&out, "curate").len(), 1, "the turn fires: {out:?}");
    // The wake strikes at the window leg + route_wait_ms, not at the hold's end.
    let out = collect(json!([window(REC), memory(), hold()]));
    let orders = routed(&out, "clock");
    assert_eq!(orders.len(), 1, "{out:?}");
    assert_eq!(orders[0]["at"], "2999-01-01T00:00:00.151Z", "{out:?}");
    // The strike's read-back claims the turn, the hold still running.
    let out = assemble(
        &knob(),
        json!({
            "header": {"context": {"session_id": SESSION, "turn_id": TURN, "iter": "0",
                                   "col_phase": "collect-wake", "store_origin": "collector"},
                       "hop": {"operation": "select", "rows_affected": 1}},
            "messages": [{"origin": "tool", "type": "tool_result", "id": "c-wake",
                          "text": json!([window(REC), memory(), hold()]).to_string()}]
        }),
    );
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0]["header"]["phase"], "collect-wake-claim", "{out:?}");
}
