//! D54g stamp (GH #1506, contract points 1 to 5, 8 and 9) -- the early router
//! acts only when it is sure; a second judge sharpens an unsure stamp.
//!
//! WHY this file exists: `talky/route` asks a small decider once per turn and
//! stamps what it said. One bar (`threshold`, 0.6) decided whether the class
//! stood, and a class that asks the person back (`clarify`) was stamped by
//! that first verdict alone. Measured on a live turn: a plain request was
//! stamped `clarify` with `p` 0.70 -- above the bar, so nothing fell back --
//! and the speaker asked the person back instead of doing what was asked.
//! A question back on a clear sentence tells the person they were not
//! understood.
//!
//! The rule these pins hold: every statement of the stamp that steers the
//! conversation has a bar of its own (`sure`); a statement the composition
//! names under `sharpen` that stays under its bar goes to a second judge, a
//! model that takes a window and orders its own view; the class that asks
//! the person back is stamped only when that second judge names it surely;
//! without a second judge the unsure statement is not stamped at all. The
//! composition may hand the router a list of moves (`moves`), asked in the
//! same decide call. Shipped, none of it is set and the stamp is the bytes it
//! was.
//!
//! GH #1718 (wave w4, strand zweitrichter): the second judge, `sharpen`,
//! `second_judge`, `second_wait_ms`, the bar `second` and the lanes
//! `in_second_view`/`in_second` are taken out (R-W4-1: no second model on a
//! turn). An unsure statement is dropped at once; the asking class stands on
//! the first verdict at its bar; the trail is `{first, p, fallback}`. The
//! names below are the history of the strand that set them; the pins are
//! rewritten onto the contract without the judge (alt -> neu in the strand's
//! report).
//!
//! THE NAMES THESE PINS FIX (strand ruling OR-d54g.stamp.1; one block, so a
//! builder who needs another name changes it here and nowhere else):
//!
//! - params of `talky/route`: `sure` (`{<statement>: bar}`, statements
//!   `path`, `move` and `second` -- the bar of the second judge's own word),
//!   `sharpen` (the statements that go to the second judge), `second_judge`
//!   (the route the call to the second judge leaves on; "" = none),
//!   `second_wait_ms` (how long a sharpened turn waits for it), `moves`
//!   (`{<name>: when it fits}`);
//! - lanes of `talky/route`: `in_second_view` (the view the second judge
//!   ordered) and `in_second` (its answer);
//! - the stateless cell carries what it needs on the hop: every header key
//!   of an emission comes back on the hop of the lane that answers it (the
//!   composite's edges lift them through the context, as `route_asked_at`
//!   and `route_state` travel today). The pins hand them back unread; the
//!   one key they name is `first`, the first verdict;
//! - the second judge answers with one JSON object,
//!   `{"path": {"choice", "p"}, "move"?: {"choice", "p"}}`;
//! - the stamp may carry `move` (a name of `moves`) and `trail`
//!   (`{first, p, fallback, sharpened, second, second_ms}`, the ledger's
//!   material, never the words of the person).
//!
//! Runs the shipped script of the cell (`support/assemble_cell.rs`); the
//! decider and the second judge are fixtures, no model is called.

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::{assemble, config_of, in_phase, lane, now_ms, run_cell, run_cell_stdout};
use serde_json::{Value, json};

const ROUTE: &str = "templates/talky/route/config.json";

const SURE: &str = "sure";
const SHARPEN: &str = "sharpen";
const SECOND: &str = "second_judge";
const SECOND_WAIT: &str = "second_wait_ms";
const MOVES: &str = "moves";
const FIRST: &str = "first";

/// The class that asks the person back (the route's knob `clarify`).
const ASKING: &str = "clarify";
/// The class a stamp without a judged class leaves on (`fallback_class`).
const FALLBACK: &str = "talk";

/// A plain request: one reading, one thing to do.
const TEXT: &str = "Please put the drive to my mother in the calendar for two o'clock.";

/// The turn of every fixture (`ctx()`), also the key of its round rows.
const TURN: &str = "c-1";
/// A round row recorded "now" for any `route_wait_ms`, and one older than any:
/// no clock in the test (the form of `assemble/gh1244...`).
const FRESH: &str = "2999-01-01T00:00:00.000000Z";
const OLD: &str = "2000-01-01T00:00:00.000000Z";
/// The same two moments in ms since the epoch, for a hop or a row that carries
/// a moment as a number: one that is over for any bound, one that is ahead of
/// any clock.
const FRESH_MS: i64 = 32_472_144_000_000;
const OLD_MS: i64 = 946_684_800_000;
/// The round row a notice on `in_route` was parked as before GH #1718 (fix
/// round 1): a row of that role may still stand in a round, and holds nothing.
const HOLD: &str = "route-hold";

type Knob = (&'static str, Value);

/// A collector that waits for the stamp (`route_wait_ms` above 0).
fn waiting() -> Vec<Knob> {
    vec![("memory_leg", json!("1")), ("route_wait_ms", json!(150))]
}

/// One round row of the turn as the store hands it back.
fn leg(role: &str, payload: Value, recorded_at: &str) -> Value {
    json!({"turn_id": TURN, "iter": 0, "role": role, "turn": payload.to_string(),
           "fired": 0, "recorded_at": recorded_at})
}

fn window(recorded_at: &str) -> Value {
    leg(
        "leg-window",
        json!({"turns": [{"role": "user", "text": TEXT, "consult_id": ""}],
               "deferred": 0, "deferred_turns": []}),
        recorded_at,
    )
}

fn memory() -> Value {
    leg("leg-memory", json!({"system": {}, "messages": []}), FRESH)
}

/// The collector's fan-in over the round rows `rows`.
fn collect(rows: Value) -> Vec<Value> {
    let out = assemble(
        &waiting(),
        assemble_cell::bundle_reply("collect", TURN, &[("c-collect-read", rows.clone())]),
    );
    // An aged fire takes the strike's claim first (GH #1564, re-check m3).
    assemble_cell::then_age_claim(&waiting(), out, rows)
}

/// The seam of a fan-in that fired, None while the turn waits.
fn seam(out: &[Value]) -> Option<&Value> {
    out.iter().find(|m| {
        let r = m["header"]["route"].as_str();
        r == Some("curate") || r == Some("answer")
    })
}

/// The stamp `msg` of the route cell as the composite hands it to the
/// collector's `in_route` (the stamp in the body, its header keys on the hop),
/// and the leg the collector parks for it.
fn parked(msg: &Value) -> Value {
    let mut hop = msg["header"].clone();
    hop.as_object_mut().expect("header").remove("route");
    let mut doc = lane("in_route", hop, ctx(), json!([]));
    doc["stamp"] = msg["stamp"].clone();
    let out = assemble(&waiting(), doc);
    let row = assemble_cell::call(in_phase(&out, "collect"), "c-collect-row")["row"].clone();
    assert_eq!(row["role"], json!("leg-route"), "{out:?}");
    serde_json::from_str(row["turn"].as_str().expect("the leg's payload")).expect("json")
}

fn ctx() -> Value {
    json!({"turn_id": "c-1", "channel": "tg:1", "audience_set": "[\"m-1\"]"})
}

fn turn() -> Value {
    lane(
        "in_turn",
        json!({}),
        ctx(),
        json!([{"origin": "user", "type": "text", "text": TEXT}]),
    )
}

// Asked an hour ahead: the duration clamps to 0, so no start time of the
// cell's process ever makes a verdict late (dev-rules § 11).
fn in_time() -> String {
    (now_ms() + 3_600_000).to_string()
}

/// The first verdict: `path` with `p`, and what the decider said beside it.
fn first(path: &str, p: f64) -> Value {
    json!({"path": {"choice": path, "p": p},
           "intent": {"choice": "task", "p": 0.86},
           "needs.tool": {"yes": 0.8},
           "families.history": {"yes": 0.69}})
}

fn with_move(mut answers: Value, name: &str, p: f64) -> Value {
    answers["move"] = json!({"choice": name, "p": p});
    answers
}

/// The decider's answer as the composite hands it back: the edge
/// `./decide -> ./route` of talky sets `hop.state` from `context.route_state`,
/// so the request of the turn is on the hop of `in_decision` (the stateless
/// cell has it from nowhere else).
fn decision(answers: Value) -> Value {
    let mut doc = lane(
        "in_decision",
        json!({"finish_reason": "stop", "asked_at": in_time(), "state": TEXT}),
        ctx(),
        json!([]),
    );
    doc["decision"] = json!({"answers": answers, "missing": [], "model": "d"});
    doc
}

/// A composition with bars of 0.9 on the class and the move; `more` on top
/// (a later entry wins). GH #1718 (was: the class sharpened by a second judge
/// with its wait bound): the judge's knobs are gone.
fn knobs(more: &[Knob]) -> Vec<Knob> {
    let mut all = vec![(SURE, json!({"path": 0.9, "move": 0.9}))];
    all.extend(more.iter().cloned());
    all
}

fn moves() -> Value {
    json!({"mirror": "the person shares a feeling and wants to be heard, not advised",
           "steady": "the person is upset and needs calm, short sentences"})
}

fn routes(out: &[Value]) -> Vec<String> {
    out.iter()
        .map(|m| m["header"]["route"].as_str().unwrap_or("").to_string())
        .collect()
}

fn on<'a>(out: &'a [Value], route: &str) -> &'a Value {
    out.iter()
        .find(|m| m["header"]["route"] == route)
        .unwrap_or_else(|| panic!("no {route} in {out:?}"))
}

fn stamp_of(out: &[Value]) -> &Value {
    &on(out, "stamp")["stamp"]
}

fn fallback_of(out: &[Value]) -> String {
    on(out, "stamp")["header"]["fallback"]
        .as_str()
        .unwrap_or("")
        .to_string()
}

/// Contract point 1: each steering statement has its own bar, and what stays
/// under it is not in the stamp.
#[test]
fn gh_d54g_stamp_a_steering_statement_below_its_threshold_is_not_stamped() {
    let bars = [(SURE, json!({"path": 0.9, "move": 0.9})), (MOVES, moves())];
    // The class under its bar (0.7 under 0.9, above the shipped 0.6): not
    // stamped, the stamp says why on the hop.
    let out = run_cell(ROUTE, &bars, decision(first("simple", 0.7))).0;
    assert_eq!(routes(&out), vec!["stamp".to_string()], "{out:?}");
    assert_eq!(stamp_of(&out)["path"], json!(FALLBACK), "{out:?}");
    assert_eq!(fallback_of(&out), "unsure", "{out:?}");
    // At its bar it stands.
    let out = run_cell(ROUTE, &bars, decision(first("simple", 0.95))).0;
    assert_eq!(stamp_of(&out)["path"], json!("simple"), "{out:?}");
    assert_eq!(fallback_of(&out), "", "{out:?}");

    // The move has its own bar: under it the stamp carries none, and the
    // class beside it stands untouched.
    let out = run_cell(
        ROUTE,
        &bars,
        decision(with_move(first("simple", 0.95), "mirror", 0.7)),
    )
    .0;
    assert_eq!(stamp_of(&out)["path"], json!("simple"), "{out:?}");
    assert!(stamp_of(&out).get("move").is_none(), "{out:?}");
    let out = run_cell(
        ROUTE,
        &bars,
        decision(with_move(first("simple", 0.95), "mirror", 0.95)),
    )
    .0;
    assert_eq!(stamp_of(&out)["move"], json!("mirror"), "{out:?}");

    // Two statements, two bars: the same 0.7 stamps the class under a bar
    // of 0.6 and leaves the move out under one of 0.9.
    let split = [(SURE, json!({"path": 0.6, "move": 0.9})), (MOVES, moves())];
    let out = run_cell(
        ROUTE,
        &split,
        decision(with_move(first("simple", 0.7), "mirror", 0.7)),
    )
    .0;
    assert_eq!(stamp_of(&out)["path"], json!("simple"), "{out:?}");
    assert!(stamp_of(&out).get("move").is_none(), "{out:?}");
}

/// Contract point 2, GH #1718 (was: an unsure statement goes to the second
/// judge, and its verdict takes the place of the unsure one): an unsure class
/// is dropped at once -- one stamp on the fallback, what the first verdict said
/// beside the class stays, the trail says why.
#[test]
fn gh_d54g_stamp_an_unsure_statement_falls_back_at_once() {
    let over = knobs(&[]);
    let out = run_cell(ROUTE, &over, decision(first("simple", 0.7))).0;
    assert_eq!(routes(&out), vec!["stamp".to_string()], "{out:?}");
    let stamp = stamp_of(&out);
    assert_eq!(stamp["path"], json!(FALLBACK), "{out:?}");
    assert_eq!(fallback_of(&out), "unsure", "{out:?}");
    assert_eq!(stamp["intent"], json!("task"), "{out:?}");
    assert_eq!(stamp["turn_id"], json!("c-1"), "{out:?}");
    // Contract point 8: the trail names the first verdict and why it fell.
    assert_eq!(
        stamp["trail"],
        json!({FIRST: "simple", "p": 0.7, "fallback": "unsure"}),
        "{out:?}"
    );
    assert!(
        !out.iter().any(|m| m.to_string().contains(TEXT)),
        "the words of the person are not on the stamp: {out:?}"
    );
}

/// Contract point 2, last sentence: a sure first verdict stands at once. A
/// partial's stamp leaves at once as well. GH #1718 (was: the asking class of
/// a sure first verdict never stood on a partial's stamp): nothing is
/// sharpened, so the asking class at its bar stands on a partial's stamp as on
/// a turn's.
#[test]
fn gh_d54g_stamp_a_sure_first_verdict_stands_on_a_partial_too() {
    let over = knobs(&[(ASKING, json!("1"))]);
    for path in ["simple", "talk", "complex"] {
        let out = run_cell(ROUTE, &over, decision(first(path, 0.95))).0;
        assert_eq!(
            routes(&out),
            vec!["stamp".to_string()],
            "{path}: one stamp at once, no view and no call: {out:?}"
        );
        let stamp = stamp_of(&out);
        assert_eq!(stamp["path"], json!(path), "{out:?}");
        assert_eq!(stamp["p"], json!(0.95), "{out:?}");
        assert_eq!(fallback_of(&out), "", "{out:?}");
        assert!(stamp["trail"].get("sharpened").is_none(), "{out:?}");
    }
    let mut partial = decision(first("simple", 0.7));
    partial["header"]["context"]["delta"] = json!("1");
    partial["header"]["hop"]["state"] = json!(TEXT);
    let out = run_cell(ROUTE, &over, partial).0;
    assert_eq!(
        routes(&out),
        vec!["delta_stamp".to_string()],
        "a partial's stamp leaves at once: {out:?}"
    );
    let mut asking = decision(first(ASKING, 0.97));
    asking["header"]["context"]["delta"] = json!("1");
    let out = run_cell(ROUTE, &over, asking).0;
    assert_eq!(
        on(&out, "delta_stamp")["stamp"]["path"],
        json!(ASKING),
        "{out:?}"
    );
}

/// GH #1718 (was: the second judge orders its own view with the request of
/// the first verdict's view, the first verdict travels with its call): the
/// first verdict's view is the only one; an unsure verdict orders no second
/// view and carries no first verdict out.
#[test]
fn gh_d54g_stamp_an_unsure_verdict_orders_no_second_view() {
    let over = knobs(&[("judge_context", json!("1")), ("context_turns", json!(2))]);
    let opened = run_cell(ROUTE, &over, turn()).0;
    assert_eq!(
        on(&opened, "view_ask")["view_ask"],
        json!({"turns": 2, "target": "decide"}),
        "check of the setup: the first verdict's request is today's"
    );
    let out = run_cell(ROUTE, &over, decision(first("simple", 0.7))).0;
    assert_eq!(routes(&out), vec!["stamp".to_string()], "{out:?}");
    assert!(
        out.iter().all(|m| m["header"].get(FIRST).is_none()),
        "no first verdict rides out: {out:?}"
    );
}

/// Contract point 3, GH #1718 (was: the asking class is stamped only when the
/// second judge names it surely): the first verdict stamps it at its bar like
/// any class; under it the turn falls back. A note steers onto it as before.
#[test]
fn gh_d54g_stamp_the_asking_class_is_stamped_at_its_bar() {
    let over = knobs(&[(ASKING, json!("1"))]);
    let out = run_cell(ROUTE, &over, decision(first(ASKING, 0.97))).0;
    assert_eq!(routes(&out), vec!["stamp".to_string()], "{out:?}");
    assert_eq!(stamp_of(&out)["path"], json!(ASKING), "{out:?}");
    assert_eq!(fallback_of(&out), "", "{out:?}");
    let out = run_cell(ROUTE, &over, decision(first(ASKING, 0.7))).0;
    assert_eq!(stamp_of(&out)["path"], json!(FALLBACK), "{out:?}");
    assert_eq!(fallback_of(&out), "unsure", "{out:?}");

    let choices = json!({"risk": {"question": "Is the person at risk?",
                                  "options": {"acute": "acute risk", "low": "no risk"},
                                  "fallback": "unknown",
                                  "notes": {"acute": "Name the emergency number."}}});
    let mut noted = first("simple", 0.95);
    noted["choices.risk"] = json!({"choice": "acute", "p": 0.99});
    let steering = knobs(&[
        (ASKING, json!("1")),
        ("notes_class", json!(ASKING)),
        ("choices", choices),
    ]);
    let out = run_cell(ROUTE, &steering, decision(noted)).0;
    assert_eq!(stamp_of(&out)["path"], json!(ASKING), "{out:?}");
    assert_eq!(
        on(&out, "stamp")["header"]["steered"],
        json!("route.risk"),
        "{out:?}"
    );
}

/// Contract point 3, GH #1718 (was: an unsure second verdict stamps no asking
/// class, and a `fallback_class` set to it falls back on the shipped class
/// where the class is sharpened): no third and no second judge; a fallback
/// class the composition names stands as set -- unsure or on an error.
#[test]
fn gh_d54g_stamp_a_named_fallback_class_stands_as_set() {
    let asking_fallback = knobs(&[(ASKING, json!("1")), ("fallback_class", json!(ASKING))]);
    let out = run_cell(ROUTE, &asking_fallback, decision(first("simple", 0.7))).0;
    assert_eq!(routes(&out), vec!["stamp".to_string()], "{out:?}");
    assert_eq!(stamp_of(&out)["path"], json!(ASKING), "{out:?}");
    assert_eq!(fallback_of(&out), "unsure", "{out:?}");
    let failed = lane(
        "in_decision",
        json!({"finish_reason": "error", "error_code": "timeout", "asked_at": in_time()}),
        ctx(),
        json!([]),
    );
    let out = run_cell(ROUTE, &asking_fallback, failed).0;
    assert_eq!(stamp_of(&out)["path"], json!(ASKING), "{out:?}");
    assert_eq!(fallback_of(&out), "error", "{out:?}");
}

/// Contract point 2: an unsure statement is not stamped -- the one way there is
/// since GH #1718 (was: the way without a second judge beside the way with
/// one).
#[test]
fn gh_d54g_stamp_without_a_second_judge_an_unsure_statement_is_dropped() {
    let over = knobs(&[(ASKING, json!("1"))]);
    let out = run_cell(ROUTE, &over, decision(first("simple", 0.7))).0;
    assert_eq!(
        routes(&out),
        vec!["stamp".to_string()],
        "nobody to ask: one stamp at once: {out:?}"
    );
    assert_eq!(stamp_of(&out)["path"], json!(FALLBACK), "{out:?}");
    assert_eq!(fallback_of(&out), "unsure", "{out:?}");
    let out = run_cell(ROUTE, &over, decision(first(ASKING, 0.7))).0;
    assert_ne!(stamp_of(&out)["path"], json!(ASKING), "{out:?}");
    let out = run_cell(ROUTE, &over, decision(first("simple", 0.95))).0;
    assert_eq!(stamp_of(&out)["path"], json!("simple"), "{out:?}");
}

/// Contract point 4, GH #1718 (was: a sharpened turn waits for its stamp under
/// `second_wait_ms`, a silent second judge closes it at the bound; fix round 1,
/// OR-W4-14, was also: the collector parks a notice on `in_route` as a hold
/// that keeps the turn waiting): the route sends no route-hold notice, talky
/// draws no notice edge, and the collector keeps no hold -- a stamp-less
/// message on `in_route` parks the route leg, a hold row left in a round holds
/// nothing, `route_wait_ms` is the one bound. An order of events, no time
/// window: the moments are fixed data (the year 2000 is over for any bound,
/// the year 2999 ahead of any clock).
#[test]
fn gh_d54g_stamp_an_unsure_turn_waits_only_for_the_one_bound() {
    let out = run_cell(ROUTE, &knobs(&[]), decision(first("simple", 0.7))).0;
    assert!(
        out.iter().all(|m| m["header"].get("wait_ms").is_none()),
        "no route-hold notice: {out:?}"
    );
    let talky = config_of("templates/talky/config.json").to_string();
    assert!(!talky.contains("wait_from"), "talky draws no notice edge");

    // A message on `in_route` without a stamp, in the old notice's form: the
    // collector parks it as the turn's route leg, never as a hold.
    let notice = lane(
        "in_route",
        json!({"wait_ms": "5000", "wait_from": OLD_MS.to_string()}),
        ctx(),
        json!([]),
    );
    let held = assemble(&[("route_wait_ms", json!(150))], notice);
    let row = assemble_cell::call(in_phase(&held, "collect"), "c-collect-row")["row"].clone();
    assert_eq!(row["role"], json!("leg-route"), "{held:?}");
    assert_eq!(row["turn_id"], json!("c-1"), "{held:?}");
    assert!(
        !held.iter().any(|m| m.to_string().contains(HOLD)),
        "no hold row: {held:?}"
    );

    // The one bound, with fixed moments; a hold row left in the round holds
    // nothing.
    let hold = |until: i64| leg(HOLD, json!({"until_ms": until}), FRESH);
    let out = collect(json!([window(OLD), memory()]));
    assert!(seam(&out).is_some(), "the bound is over: {out:?}");
    let out = collect(json!([window(FRESH), memory()]));
    assert!(seam(&out).is_none(), "the bound runs: {out:?}");
    let out = collect(json!([window(OLD), memory(), hold(FRESH_MS)]));
    assert!(seam(&out).is_some(), "a hold row holds nothing: {out:?}");
    let stamped = leg("leg-route", json!({"path": "simple"}), FRESH);
    let out = collect(json!([window(OLD), hold(FRESH_MS), stamped]));
    let s = seam(&out).unwrap_or_else(|| panic!("the stamp came: {out:?}"));
    assert_eq!(s["header"]["path"], json!("simple"), "{out:?}");
}

/// Contract point 5: the composition's moves are asked in the SAME decide
/// call, with `none`; an unsure move alone sharpens nothing (GH #1718: and no
/// second judge is asked for a move any more). And the stamp's
/// move and trail reach the curate seam: the collector parks both with the
/// stamp's leg and carries them as `hop.move` and `hop.trail`.
#[test]
fn gh_d54g_stamp_a_stamp_may_carry_a_move_asked_in_the_same_call() {
    let over = knobs(&[(MOVES, moves())]);
    // One decide call, the move among its questions.
    let out = run_cell(ROUTE, &over, turn()).0;
    assert_eq!(routes(&out), vec!["decide".to_string()], "{out:?}");
    let q = &on(&out, "decide")["decide"]["questions"]["move"];
    assert_eq!(q["kind"], json!("choice"), "{out:?}");
    let options = q["options"].as_object().expect("the move's options");
    let mut names: Vec<&str> = options.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        vec!["mirror", "none", "steady"],
        "the list and `none`: {q}"
    );
    assert_eq!(options["mirror"], moves()["mirror"], "{q}");
    // Without a list the question is not asked.
    let bare = run_cell(ROUTE, &knobs(&[]), turn()).0;
    assert!(
        on(&bare, "decide")["decide"]["questions"]
            .get("move")
            .is_none(),
        "{bare:?}"
    );

    // A sure move stands on the stamp; `none` and a name outside the list
    // never do.
    let sure = with_move(first("talk", 0.95), "mirror", 0.95);
    let out = run_cell(ROUTE, &over, decision(sure)).0;
    assert_eq!(stamp_of(&out)["move"], json!("mirror"), "{out:?}");
    assert_eq!(stamp_of(&out)["path"], json!("talk"), "{out:?}");
    for name in ["none", "made_up"] {
        let out = run_cell(
            ROUTE,
            &over,
            decision(with_move(first("talk", 0.95), name, 0.99)),
        )
        .0;
        assert!(stamp_of(&out).get("move").is_none(), "{name}: {out:?}");
    }

    // An unsure move beside a sure class: no move, and nobody is asked.
    let unsure = with_move(first("talk", 0.95), "mirror", 0.7);
    let out = run_cell(ROUTE, &over, decision(unsure)).0;
    assert_eq!(
        routes(&out),
        vec!["stamp".to_string()],
        "an unsure move alone sharpens nothing: {out:?}"
    );
    assert!(stamp_of(&out).get("move").is_none(), "{out:?}");
    assert_eq!(stamp_of(&out)["path"], json!("talk"), "{out:?}");

    // A sure move is a statement of its own (strand ruling OR-d54g.stamp.12):
    // beside an unsure class the class falls back and the move stands.
    // GH #1718 (was: the class is sharpened anyway, the second judge names the
    // move too): nobody else is asked for the move.
    let unsure_class = with_move(first("simple", 0.7), "mirror", 0.95);
    let out = run_cell(ROUTE, &over, decision(unsure_class)).0;
    assert_eq!(routes(&out), vec!["stamp".to_string()], "{out:?}");
    assert_eq!(stamp_of(&out)["path"], json!(FALLBACK), "{out:?}");
    assert_eq!(fallback_of(&out), "unsure", "{out:?}");
    assert_eq!(stamp_of(&out)["move"], json!("mirror"), "{out:?}");

    // The collector is the stamp's only way to the curator. The stamp above,
    // handed to `in_route`, is parked with its move and its trail ...
    let sent = on(&out, "stamp");
    let trail = sent["stamp"]["trail"].clone();
    assert_eq!(
        trail["fallback"],
        json!("unsure"),
        "check of the setup: {out:?}"
    );
    let kept = parked(sent);
    assert_eq!(kept["move"], json!("mirror"), "{kept}");
    assert_eq!(kept["trail"], trail, "{kept}");
    assert_eq!(kept["path"], json!(FALLBACK), "{kept}");
    // ... and both ride on the seam of the turn beside the class: the move
    // as its name, the trail as the JSON text of the object.
    let fired = collect(json!([
        window(FRESH),
        memory(),
        leg("leg-route", kept, FRESH)
    ]));
    let s = seam(&fired).unwrap_or_else(|| panic!("every leg stands: {fired:?}"));
    assert_eq!(s["header"]["move"], json!("mirror"), "{s}");
    let rode: Value = serde_json::from_str(s["header"]["trail"].as_str().expect("the trail"))
        .expect("the trail is JSON text");
    assert_eq!(rode, trail, "{s}");
    // A stamp without them leaves the seam of before: neither key is there.
    let plain = run_cell(ROUTE, &[], decision(first("talk", 0.95))).0;
    let kept = parked(on(&plain, "stamp"));
    assert!(
        kept.get("move").is_none() && kept.get("trail").is_none(),
        "{kept}"
    );
    let fired = collect(json!([
        window(FRESH),
        memory(),
        leg("leg-route", kept, FRESH)
    ]));
    let s = seam(&fired).unwrap_or_else(|| panic!("every leg stands: {fired:?}"));
    assert!(
        s["header"].get("move").is_none() && s["header"].get("trail").is_none(),
        "no move, no trail, the seam of before: {s}"
    );
}

/// What the route of master stamped for these verdicts (computed from
/// `templates/talky/route/config.json` at 5450dc7ba5, asked an hour ahead).
const TODAY_SURE: &str = r#"{"header": {"route": "stamp", "turn_id": "c-1", "path": "simple"}, "messages": [], "stamp": {"turn_id": "c-1", "path": "simple", "p": 0.9, "intent": "task", "needs": ["tool"], "families": ["history"], "duration": 0}}"#;
const TODAY_UNSURE: &str = r#"{"header": {"route": "stamp", "turn_id": "c-1", "path": "talk", "fallback": "unsure"}, "messages": [], "stamp": {"turn_id": "c-1", "path": "talk", "p": 0.0, "intent": "task", "needs": [], "families": [], "duration": 0}}"#;
const TODAY_ASKING: &str = r#"{"header": {"route": "stamp", "turn_id": "c-1", "path": "clarify"}, "messages": [], "stamp": {"turn_id": "c-1", "path": "clarify", "p": 0.7, "intent": "task", "needs": [], "families": ["history"], "duration": 0}}"#;
const TODAY_ERROR: &str = r#"{"header": {"route": "stamp", "turn_id": "c-1", "path": "talk", "fallback": "error"}, "messages": [], "stamp": {"turn_id": "c-1", "path": "talk", "p": 0.0, "intent": "", "needs": [], "families": [], "duration": 0}}"#;

/// Contract point 9: without bars, without a list and without a second
/// judge the stamp is the bytes it was -- and that is how the cell ships.
#[test]
fn gh_d54g_stamp_fresh_params_leave_the_stamp_byte_identical() {
    let mut failures = Vec::new();
    // The stamps of today, byte for byte, under the shipped params.
    let mut asking_low_tool = first(ASKING, 0.7);
    asking_low_tool["needs.tool"] = json!({"yes": 0.46});
    let failed = lane(
        "in_decision",
        json!({"finish_reason": "error", "error_code": "provider_timeout",
               "asked_at": in_time()}),
        ctx(),
        json!([]),
    );
    let cases: [(&str, Vec<Knob>, Value, &str); 4] = [
        ("sure", vec![], decision(first("simple", 0.9)), TODAY_SURE),
        (
            "unsure",
            vec![],
            decision(first("simple", 0.55)),
            TODAY_UNSURE,
        ),
        // With today's knob alone the first verdict stamps the asking class
        // as it did: the new rule begins with the new params.
        (
            "asking",
            vec![(ASKING, json!("1"))],
            decision(asking_low_tool),
            TODAY_ASKING,
        ),
        ("error", vec![], failed, TODAY_ERROR),
    ];
    for (name, over, doc, want) in cases {
        let got = run_cell_stdout(ROUTE, &over, doc).0;
        if got.trim_end() != want {
            failures.push(format!(
                "{name}: the stamp is not today's bytes:\n got {}\nwant {want}",
                got.trim_end()
            ));
        }
    }
    // The decide call of a shipped turn asks no move.
    let out = run_cell(ROUTE, &[], turn()).0;
    if on(&out, "decide")["decide"]["questions"]
        .get("move")
        .is_some()
    {
        failures.push(format!("shipped, the decide call asks a move: {out:?}"));
    }
    // And the cell ships the new params neutral.
    let params = config_of(ROUTE)["params"].clone();
    for (name, neutral) in [(SURE, json!({})), (MOVES, json!({}))] {
        if params.get(name) != Some(&neutral) {
            failures.push(format!(
                "the route ships `{name}` as {neutral}: {:?}",
                params.get(name)
            ));
        }
    }
    // GH #1718 (was: `sharpen` [], `second_judge` "" and `second_wait_ms` a
    // number): the second judge's knobs are gone.
    for gone in [SHARPEN, SECOND, SECOND_WAIT] {
        if params.get(gone).is_some() {
            failures.push(format!("the route still ships `{gone}`"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
