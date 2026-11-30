//! W3 fenster (GH #1662; A5, R-39-4, OR-W3-P-6): what the window holds raw is
//! not recalled a second time.
//!
//! The curator's ask names `recall_held_since`: the time of the oldest raw
//! turn of the running session in the window it built last. The recall drops,
//! before rank and budget, every episode of the asking session from then on and
//! every fact drawn from one of them. What fell out of the window stays
//! recallable, another session is untouched, an asker that serves someone else
//! is never filtered, the session read for a lift (R-KF-2) stays whole, and
//! without the key the recall answers as before.
//!
//! Everything runs the REAL `params.script_inline` of `recall` against
//! injected store replies -- no model, no cost, invented people only.

// harness_fold: #[path = "support/memory_hive_subject.rs"]
#[allow(unused_imports)]
use crate::support; // harness_fold: mod support;

use meclaw_core::serde_json::{self, Value, json};
use meclaw_testing::{emit_all, shipped_script};
use support::*;

const SESSION: &str = "s-2";
const OTHER_SESSION: &str = "s-1";
const ROUND: [&str; 2] = ["agent:a", "member:e"];
const AUDIENCE: &str = r#"["agent:a","member:e"]"#;
/// The oldest raw turn of the session in the window, in the episode's own
/// time format (`happened_at`, what the curator's wall keeps as `at`).
const HELD_SINCE: &str = "2026-03-01T10:00:00.000000Z";
const BEFORE: &str = "2026-03-01T09:00:00.000000Z";
const HELD_AT: &str = "2026-03-01T10:00:00.000000Z";
const LATER: &str = "2026-03-01T10:05:00.000000Z";

const OLD_TURN: &str = "ep-old";
const HELD_TURN: &str = "ep-held";
const NEWEST_TURN: &str = "ep-newest";
const ELSEWHERE: &str = "ep-elsewhere";

const OLD_WORDS: &str = "The plum tree in the garden needs pruning.";
const HELD_WORDS: &str = "My sister Mara moves to Hamburg in May.";
const NEWEST_WORDS: &str = "Mara found a flat near the harbour.";
const ELSEWHERE_WORDS: &str = "Mara called me last week about the move.";

fn config(path: &str) -> Value {
    let path = format!("{}/{}", env!("CARGO_MANIFEST_DIR"), path);
    serde_json::from_str(&std::fs::read_to_string(&path).expect("config")).expect("json")
}

fn episode(id: &str, session: &str, content: &str, at: &str) -> Value {
    json!({"id": id, "session_id": session, "sender": "user", "speaker": "member:e",
           "content": content, "happened_at": at, "recorded_at": at,
           "channel": "direct:e", "audience_set": AUDIENCE})
}

/// The asking session's turns, newest first, as the store reads them.
fn session_turns() -> Vec<Value> {
    vec![
        episode(NEWEST_TURN, SESSION, NEWEST_WORDS, LATER),
        episode(HELD_TURN, SESSION, HELD_WORDS, HELD_AT),
        episode(OLD_TURN, SESSION, OLD_WORDS, BEFORE),
    ]
}

fn reply(context: Value, legs: &[(&str, Value)]) -> Value {
    json!({
        "params": config(RECALL)["params"].clone(),
        "header": {"context": context,
                   "hop": {"operation": "bundle", "rows_affected": 2, "bundle_errors": 0}},
        "messages": legs.iter().map(|(id, rows)| json!(
            {"origin": "tool", "type": "tool_result", "id": id,
             "text": rows.to_string()})).collect::<Vec<_>>(),
        "results": legs.iter().map(|(id, _)| json!(
            {"tool_call_id": id, "operation": "select"})).collect::<Vec<_>>()
    })
}

fn ask_context(phase: &str, tier: &str, ask: &Value) -> Value {
    let mut c = json!({"mem_phase": phase, "recall_id": "r1", "memory_tier": tier,
                       "recall_query": "What about Mara?",
                       "recall_as_of": "2026-03-02T00:00:00Z",
                       "recall_window_from": "", "recall_window_to": "",
                       "audience_now": ROUND, "channel": "direct:e",
                       "session_id": SESSION, "turn_id": "s-2#7"});
    for (k, v) in ask.as_object().expect("ask") {
        c[k] = v.clone();
    }
    c
}

/// The tier-0 bundle message for the store's answer to the legs bundle.
fn tier0(ask: &Value, foresight: Value, knobs: &Value) -> Value {
    let mut doc = reply(
        ask_context("legs", "0", ask),
        &[
            ("r-leg-episodes", Value::Array(session_turns())),
            ("r-leg-beliefs", json!([])),
            ("r-leg-foresight", foresight),
            ("r-leg-mutes", json!([])),
        ],
    );
    for (k, v) in knobs.as_object().expect("knobs") {
        doc["params"][k] = v.clone();
    }
    let out = emit_all(&shipped_script(RECALL), &doc);
    out.iter()
        .find(|m| m["header"]["route"] == "bundle")
        .unwrap_or_else(|| panic!("no bundle: {out:?}"))
        .clone()
}

fn text_of(bundle: &Value) -> String {
    bundle["messages"][0]["text"]
        .as_str()
        .expect("text")
        .to_string()
}

fn fact(id: &str, episode: &str, session: &str, claim: &str) -> Value {
    json!({"id": id, "episode_id": episode, "session_id": session,
           "subject": "user", "canonical_subject": "user",
           "predicate": "sister_moves_to", "canonical_predicate": "sister_moves_to",
           "claim": claim, "valid_from": BEFORE, "valid_until": null,
           "expired_at": null, "recorded_at": BEFORE, "fact_kind": "world",
           "channel": "direct:e", "audience_set": AUDIENCE, "source": ""})
}

/// The tier-1 fan as the store answers it; returns the parked `legs` payload.
fn fan(ask: &Value, kw_ep: Vec<Value>, kw_fact: Vec<Value>, temporal: Vec<Value>) -> Value {
    parked_fan(
        ask,
        &[
            ("r-fan-kw-ep", Value::Array(kw_ep)),
            ("r-fan-kw-fact", Value::Array(kw_fact)),
            ("r-fan-temporal", Value::Array(temporal)),
            ("r-fan-mutes", json!([])),
            ("r-fan-session", Value::Array(session_turns())),
            ("r-fan-model", json!([])),
        ],
    )
}

/// The fan's answer to the store's `legs`; returns the parked `legs` payload.
fn parked_fan(ask: &Value, legs: &[(&str, Value)]) -> Value {
    let doc = reply(ask_context("t1-fan", "1", ask), legs);
    let out = emit_all(&shipped_script(RECALL), &doc);
    let parked: Vec<Value> = out
        .iter()
        .flat_map(|m| m["messages"].as_array().cloned().unwrap_or_default())
        .filter_map(|x| serde_json::from_str::<Value>(x["text"].as_str()?).ok())
        .filter(|op| op["table"] == "recall_scratch" && op["row"]["leg"] == "legs")
        .collect();
    assert_eq!(parked.len(), 1, "the fan parks its legs once: {out:?}");
    serde_json::from_str(parked[0]["row"]["payload"].as_str().expect("payload")).expect("json")
}

fn ids(payload: &Value, leg: &str) -> Vec<String> {
    let leg = &payload[leg];
    let hits = if leg.is_array() { leg } else { &leg["hits"] };
    hits.as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|h| h["id"].as_str().map(str::to_string))
        .collect()
}

fn held() -> Value {
    json!({"recall_held_since": HELD_SINCE})
}

fn kw_episodes() -> Vec<Value> {
    vec![
        episode(HELD_TURN, SESSION, HELD_WORDS, HELD_AT),
        episode(NEWEST_TURN, SESSION, NEWEST_WORDS, LATER),
        episode(OLD_TURN, SESSION, OLD_WORDS, BEFORE),
        episode(ELSEWHERE, OTHER_SESSION, ELSEWHERE_WORDS, LATER),
    ]
}

#[test]
fn a_turn_the_window_holds_is_not_recalled() {
    // tier 0: the leg reads the running session, and what the window holds
    // raw does not leave -- even with one seat only, the seat goes to the
    // older turn and is not left empty (budget after the drop).
    let text = text_of(&tier0(&held(), json!([]), &json!({})));
    assert!(
        !text.contains(HELD_WORDS) && !text.contains(NEWEST_WORDS),
        "a held turn is not recalled: {text}"
    );
    let one_seat = text_of(&tier0(
        &held(),
        json!([]),
        &json!({"tier0_max_episodes": 1}),
    ));
    assert!(
        one_seat.contains(OLD_WORDS),
        "the seat goes to what is left after the drop: {one_seat}"
    );
    // tier 1: the keyword leg's rank list holds no held turn
    let legs = fan(&held(), kw_episodes(), vec![], vec![]);
    let got = ids(&legs, "kw-ep");
    assert!(
        !got.contains(&HELD_TURN.to_string()) && !got.contains(&NEWEST_TURN.to_string()),
        "the rank list is built after the drop: {got:?}"
    );
    assert_eq!(
        legs["kw-ep-raw"]["n"],
        json!(2),
        "and so is the count: {legs}"
    );
}

/// A store over `rows` (each tagged with its `_table`, a search hit with its
/// `_rank`, smaller is better) that answers the where forms, the order and the
/// limit the recall asks with -- so a page comes back as full as the store's.
fn store_answer(op: &Value, rows: &[Value]) -> Value {
    let cmp = |v: &Value, o: &str, a: &Value| -> bool {
        match o {
            "eq" => v == a,
            "neq" => !v.is_null() && v != a,
            "lt" | "lte" | "gt" | "gte" => match (v.as_str(), a.as_str()) {
                (Some(x), Some(y)) => match o {
                    "lt" => x < y,
                    "lte" => x <= y,
                    "gt" => x > y,
                    _ => x >= y,
                },
                _ => false,
            },
            "in" => a.as_array().is_some_and(|l| l.contains(v)),
            "is_null" => v.is_null() == a.as_bool().unwrap_or(false),
            _ => panic!("the test store knows no `{o}`"),
        }
    };
    let keep = |r: &Value| -> bool {
        op["where"]
            .as_object()
            .into_iter()
            .flatten()
            .all(|(col, cond)| {
                let v = &r[col];
                match cond.as_object() {
                    None => v == cond,
                    Some(c) => c.iter().all(|(o, a)| {
                        if o == "or_null" {
                            v.is_null()
                                || a.as_object()
                                    .expect("or_null wraps a comparison")
                                    .iter()
                                    .all(|(o2, a2)| cmp(v, o2, a2))
                        } else {
                            cmp(v, o, a)
                        }
                    }),
                }
            })
    };
    let mut got: Vec<Value> = rows
        .iter()
        .filter(|r| r["_table"] == op["table"] && keep(r))
        .cloned()
        .collect();
    match op["operation"].as_str() {
        Some("search") => got.sort_by(|a, b| {
            a["_rank"]
                .as_f64()
                .partial_cmp(&b["_rank"].as_f64())
                .expect("a rank")
        }),
        Some("select") => {
            for o in op["order_by"].as_array().into_iter().flatten().rev() {
                let col = o["col"].as_str().expect("col");
                let key = |r: &Value| r[col].as_str().map(str::to_string);
                got.sort_by(|a, b| {
                    let c = key(a).cmp(&key(b));
                    if o["dir"] == "desc" { c.reverse() } else { c }
                });
            }
        }
        other => panic!("the test store answers no {other:?}"),
    }
    if let Some(n) = op["limit"].as_u64() {
        got.truncate(usize::try_from(n).expect("limit"));
    }
    for r in &mut got {
        let rank = r["_rank"].clone();
        let o = r.as_object_mut().expect("a row");
        o.retain(|k, _| !k.starts_with('_'));
        if op["operation"] == "search" {
            o.insert("rank".into(), rank);
        }
    }
    Value::Array(got)
}

/// Fix round 1 (review I1): the store's page counts after the drop too, or the
/// seats of the held turns stay empty. Sixty held turns of the session match
/// the question better than an older one, more than a page of the keyword leg
/// holds, and each carries a newer fact than the older turn's: the older turn
/// and its fact still reach the keyword legs and the temporal leg.
#[test]
fn a_full_page_of_held_turns_leaves_room_for_an_older_one() {
    let tag = |mut row: Value, table: &str, rank: f64| -> Value {
        row["_table"] = json!(table);
        row["_rank"] = json!(rank);
        row
    };
    let mut rows = Vec::new();
    for i in 0..60_u32 {
        let turn = format!("ep-h{i:02}");
        let at = format!("2026-03-01T10:{i:02}:00.000000Z");
        rows.push(tag(
            episode(&turn, SESSION, "Mara again, and Mara once more.", &at),
            "episodes",
            -10.0 + f64::from(i) / 100.0,
        ));
        let mut f = fact(
            &format!("f-h{i:02}"),
            &turn,
            SESSION,
            "Mara moves to Hamburg",
        );
        f["recorded_at"] = json!(at);
        rows.push(tag(f, "facts", -10.0));
    }
    rows.push(tag(
        episode(OLD_TURN, SESSION, "Mara planted the plum tree.", BEFORE),
        "episodes",
        -1.0,
    ));
    rows.push(tag(
        fact("f-old", OLD_TURN, SESSION, "Mara planted the plum tree"),
        "facts",
        -1.0,
    ));
    let mut c = ask_context("", "1", &held());
    c.as_object_mut().expect("ctx").remove("mem_phase");
    let out = emit_all(
        &shipped_script(RECALL),
        &json!({"params": config(RECALL)["params"].clone(),
                "header": {"context": c, "hop": {"route": "in_query"}},
                "messages": [{"origin": "user", "type": "text", "text": "What about Mara?"}]}),
    );
    let fan_msg = out
        .iter()
        .find(|m| m["header"]["phase"] == "t1-fan")
        .unwrap_or_else(|| panic!("no fan: {out:?}"));
    let calls: Vec<(String, Value)> = fan_msg["messages"]
        .as_array()
        .expect("calls")
        .iter()
        .map(|m| {
            let op: Value = serde_json::from_str(m["text"].as_str().expect("op")).expect("json");
            (m["id"].as_str().expect("id").to_string(), op)
        })
        .collect();
    let page = calls
        .iter()
        .find(|(id, _)| id == "r-fan-kw-ep")
        .map(|(_, op)| op["limit"].as_u64().expect("a limit"))
        .expect("the keyword leg");
    assert!(page < 60, "more held turns than a page holds: {page}");
    let answers: Vec<(String, Value)> = calls
        .iter()
        .map(|(id, op)| (id.clone(), store_answer(op, &rows)))
        .collect();
    let legs = parked_fan(
        &held(),
        &answers
            .iter()
            .map(|(id, v)| (id.as_str(), v.clone()))
            .collect::<Vec<_>>(),
    );
    assert_eq!(ids(&legs, "kw-ep"), vec![OLD_TURN.to_string()], "{legs}");
    assert_eq!(ids(&legs, "kw-fact"), vec!["f-old".to_string()], "{legs}");
    assert_eq!(ids(&legs, "temporal"), vec!["f-old".to_string()], "{legs}");
}

/// Fix round 2 (review I-1): the semantic leg asks deeper by the held turns.
/// An embedding row names no session, so the store cannot leave the held
/// turns off the page; the page grows by them instead. Thirty held turns and a
/// fact of each are the question's nearest neighbours, more than the page of
/// 40 holds; an older turn of the session stands behind them and still reaches
/// the semantic leg after the drop.
#[test]
fn a_full_semantic_page_of_held_hits_leaves_room_for_an_older_one() {
    let scratch = |leg: &str, payload: &Value| -> Value {
        json!({"request_id": "r1", "leg": leg, "payload": payload.to_string(), "fired": 0})
    };
    let calls = |out: &[Value]| -> Vec<(String, Value)> {
        out.iter()
            .flat_map(|m| m["messages"].as_array().cloned().unwrap_or_default())
            .filter(|t| t["type"] == "tool_call")
            .map(|t| {
                let op: Value =
                    serde_json::from_str(t["text"].as_str().expect("op")).expect("json");
                (t["id"].as_str().expect("id").to_string(), op)
            })
            .collect()
    };
    let turns: Vec<String> = (0..30_u32).map(|i| format!("ep-h{i:02}")).collect();
    let mut embeddings = Vec::new();
    let mut episodes = Vec::new();
    let mut facts = Vec::new();
    for (i, turn) in turns.iter().enumerate() {
        let d = u32::try_from(i).expect("small");
        embeddings.push(json!({"owner_id": turn, "model_id": "m-1",
                               "owner_table": "episodes", "distance": 10 + d}));
        embeddings.push(json!({"owner_id": format!("f-h{i:02}"), "model_id": "m-1",
                               "owner_table": "facts", "distance": 10 + d}));
        let at = format!("2026-03-01T10:{i:02}:00.000000Z");
        episodes.push(episode(turn, SESSION, &format!("Mara, turn {i}."), &at));
        let mut f = fact(
            &format!("f-h{i:02}"),
            turn,
            SESSION,
            "Mara moves to Hamburg",
        );
        f["recorded_at"] = json!(at);
        facts.push(f);
    }
    embeddings.push(json!({"owner_id": OLD_TURN, "model_id": "m-1",
                           "owner_table": "episodes", "distance": 100}));
    episodes.push(episode(OLD_TURN, SESSION, OLD_WORDS, BEFORE));
    let legs = json!({"kw-ep": [], "kw-fact": [], "temporal": [], "self": [], "beliefs": [],
                      "anchors": [], "axis": {}, "model": {"model_id": "m-1", "dim": 1024},
                      "lifted": [], "held": turns});
    // the rendezvous: how deep the semantic page is asked
    let rendezvous = emit_all(
        &shipped_script(RECALL),
        &reply(
            ask_context("t1-qvec-park", "1", &held()),
            &[(
                "r-t1-qvec-park-read",
                json!([
                    scratch("legs", &legs),
                    scratch("qvec", &json!({"vector": [1, 2, 3], "degraded": false}))
                ]),
            )],
        ),
    );
    let similar = calls(&rendezvous)
        .into_iter()
        .find(|(id, _)| id == "r-join-sem")
        .map(|(_, op)| op)
        .unwrap_or_else(|| panic!("no semantic leg: {rendezvous:?}"));
    let depth = usize::try_from(similar["limit"].as_u64().expect("a limit")).expect("limit");
    let page: Vec<Value> = embeddings.iter().take(depth).cloned().collect();
    // the join: the page as the store answers it, hydrated
    let join = emit_all(
        &shipped_script(RECALL),
        &reply(
            ask_context("t1-join", "1", &held()),
            &[("r-join-anchor", json!([])), ("r-join-sem", json!(page))],
        ),
    );
    let join_calls = calls(&join);
    let sem = join_calls
        .iter()
        .find(|(_, op)| op["table"] == "recall_scratch" && op["row"]["leg"] == "sem")
        .map(|(_, op)| {
            serde_json::from_str::<Value>(op["row"]["payload"].as_str().expect("p")).expect("json")
        })
        .unwrap_or_else(|| panic!("no parked sem: {join:?}"));
    let answer = |id: &str, rows: &[Value]| -> Value {
        let op = &join_calls
            .iter()
            .find(|(c, _)| c == id)
            .expect("a companion page")
            .1;
        let want = op["where"]["id"]["in"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let mut got: Vec<Value> = rows
            .iter()
            .filter(|r| want.contains(&r["id"]))
            .cloned()
            .collect();
        got.truncate(usize::try_from(op["limit"].as_u64().expect("limit")).expect("limit"));
        json!(got)
    };
    let fused_out = emit_all(
        &shipped_script(RECALL),
        &reply(
            ask_context("t1-legs", "1", &held()),
            &[
                ("r-legs-sem-aud", answer("r-legs-sem-aud", &facts)),
                ("r-legs-sem-aud-ep", answer("r-legs-sem-aud-ep", &episodes)),
                (
                    "r-legs-read",
                    json!([scratch("legs", &legs), scratch("sem", &sem)]),
                ),
            ],
        ),
    );
    let fused = calls(&fused_out)
        .into_iter()
        .find(|(_, op)| op["table"] == "recall_scratch" && op["row"]["leg"] == "fused")
        .map(|(_, op)| {
            serde_json::from_str::<Value>(op["row"]["payload"].as_str().expect("p")).expect("json")
        })
        .unwrap_or_else(|| panic!("no fusion: {fused_out:?}"));
    let semantic: Vec<String> = fused["candidates"]
        .as_array()
        .expect("candidates")
        .iter()
        .filter(|c| {
            c["legs"]
                .as_array()
                .is_some_and(|l| l.contains(&json!("semantic")))
        })
        .filter_map(|c| c["id"].as_str().map(str::to_string))
        .collect();
    assert_eq!(
        semantic,
        vec![OLD_TURN.to_string()],
        "the older turn takes a seat: {fused}"
    );
}

#[test]
fn a_turn_of_the_session_from_before_is_recalled() {
    let text = text_of(&tier0(&held(), json!([]), &json!({})));
    assert!(
        text.contains(OLD_WORDS),
        "what fell out of the window may come back: {text}"
    );
    let legs = fan(&held(), kw_episodes(), vec![], vec![]);
    assert!(
        ids(&legs, "kw-ep").contains(&OLD_TURN.to_string()),
        "{legs}"
    );
}

#[test]
fn a_fact_of_a_held_turn_is_not_recalled() {
    let held_fact = fact("f-held", HELD_TURN, SESSION, "sister Mara moves to Hamburg");
    let old_fact = fact("f-old", OLD_TURN, SESSION, "the plum tree needs pruning");
    let legs = fan(
        &held(),
        vec![],
        vec![held_fact.clone(), old_fact.clone()],
        vec![held_fact.clone(), old_fact.clone()],
    );
    for leg in ["kw-fact", "temporal"] {
        let got = ids(&legs, leg);
        assert!(
            !got.contains(&"f-held".to_string()),
            "{leg}: a fact drawn from a held turn is dropped: {got:?}"
        );
        assert!(
            got.contains(&"f-old".to_string()),
            "{leg}: a fact of an older turn stays: {got:?}"
        );
    }
    // tier 0: a foresight fact of a held turn leaves no line either
    let mut foresight = fact("f-soon", HELD_TURN, SESSION, "Mara moves in May");
    foresight["fact_kind"] = json!("foresight");
    foresight["valid_until"] = json!("2026-06-01T00:00:00Z");
    let text = text_of(&tier0(&held(), json!([foresight]), &json!({})));
    assert!(!text.contains("Mara moves in May"), "{text}");
}

#[test]
fn another_session_is_untouched() {
    // An episode of another session at a time after `recall_held_since` is no
    // turn of this window.
    let legs = fan(&held(), kw_episodes(), vec![], vec![]);
    assert!(
        ids(&legs, "kw-ep").contains(&ELSEWHERE.to_string()),
        "{legs}"
    );
    let other = fact(
        "f-else",
        ELSEWHERE,
        OTHER_SESSION,
        "Mara called about the move",
    );
    let legs = fan(&held(), vec![], vec![other], vec![]);
    assert_eq!(ids(&legs, "kw-fact"), vec!["f-else".to_string()], "{legs}");
}

#[test]
fn a_foreign_asker_is_not_filtered() {
    for caller in ["outside", "objects", "resident"] {
        let ask = json!({"recall_held_since": HELD_SINCE, "recall_caller": caller});
        let got = ids(&fan(&ask, kw_episodes(), vec![], vec![]), "kw-ep");
        assert!(
            got.contains(&HELD_TURN.to_string()),
            "an ask by `{caller}` serves someone else's window: {got:?}"
        );
        let text = text_of(&tier0(&ask, json!([]), &json!({})));
        assert!(text.contains(HELD_WORDS), "{caller}: {text}");
    }
}

#[test]
fn a_lift_still_reads_the_running_session() {
    // R-KF-2: the held turn takes a muted topic of an older session up; the
    // lift reads it off the session although the turn itself is not recalled.
    let mark = "forget_request:r1@member:e";
    let muted_at = "2026-02-10T09:00:00Z";
    let mut owed = episode(
        "ep-owed",
        OTHER_SESSION,
        "My neighbour owes me money, two hundred euros.",
        "2026-02-01T09:00:00Z",
    );
    owed["muted_at"] = json!(muted_at);
    owed["mute_source"] = json!(mark);
    owed["mute_words"] = json!("money neighbour owes");
    owed["unmuted_at"] = json!("");
    let take_up = episode(
        HELD_TURN,
        SESSION,
        "Did my neighbour ever pay back the money he owes me?",
        HELD_AT,
    );
    let mut ask = held();
    ask["recall_query"] = json!("How is he doing these days?");
    let doc = reply(
        ask_context("legs", "0", &ask),
        &[
            ("r-leg-episodes", json!([owed, take_up])),
            ("r-leg-beliefs", json!([])),
            ("r-leg-foresight", json!([])),
            (
                "r-leg-mutes",
                json!([{"mute_source": mark, "mute_words": "money neighbour owes",
                                    "muted_at": muted_at, "unmuted_at": null}]),
            ),
        ],
    );
    let out = emit_all(&shipped_script(RECALL), &doc);
    let text = text_of(
        out.iter()
            .find(|m| m["header"]["route"] == "bundle")
            .unwrap_or_else(|| panic!("no bundle: {out:?}")),
    );
    assert!(
        text.contains("two hundred euros"),
        "the held turn still lifts the mute: {text}"
    );
    assert!(
        !text.contains("pay back"),
        "and is itself not recalled: {text}"
    );
}

#[test]
fn without_the_key_the_recall_is_as_before() {
    // No key and an empty key are the same request, and every turn is there.
    for ask in [json!({}), json!({"recall_held_since": ""})] {
        let text = text_of(&tier0(&ask, json!([]), &json!({})));
        for words in [OLD_WORDS, HELD_WORDS, NEWEST_WORDS] {
            assert!(text.contains(words), "{ask}: {text}");
        }
        let got = ids(&fan(&ask, kw_episodes(), vec![], vec![]), "kw-ep");
        assert_eq!(got.len(), 4, "{ask}: {got:?}");
    }
    let bare = tier0(&json!({}), json!([]), &json!({}));
    let empty = tier0(&json!({"recall_held_since": ""}), json!([]), &json!({}));
    assert_eq!(bare, empty, "byte for byte");
    let bare = fan(&json!({}), kw_episodes(), vec![], vec![]);
    assert!(
        bare.get("held").is_none(),
        "nothing parked without the key: {bare}"
    );
    // Against the recall of before #1662: four asks without the key -- the
    // tier-0 bundle, the tier-1 fan, the tier-0 and the tier-1 request --
    // and what the recall at that revision answered them, recorded by
    // `tests/fixtures/w3_fenster/make_without_key.py` (never by hand). No key
    // and an empty key both answer exactly that.
    let golden = config(WITHOUT_KEY);
    let script = shipped_script(RECALL);
    let params = config(RECALL)["params"].clone();
    for case in golden["cases"].as_array().expect("cases") {
        for key in [None, Some("")] {
            let mut doc = case["input"].clone();
            if let Some(k) = key {
                doc["header"]["context"]["recall_held_since"] = json!(k);
            }
            doc["params"] = params.clone();
            assert_eq!(
                normal(&Value::Array(emit_all(&script, &doc))),
                case["output"],
                "{} with the key {key:?}: the answer of {}",
                case["name"],
                golden["made_from"]
            );
        }
    }
}

/// The golden of `without_the_key_the_recall_is_as_before`.
const WITHOUT_KEY: &str = "tests/fixtures/w3_fenster/without_key.json";
/// What the strand namen (#1663) changed in the fan on purpose (pinned in
/// gh1089): no part of what the key may not change.
const NOT_COMPARED: [&str; 4] = ["anchors", "anchor_rank", "anchor_cut", "anchor_keys"];
/// The column the strand verweis (#1664) added to the episode reads on
/// purpose (pinned in gh1664_a_recalled_episode_hands_its_reference_on): no
/// part of what the key may not change.
const NOT_COMPARED_COLUMNS: [&str; 1] = ["wall_ref"];

fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == b'-',
            _ => c.is_ascii_digit() || (b'a'..=b'f').contains(&c),
        })
}

/// The normal form of an answer, the rules of `make_without_key.py`: a fresh
/// uuid is "<uuid>", a `created_at` is "<now>", a string that holds JSON is
/// that JSON, and `NOT_COMPARED` and `NOT_COMPARED_COLUMNS` (out of a
/// `columns` list) are left out.
fn normal(v: &Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(
            o.iter()
                .filter(|(k, _)| !NOT_COMPARED.contains(&k.as_str()))
                .map(|(k, x)| {
                    let x = if k == "created_at" {
                        json!("<now>")
                    } else if let (true, Value::Array(cols)) = (k == "columns", x) {
                        Value::Array(
                            cols.iter()
                                .filter(|c| !NOT_COMPARED_COLUMNS.iter().any(|n| *c == n))
                                .map(normal)
                                .collect(),
                        )
                    } else {
                        normal(x)
                    };
                    (k.clone(), x)
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(normal).collect()),
        Value::String(s) if is_uuid(s) => json!("<uuid>"),
        Value::String(s) if s.starts_with('{') || s.starts_with('[') => {
            match serde_json::from_str::<Value>(s) {
                Ok(j) => json!({"json": normal(&j)}),
                Err(_) => v.clone(),
            }
        }
        _ => v.clone(),
    }
}

#[test]
fn the_hive_door_promotes_the_key_from_the_ask() {
    // The key is the curator's hop key; the hive's door hands it to recall's
    // context next to `affect_filter`, and the cell declares it.
    let hive = config(HIVE_CONFIG);
    let door = hive["params"]["graph"]["edges"]
        .as_array()
        .expect("edges")
        .iter()
        .find(|e| {
            e["from"] == "."
                && e["to"] == "./recall"
                && e["condition"]
                    .as_str()
                    .is_some_and(|c| c.contains("in_query"))
        })
        .expect("the in_query door")
        .clone();
    assert_eq!(
        door["modifier"]["set_context"]["recall_held_since"],
        json!("has(hop.recall_held_since) ? hop.recall_held_since : ''"),
        "{door}"
    );
    assert!(
        config(RECALL)["contract"]["consumes"]["context"]["recall_held_since"].is_object(),
        "recall declares the key it reads"
    );
}
