//! GH #1555 (w3, heard turn, knob 1) -- the policy names the sections the silent
//! call of a heard turn may write.
//!
//! WHY this file exists: the silent call of a heard turn (GH #1538) was told
//! "write only the section `memory`" by a constant of the policy, and the
//! composite's edges let out only a section of that name. A set that wants
//! `needs` and `topics` of a heard turn too (both have readers in the
//! companion domain) had no knob. Now `./policy` declares `silent_sections`
//! (the curator ships `[]`; `talky` sets `["memory"]`, the behaviour of before): the list rides on the call
//! as the policy's stamp (head `call_sections`), and the core's leaf
//! `instructions.sidecar.silent` names exactly those sections.
//!
//! The hive in one process (`support/curator_hive.rs`), the composite's
//! shipped edges, every knob as an instance's override; no model.

// harness_fold: #[path = "support/assistant_followup.rs"]
#[allow(unused_imports)]
use crate::assistant_followup; // harness_fold: mod assistant_followup;
// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;
// harness_fold: #[path = "support/curator_live.rs"]
#[allow(unused_imports)]
use crate::curator_live; // harness_fold: mod curator_live;

use assistant_followup::{curator, out_of};
use curator_hive::*;
use curator_live::{LIVE, Passed, edges_of, live_keys, through};
use meclaw_colony::mutation::subtree::{check_override_params, parse_subtree};
use meclaw_colony::templates::{TemplateEntry, TemplatesRegistry, scan_templates_dir};
use meclaw_core::serde_json::{Value, json};

/// The knob of the policy this strand adds.
const KNOB: &str = "silent_sections";
/// The policy's stamp on the silent call: the sections it may write.
const STAMP: &str = "call_sections";
/// Knob 2 of the policy: the sections whose check a heard turn runs.
const CHECK: &str = "silent_answer_check";
/// The policy's stamp on the silent call: the sections whose check leaves.
const CHECK_STAMP: &str = "call_check";
/// The answer the voice spoke in the heard turn, as `silent_calls` files it.
const SPOKEN: &str = "Oh no, I am sorry to hear that.";
/// A silent answer's check of the section `claims`, asking for its sources.
fn claims_check() -> Value {
    json!({"route": "answer_check", "section": "claims", "turn_id": TURN,
           "section_written": "1", "answer_check_sources": "turn+recall"})
}
const SESSION: &str = "phone-session-1";
const TURN: &str = "phone-turn-1";
/// The core's word to the silent call before GH #1555, byte for byte.
const SHIPPED_TEXT: &str = "This turn is silent: the person has been answered already, and nobody hears \
     or reads what you write now. Write only the section `memory` of the contract \
     above, from what the person said in this turn; write no answer to the person.";

/// The lead's `listen_sections`: a target and a gate over the stamp's choices.
fn listen() -> Value {
    json!(
        json!({"target": "quick_bridge",
               "when": {"depth": ["important"], "risk": ["strained", "acute"]}})
        .to_string()
    )
}

fn choice(value: &str) -> Value {
    json!({"value": value, "p": 0.9, "source": "model"})
}

/// The heard turn of a running session over the lead's gate, `over` on top
/// of the hearing hive: every model call it sent.
fn silent_calls(over: &[(&str, &str, Value)]) -> (Hive, Vec<Msg>) {
    let mut all: Vec<(&str, &str, Value)> = vec![
        ("policy", "live_feed", json!("1")),
        ("lead", "live_turn", json!("listen")),
        ("lead", "listen_sections", listen()),
    ];
    all.extend(over.iter().cloned());
    let mut h = curator(&all).reporting_composite("talky");
    h.out.clear();
    let mut hop = json!({"session_id": SESSION, "turn_id": TURN, "iter": "0", "phase": "",
                         "path": "talk", "needs": "", "families": "",
                         "choices": json!({"depth": choice("important"),
                                           "risk": choice("strained")}).to_string()});
    let mut ctx = json!({"session_id": SESSION, "turn_id": TURN, "iter": "0",
                         "channel": "test", "audience_set": ROUND_E, "path": "talk"});
    for (k, v) in obj(live_keys(LIVE)) {
        hop[k.as_str()] = v.clone();
        ctx[k.as_str()] = v;
    }
    h.lane(
        "in_curate",
        ctx,
        hop,
        json!({"messages": [user("My knee has hurt since yesterday."),
                            said(SPOKEN)]}),
    );
    let sent: Vec<Msg> = h
        .out
        .iter()
        .filter(|m| m.route() == "model_call")
        .cloned()
        .collect();
    (h, sent)
}

/// The one silent call of `over`.
fn silent_call(over: &[(&str, &str, Value)]) -> Msg {
    let (h, sent) = silent_calls(over);
    assert_eq!(sent.len(), 1, "one silent call: {:?} {:?}", h.out, h.stderr);
    assert_eq!(sent[0].hop["call_kind"], json!("sections"), "{:?}", sent[0]);
    sent[0].clone()
}

/// The core's word to the silent call in `call`'s section contract.
fn silent_text(call: &Msg) -> String {
    let system = call.body.get("system").cloned().unwrap_or(Value::Null);
    system["instructions"]["sidecar"]["silent"]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("the silent leaf stands in the contract: {system}"))
        .to_string()
}

/// The context of `call`'s answer: the composite's edge to the call's target
/// lifts the call's head into it (`call_kind`, and since GH #1555 the stamp).
fn lifted(call: &Msg) -> Value {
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
    Value::Object(p.context)
}

/// `ctx` without the call's kind and stamp: the same answer as a typed turn's.
fn typed(ctx: &Value) -> Value {
    let mut c = obj(ctx.clone());
    c.remove("call_kind");
    c.remove(STAMP);
    Value::Object(c)
}

/// The section `name` as the splitter emits it, through talky's edges out of
/// `./splitter` with the context `ctx`.
fn section_out(ctx: &Value, name: &str) -> Vec<Passed> {
    through(
        "talky",
        "./splitter",
        ctx.clone(),
        json!({"route": "sidecar", "section": name, "turn_id": TURN}),
    )
}

/// One section's payload, the splitter's body.
fn section_body(name: &str) -> Value {
    json!({"messages": [], "section": name,
           "payload": {"items": [{"text": format!("the {name} of the turn")}]}})
}

fn shipped_registry() -> TemplatesRegistry {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let scanned = scan_templates_dir(&root.join("templates")).unwrap_or_default();
    TemplatesRegistry::from_entries(
        scanned
            .into_iter()
            .map(|s| TemplateEntry {
                template_id: format!("scan-{}", s.name),
                name: s.name,
                version: s.version,
                filesystem_path: s.filesystem_path,
            })
            .collect(),
    )
}

/// Knob 1 set to three sections: the policy's stamp on the silent call names
/// exactly them, in the knob's order. (The edges that read the stamp: the
/// second order of #1555.)
#[test]
fn a_heard_turn_hands_out_the_sections_its_policy_names() {
    if !shipped() {
        return;
    }
    for (value, want) in [
        (
            json!(["memory", "needs", "topics"]),
            json!(["memory", "needs", "topics"]),
        ),
        (json!("needs, topics"), json!(["needs", "topics"])),
        (json!("[\"topics\"]"), json!(["topics"])),
    ] {
        let call = silent_call(&[("policy", KNOB, value.clone())]);
        assert_eq!(call.hop[STAMP], want, "{value}: the stamp: {:?}", call.hop);
    }
    // The edges read the stamp (the second order of #1555): the context of the
    // answer carries it, every named section reaches `./curator` on
    // `in_section` once, and the curator hands a registered one out of talky
    // on `sidecar` the way `memory` leaves.
    let three = json!(["memory", "needs", "topics"]);
    let reg = json!({"memory": {"lane": "sidecar", "mark": "topic"},
                     "needs": {"lane": "sidecar"}, "topics": {"lane": "sidecar"}});
    let (mut h, sent) =
        silent_calls(&[("policy", KNOB, three.clone()), ("intake", "sections", reg)]);
    assert_eq!(sent.len(), 1, "one silent call: {:?}", h.stderr);
    let ctx = lifted(&sent[0]);
    assert_eq!(
        ctx[STAMP], three,
        "the stamp rides the answer's context: {ctx}"
    );
    for name in ["needs", "topics"] {
        let passed = section_out(&ctx, name);
        assert_eq!(passed.len(), 1, "{name}: {passed:?}");
        assert_eq!(passed[0].to, "./curator", "{name}: {passed:?}");
        assert_eq!(passed[0].hop["route"], json!("in_section"), "{name}");
        h.out.clear();
        h.lane(
            "in_section",
            Value::Object(passed[0].context.clone()),
            Value::Object(passed[0].hop.clone()),
            section_body(name),
        );
        let fwd = h.routed("sidecar");
        assert_eq!(
            fwd.len(),
            1,
            "{name}: the curator hands it on: {:?} {:?}",
            h.out,
            h.stderr
        );
        let rim = out_of("./talky", &fwd[0]);
        assert_eq!(rim.len(), 1, "{name}: out of talky once");
        assert_eq!(rim[0].hop["section"], json!(name), "{:?}", rim[0]);
    }
    assert_eq!(
        section_out(&ctx, "memory").len(),
        1,
        "memory still goes once"
    );
    // A turn of its own carries no stamp: the knob only reaches the silent call.
    let mut h =
        curator(&[("policy", KNOB, json!(["memory", "needs"]))]).reporting_composite("talky");
    h.out.clear();
    h.lane(
        "in_curate",
        json!({"session_id": "text-1", "turn_id": "text-turn-1", "iter": "0",
               "channel": "test", "audience_set": ROUND_E, "path": "talk"}),
        json!({"session_id": "text-1", "turn_id": "text-turn-1", "iter": "0", "phase": "",
               "path": "talk", "needs": "", "families": ""}),
        json!({"messages": [user("Hello.")]}),
    );
    let own: Vec<_> = h.out.iter().filter(|m| m.route() == "model_call").collect();
    assert_eq!(own.len(), 1, "{:?} {:?}", h.out, h.stderr);
    assert!(
        own[0].hop.get(STAMP).is_none(),
        "a turn of its own: {:?}",
        own[0].hop
    );
}

/// The core's word to the silent call names exactly the knob's sections.
#[test]
fn the_silent_call_is_told_exactly_its_sections() {
    if !shipped() {
        return;
    }
    let three = silent_text(&silent_call(&[(
        "policy",
        KNOB,
        json!(["memory", "needs", "topics"]),
    )]));
    assert!(
        three.contains(
            "Write only the sections `memory`, `needs` and `topics` of the contract above"
        ),
        "three sections: {three}"
    );
    let two = silent_text(&silent_call(&[(
        "policy",
        KNOB,
        json!(["needs", "topics"]),
    )]));
    assert!(
        two.contains("Write only the sections `needs` and `topics` of the contract above"),
        "two sections: {two}"
    );
    assert!(
        !two.contains("`memory`"),
        "a section the knob does not name is not told: {two}"
    );
    let one = silent_text(&silent_call(&[("policy", KNOB, json!(["topics"]))]));
    assert!(
        one.contains("Write only the section `topics` of the contract above"),
        "one section: {one}"
    );
}

/// Shipped: the curator names no section (an omni curator, R-58-7), talky's
/// marker names `memory`, and talky's silent call is told what it was told
/// before GH #1555, byte for byte, its stamp naming `memory` alone. A policy
/// without a section sends no silent call: the heard turn parks as before.
#[test]
fn shipped_the_heard_turn_is_byte_identical() {
    if !shipped() {
        return;
    }
    assert_eq!(
        cell_config("policy")["params"][KNOB],
        json!([]),
        "the curator ships none"
    );
    let talky = read_json(&repo("templates/talky/curator/config.json"));
    assert_eq!(
        talky["override_params"]["policy"][KNOB],
        json!(["memory"]),
        "talky ships its section of the memory"
    );
    // Knob 2 ships off, in the curator and in talky.
    assert_eq!(
        cell_config("policy")["params"][CHECK],
        json!([]),
        "no check of a heard turn"
    );
    assert!(
        talky["override_params"]["policy"].get(CHECK).is_none(),
        "talky switches no check on"
    );
    let call = silent_call(&[]);
    assert_eq!(
        silent_text(&call),
        SHIPPED_TEXT,
        "the core's word of before"
    );
    assert_eq!(call.hop[STAMP], json!(["memory"]), "{:?}", call.hop);
    assert!(
        call.hop.get(CHECK_STAMP).is_none(),
        "no check stamp on the head of before: {:?}",
        call.hop
    );
    // Over the edges: the shipped stamp lets `memory` alone out of the
    // splitter, onto the curator, once; `claims` and `needs` stay in.
    let ctx = lifted(&call);
    assert_eq!(ctx[STAMP], json!(["memory"]), "{ctx}");
    let memory = section_out(&ctx, "memory");
    assert_eq!(memory.len(), 1, "{memory:?}");
    assert_eq!(memory[0].to, "./curator");
    for name in ["claims", "needs", "things", "window"] {
        assert!(
            section_out(&ctx, name).is_empty(),
            "{name} leaves the silent call"
        );
    }
    // No check of the silent answer leaves, with sources or without, nor
    // one the curator hands on.
    let mut bare = claims_check();
    if let Some(m) = bare.as_object_mut() {
        m.remove("answer_check_sources");
    }
    for check in [claims_check(), bare] {
        assert!(
            through("talky", "./splitter", ctx.clone(), check.clone()).is_empty(),
            "shipped, the silent check stays in: {check}"
        );
    }
    let handed = json!({"route": "answer_check", "section": "claims", "turn_id": TURN});
    assert!(
        through("talky", "./curator", ctx.clone(), handed)
            .iter()
            .all(|p| p.to != "."),
        "shipped, the curator lets no silent check out"
    );
    // A typed turn's context carries an empty stamp, and every edge that
    // clears the call's kind on the way out clears the stamp with it: no
    // message leaves talky with a key it did not carry before.
    for e in edges_of("talky") {
        let Some(gone) = e["modifier"]["delete_context"].as_array() else {
            continue;
        };
        if gone.contains(&json!("call_kind")) {
            assert!(gone.contains(&json!(STAMP)), "an exit keeps the stamp: {e}");
            assert!(
                gone.contains(&json!(CHECK_STAMP)),
                "an exit keeps the check stamp: {e}"
            );
        }
    }
    for none in [json!([]), json!(""), Value::Null] {
        let (h, sent) = silent_calls(&[("policy", KNOB, none.clone())]);
        assert!(
            sent.is_empty(),
            "{none}: no silent call: {sent:?} {:?}",
            h.stderr
        );
        let parked = h.rows("SELECT value FROM marks WHERE kind = 'turn_parked' ORDER BY seq");
        assert_eq!(
            parked.len(),
            1,
            "{none}: the turn is heard as before: {parked:?} {:?}",
            h.stderr
        );
    }
}

/// Both knobs are declared with their shipped value and a set may turn them.
#[test]
fn a_set_override_of_both_switches_is_accepted() {
    let policy = cell_config("policy");
    for knob in [KNOB, CHECK] {
        let setting = &policy["contract"]["settings"][knob];
        assert_eq!(setting["type"], json!("array"), "{knob}: {setting}");
        assert_eq!(
            setting["default"],
            json!([]),
            "{knob}: the setting's default is the param"
        );
        assert_eq!(policy["params"][knob], json!([]), "{knob}: shipped");
        assert!(
            setting["description"]
                .as_str()
                .is_some_and(|d| !d.is_empty()),
            "the setting says what it does: {setting}"
        );
    }
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let parsed = parse_subtree(&root.join("templates/curator"), &shipped_registry())
        .unwrap_or_else(|e| panic!("the shipped curator template parses: {e:?}"));
    let cell = parsed
        .cells
        .into_iter()
        .find(|c| c.rel_path == "policy")
        .expect("the curator has a policy cell");
    for over in [
        json!({KNOB: ["memory", "needs", "topics"]}),
        json!({KNOB: ["memory"]}),
        json!({KNOB: []}),
        json!({CHECK: ["claims"]}),
        json!({KNOB: ["memory", "needs", "topics"], CHECK: ["claims"]}),
    ] {
        if let Err(why) = check_override_params(&cell, Some("policy"), "curator", &over) {
            panic!("a set's {over} on curator/policy must pass the door: {why:?}");
        }
    }
}

/// A section the stamp does not name stays inside talky -- neither onto the
/// curator nor out of the rim --, whether the curator registers it or not; a
/// typed turn's answer takes the road it always took.
#[test]
fn a_section_the_policy_does_not_name_stays_in() {
    if !shipped() {
        return;
    }
    let call = silent_call(&[("policy", KNOB, json!(["needs"]))]);
    let ctx = lifted(&call);
    assert_eq!(ctx[STAMP], json!(["needs"]), "{ctx}");
    for name in ["memory", "topics", "claims", "things", "window", "gap"] {
        let passed = section_out(&ctx, name);
        assert!(
            passed.is_empty(),
            "{name} leaves the silent call: {passed:?}"
        );
    }
    let needs = section_out(&ctx, "needs");
    assert_eq!(needs.len(), 1, "{needs:?}");
    assert_eq!(needs[0].to, "./curator");
    // A typed turn: `memory` to the curator, an unregistered `claims` out
    // of the rim, as before GH #1555.
    let own = typed(&ctx);
    let memory = section_out(&own, "memory");
    assert_eq!(memory.len(), 1, "{memory:?}");
    assert_eq!(memory[0].to, "./curator");
    let claims = section_out(&own, "claims");
    assert_eq!(claims.len(), 1, "{claims:?}");
    assert_eq!(claims[0].to, ".");
}

/// The silent call's edges know a section by the stamp alone: a name nobody
/// ships passes when the stamp names it and `memory` stays in when it does
/// not; and no edge out of the splitter that a silent answer can take carries
/// a section's name in its condition.
#[test]
fn no_edge_of_the_silent_call_knows_a_section_by_name() {
    if !shipped() {
        return;
    }
    let call = silent_call(&[("policy", KNOB, json!(["zq_made_up"]))]);
    let ctx = lifted(&call);
    let made_up = section_out(&ctx, "zq_made_up");
    assert_eq!(made_up.len(), 1, "{made_up:?}");
    assert_eq!(made_up[0].to, "./curator");
    assert_eq!(made_up[0].hop["route"], json!("in_section"));
    assert!(
        section_out(&ctx, "memory").is_empty(),
        "memory is no name of its own"
    );
    // The text: an edge out of the splitter either refuses a silent answer
    // outright or names no section.
    let refuses = "!(has(context.call_kind) && context.call_kind == 'sections')";
    let mut silent_edges = 0;
    for e in edges_of("talky") {
        if e["from"] != json!("./splitter") {
            continue;
        }
        let c = e["condition"].as_str().unwrap_or("");
        if c.contains(refuses) {
            continue;
        }
        silent_edges += 1;
        assert!(
            !c.contains("hop.section =="),
            "an edge of the silent call knows a section by name: {e}"
        );
    }
    assert!(silent_edges >= 1, "the silent call has its edge");
}

/// Knob 2 (`silent_answer_check`, GH #1555): the silent call is told to say
/// what the spoken answer claims, its stamp `call_check` names the checked
/// sections (which also ride in `call_sections`), and the silent answer's check
/// with sources goes to the curator on `in_answer_check` and out of talky on
/// `answer_check`. A check without sources (it would carry the silent answer)
/// and one of a section the stamp does not name stay in.
#[test]
fn a_heard_turn_checks_the_spoken_answer_when_asked() {
    if !shipped() {
        return;
    }
    let call = silent_call(&[("policy", CHECK, json!(["claims"]))]);
    assert_eq!(call.hop[CHECK_STAMP], json!(["claims"]), "{:?}", call.hop);
    assert_eq!(
        call.hop[STAMP],
        json!(["memory", "claims"]),
        "{:?}",
        call.hop
    );
    let text = silent_text(&call);
    assert!(
        text.contains("Write only the sections `memory` and `claims` of the contract above"),
        "{text}"
    );
    assert!(
        text.contains(
            "In the section `claims`, name what the answer the person heard in this turn claims"
        ),
        "{text}"
    );
    let ctx = lifted(&call);
    assert_eq!(ctx[CHECK_STAMP], json!(["claims"]), "{ctx}");
    let passed = through("talky", "./splitter", ctx.clone(), claims_check());
    assert_eq!(passed.len(), 1, "{passed:?}");
    assert_eq!(passed[0].to, "./curator");
    assert_eq!(passed[0].hop["route"], json!("in_answer_check"));
    let mut bare = claims_check();
    if let Some(m) = bare.as_object_mut() {
        m.remove("answer_check_sources");
    }
    assert!(
        through("talky", "./splitter", ctx.clone(), bare).is_empty(),
        "a silent check without sources stays in"
    );
    let mut other = claims_check();
    other["section"] = json!("memory");
    assert!(
        through("talky", "./splitter", ctx.clone(), other).is_empty(),
        "a check the stamp does not name stays in"
    );
    let handed = json!({"route": "answer_check", "section": "claims", "turn_id": TURN});
    let rim: Vec<_> = through("talky", "./curator", ctx.clone(), handed)
        .into_iter()
        .filter(|p| p.to == ".")
        .collect();
    assert_eq!(rim.len(), 1, "the curator's check leaves talky: {rim:?}");
    // The check lives on the stamp alone: without the knob it stays in.
    let plain = lifted(&silent_call(&[]));
    assert!(
        through("talky", "./splitter", plain, claims_check()).is_empty(),
        "without the knob the check stays in"
    );
}

/// Knob 2: the curator hands the silent answer's check the words the person
/// heard, as the wall holds them for the turn (`verify_answer`), beside the
/// person's words (`verify_turn`) -- never the silent answer. A typed turn's
/// check keeps the answer it was sent with.
#[test]
fn the_check_reads_the_words_the_wall_holds() {
    if !shipped() {
        return;
    }
    let (mut h, sent) = silent_calls(&[("policy", CHECK, json!(["claims"]))]);
    assert_eq!(sent.len(), 1, "one silent call: {:?}", h.stderr);
    let call = &sent[0];
    let mut ctx = obj(lifted(call));
    for k in ["curator_call", "turn_id", "session_id", "iter"] {
        if let Some(v) = call.hop.get(k) {
            ctx.insert(k.into(), v.clone());
        }
    }
    let mut hop = claims_check();
    if let Some(m) = hop.as_object_mut() {
        m.remove("route");
    }
    let body = json!({"messages": [], "section": "claims",
                      "verify_answer": "I have noted that."});
    h.out.clear();
    h.lane(
        "in_answer_check",
        Value::Object(ctx.clone()),
        hop.clone(),
        body.clone(),
    );
    let got = h.routed("answer_check");
    assert_eq!(got.len(), 1, "{:?} {:?}", h.out, h.stderr);
    assert!(got[0].hop.get("sources_error").is_none(), "{:?}", got[0]);
    assert_eq!(
        got[0].body["verify_answer"],
        json!(SPOKEN),
        "the spoken answer: {:?}",
        got[0].body
    );
    assert!(
        got[0].body["verify_turn"]
            .as_str()
            .is_some_and(|t| t.contains("My knee has hurt since yesterday.")),
        "the person's words: {:?}",
        got[0].body
    );
    ctx.remove("call_kind");
    h.out.clear();
    h.lane("in_answer_check", Value::Object(ctx), hop, body);
    let got = h.routed("answer_check");
    assert_eq!(got.len(), 1, "{:?} {:?}", h.out, h.stderr);
    assert_eq!(
        got[0].body["verify_answer"],
        json!("I have noted that."),
        "a typed turn's check: {:?}",
        got[0].body
    );
}

/// The talky's splitter, as shipped, over one completion of `turns` under
/// the context `ctx`, its knob `answer_check` naming `claims` and asking for
/// the turn's sources: every message it emitted, in emission order.
fn split_silent(ctx: &Value, turns: Value) -> Vec<Value> {
    let path = repo("templates/talky/splitter/config.json");
    let mut params = read_json(&path)["params"].clone();
    if let Some(p) = params.as_object_mut() {
        p.remove("script_inline");
        p.insert("answer_check".into(), json!(["claims"]));
        p.insert("answer_check_sources".into(), json!("turn+recall"));
    }
    let doc = json!({"header": {"hop": {"finish_reason": "stop"}, "context": ctx},
                     "messages": turns, "params": params});
    let out = meclaw_testing::run_shipped_script(
        &meclaw_testing::shipped_script(&path.to_string_lossy()),
        &meclaw_testing::code_stdin(&doc).to_string(),
    );
    assert!(
        out.status.success(),
        "the splitter exited non-zero: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    match meclaw_core::serde_json::from_slice::<Value>(&out.stdout).expect("json") {
        Value::Array(a) => a,
        one => vec![one],
    }
}

/// GH #1735 (w4 teil-4, K2): the silent call does what it is told and writes
/// no answer, only its sections -- measured in the soul2me run w4-teil-4
/// (scherbe b04s0, L19179: the block alone). Until this pin the splitter sent
/// no `answer_check` for an answer with no text, so the check of the spoken
/// answer never left, the checker that joins it with the turn's sections
/// never got its half (L19288 `profile_unjoined`), and the check ran only
/// when the model broke the silent rule and wrote prose. Now a silent call's
/// check leaves without text of its own, passes talky's edges to the curator,
/// and reaches the checker with the words the person heard; a turn of its own
/// with no text still sends none.
#[test]
fn a_silent_call_without_words_still_checks_the_spoken_answer() {
    if !shipped() {
        return;
    }
    let (mut h, sent) = silent_calls(&[("policy", CHECK, json!(["claims"]))]);
    assert_eq!(sent.len(), 1, "one silent call: {:?}", h.stderr);
    let call = &sent[0];
    let mut ctx = obj(lifted(call));
    for k in ["curator_call", "turn_id", "session_id", "iter"] {
        if let Some(v) = call.hop.get(k) {
            ctx.insert(k.into(), v.clone());
        }
    }
    let ctx = Value::Object(ctx);
    // The silent answer as the run measured it: the block, no word beside it.
    let block = json!({"memory": {"nothing_new": true, "facts": [],
                                  "topic": {"movement": "continue"}},
                       "claims": {"items": []}});
    let silent = json!([{"origin": "assistant", "type": "text",
                         "text": format!("```sidecar\n{block}\n```")}]);
    let out = split_silent(&ctx, silent.clone());
    let checks: Vec<&Value> = out
        .iter()
        .filter(|m| m["header"]["route"] == json!("answer_check"))
        .collect();
    assert_eq!(checks.len(), 1, "the silent call's check leaves: {out:?}");
    let check = checks[0];
    assert_eq!(check["header"]["section"], json!("claims"), "{check}");
    assert_eq!(
        check["header"]["answer_check_sources"],
        json!("turn+recall"),
        "{check}"
    );
    // Over talky's edges: to the curator on `in_answer_check`.
    let passed = through("talky", "./splitter", ctx.clone(), check["header"].clone());
    assert_eq!(passed.len(), 1, "{passed:?}");
    assert_eq!(passed[0].to, "./curator");
    assert_eq!(passed[0].hop["route"], json!("in_answer_check"));
    // And the checker gets the spoken answer, the positive receipt.
    let mut hop = check["header"].clone();
    if let Some(m) = hop.as_object_mut() {
        m.remove("route");
    }
    let mut body = check.clone();
    if let Some(m) = body.as_object_mut() {
        m.remove("header");
    }
    h.out.clear();
    h.lane("in_answer_check", ctx.clone(), hop, body);
    let got = h.routed("answer_check");
    assert_eq!(got.len(), 1, "{:?} {:?}", h.out, h.stderr);
    assert!(got[0].hop.get("sources_error").is_none(), "{:?}", got[0]);
    assert_eq!(
        got[0].body["verify_answer"],
        json!(SPOKEN),
        "the spoken answer: {:?}",
        got[0].body
    );
    // A turn of its own with no text keeps the rule: no check of nothing.
    let own = split_silent(&typed(&ctx), silent.clone());
    assert!(
        own.iter()
            .all(|m| m["header"]["route"] != json!("answer_check")),
        "a turn of its own with no text sends no check: {own:?}"
    );
    // A silent call whose policy checks no section (knob 2 empty, as
    // shipped) sends no check either: none would have an edge out of the
    // splitter, so each would end as a dead letter on every heard turn.
    let (_, plain) = silent_calls(&[]);
    assert_eq!(plain.len(), 1, "one silent call");
    let mut pctx = obj(lifted(&plain[0]));
    for k in ["curator_call", "turn_id", "session_id", "iter"] {
        if let Some(v) = plain[0].hop.get(k) {
            pctx.insert(k.into(), v.clone());
        }
    }
    let unchecked = split_silent(&Value::Object(pctx), silent);
    assert!(
        unchecked
            .iter()
            .all(|m| m["header"]["route"] != json!("answer_check")),
        "a silent call its policy checks not sends no check: {unchecked:?}"
    );
}
