//! GH #1658 (R-39-5, A4) -- the collector asks no recall; it gathers the leg.
//!
//! WHY this file exists: the collector asked the memory itself when it opened
//! a round (`open_round`, emit `recall`, lane `in_recall_ask` at the
//! curator), and its knob `memory_tier` was both the tier of that ask and the
//! switch of the leg. Whether a turn is asked is the curator's word now: the
//! curator answers every opened round with one leg (the bundle, or an empty
//! one at once), and the collector only gathers it where it is wired. Its knob
//! `memory_leg` says that the composite has the leg -- no tier, no decision
//! -- and a lock holds it to the edge that brings the leg in (`in_bundle`).
//! A round the collector keys itself (an advice, a delegation) is no round the
//! curator was asked about: it waits for no memory leg (OR-w3.anstoss.1).
//!
//! Runs the shipped `collector/assemble` script (`support/assemble_cell.rs`)
//! and reads the shipped template configs.

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::*;
use serde_json::{Value, json};

const TURN: &str = "t1";
/// A window leg recorded "now" for any wait: no clock in the test.
const FRESH: &str = "2999-01-01T00:00:00.000000Z";

fn leg(role: &str, payload: Value) -> Value {
    json!({"turn_id": TURN, "iter": 0, "role": role, "turn": payload.to_string(),
           "fired": 0, "recorded_at": FRESH})
}

fn window_of(role: &str) -> Value {
    leg(
        "leg-window",
        json!({"turns": [{"role": role, "text": "I just got back from the lake",
                          "consult_id": if role == "user" { "" } else { "c-1" }}],
               "deferred": 0, "deferred_turns": []}),
    )
}

fn collect(over: &[(&str, Value)], rows: Value) -> Vec<Value> {
    assemble(
        over,
        bundle_reply("collect", TURN, &[("c-collect-read", rows)]),
    )
}

fn seam(out: &[Value]) -> Option<&Value> {
    out.iter().find(|m| {
        let r = m["header"]["route"].as_str();
        r == Some("curate") || r == Some("answer")
    })
}

fn leg_on() -> Vec<(&'static str, Value)> {
    vec![("memory_leg", json!("1"))]
}

fn edges_of(rel: &str) -> Vec<Value> {
    config_of(rel)["params"]["graph"]["edges"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// The edges of a composite that bring a memory bundle into its collector.
fn bundle_edges_into_collector(rel: &str) -> Vec<Value> {
    edges_of(rel)
        .into_iter()
        .filter(|e| e["to"] == "./collector")
        .filter(|e| {
            let cond = e["condition"].as_str().unwrap_or("");
            let set = e["modifier"]["set_hop"]["route"].as_str().unwrap_or("");
            set == "'in_bundle'" || (set.is_empty() && cond.contains("'in_bundle'"))
        })
        .collect()
}

/// The three composites that hold a collector and a curator.
const COMPOSITES: [&str; 3] = ["talky", "cogny", "simple-agent"];

/// The template a composite's collector refs, and whether it is the living
/// one: the living collector is the ref that names the tree's own version
/// (`templates/collector/template.json`); any other ref is a frozen one.
fn collector_ref(composite: &str) -> (String, bool) {
    let r = config_of(&format!("templates/{composite}/collector/config.json"))["cell"]["template"]
        .as_str()
        .unwrap_or("")
        .to_string();
    let living = format!(
        "collector@{}",
        config_of("templates/collector/template.json")["version"]
            .as_str()
            .unwrap_or("")
    );
    let is_living = r == living;
    (r, is_living)
}

/// The switch of the memory leg as a composite sets it: the ref's override
/// of `assemble`, else the referenced template's default. The living
/// collector names it `memory_leg`; the frozen `collector@7.0.1` (GH #1564)
/// still has its old `memory_tier`, which was the same switch.
fn leg_knob_of(composite: &str) -> Value {
    let (r, living) = collector_ref(composite);
    let key = if living { "memory_leg" } else { "memory_tier" };
    let over = config_of(&format!("templates/{composite}/collector/config.json"))
        ["override_params"]["assemble"][key]
        .clone();
    if !over.is_null() {
        return over;
    }
    if living {
        config_of(ASSEMBLE)["params"][key].clone()
    } else {
        config_of(&format!("templates/{r}/assemble/config.json"))["params"][key].clone()
    }
}

fn on(v: &Value) -> bool {
    matches!(v, Value::Bool(true))
        || matches!(
            v.as_str().map(|s| s.trim().to_lowercase()).as_deref(),
            Some("1") | Some("true") | Some("on")
        )
}

/// A turn opens with the leg on: the turn-open bundle leaves, and no
/// `recall` -- not from the script, not in the collector's declared emits,
/// and no edge of talky carries one from the collector to the curator.
#[test]
fn the_collector_asks_no_recall() {
    let out = assemble(
        &leg_on(),
        lane(
            "in_turn",
            json!({"turn_id": TURN}),
            json!({"turn_id": TURN}),
            json!([{"origin": "user", "type": "text", "text": "what do you know?"}]),
        ),
    );
    assert!(!out.is_empty(), "the turn opens: {out:?}");
    assert!(
        out.iter().all(|m| m["header"]["route"] != "recall"),
        "the collector asks no recall: {out:?}"
    );
    let hive = config_of("templates/collector/config.json");
    let declared = hive.to_string();
    assert!(
        !declared.contains("\"route\":\"recall\""),
        "the collector declares no recall emit"
    );
    for composite in COMPOSITES {
        for e in edges_of(&format!("templates/{composite}/config.json")) {
            if e["from"] == "./collector" {
                let s = e.to_string();
                assert!(
                    !s.contains("'recall'") && !s.contains("in_recall_ask"),
                    "no recall edge out of {composite}'s collector: {s}"
                );
            }
        }
    }
}

/// The knob says the composite HAS the leg: `memory_leg`, a switch, shipped
/// off; no `memory_tier` on the collector any more, and the tier of a talky
/// in an assistant sits at its curator. Lock: on in a composite iff an edge
/// of that composite brings `in_bundle` into its collector.
#[test]
fn the_collectors_knob_names_the_leg_and_no_tier() {
    let params = &config_of(ASSEMBLE)["params"];
    assert!(
        params.get("memory_tier").is_none(),
        "no tier on the collector: {params}"
    );
    assert_eq!(params["memory_leg"], json!(""), "shipped off");
    let doc = config_of(ASSEMBLE).to_string();
    assert!(
        !doc.contains("\"memory_tier\":{"),
        "no settings entry for a tier either"
    );
    // The lock, for every composite: the knob is on iff an edge brings
    // `in_bundle` into its collector.
    for composite in COMPOSITES {
        let rel = format!("templates/{composite}/config.json");
        let wired = !bundle_edges_into_collector(&rel).is_empty();
        assert_eq!(
            on(&leg_knob_of(composite)),
            wired,
            "{composite}: the knob names the leg iff in_bundle reaches the collector"
        );
    }
    // talky and cogny gather the curator's leg; simple-agent's frozen
    // collector (no clock, GH #1564) gathers none.
    for composite in ["talky", "cogny"] {
        assert!(
            collector_ref(composite).1,
            "{composite} refs the living collector"
        );
        assert!(
            !bundle_edges_into_collector(&format!("templates/{composite}/config.json")).is_empty(),
            "{composite} gathers the curator's leg"
        );
    }
    assert!(
        bundle_edges_into_collector("templates/simple-agent/config.json").is_empty(),
        "simple-agent's frozen collector gathers no memory leg"
    );
    // The tier moved to the curator of an assistant's two surfaces.
    for rel in [TALKY_REF, TALKY_CHAT_REF] {
        let over = &config_of(rel)["override_params"];
        assert!(
            over["collector/assemble"].get("memory_tier").is_none(),
            "{rel}: no tier at the collector"
        );
        assert_eq!(
            over["curator/push"]["memory_tier"], "1",
            "{rel}: the curator asks"
        );
    }
}

/// A composite without the leg: the fan-in completes on the window alone;
/// with the leg on, the same rows wait for it -- and fire once it stands.
#[test]
fn a_composite_without_the_leg_waits_for_nothing() {
    let off = collect(&[], json!([window_of("user")]));
    assert!(seam(&off).is_some(), "no leg, no wait: {off:?}");
    let waits = collect(&leg_on(), json!([window_of("user")]));
    assert!(
        seam(&waits).is_none(),
        "the leg is wired: it waits: {waits:?}"
    );
    // The curator's empty leg, as the collector parks it (hop
    // `recall_unasked` "1" on `in_bundle`).
    let empty = leg(
        "leg-memory",
        json!({"system": {}, "messages": [], "unasked": true}),
    );
    let out = collect(&leg_on(), json!([window_of("user"), empty]));
    let s = seam(&out).unwrap_or_else(|| panic!("the empty leg ends the wait: {out:?}"));
    let text = s.to_string();
    assert!(
        !text.contains("memory_recall"),
        "an empty leg puts no memory pair in front of the brain: {s}"
    );
}

/// The turn-open reply of round [`TURN`] whose own row has `role`, with
/// `others` (rows of other turns the store reads back beside it).
fn opened(role: &str, others: Vec<Value>) -> Value {
    let mut win = others;
    win.push(
        json!({"id": "r9", "session_id": SESSION, "turn_id": TURN, "role": role,
                    "content": "I just got back from the lake", "recorded_at": FRESH,
                    "deferred": 0,
                    "consult_id": if role == "user" { "" } else { "c-1" }}),
    );
    bundle_reply(
        "turn-open",
        TURN,
        &[
            ("c-open-round", json!([])),
            ("c-open-win", Value::Array(win)),
            ("c-open-scope", json!([])),
            ("c-open-roster", json!([])),
        ],
    )
}

/// The window leg the shipped turn-open parks for the round, as the fan-in
/// reads it back.
fn parked_window(role: &str, others: Vec<Value>) -> Value {
    let out = assemble(&leg_on(), opened(role, others));
    let collect = out
        .iter()
        .find(|m| m["header"]["route"] == "cstore" && m["header"]["phase"] == "collect")
        .unwrap_or_else(|| panic!("the round opens: {out:?}"));
    let row = call(collect, "c-collect-row")["row"].clone();
    assert_eq!(row["role"], "leg-window", "{row}");
    json!({"turn_id": TURN, "iter": 0, "role": "leg-window", "turn": row["turn"],
           "fired": 0, "recorded_at": FRESH})
}

/// OR-w3.anstoss.1: a round the collector keys itself -- an advice, a
/// delegation -- was never opened at the curator and waits for no memory leg.
/// Rewritten (fix round 1, review T1 I1): the window leg is the one the
/// shipped turn-open parks, no longer built by hand -- whether the round is
/// an event's is the turn-open's word about its own row.
#[test]
fn an_advice_round_waits_for_no_memory_leg() {
    for role in ["advice", "delegation"] {
        let out = collect(&leg_on(), json!([parked_window(role, vec![])]));
        assert!(
            seam(&out).is_some(),
            "{role}: waits for no memory leg: {out:?}"
        );
    }
}

/// Review T1 I1: an advice or a delegation deferred behind an open round
/// rides the NEXT round of the session, which a turn of the person opens.
/// That round is the person's: the curator was told of it, so it waits for
/// its memory leg -- the deferred event rows in its window do not make it an
/// event's round.
#[test]
fn a_deferred_event_riding_a_turns_round_still_waits_for_its_leg() {
    let deferred = vec![
        json!({"id": "r1", "session_id": SESSION, "turn_id": "t0~dlg", "role": "delegation",
               "content": "book the table", "recorded_at": FRESH, "deferred": 1,
               "consult_id": "dlg-1"}),
        json!({"id": "r2", "session_id": SESSION, "turn_id": "t0~adv", "role": "advice",
               "content": "berlin: 21C", "recorded_at": FRESH, "deferred": 1,
               "consult_id": "c-0"}),
    ];
    let win = parked_window("user", deferred);
    assert!(
        win["turn"]
            .as_str()
            .unwrap_or("")
            .contains("book the table"),
        "the deferred rows ride the round: {win}"
    );
    let waits = collect(&leg_on(), json!([win.clone()]));
    assert!(
        seam(&waits).is_none(),
        "the person's round waits for its memory leg: {waits:?}"
    );
    let empty = leg(
        "leg-memory",
        json!({"system": {}, "messages": [], "unasked": true}),
    );
    let out = collect(&leg_on(), json!([win, empty]));
    assert!(seam(&out).is_some(), "and fires once it stands: {out:?}");
}

/// OR-w3.anstoss.5: a turn that reaches the collector with no key of its own
/// (a run turn at cogny: no `hop.turn_id`, no `context.turn_id`) is keyed
/// by the collector itself -- a key the curator never heard of, which keys
/// its leg under "". Such a round waits for no memory leg, like an event's;
/// the same turn under a channel's key still waits for it.
#[test]
fn a_round_the_collector_mints_the_key_of_waits_for_no_memory_leg() {
    let turn = |tid: &str| {
        let hop = if tid.is_empty() {
            json!({})
        } else {
            json!({"turn_id": tid})
        };
        let ctx = if tid.is_empty() {
            json!({})
        } else {
            json!({"turn_id": tid})
        };
        lane(
            "in_turn",
            hop,
            ctx,
            json!([{"origin": "user", "type": "text", "text": "I just got back from the lake"}]),
        )
    };
    let minted = drive_with(
        &leg_on(),
        &mut WindowStore::holding("round", Vec::new()),
        turn(""),
    );
    assert!(
        seam(&minted).is_some(),
        "a round the collector keys itself waits for no memory leg: {minted:?}"
    );
    let keyed = drive_with(
        &leg_on(),
        &mut WindowStore::holding("round", Vec::new()),
        turn("s1#1"),
    );
    assert!(
        seam(&keyed).is_none(),
        "a round under the channel's key waits for its memory leg: {keyed:?}"
    );
}

/// The memory leg's own park-and-read, as the store hands it back: the gate it
/// carried beside its op comes back as `context.col_gate`.
fn memory_read(over: &[(&str, Value)], rows: Value) -> Vec<Value> {
    let mut doc = bundle_reply("collect", TURN, &[("c-collect-read", rows)]);
    doc["header"]["context"]["col_gate"] = json!("leg-memory");
    assemble(over, doc)
}

/// GH #1658, the gate red of `talky_composite` (9 of 30 under load, 0 of 30
/// on master): the curator answers EVERY round with a leg, also a round whose
/// stamp ended the wait for it. That round fires on the read-back of the leg
/// that completed it, and its `fired` mark is a store message of its own
/// behind the seam -- a leg parked in front of that mark reads the same
/// complete set with the window leg unfired. It completes nothing: the set
/// was complete without it, and the read that saw that fired. So it parks,
/// and the brain is asked once. A leg the round DOES wait for still completes
/// it. No clock: the order of the store is fixed data in the rows.
#[test]
fn a_memory_leg_the_round_did_not_wait_for_fires_nothing() {
    let knobs = vec![("memory_leg", json!("1")), ("route_wait_ms", json!(150))];
    let stamp = leg(
        "leg-route",
        json!({"turn_id": TURN, "path": "simple", "p": 0.9, "intent": "chat",
               "needs": [], "families": [], "duration": 400}),
    );
    let empty = leg(
        "leg-memory",
        json!({"system": {}, "messages": [], "unasked": true}),
    );
    let first = collect(&knobs, json!([window_of("user"), stamp.clone()]));
    assert!(
        seam(&first).is_some(),
        "the stamp ends the wait for the memory leg, the round fires: {first:?}"
    );
    let late = memory_read(&knobs, json!([window_of("user"), stamp, empty.clone()]));
    assert!(
        seam(&late).is_none(),
        "a leg the round did not wait for fires it a second time: {late:?}"
    );
    let owed = memory_read(&leg_on(), json!([window_of("user"), empty]));
    assert!(
        seam(&owed).is_some(),
        "a leg the round waits for completes it: {owed:?}"
    );
}
