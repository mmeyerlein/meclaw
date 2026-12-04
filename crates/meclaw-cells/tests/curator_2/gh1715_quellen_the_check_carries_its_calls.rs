//! GH #1715 (w4 quellen, R-NX-31 part A) -- the check of a sent answer names
//! the calls of its turn and the sources of the pins in its window.
//!
//! The curator's `in_answer_check` (GH #1306) hands a check on with the words
//! of its turn (`verify_turn`) and the recall of its window (`verify_recall`).
//! The tool rows of the same turn stood beside them on the wall and were not
//! read: no code cell saw the answer, its sidecar and the calls of a turn
//! together. The splitter's knob `answer_check_sources` takes the form
//! `turn+recall+calls`; with it the check carries `verify_calls` -- per tool
//! call of the turn, in wall order, its name, op, status and whether the round
//! waited for it; no argument, no result -- and `verify_sources`, the names of
//! the sources of the pins that stood in the window of the answer. Without
//! `calls` the check is the check of before.
//!
//! With `calls` the check also carries `verify_turn_parts`: the words of the
//! turn row by row, `{turn, ref, speaker, text}` -- the turn, the short id the
//! window shows the row under, the participant reference (`member:<id>` of the
//! round for the person, `peer:<ref>` for a peer) and the row's words. A
//! checker that may quote only the person quotes against a row of the person.

// harness_fold: #[path = "support/assistant_followup.rs"]
#[allow(unused_imports)]
use crate::assistant_followup; // harness_fold: mod assistant_followup;
// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;
// harness_fold: #[path = "support/curator_live.rs"]
#[allow(unused_imports)]
use crate::curator_live; // harness_fold: mod curator_live;

use assistant_followup::curator;
use curator_hive::*;
use curator_live::{LIVE, live_keys, through};
use meclaw_core::serde_json::{self as sj, Value, json};

const SPLITTER: &str = "templates/talky/splitter/config.json";
const INTAKE: &str = "templates/curator/intake/config.json";
const CALLS: &str = "turn+recall+calls";
const PLAIN: &str = "turn+recall";

const ASK: &str = "Will it rain at the allotment on Saturday?";
const PROSE: &str = "Light rain is likely on Saturday morning.";
const RECALL: &str = "The person keeps an allotment at Marigold Lane.";
const WEATHER: &str = "{\"forecast\": \"drizzle 6mm at Marigold Lane\"}";
const SECRET_ARG: &str = "Marigold Lane 17";

fn abs(rel: &str) -> String {
    repo(rel).to_string_lossy().to_string()
}

fn split_check(sources: &str) -> Value {
    let mut p = read_json(&repo(SPLITTER))["params"].clone();
    let o = p.as_object_mut().expect("params");
    o.remove("script_inline");
    o.insert("answer_check".into(), json!(["claims"]));
    o.insert("answer_check_sources".into(), json!(sources));
    let doc = json!({
        "header": {"hop": {"finish_reason": "stop"},
                   "context": {"session_id": "s1", "turn_id": "t2"}},
        "messages": [said(PROSE)],
        "params": p,
    });
    let out = meclaw_testing::run_shipped_script(
        &meclaw_testing::shipped_script(&abs(SPLITTER)),
        &meclaw_testing::code_stdin(&doc).to_string(),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let all = match sj::from_slice::<Value>(&out.stdout).expect("json") {
        Value::Array(a) => a,
        one => vec![one],
    };
    let c: Vec<Value> = all
        .into_iter()
        .filter(|m| m["header"]["route"] == json!("answer_check"))
        .collect();
    assert_eq!(c.len(), 1, "one check: {c:?}");
    c[0].clone()
}

fn hand_in(h: &mut Hive, call: &Msg, check: &Value) {
    let mut ctx = call.context.clone();
    for k in ["curator_call", "turn_id", "session_id", "iter"] {
        ctx.insert(k.into(), call.hop[k].clone());
    }
    let mut hop = check["header"].clone();
    hop.as_object_mut().expect("hop").remove("route");
    let mut body = check.clone();
    body.as_object_mut().expect("body").remove("header");
    h.out.clear();
    h.lane("in_answer_check", Value::Object(ctx), hop, body);
}

fn the_one(h: &Hive) -> Msg {
    let got = h.routed("answer_check");
    assert_eq!(got.len(), 1, "{:?} {:?}", h.out, h.stderr);
    got[0].clone()
}

fn call_with(id: &str, name: &str, args: Value) -> Value {
    json!({"origin": "assistant", "type": "tool_call", "id": id,
           "text": json!({"name": name, "arguments": args.to_string()}).to_string()})
}

/// Turn t1 made a call of its own; turn t2 asked, called the weather (with an
/// argument), the memory and the history family (op `read`) in its tool
/// round, and the answer round (iteration 1) saw the results of the first two
/// and none of the third. Turn t3 called after the answer.
fn calls_turn(h: &mut Hive) -> Msg {
    let first = h.curate(
        "s1",
        "t1",
        0,
        json!([
            user("What is on today?"),
            call_with("c0", "calendar_list", json!({})),
            tool_result("c0", "{\"items\": []}")
        ]),
        mode("Be brief."),
    );
    h.tap(&first, "stop", json!({}), json!([said("Nothing today.")]));
    h.curate("s1", "t2", 0, json!([user(ASK)]), mode("Be brief."));
    let answer = h.curate(
        "s1",
        "t2",
        1,
        json!([
            user(ASK),
            call_with("c1", "weather_get", json!({"place": SECRET_ARG})),
            tool_call("r1", "memory_recall"),
            call_with(
                "c2",
                "history",
                json!({"op": "read", "args": {"ref": "#abc"}})
            ),
            tool_result("c1", WEATHER),
            tool_result("r1", RECALL)
        ]),
        mode("Be brief."),
    );
    h.curate(
        "s1",
        "t3",
        0,
        json!([
            user("And on Sunday?"),
            call_with("c3", "weather_get", json!({"place": "x"})),
            tool_result("c3", "{}")
        ]),
        mode("Be brief."),
    );
    answer
}

#[test]
fn the_check_carries_the_calls_of_its_turn() {
    if !shipped() {
        return;
    }
    let mut h = Hive::new();
    h.check_emits = true;
    let call = calls_turn(&mut h);
    let check = split_check(CALLS);
    assert_eq!(check["header"]["answer_check_sources"], json!(CALLS));
    hand_in(&mut h, &call, &check);
    assert!(h.emit_violations.is_empty(), "{:?}", h.emit_violations);
    let m = the_one(&h);
    assert!(m.hop.get("sources_error").is_none(), "{m:?}");
    assert_eq!(m.body["verify_turn"], ASK);
    assert_eq!(
        m.body["verify_calls"],
        json!([
            {"name": "weather_get", "op": "", "status": "ok", "waited": true},
            {"name": "memory_recall", "op": "", "status": "ok", "waited": true},
            {"name": "history", "op": "read", "status": "open", "waited": false}
        ]),
        "the calls of t2 in wall order; t1's and t3's stay out"
    );
    // Declared where it leaves.
    let emits = &read_json(&repo(INTAKE))["contract"]["emits"];
    for k in ["verify_calls", "verify_sources"] {
        assert!(emits["body"][k].is_object(), "body.{k} is not declared");
    }
}

#[test]
fn the_calls_carry_no_arguments_and_no_results() {
    if !shipped() {
        return;
    }
    let mut h = Hive::new();
    let call = calls_turn(&mut h);
    hand_in(&mut h, &call, &split_check(CALLS));
    let m = the_one(&h);
    for c in m.body["verify_calls"].as_array().expect("verify_calls") {
        let keys: Vec<&String> = c.as_object().expect("a call").keys().collect();
        assert_eq!(keys, vec!["name", "op", "status", "waited"], "{c}");
    }
    let all = json!({"hop": m.hop, "body": m.body}).to_string();
    for word in [SECRET_ARG, "drizzle", "#abc"] {
        assert!(!all.contains(word), "`{word}` left with the check: {all}");
    }
}

#[test]
fn a_turn_without_calls_carries_an_empty_list() {
    if !shipped() {
        return;
    }
    let mut h = Hive::new();
    let first = h.curate(
        "s1",
        "t1",
        0,
        json!([
            user("Hello."),
            call_with("c0", "calendar_list", json!({})),
            tool_result("c0", "{}")
        ]),
        mode("Be brief."),
    );
    h.tap(&first, "stop", json!({}), json!([said("Hi.")]));
    let call = h.curate("s1", "t2", 0, json!([user(ASK)]), mode("Be brief."));
    let check = split_check(CALLS);
    hand_in(&mut h, &call, &check);
    let m = the_one(&h);
    assert_eq!(m.body["verify_calls"], json!([]));
    assert_eq!(m.body["verify_sources"], json!([]));
    assert_eq!(m.body["verify_turn"], ASK);
    // A read of the calls or the pins that failed is said, never an empty list.
    for leg in ["a-calls", "a-pins"] {
        let mut h = Hive::new();
        let call = calls_turn(&mut h);
        h.ledger_may_refuse = true;
        h.refuse_legs = vec![(leg.to_string(), "query_timeout".to_string())];
        hand_in(&mut h, &call, &check);
        assert!(h.refuse_legs.is_empty(), "{leg}: the read failed");
        let m = the_one(&h);
        assert_eq!(m.hop["sources_error"], "store_error", "{leg}");
        for k in ["verify_calls", "verify_sources", "verify_turn"] {
            assert!(m.body.get(k).is_none(), "{leg}: {k} {m:?}");
        }
        assert_eq!(m.body["verify_answer"], PROSE, "{leg}");
    }
}

fn pin_row(h: &Hive, hash: &str, source: &str, until: Option<&str>, round: &str) {
    // `at` in the order the rows are laid: the hash says it.
    let at = format!("2026-01-01T00:00:00.0000{}Z", &hash[2..]);
    h.db.execute(
        "INSERT INTO pins (hash, source, until, at, audience_set) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![hash, source, until, at, round],
    )
    .expect("pin row");
}

#[test]
fn the_check_names_the_sources_of_the_pins_in_its_window() {
    if !shipped() {
        return;
    }
    let mut h = Hive::new();
    h.check_emits = true;
    let call = calls_turn(&mut h);
    let e = round_canon(ROUND_E).expect("round");
    pin_row(&h, "aa01", "agenda", None, &e);
    pin_row(&h, "aa02", "agenda", Some(""), &e);
    pin_row(
        &h,
        "aa03",
        "calendar",
        Some("2999-01-01T00:00:00.000000Z"),
        &e,
    );
    // Ended, the model's own, another round's: none stood in the window.
    pin_row(
        &h,
        "aa04",
        "weather",
        Some("2020-01-01T00:00:00.000000Z"),
        &e,
    );
    pin_row(&h, "aa05", "model", None, &e);
    pin_row(&h, "aa06", "neighbours", None, "[\"member:x\"]");
    hand_in(&mut h, &call, &split_check(CALLS));
    assert!(h.emit_violations.is_empty(), "{:?}", h.emit_violations);
    let m = the_one(&h);
    assert_eq!(
        m.body["verify_sources"],
        json!(["agenda", "calendar"]),
        "the names of the pins that stood, each once, in the order they came"
    );
}

#[test]
fn without_calls_in_the_sources_the_message_is_byte_identical() {
    if !shipped() {
        return;
    }
    let mut h = Hive::new();
    let call = calls_turn(&mut h);
    pin_row(
        &h,
        "aa01",
        "agenda",
        None,
        &round_canon(ROUND_E).expect("round"),
    );
    // The splitter: `turn+recall` stamps as before, `calls` only adds itself.
    let plain = split_check(PLAIN);
    let with = split_check(CALLS);
    let mut back = with.clone();
    back["header"]["answer_check_sources"] = json!(PLAIN);
    assert_eq!(canonical(&back), canonical(&plain));
    // The curator: without `calls` no read more and no field more ...
    h.ledger_ops.clear();
    hand_in(&mut h, &call, &plain);
    let before = the_one(&h);
    let plain_ops = h.ledger_ops.len();
    assert!(
        !h.ledger_ops
            .iter()
            .any(|(_, op)| op["table"] == json!("pins")),
        "the pins read without calls: {:?}",
        h.ledger_ops
    );
    // ... and with it the same check plus the three fields, two reads more.
    h.ledger_ops.clear();
    hand_in(&mut h, &call, &with);
    let after = the_one(&h);
    assert_eq!(h.ledger_ops.len(), plain_ops + 2, "{:?}", h.ledger_ops);
    let mut hop = after.hop.clone();
    hop.insert("answer_check_sources".into(), json!(PLAIN));
    let mut body = after.body.clone();
    assert!(body.remove("verify_calls").is_some());
    assert!(body.remove("verify_sources").is_some());
    assert!(body.remove("verify_turn_parts").is_some());
    assert_eq!(canonical(&json!(hop)), canonical(&json!(before.hop)));
    assert_eq!(canonical(&json!(body)), canonical(&json!(before.body)));
}

/// The words of the turn arrive row by row beside `verify_turn`: one part per
/// wall row of the person or a peer, in wall order, with the turn, the row's
/// short id and the speaker. `verify_turn` keeps its bytes; without `calls`
/// no part leaves.
#[test]
fn the_words_of_the_person_arrive_line_by_line() {
    if !shipped() {
        return;
    }
    let peer = json!({"origin": "peer", "type": "text", "speaker": "Anna",
                      "speaker_ref": "peer:anna", "text": "Bring the big bowl."});
    let mut h = Hive::new();
    h.check_emits = true;
    let first = h.curate(
        "s1",
        "t1",
        0,
        json!([user("Good morning.")]),
        mode("Be brief."),
    );
    h.tap(&first, "stop", json!({}), json!([said("Morning.")]));
    let call = h.curate(
        "s1",
        "t2",
        0,
        json!([user("First the salad."), peer, user("Then the cake.")]),
        mode("Be brief."),
    );
    hand_in(&mut h, &call, &split_check(CALLS));
    assert!(h.emit_violations.is_empty(), "{:?}", h.emit_violations);
    let m = the_one(&h);
    assert!(m.hop.get("sources_error").is_none(), "{m:?}");
    assert_eq!(
        m.body["verify_turn"],
        "First the salad.\nBring the big bowl.\nThen the cake."
    );
    let refs: Vec<String> = h
        .rows(
            "SELECT hash FROM wall WHERE turn_id = 't2' AND kind IN ('user', 'peer') \
             ORDER BY seq",
        )
        .iter()
        .map(|r| format!("#{}", &r[0].as_str().expect("a hash")[..12]))
        .collect();
    assert_eq!(refs.len(), 3, "three rows of the turn");
    assert_eq!(
        m.body["verify_turn_parts"],
        json!([
            {"turn": "t2", "ref": refs[0], "speaker": "member:e", "text": "First the salad."},
            {"turn": "t2", "ref": refs[1], "speaker": "peer:anna", "text": "Bring the big bowl."},
            {"turn": "t2", "ref": refs[2], "speaker": "member:e", "text": "Then the cake."}
        ]),
        "one part per row, in wall order; t1's words stay out"
    );
    let emits = &read_json(&repo(INTAKE))["contract"]["emits"];
    assert!(
        emits["body"]["verify_turn_parts"].is_object(),
        "body.verify_turn_parts is not declared"
    );
    // Without `calls` the parts stay home.
    hand_in(&mut h, &call, &split_check(PLAIN));
    let m = the_one(&h);
    assert!(m.body.get("verify_turn_parts").is_none(), "{m:?}");
}

// --- GH #1715 order 3: the heard turn -------------------------------------
// The heard turn of a running session (GH #1504) is answered by the voice
// itself; the curator's silent call writes its sections, and with the
// policy's knob `silent_answer_check` (GH #1555) the check of `claims`
// reads the answer the person heard. With `calls` it carries the same fields
// as a typed turn's check: the spoken answer, the person's words line by
// line, the voice's calls and delegations, the pins' sources. The voice
// itself calls no tool: what it hands on is a delegation, whose answer round
// runs under the call's own session and the turn's label
// (`<label>~<deadline_ms>~<hex8>`, GH #1498); its calls are made there.

const HEARD_SESSION: &str = "phone-session-7";
const HEARD_TURN: &str = "call-7#3";
const HEARD_CALL: &str = "call-7";
const HEARD_SPOKEN: &str = "Oh dear, let me look that up for you.";
const HEARD_ASK: &str = "Is the pharmacy on Linden Square open today?";
/// A deadline no run of this test reaches (2100-01-01).
const OPEN_UNTIL: u64 = 4_102_444_800_000;

fn heard_listen() -> Value {
    json!(
        json!({"target": "quick_bridge",
               "when": {"depth": ["important"], "risk": ["strained", "acute"]}})
        .to_string()
    )
}

fn heard_choice(value: &str) -> Value {
    json!({"value": value, "p": 0.9, "source": "model"})
}

/// The heard turn over the lead's gate with knob 2 on `claims` (`check`
/// false: without it): the hive and the one silent call.
fn heard_turn(check: bool) -> (Hive, Msg) {
    let mut all: Vec<(&str, &str, Value)> = vec![
        ("policy", "live_feed", json!("1")),
        ("lead", "live_turn", json!("listen")),
        ("lead", "listen_sections", heard_listen()),
    ];
    if check {
        all.push(("policy", "silent_answer_check", json!(["claims"])));
    }
    let mut h = curator(&all).reporting_composite("talky");
    h.out.clear();
    let mut hop = json!({"session_id": HEARD_SESSION, "turn_id": HEARD_TURN, "iter": "0",
                         "phase": "", "path": "talk", "needs": "", "families": "",
                         "choices": json!({"depth": heard_choice("important"),
                                           "risk": heard_choice("strained")}).to_string()});
    let mut ctx = json!({"session_id": HEARD_SESSION, "turn_id": HEARD_TURN, "iter": "0",
                         "channel": "test", "audience_set": ROUND_E, "path": "talk"});
    for (k, v) in obj(live_keys(LIVE)) {
        hop[k.as_str()] = v.clone();
        ctx[k.as_str()] = v;
    }
    h.lane(
        "in_curate",
        ctx,
        hop,
        json!({"messages": [user(HEARD_ASK), said(HEARD_SPOKEN)]}),
    );
    let sent: Vec<Msg> = h
        .out
        .iter()
        .filter(|m| m.route() == "model_call")
        .cloned()
        .collect();
    assert_eq!(sent.len(), 1, "one silent call: {:?} {:?}", h.out, h.stderr);
    assert_eq!(sent[0].hop["call_kind"], json!("sections"), "{:?}", sent[0]);
    (h, sent[0].clone())
}

/// The context of the silent call's answer, as talky's edge to the call's
/// target lifts it, with the call's turn keys.
fn heard_ctx(call: &Msg) -> Value {
    let target = call.hop.get("target").and_then(Value::as_str).unwrap_or("");
    let to = format!("./{target}");
    let p = through(
        "talky",
        "./curator",
        Value::Object(call.context.clone()),
        Value::Object(call.hop.clone()),
    )
    .into_iter()
    .find(|p| p.to == to)
    .unwrap_or_else(|| panic!("the call reaches {to} through talky's edges"));
    let mut ctx = p.context;
    for k in ["curator_call", "turn_id", "session_id", "iter"] {
        if let Some(v) = call.hop.get(k) {
            ctx.insert(k.into(), v.clone());
        }
    }
    Value::Object(ctx)
}

/// One delegation round of the heard turn: its own session (the call id),
/// keyed by the turn's label; `rows` after the frame at iteration 1, and its
/// answer when `answer` is set.
fn delegation(h: &mut Hive, tag: &str, rows: Value, answer: Option<&str>) {
    let round = format!("{HEARD_TURN}~{OPEN_UNTIL}~{tag}");
    let did = format!("item_{tag}");
    let frame = user(&format!(
        "[delegation {did} from the voice channel: the caller expects backend work; \
         last heard: Is the pharmacy ...]"
    ));
    let mut msgs = vec![frame];
    msgs.extend(rows.as_array().cloned().unwrap_or_default());
    h.out.clear();
    let keys = |iter: &str| {
        json!({"session_id": HEARD_CALL, "turn_id": round, "iter": iter, "phase": "",
               "path": "", "needs": "", "families": "", "delegation_id": did,
               "live": HEARD_CALL, "channel": "test", "audience_set": ROUND_E})
    };
    let it = if msgs.len() > 1 { "1" } else { "0" };
    h.lane("in_curate", keys(it), keys(it), json!({"messages": msgs}));
    let calls: Vec<Msg> = h
        .out
        .iter()
        .filter(|m| ["brain", "quick", "model_call"].contains(&m.route()))
        .cloned()
        .collect();
    assert_eq!(
        calls.len(),
        1,
        "the delegation makes its call: {:?} {:?}",
        h.out,
        h.stderr
    );
    if let Some(text) = answer {
        h.tap(&calls[0], "stop", json!({}), json!([said(text)]));
    }
}

fn heard_check() -> Value {
    json!({"section": "claims", "turn_id": HEARD_TURN, "section_written": "1",
           "answer_check_sources": CALLS})
}

/// GH #1715 contract 3: the check of a heard turn carries what a typed
/// turn's carries -- the answer the person heard, the person's words line by
/// line, the voice's delegations and the calls made for them in wall order
/// (a delegation answered is `ok`, one still open `open`), the pins'
/// sources -- and never the silent answer.
#[test]
fn the_heard_turn_carries_the_same_fields() {
    if !shipped() {
        return;
    }
    let (mut h, call) = heard_turn(true);
    delegation(
        &mut h,
        "ab12cd34",
        json!([
            call_with("c1", "places_lookup", json!({"place": "Linden Square 4"})),
            tool_result("c1", "{\"open\": \"until 18:00\"}")
        ]),
        Some("The pharmacy is open until six."),
    );
    delegation(&mut h, "ef56ab78", json!([]), None);
    pin_row(&h, "p-9", "agenda", None, ROUND_E);
    let ctx = heard_ctx(&call);
    h.out.clear();
    h.lane(
        "in_answer_check",
        ctx,
        heard_check(),
        json!({"messages": [], "section": "claims", "verify_answer": "I have noted that."}),
    );
    let m = the_one(&h);
    assert!(m.hop.get("sources_error").is_none(), "{m:?} {:?}", h.stderr);
    assert_eq!(m.body["verify_answer"], json!(HEARD_SPOKEN), "{:?}", m.body);
    assert_eq!(m.body["verify_turn"], json!(HEARD_ASK), "{:?}", m.body);
    let refs: Vec<String> = h
        .rows(&format!(
            "SELECT hash FROM wall WHERE turn_id = '{HEARD_TURN}' AND kind = 'user' ORDER BY seq"
        ))
        .iter()
        .map(|r| format!("#{}", &r[0].as_str().expect("a hash")[..12]))
        .collect();
    assert_eq!(refs.len(), 1, "one line of the person");
    assert_eq!(
        m.body["verify_turn_parts"],
        json!([{"turn": HEARD_TURN, "ref": refs[0], "speaker": "member:e", "text": HEARD_ASK}]),
        "{:?}",
        m.body
    );
    assert_eq!(
        m.body["verify_calls"],
        json!([
            {"name": "delegation", "op": "", "status": "ok", "waited": true},
            {"name": "places_lookup", "op": "", "status": "ok", "waited": true},
            {"name": "delegation", "op": "", "status": "open", "waited": false}
        ]),
        "{:?}",
        m.body
    );
    assert_eq!(m.body["verify_sources"], json!(["agenda"]), "{:?}", m.body);
    let text = Value::Object(m.body.clone()).to_string();
    assert!(!text.contains("Linden Square 4"), "no argument: {text}");
    assert!(!text.contains("until 18:00"), "no result: {text}");
    assert!(
        !text.contains("I have noted that."),
        "never the silent answer: {text}"
    );
}

/// The edges of `answer_check` with `calls`: the silent call's check leaves
/// the splitter for the curator only on the policy's stamp `call_check`, and
/// the curator's check leaves talky; without the knob it stays in.
#[test]
fn the_heard_turns_check_with_calls_leaves_only_on_its_stamp() {
    if !shipped() {
        return;
    }
    let mut hop = heard_check();
    hop["route"] = json!("answer_check");
    let (_, call) = heard_turn(true);
    let ctx = heard_ctx(&call);
    assert_eq!(ctx["call_check"], json!(["claims"]), "{ctx}");
    let passed = through("talky", "./splitter", ctx.clone(), hop.clone());
    assert_eq!(passed.len(), 1, "{passed:?}");
    assert_eq!(passed[0].to, "./curator");
    assert_eq!(passed[0].hop["route"], json!("in_answer_check"));
    let handed = json!({"route": "answer_check", "section": "claims", "turn_id": HEARD_TURN});
    let rim: Vec<_> = through("talky", "./curator", ctx, handed.clone())
        .into_iter()
        .filter(|p| p.to == ".")
        .collect();
    assert_eq!(rim.len(), 1, "the curator's check leaves talky: {rim:?}");
    let (_, plain) = heard_turn(false);
    let ctx = heard_ctx(&plain);
    assert!(
        through("talky", "./splitter", ctx.clone(), hop).is_empty(),
        "without the knob the silent check stays in"
    );
    assert!(
        through("talky", "./curator", ctx, handed)
            .into_iter()
            .all(|p| p.to != "."),
        "without the knob nothing of it leaves talky"
    );
}

/// GH #1715 fix round 1b (review M3): a call id is unique only within its
/// round. Two delegation rounds of one heard turn that each call `c1` -- the
/// same call, word for word -- are two calls, each with the result of its
/// own round, never one.
#[test]
fn the_same_call_id_in_two_rounds_stays_two_calls() {
    if !shipped() {
        return;
    }
    let (mut h, call) = heard_turn(true);
    let pair = || {
        json!([
            call_with("c1", "places_lookup", json!({"place": "Linden Square 4"})),
            tool_result("c1", "{\"open\": \"until 18:00\"}")
        ])
    };
    delegation(
        &mut h,
        "ab12cd34",
        pair(),
        Some("The pharmacy is open until six."),
    );
    delegation(&mut h, "ef56ab78", pair(), None);
    let ctx = heard_ctx(&call);
    h.out.clear();
    h.lane(
        "in_answer_check",
        ctx,
        heard_check(),
        json!({"messages": [], "section": "claims", "verify_answer": "I have noted that."}),
    );
    let m = the_one(&h);
    assert!(m.hop.get("sources_error").is_none(), "{m:?} {:?}", h.stderr);
    assert_eq!(
        m.body["verify_calls"],
        json!([
            {"name": "delegation", "op": "", "status": "ok", "waited": true},
            {"name": "places_lookup", "op": "", "status": "ok", "waited": true},
            {"name": "delegation", "op": "", "status": "open", "waited": false},
            {"name": "places_lookup", "op": "", "status": "ok", "waited": true}
        ]),
        "{:?}",
        m.body
    );
}

/// GH #1715 fix round 1b (review M3): the read of a heard turn's delegation
/// rounds is bounded; when the bound cuts rows of the turn, the check says so
/// (`verify_calls_cut`) -- a list that stops early never looks whole. Below
/// the bound the field is absent.
#[test]
fn a_cut_call_list_says_so() {
    if !shipped() {
        return;
    }
    let (mut h, call) = heard_turn(true);
    let ctx = heard_ctx(&call);
    let check = |h: &mut Hive| {
        h.out.clear();
        h.lane(
            "in_answer_check",
            ctx.clone(),
            heard_check(),
            json!({"messages": [], "section": "claims", "verify_answer": "I have noted that."}),
        );
        let m = the_one(h);
        assert!(m.hop.get("sources_error").is_none(), "{m:?} {:?}", h.stderr);
        m
    };
    delegation(&mut h, "ab12cd34", json!([]), None);
    let whole = check(&mut h);
    assert!(
        whole.body.get("verify_calls_cut").is_none(),
        "no cut, no field: {:?}",
        whole.body
    );
    let mut many = Vec::new();
    for i in 0..110 {
        let id = format!("c{i}");
        many.push(call_with(&id, "places_lookup", json!({"n": i})));
        many.push(tool_result(&id, "{}"));
    }
    delegation(&mut h, "ef56ab78", Value::Array(many), None);
    let m = check(&mut h);
    assert_eq!(
        m.body.get("verify_calls_cut"),
        Some(&json!(true)),
        "{:?}",
        m.body
    );
    let listed = m.body["verify_calls"]
        .as_array()
        .expect("verify_calls")
        .len();
    assert!(listed < 112, "the list stops at the bound: {listed}");
}
