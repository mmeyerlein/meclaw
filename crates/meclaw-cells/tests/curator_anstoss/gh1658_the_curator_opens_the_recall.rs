//! GH #1658 (R-39-5, A4) -- the curator asks the memory when a round opens.
//!
//! WHY this file exists: the collector asked the memory itself when it opened
//! a round (`open_round`, emit `recall`, lane `in_recall_ask`), and the curator
//! only built the question. Whether a turn is asked is the curator's word
//! (R-39-5): the turn the collector is given now reaches the curator too, on
//! `in_round_open`, drawn out of the same cell beside the edge to the
//! collector (in talky `./session-keeper`), and `./push` builds the keys of the
//! ask itself -- the collector's head no longer supplies them. It runs beside
//! the route's verdict, as before: the keeper's turn fans out to the route and
//! the curator in one step, and the ask waits for no stamp.
//!
//! The hive half runs in `support/curator_hive.rs` (the shipped scripts, the
//! hive's own edges, a real ledger); the talky half asks the colony's router
//! what it does with the keeper's turn.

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

/// The hop of the keeper's `turn` as the talky edge hands it on: the
/// keeper's keys, the route renamed.
fn keeper_hop(session: &str, turn: &str) -> Value {
    json!({"phase": "", "channel": "test", "session_id": session, "turn_id": turn})
}

/// The round of `turn` opens: the keeper's turn on `in_round_open`; returns
/// every `recall` that left the hive for it.
fn open(h: &mut Hive, session: &str, turn: &str, text: &str) -> Vec<Msg> {
    h.out.clear();
    h.lane(
        "in_round_open",
        json!({"session_id": session, "channel": "test", "audience_set": ROUND_E,
               "turn_id": turn}),
        keeper_hop(session, turn),
        json!({"messages": [user(text)]}),
    );
    h.routed("recall")
}

fn round(h: &mut Hive, session: &str, turn: &str, text: &str, reply: &str) {
    assert_eq!(open(h, session, turn, text).len(), 1, "{:?}", h.stderr);
    let call = h.curate(session, turn, 0, json!([user(text)]), mode(""));
    h.tap(&call, "stop", json!({}), json!([said(reply)]));
}

// ------------------------------------------------------------ talky's edges

fn talky_edges() -> Vec<EdgeSpec> {
    edges_of("talky")
}

/// The edges a shipped composite draws, as the colony parses them.
fn edges_of(composite: &str) -> Vec<EdgeSpec> {
    let rel = format!("templates/{composite}/config.json");
    let raw = std::fs::read_to_string(repo(&rel)).expect("composite");
    let cfg: Value = sj::from_str(&raw).expect("composite json");
    let params: HiveParams = sj::from_value(cfg["params"].clone()).expect("composite params");
    params.graph.edges
}

fn abs(endpoint: &str) -> String {
    abs_in(TALKY, endpoint)
}

/// An endpoint of a composite mounted at `root`, as the colony names it.
fn abs_in(root: &str, endpoint: &str) -> String {
    match endpoint {
        "." => root.to_string(),
        other => format!("{root}/{}", other.trim_start_matches("./")),
    }
}

fn talky_table() -> EdgeTable {
    table_of(talky_edges())
}

/// The colony's edge table of a composite mounted at [`TALKY`].
fn table_of(edges: Vec<EdgeSpec>) -> EdgeTable {
    table_in(TALKY, edges)
}

/// The colony's edge table of a composite mounted at `root`.
fn table_in(root: &str, edges: Vec<EdgeSpec>) -> EdgeTable {
    let mut t = EdgeTable::new();
    for spec in edges {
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
            from: Path::new(&abs_in(root, &spec.from)),
            to: Path::new(&abs_in(root, &spec.to)),
            condition,
            modifier,
            is_default: spec.is_default,
            lane: spec.lane.clone(),
            tap: spec.tap,
        });
    }
    t
}

/// Where one message of `from` goes in ONE step: (target, route, the
/// round key it carries -- `hop.turn_id`, else `context.turn_id`).
fn fans(table: &EdgeTable, from: &str, hs: &Headers) -> Vec<(String, String, String)> {
    apply_edges(table, &Path::new(&abs(from)), hs)
        .into_iter()
        .map(|d| {
            let get = |m: &Map<String, Value>, k: &str| {
                m.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string()
            };
            let route = get(&d.headers_out.hop, "route");
            let mut key = get(&d.headers_out.hop, "turn_id");
            if key.is_empty() {
                key = get(&d.headers_out.context, "turn_id");
            }
            (d.target.as_str().to_string(), route, key)
        })
        .collect()
}

fn headers(context: &[(&str, &str)], hop: &[(&str, &str)]) -> Headers {
    let map = |pairs: &[(&str, &str)]| -> Map<String, Value> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), Value::String((*v).to_string())))
            .collect()
    };
    Headers::from_parts(map(context), map(hop))
}

/// Where the keeper's `turn` goes in ONE step: target -> the route it
/// arrives on.
fn keeper_turn_fans_to() -> Vec<(String, String)> {
    let hs = headers(
        &[
            ("channel", "test"),
            ("audience_set", ROUND_E),
            ("turn_id", "s1#1"),
        ],
        &[
            ("route", "turn"),
            ("phase", ""),
            ("channel", "test"),
            ("session_id", "s1"),
            ("turn_id", "s1#1"),
        ],
    );
    apply_edges(&talky_table(), &Path::new(&abs("./session-keeper")), &hs)
        .into_iter()
        .map(|d| {
            let route = d
                .headers_out
                .hop
                .get("route")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            (d.target.as_str().to_string(), route)
        })
        .collect()
}

// ------------------------------------------------------------------ the pins

/// The keeper's turn reaches the curator on `in_round_open` beside the
/// collector's `in_turn`, and the curator answers it with exactly one ask.
#[test]
fn the_curator_asks_the_memory_when_the_round_opens() {
    if !push_shipped() {
        return;
    }
    let fan = keeper_turn_fans_to();
    assert!(
        fan.contains(&(abs("./curator"), "in_round_open".to_string())),
        "the keeper's turn reaches the curator: {fan:?}"
    );
    assert!(
        fan.contains(&(abs("./collector"), "in_turn".to_string())),
        "and still the collector: {fan:?}"
    );
    let mut h = asking();
    let asks = open(&mut h, "s1", "s1#1", "How is my sister doing?");
    assert!(
        h.emit_violations.is_empty(),
        "every route the ask takes is declared: {:?}",
        h.emit_violations
    );
    assert_eq!(
        asks.len(),
        1,
        "one ask per opened round: {:?} {:?}",
        h.out,
        h.stderr
    );
}

/// The ask carries the person's words and the keys `./push` built itself --
/// the collector's eight and `recall_held_since`, none of the keeper's own.
#[test]
fn the_ask_carries_the_persons_words_and_its_own_keys() {
    if !push_shipped() {
        return;
    }
    let mut h = asking();
    let words = "What did Hanna tell us yesterday?";
    let asks = open(&mut h, "s1", "s1~3", words);
    assert_eq!(asks.len(), 1, "{:?}", h.stderr);
    let hop = &asks[0].hop;
    let got: BTreeSet<&str> = hop.keys().map(String::as_str).collect();
    let want: BTreeSet<&str> = [
        "route",
        "phase",
        "turn_id",
        "session_id",
        "iter",
        "recall_query",
        "memory_tier",
        "recall_window_from",
        "recall_window_to",
        "recall_held_since",
        // GH #1040: the answering model's package, which only this hive knows.
        "recall_input_soft",
    ]
    .into_iter()
    .collect();
    assert_eq!(got, want, "its own keys and no other: {hop:?}");
    assert_eq!(hop["phase"], "recall");
    // Keyed as the collector keys the round: `~` made safe.
    assert_eq!(hop["turn_id"], "s1_3");
    assert_eq!(hop["session_id"], "s1");
    assert_eq!(hop["iter"], "0");
    assert_eq!(hop["memory_tier"], "1");
    assert_eq!(hop["recall_window_from"], "");
    assert_eq!(hop["recall_window_to"], "");
    let q = hop["recall_query"].as_str().unwrap_or("");
    assert!(
        q.ends_with(words),
        "the person's words close the question: {q}"
    );
    let body = asks[0].messages();
    assert_eq!(body.len(), 1, "{body:?}");
    assert_eq!(body[0]["origin"], "user");
    assert_eq!(body[0]["text"], hop["recall_query"]);
}

/// `recall_held_since`: empty while the round has no window; after a round,
/// the time of the oldest raw turn row of the session in the window the
/// policy built last; empty for a session the window does not hold.
#[test]
fn the_ask_names_since_when_the_window_holds_the_session() {
    if !push_shipped() {
        return;
    }
    let mut h = asking();
    let first = open(&mut h, "s1", "s1#1", "I was in the garden today.");
    assert_eq!(first.len(), 1, "{:?}", h.stderr);
    assert_eq!(first[0].hop["recall_held_since"], "", "no window yet");
    let call = h.curate(
        "s1",
        "s1#1",
        0,
        json!([user("I was in the garden today.")]),
        mode(""),
    );
    h.tap(
        &call,
        "stop",
        json!({}),
        json!([said("Nice, what is in bloom?")]),
    );
    let oldest = h.rows(
        "SELECT CASE WHEN COALESCE(turn_at, '') <> '' THEN turn_at ELSE at END FROM wall \
         WHERE session_id = 's1' AND kind IN ('user', 'peer', 'assistant') ORDER BY seq LIMIT 1",
    );
    let want = oldest[0][0].as_str().expect("a turn row of s1").to_string();
    assert!(!want.is_empty());
    let next = open(&mut h, "s1", "s1#2", "Die Rosen.");
    assert_eq!(next.len(), 1, "{:?}", h.stderr);
    assert_eq!(
        next[0].hop["recall_held_since"],
        want.as_str(),
        "{:?} plan {:?} stderr {:?}",
        next[0].hop,
        h.plan_in(ROUND_E),
        h.stderr
    );
    let other = open(&mut h, "s2", "s2#1", "Hello.");
    assert_eq!(other.len(), 1, "{:?}", h.stderr);
    assert_eq!(
        other[0].hop["recall_held_since"], "",
        "the window holds nothing of s2"
    );
}

/// The ask runs beside the route's verdict: the keeper's one turn reaches the
/// route and the curator in the same step, and the curator's ask leaves
/// without any stamp having come in.
#[test]
fn the_recall_is_out_while_the_judge_is_still_out() {
    if !push_shipped() {
        return;
    }
    let fan = keeper_turn_fans_to();
    assert!(
        fan.contains(&(abs("./route"), "in_turn".to_string())),
        "the route judges the same turn: {fan:?}"
    );
    assert!(
        fan.contains(&(abs("./curator"), "in_round_open".to_string())),
        "and the curator opens the recall in the same step: {fan:?}"
    );
    let mut h = asking();
    round(&mut h, "s1", "s1#1", "Tell me something.", "Sure.");
    let asks = open(&mut h, "s1", "s1#2", "What happened yesterday?");
    assert_eq!(
        asks.len(),
        1,
        "the ask is out, no stamp came: {:?}",
        h.stderr
    );
}

/// A curator that does not ask (its `memory_tier` "", as shipped) answers the
/// opened round at once with one EMPTY leg on `bundle`, keyed as the
/// collector keys the round -- no ask, no deadline to wait for, no clock.
#[test]
fn a_round_the_curator_does_not_ask_gets_an_empty_leg_at_once() {
    if !push_shipped() {
        return;
    }
    let mut h = Hive::new().reporting_composite("talky");
    let asks = open(&mut h, "s1", "s1~3", "How was the day?");
    assert!(asks.is_empty(), "no ask: {asks:?}");
    let legs = h.routed("bundle");
    assert!(
        h.emit_violations.is_empty(),
        "the leg's route is declared: {:?}",
        h.emit_violations
    );
    assert_eq!(
        legs.len(),
        1,
        "one leg per opened round: {:?} {:?}",
        h.out,
        h.stderr
    );
    let leg = &legs[0];
    assert_eq!(
        leg.hop["turn_id"], "s1_3",
        "keyed as the collector keys the round"
    );
    assert_eq!(leg.hop["session_id"], "s1");
    assert_eq!(
        leg.hop["recall_unasked"], "1",
        "marked: no memory was asked, so none found nothing"
    );
    assert!(
        leg.messages().is_empty(),
        "an empty leg: {:?}",
        leg.messages()
    );
    assert!(
        h.clock.is_empty(),
        "nothing waits for a clock: {:?}",
        h.clock
    );
}

/// A talky without a tier at its curator (standalone, as shipped): the
/// curator's empty leg reaches the collector on `in_bundle`, under the
/// round's key -- the fan-in never waits for a recall that is not asked.
#[test]
fn a_composite_without_a_tier_gets_an_empty_leg_at_once() {
    if !push_shipped() {
        return;
    }
    let tier = sj::from_str::<Value>(
        &std::fs::read_to_string(repo("templates/talky/curator/config.json")).expect("ref"),
    )
    .expect("ref json")["override_params"]["push"]["memory_tier"]
        .clone();
    assert!(
        tier.is_null() || tier == "",
        "talky ships its curator without a tier: {tier}"
    );
    let hs = headers(
        &[("channel", "test"), ("audience_set", ROUND_E)],
        &[
            ("route", "bundle"),
            ("turn_id", "s1_3"),
            ("session_id", "s1"),
        ],
    );
    let to: Vec<(String, String, String)> =
        apply_edges(&talky_table(), &Path::new(&abs("./curator")), &hs)
            .into_iter()
            .map(|d| {
                let route = d
                    .headers_out
                    .hop
                    .get("route")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let turn = d
                    .headers_out
                    .context
                    .get("turn_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                (d.target.as_str().to_string(), route, turn)
            })
            .collect();
    assert_eq!(
        to,
        vec![(
            abs("./collector"),
            "in_bundle".to_string(),
            "s1_3".to_string()
        )],
        "the empty leg goes to the collector, under the round's key"
    );
    let mut h = Hive::new().reporting_composite("talky");
    open(&mut h, "s1", "s1#1", "Hello.");
    assert_eq!(h.routed("bundle").len(), 1, "{:?}", h.stderr);
}

/// cogny: the round opens at the composite's own entrance -- the consult on
/// `in_turn` reaches `./curator` on `in_round_open` beside `./collector`,
/// and both carry the same round key. A consult carries no turn id of its own
/// (the asking level drops it), so the entrance keys the round with the call
/// that asked (`hop.tool_call_id`) on both edges: the collector would mint a
/// key nobody else knows, and the curator's leg would never find its round.
#[test]
fn cognys_entrance_opens_the_round_at_the_curator_under_the_collectors_key() {
    let table = table_of(edges_of("cogny"));
    let hs = headers(
        &[("session_id", "s1"), ("consult_id", "call-7")],
        &[("route", "in_turn"), ("tool_call_id", "call-7")],
    );
    let fan = fans(&table, ".", &hs);
    assert!(
        fan.contains(&(
            abs("./collector"),
            "in_turn".to_string(),
            "call-7".to_string()
        )),
        "the consult reaches the collector, keyed by its call: {fan:?}"
    );
    assert!(
        fan.contains(&(
            abs("./curator"),
            "in_round_open".to_string(),
            "call-7".to_string()
        )),
        "the same consult opens the round at the curator, under the same key: {fan:?}"
    );
    // A caller that names its turn keeps it, at both cells.
    let named = headers(
        &[("session_id", "s1")],
        &[
            ("route", "in_turn"),
            ("turn_id", "t-9"),
            ("tool_call_id", "call-8"),
        ],
    );
    let fan = fans(&table, ".", &named);
    for to in ["./collector", "./curator"] {
        assert!(
            fan.iter().any(|(t, _, k)| t == &abs(to) && k == "t-9"),
            "{to}: the caller's turn id is the round key: {fan:?}"
        );
    }
}

/// OR-w3.anstoss.4 (review T1 M1 / T2 M9): a provider that leaves its tool
/// call ids empty gets them filled by the dispatcher by index (`call-0`), so
/// every consult of a session with one call asks under the same call id. The
/// assistant's consult edges hand the asker's turn id along, and cogny's
/// entrance keys the round as `<turn of the asker>:<tool_call_id>` at both
/// cells: two consults of one session land under two keys, the collector and
/// the curator agree on each, and each gets its own leg.
#[test]
fn two_consults_of_one_session_with_the_same_call_id_get_a_round_and_a_leg_each() {
    if !push_shipped() {
        return;
    }
    const GENERATION: &str = "/a";
    let outer = table_in(GENERATION, edges_of("assistant"));
    let core = abs_in(GENERATION, "./cogny");
    let inner = table_in(&core, edges_of("cogny"));
    let mut h = Hive::new().reporting_composite("cogny");
    let mut keys = Vec::new();
    let mut legs = Vec::new();
    for asker_turn in ["s1#1", "s1#2"] {
        let call = headers(
            &[
                ("session_id", "s1"),
                ("channel", "test"),
                ("audience_set", ROUND_E),
                ("turn_id", asker_turn),
            ],
            &[
                ("route", "tool"),
                ("tool_name", "consult_cogny"),
                ("tool_call_id", "call-0"),
                ("consult_id", "call-0"),
                ("async", "1"),
            ],
        );
        let into: Vec<_> = apply_edges(&outer, &Path::new(&abs_in(GENERATION, "./talky")), &call)
            .into_iter()
            .filter(|d| d.target.as_str() == core)
            .collect();
        assert_eq!(
            into.len(),
            1,
            "the consult of {asker_turn} reaches the core once"
        );
        let fan = apply_edges(&inner, &Path::new(&core), &into[0].headers_out);
        let at = |to: &str| {
            fan.iter()
                .find(|d| d.target.as_str() == abs_in(&core, to))
                .unwrap_or_else(|| panic!("the consult of {asker_turn} reaches {to}"))
        };
        let key_of = |d: &meclaw_colony::edge_table::EdgeDecision| {
            d.headers_out
                .hop
                .get("turn_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        let (col, cur) = (key_of(at("./collector")), key_of(at("./curator")));
        assert!(!col.is_empty(), "the round of {asker_turn} has a key");
        assert_eq!(
            col, cur,
            "collector and curator key the round of {asker_turn} alike"
        );
        keys.push(col);
        let open = at("./curator");
        h.out.clear();
        h.lane(
            "in_round_open",
            Value::Object(open.headers_out.context.clone()),
            Value::Object(open.headers_out.hop.clone()),
            json!({"messages": [user("What do you know about the lake?")]}),
        );
        legs.extend(h.routed("bundle"));
    }
    assert_ne!(
        keys[0], keys[1],
        "two consults of one session under the same call id are two rounds"
    );
    let leg_keys: Vec<String> = legs
        .iter()
        .map(|m| m.hop["turn_id"].as_str().unwrap_or("").to_string())
        .collect();
    assert_eq!(
        leg_keys, keys,
        "each consult gets its own leg, under its own key: {:?}",
        h.stderr
    );
}

/// cogny ships its curator without a tier (a problem solver asks on
/// purpose): the curator's empty leg goes back to the collector on
/// `in_bundle`, under the round's key, at once.
#[test]
fn cognys_curator_without_a_tier_hands_the_empty_leg_to_its_collector() {
    if !push_shipped() {
        return;
    }
    let tier = sj::from_str::<Value>(
        &std::fs::read_to_string(repo("templates/cogny/curator/config.json")).expect("ref"),
    )
    .expect("ref json")["override_params"]["push"]["memory_tier"]
        .clone();
    assert!(
        tier.is_null() || tier == "",
        "cogny ships its curator without a tier: {tier}"
    );
    let hs = headers(
        &[("session_id", "s1")],
        &[
            ("route", "bundle"),
            ("turn_id", "call-7"),
            ("session_id", "s1"),
            ("recall_unasked", "1"),
        ],
    );
    let to = fans(&table_of(edges_of("cogny")), "./curator", &hs);
    assert_eq!(
        to,
        vec![(
            abs("./collector"),
            "in_bundle".to_string(),
            "call-7".to_string()
        )],
        "the empty leg goes to cogny's collector, under the round's key"
    );
    let mut h = Hive::new().reporting_composite("cogny");
    h.lane(
        "in_round_open",
        json!({"session_id": "s1", "channel": "test", "audience_set": ROUND_E,
               "consult_id": "call-7"}),
        json!({"tool_call_id": "call-7", "turn_id": "call-7", "session_id": "s1"}),
        json!({"messages": [user("What do you know about the lake?")]}),
    );
    let legs = h.routed("bundle");
    assert_eq!(legs.len(), 1, "one leg at once: {:?} {:?}", h.out, h.stderr);
    assert_eq!(legs[0].hop["turn_id"], "call-7");
    assert!(h.routed("recall").is_empty(), "no ask: {:?}", h.out);
}

/// simple-agent pins the collector without the clock (`collector@7.0.1`,
/// frozen, GH #1564): that collector gathers no leg the curator could
/// answer, so simple-agent opens no round at its curator and draws no road
/// for a round's recall -- its door's turn reaches the collector alone.
#[test]
fn simple_agent_opens_no_round_at_its_curator() {
    let edges = edges_of("simple-agent");
    let open: Vec<&EdgeSpec> = edges
        .iter()
        .filter(|e| spec_text(e).contains("in_round_open"))
        .collect();
    assert!(open.is_empty(), "no in_round_open edge: {open:?}");
    let table = table_of(edges);
    let round = headers(
        &[("session_id", "s1"), ("turn_id", "t1")],
        &[
            ("route", "bundle"),
            ("recall_caller", "round"),
            ("turn_id", "t1"),
        ],
    );
    let to = fans(&table, "./memory-hive", &round);
    assert!(
        to.iter().all(|(t, _, _)| t != &abs("./collector")),
        "no round's recall comes back into the frozen collector: {to:?}"
    );
    let ask = headers(
        &[("session_id", "s1")],
        &[("route", "recall"), ("turn_id", "t1")],
    );
    let to = fans(&table, "./curator", &ask);
    assert!(
        to.is_empty(),
        "no round's recall leaves the curator (only a gap's does): {to:?}"
    );
}

/// An edge as text, to look for a lane name anywhere in it.
fn spec_text(e: &EdgeSpec) -> String {
    format!("{:?}", e)
}

/// What leaves the hive for one keeper turn of `messages`: (asks, legs).
fn open_with(h: &mut Hive, turn: &str, messages: Value) -> (Vec<Msg>, Vec<Msg>) {
    h.out.clear();
    h.lane(
        "in_round_open",
        json!({"session_id": "s1", "channel": "test", "audience_set": ROUND_E,
               "turn_id": turn}),
        keeper_hop("s1", turn),
        json!({ "messages": messages }),
    );
    (h.routed("recall"), h.routed("bundle"))
}

/// Review T1 I2: the curator answers only a turn the collector opens a round
/// for -- read off the structure as `open_round` reads it, never off the
/// words. The greeting of a duplex call (an empty `user` half beside the
/// agent's own sentence, GH #1378) and a peer arrival without text open no
/// round there, so they get no ask -- the agent's sentence is never the
/// question -- and no leg either, asking curator or not.
#[test]
fn a_turn_that_opens_no_round_at_the_collector_gets_no_ask_and_no_leg() {
    if !push_shipped() {
        return;
    }
    let greeting = json!([
        {"origin": "user", "type": "text", "text": ""},
        {"origin": "assistant", "type": "text", "text": "Hello, this is your assistant. How are you?"}
    ]);
    let textless_peer = json!([{"origin": "peer", "type": "image", "text": ""}]);
    for (case, body) in [("greeting", greeting), ("textless peer", textless_peer)] {
        for asks_memory in [true, false] {
            let mut h = if asks_memory {
                asking()
            } else {
                Hive::new().reporting_composite("talky")
            };
            let (asks, legs) = open_with(&mut h, "s1#1", body.clone());
            assert!(
                asks.is_empty(),
                "{case} (asking {asks_memory}): no ask: {asks:?}"
            );
            assert!(
                legs.is_empty(),
                "{case} (asking {asks_memory}): no round, no leg: {legs:?} {:?}",
                h.stderr
            );
        }
    }
}

/// Review T1 I2 / T1 M4: a peer arrival asks with the words the collector
/// opens its round with -- the last text of the arrival, the peer's or the
/// person's, in arrival order.
#[test]
fn a_peer_arrival_asks_with_the_last_words_of_the_arrival() {
    if !push_shipped() {
        return;
    }
    for (body, want) in [
        (
            json!([user("And you?"), {"origin": "peer", "type": "text", "text": "I was at the lake."}]),
            "I was at the lake.",
        ),
        (
            json!([{"origin": "peer", "type": "text", "text": "I was at the lake."}, user("And you?")]),
            "And you?",
        ),
    ] {
        let mut h = asking();
        let (asks, _) = open_with(&mut h, "s1#1", body);
        assert_eq!(asks.len(), 1, "{:?}", h.stderr);
        let q = asks[0].hop["recall_query"].as_str().unwrap_or("");
        assert!(q.ends_with(want), "asks with {want:?}: {q}");
    }
}

/// OR-w3.anstoss.5: a turn without a key (a run turn at cogny) is keyed by
/// the collector itself, and that round waits for no leg. The curator parks
/// it: no ask, no leg -- asking curator or not.
#[test]
fn a_turn_without_a_key_gets_no_ask_and_no_leg() {
    if !push_shipped() {
        return;
    }
    for asks_memory in [true, false] {
        let mut h = if asks_memory {
            asking()
        } else {
            Hive::new().reporting_composite("talky")
        };
        let (asks, legs) = open_with(&mut h, "", json!([user("I just got back from the lake")]));
        assert!(asks.is_empty(), "asking {asks_memory}: no ask: {asks:?}");
        assert!(
            legs.is_empty(),
            "asking {asks_memory}: no leg under an empty key: {legs:?} {:?}",
            h.stderr
        );
    }
}
