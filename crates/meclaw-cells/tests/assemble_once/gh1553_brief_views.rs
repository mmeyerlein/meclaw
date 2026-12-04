//! GH #1553 (wave w4, strand `brief`, affinity 4.0.0) -- the brief renders a
//! person from ENTRIES, not from a document.
//!
//! The affinity keeps no AIeOS document any more: a person is the row in
//! `entities` (`kind`, `display_name`, `mx`) plus the append-only rows of
//! `entries` (`class`, `value`, `origin`, `status`, `audience_set`, ...).
//! `affinity/brief` reads its views from there:
//!
//! - the name parts are entries of the class `name` (`value {part, text}`),
//!   each cut on its own: R-AF-3 on the entry's `audience_set`, then the
//!   release of its class, `entry:name`;
//! - `identity` is names + `kind`, for an agent also the valid `core` entries
//!   in seed order; `identity_short` is names + `kind`; `peer` is names +
//!   `mx.peer` + trust; `channel` is `mx.channel_personas.<channel>`; `brain`
//!   is `mx.brain` with `persona.self` out of the agent's valid `core`
//!   entries once there are any; `hints` are the valid `clarification`
//!   entries of the round;
//! - no view shows an entry with status `hypothesis`, origin `interpreted`
//!   or of an internal class, nor one that is superseded, revoked or expired.
//!
//! Driven through the SHIPPED `brief` script over stdin, one phase per run,
//! against a store double that answers every read generically (`where`,
//! `order_by`, `columns`). Its rows carry every column of the SHIPPED store
//! schema (`templates/affinity/store/config.json`, affinity 4.0.0), and a read
//! of a column that schema does not declare -- `aieos` above all -- is a
//! failure, the way the real store refuses an unknown column.

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::{repo, run_cell};
use serde_json::{Value, json};

const BRIEF: &str = "templates/affinity/brief/config.json";
const STORE: &str = "templates/affinity/store/config.json";

const SUBJECT: &str = "entity:jonas";
const CHANNEL: &str = "peer-friend";
const ASKER: &str = "agent:alpha";

fn shipped() -> bool {
    repo(BRIEF).is_file()
}

/// What the store holds for one case.
struct Record {
    subject: &'static str,
    kind: &'static str,
    display_name: &'static str,
    mx: Value,
    /// `(field_path, mode, audience)` -- every row with `audience_set` null
    disclosure: Vec<(&'static str, &'static str, &'static str)>,
    entries: Vec<Value>,
}

impl Record {
    fn person() -> Self {
        Record {
            subject: SUBJECT,
            kind: "person",
            display_name: "Jonas Berg",
            mx: json!({}),
            disclosure: vec![],
            entries: vec![],
        }
    }
}

/// Where an entry stands: its `status` and its `origin`.
struct Fate<'a> {
    status: &'a str,
    origin: &'a str,
}

/// One `entries` row, the way the store hands it back: json columns as text.
fn entry(
    id: &str,
    subject: &str,
    class: &str,
    value: Value,
    fate: Fate<'_>,
    audience_set: Option<&[&str]>,
    recorded_at: &str,
) -> Value {
    let Fate { status, origin } = fate;
    json!({
        "id": id, "entity_ref": subject, "class": class, "value": value.to_string(),
        "origin": origin, "status": status,
        "audience_set": audience_set.map(|a| json!(a).to_string()),
        "quote_ref": json!({}).to_string(), "told_by": "", "source_ref": "seed",
        "release": "companion", "purpose": json!(["conduct"]).to_string(),
        "consent": json!({}).to_string(),
        "supersedes": "", "superseded_by": "",
        "valid_from": "", "valid_until": "", "expires_at": "",
        "proposal_id": "", "decided_by": "seed",
        "recorded_at": recorded_at,
    })
}

fn name(id: &str, subject: &str, part: &str, text: &str, round: Option<&[&str]>) -> Value {
    entry(
        id,
        subject,
        "name",
        json!({"part": part, "text": text}),
        Fate {
            status: "valid",
            origin: "said",
        },
        round,
        "2026-11-10T10:00:00Z",
    )
}

fn door(subject: &str, asker: &str, request: Value, round: &[&str]) -> Value {
    let mut call = request;
    if call.get("subject").is_none() && !subject.is_empty() {
        call["subject"] = json!(subject);
    }
    json!({
        "header": {"hop": {"route": "in_brief"},
                   "context": {"asker": asker, "channel_node": CHANNEL,
                               "audience_set": json!(round).to_string(), "aff_phase": "",
                               "aff_carry": "", "aff_subscriber": ""}},
        "messages": [{"origin": "assistant", "type": "tool_call", "id": "call-w4",
                      "text": call.to_string()}]
    })
}

fn op_of(m: &Value) -> Value {
    serde_json::from_str(m["messages"][0]["text"].as_str().unwrap()).unwrap()
}

fn store_reply(asked: &Value, rows: Value) -> Value {
    let h = &asked["header"];
    json!({
        "header": {
            "hop": {"operation": op_of(asked)["operation"]},
            "context": {
                "affinity_origin": "brief",
                "aff_phase": h["phase"], "aff_subject": h["subject"],
                "aff_audience": h["audience"], "aff_channel": h["channel"],
                "aff_slots": h["slots"], "aff_carry": h["carry"],
                "aff_subscriber": h["subscriber"]
            }
        },
        "messages": [{"origin": "tool", "type": "tool_result", "id": "s1",
                      "text": rows.to_string()}]
    })
}

/// `where` the way the store reads it: equality, or `{"in": [...]}`.
fn matches(row: &Value, filter: &Value) -> bool {
    let Some(filter) = filter.as_object() else {
        return true;
    };
    filter.iter().all(|(col, want)| {
        let have = row.get(col).cloned().unwrap_or(Value::Null);
        match want.get("in").and_then(Value::as_array) {
            Some(any) => any.contains(&have),
            None => &have == want,
        }
    })
}

/// The columns the SHIPPED store declares for `table`.
fn schema_columns(table: &str) -> Vec<String> {
    let store: Value =
        serde_json::from_str(&std::fs::read_to_string(repo(STORE)).expect("the store ships"))
            .expect("the store config is JSON");
    store["params"]["schema"][table]
        .as_object()
        .unwrap_or_else(|| panic!("the shipped store has no table `{table}`"))
        .keys()
        .cloned()
        .collect()
}

/// A generic `select`: filter, order, project -- a column the shipped schema
/// does not declare, or the row lacks, is a read the real store refuses, so it
/// fails here.
fn select(table: &str, rows: &[Value], op: &Value) -> Value {
    let declared = schema_columns(table);
    let mut hit: Vec<Value> = rows
        .iter()
        .filter(|r| matches(r, &op["where"]))
        .cloned()
        .collect();
    if let Some(order) = op["order_by"].as_array() {
        for key in order.iter().rev() {
            let col = key["col"].as_str().unwrap_or_default().to_string();
            let desc = key["dir"].as_str() == Some("desc");
            hit.sort_by(|a, b| {
                let (x, y) = (a[&col].to_string(), b[&col].to_string());
                if desc { y.cmp(&x) } else { x.cmp(&y) }
            });
        }
    }
    if let Some(limit) = op["limit"].as_u64() {
        hit.truncate(limit as usize);
    }
    let cols: Vec<String> = op["columns"]
        .as_array()
        .map(|c| c.iter().map(|c| c.as_str().unwrap().to_string()).collect())
        .unwrap_or_default();
    Value::Array(
        hit.into_iter()
            .map(|r| {
                if cols.is_empty() {
                    return r;
                }
                let mut out = json!({});
                for c in &cols {
                    assert!(
                        declared.contains(c),
                        "the brief read the column `{c}`, which the shipped `{table}` schema does not declare: {op}"
                    );
                    let v = r.get(c).unwrap_or_else(|| {
                        panic!(
                            "the brief read the column `{c}`, which `{table}` does not hold: {op}"
                        )
                    });
                    out[c] = v.clone();
                }
                out
            })
            .collect(),
    )
}

fn answer_of(rec: &Record, op: &Value) -> Value {
    let entity = json!({"entity_id": rec.subject, "kind": rec.kind,
                        "display_name": rec.display_name, "status": "active",
                        "mx": rec.mx.to_string(), "recorded_at": "2026-11-01T00:00:00Z"});
    let disclosure: Vec<Value> = rec
        .disclosure
        .iter()
        .map(|(p, mode, aud)| {
            json!({"id": format!("d-{p}"), "entity_id": rec.subject, "field_path": p,
                   "mode": mode, "decided_at": "2026-11-01T00:00:00Z",
                   "audience": aud, "audience_set": null})
        })
        .collect();
    let trust = vec![
        json!({"id": "t1", "entity_id": rec.subject, "audience": ASKER,
                            "level": "known", "decided_at": "2026-11-01T00:00:00.000000Z"}),
    ];
    match (
        op["operation"].as_str().unwrap_or_default(),
        op["table"].as_str().unwrap_or_default(),
    ) {
        ("select", "entities") => select("entities", &[entity], op),
        ("select", "trust") => select("trust", &trust, op),
        ("select", "disclosure") => select("disclosure", &disclosure, op),
        ("select", "entries") => select("entries", &rec.entries, op),
        ("traverse", _) => json!([]),
        other => panic!("the brief asked the store for something unexpected: {other:?} {op}"),
    }
}

/// One request, run to its answer.
fn ask(rec: &Record, asker: &str, request: Value, round: &[&str]) -> Value {
    let mut doc = door(rec.subject, asker, request, round);
    for _ in 0..16 {
        let (out, _) = run_cell(BRIEF, &[], doc.clone());
        if let Some(ans) = out.iter().find(|m| m["header"]["route"] == "answer") {
            return ans.clone();
        }
        let next: Vec<&Value> = out
            .iter()
            .filter(|m| {
                m["header"]["route"] == "astore" && m["header"]["phase"].as_str() != Some("audit")
            })
            .collect();
        assert_eq!(next.len(), 1, "one store read per phase: {out:?}");
        doc = store_reply(next[0], answer_of(rec, &op_of(next[0])));
    }
    panic!("the lane never answered");
}

fn brief(rec: &Record, slots: Value) -> Value {
    ask(rec, ASKER, json!({"slots": slots}), &[ASKER, rec.subject])
}

/// The pack's structure on the tool lane: the JSON below the receipt line.
fn structure(ans: &Value) -> Value {
    let text = ans["messages"][0]["text"]
        .as_str()
        .expect("tool_result text");
    match text.split_once('\n') {
        Some((_, json)) => serde_json::from_str(json).expect("pack JSON"),
        None => json!({}),
    }
}

fn receipt(ans: &Value) -> String {
    let text = ans["messages"][0]["text"]
        .as_str()
        .expect("tool_result text");
    text.split('\n').next().unwrap_or_default().to_string()
}

fn keys(v: &Value) -> Vec<String> {
    let mut k: Vec<String> = v
        .as_object()
        .unwrap_or_else(|| panic!("an object: {v}"))
        .keys()
        .cloned()
        .collect();
    k.sort();
    k
}

fn jonas_names(rec: &mut Record, round: Option<&[&str]>) {
    rec.entries.extend([
        name("en-000000000001", SUBJECT, "first", "Jonas", round),
        name("en-000000000002", SUBJECT, "middle", "Peter", round),
        name("en-000000000003", SUBJECT, "last", "Berg", round),
        name("en-000000000004", SUBJECT, "nickname", "Jo", round),
    ]);
}

#[test]
fn the_name_comes_from_released_name_entries() {
    if !shipped() {
        return;
    }
    let mut rec = Record::person();
    rec.disclosure = vec![("entry:name", "share", "*")];
    jonas_names(&mut rec, Some(&[ASKER, SUBJECT]));

    let ans = brief(&rec, json!(["identity", "identity_short", "peer"]));
    let pack = structure(&ans);
    assert_eq!(
        pack["identity"]["names"],
        json!({"first": "Jonas", "middle": "Peter", "last": "Berg", "nickname": "Jo"}),
        "the identity slot names the released name entries: {pack}"
    );
    assert_eq!(pack["identity"]["kind"], "person", "{pack}");
    assert_eq!(pack["peer"]["names"], pack["identity"]["names"], "{pack}");
    assert_eq!(
        pack["identity_short"]["short"], "Jonas Peter Berg \"Jo\" (person)",
        "{pack}"
    );
    // every word of `display_name` is a released part: the head reads it
    assert!(
        receipt(&ans).starts_with("affinity brief on Jonas Berg (person)"),
        "{}",
        receipt(&ans)
    );
    assert_eq!(ans["who"]["name"], "Jonas Berg", "{ans}");

    // the `list` read names the person by the same entries
    let listed = ask(&rec, ASKER, json!({"op": "list"}), &[ASKER]);
    assert_eq!(
        listed["people"],
        json!([{"name": "Jonas Berg"}]),
        "{listed}"
    );
}

#[test]
fn an_unreleased_part_stays_hidden() {
    if !shipped() {
        return;
    }
    // (a) R-AF-3 on the ENTRY: the last name was said with the asker alone, so
    // a round with Jonas in it is no subset of that; the middle name carries no
    // audience set at all (fail-closed).
    let mut rec = Record::person();
    rec.disclosure = vec![("entry:name", "share", "*")];
    rec.entries = vec![
        name(
            "en-000000000001",
            SUBJECT,
            "first",
            "Jonas",
            Some(&[ASKER, SUBJECT]),
        ),
        name("en-000000000002", SUBJECT, "middle", "Peter", None),
        name("en-000000000003", SUBJECT, "last", "Berg", Some(&[ASKER])),
    ];
    let ans = brief(&rec, json!(["identity", "identity_short", "peer"]));
    let pack = structure(&ans);
    assert_eq!(
        pack["identity"]["names"],
        json!({"first": "Jonas"}),
        "{pack}"
    );
    let all = ans.to_string();
    for hidden in ["Berg", "Peter"] {
        assert!(
            !all.contains(hidden),
            "`{hidden}` was not released to this round: {all}"
        );
    }
    assert!(
        receipt(&ans).starts_with("affinity brief on Jonas (person)"),
        "{}",
        receipt(&ans)
    );
    assert_eq!(ans["who"]["name"], "Jonas", "{ans}");
    let listed = ask(&rec, ASKER, json!({"op": "list"}), &[ASKER, SUBJECT]);
    assert_eq!(listed["people"], json!([{"name": "Jonas"}]), "{listed}");

    // (b) the class is not released to the round: no name part reaches any
    // slot, the head, `who` or the list -- whatever else is released.
    let mut rec = Record::person();
    rec.disclosure = vec![("entry:core", "share", "*"), ("mx.relations", "share", "*")];
    jonas_names(&mut rec, Some(&[ASKER, SUBJECT]));
    let ans = brief(
        &rec,
        json!(["identity", "identity_short", "peer", "relationship"]),
    );
    let all = ans.to_string();
    for hidden in ["Jonas", "Berg", "Peter"] {
        assert!(
            !all.contains(hidden),
            "`entry:name` was released to nobody: {all}"
        );
    }
    let listed = ask(&rec, ASKER, json!({"op": "list"}), &[ASKER, SUBJECT]);
    assert_eq!(listed["people"], json!([]), "{listed}");

    // (c) a newer `redact` on the class withdraws it
    let mut rec = Record::person();
    rec.disclosure = vec![
        ("entry:name", "redact", "*"),
        ("mx.relations", "share", "*"),
    ];
    jonas_names(&mut rec, Some(&[ASKER, SUBJECT]));
    let ans = brief(&rec, json!(["identity", "peer", "relationship"]));
    assert!(!ans.to_string().contains("Jonas"), "{ans}");
}

#[test]
fn an_agent_shows_its_core_entries() {
    if !shipped() {
        return;
    }
    let me = "agent:aiden";
    let subject = "entity:aiden";
    let core = |id: &str, text: &str, at: &str| {
        entry(
            id,
            subject,
            "core",
            json!({"text": text}),
            Fate {
                status: "valid",
                origin: "set",
            },
            Some(&[me]),
            at,
        )
    };
    let mut rec = Record {
        subject,
        kind: "agent",
        display_name: "Aiden",
        mx: json!({}),
        disclosure: vec![("entry:name", "share", me), ("entry:core", "share", me)],
        // handed over newest first: the slot keeps the order they were recorded in
        entries: vec![
            core(
                "en-0000000000k3",
                "Name the source of a fact.",
                "2026-11-10T10:00:03Z",
            ),
            core(
                "en-0000000000k2",
                "Never guess a date.",
                "2026-11-10T10:00:02Z",
            ),
            entry(
                "en-0000000000n1",
                subject,
                "name",
                json!({"part": "first", "text": "Aiden"}),
                Fate {
                    status: "valid",
                    origin: "set",
                },
                Some(&[me]),
                "2026-11-10T10:00:00Z",
            ),
            core(
                "en-0000000000k1",
                "Answer in two sentences.",
                "2026-11-10T10:00:01Z",
            ),
        ],
    };
    let ans = ask(&rec, me, json!({"slots": ["identity"]}), &[me]);
    let pack = structure(&ans);
    assert_eq!(
        pack["identity"],
        json!({"names": {"first": "Aiden"}, "kind": "agent",
               "core": ["Answer in two sentences.", "Never guess a date.",
                        "Name the source of a fact."]}),
        "{pack}"
    );

    // a person's `core` entries are no part of its identity slot
    rec.kind = "person";
    let ans = ask(&rec, me, json!({"slots": ["identity"]}), &[me]);
    let pack = structure(&ans);
    assert_eq!(keys(&pack["identity"]), vec!["kind", "names"], "{pack}");
    assert!(!ans.to_string().contains("Never guess a date."), "{ans}");
}

#[test]
fn no_view_shows_a_hypothesis_an_interpretation_or_an_internal_class() {
    if !shipped() {
        return;
    }
    let round: &[&str] = &[ASKER, SUBJECT];
    let e = |id: &str, class: &str, value: Value, status: &str, origin: &str, at: &str| {
        entry(
            id,
            SUBJECT,
            class,
            value,
            Fate { status, origin },
            Some(round),
            at,
        )
    };
    let part = |p: &str, t: &str| json!({"part": p, "text": t});
    let ask_ = |q: &str| json!({"text": q, "answer": "after lunch", "class": "time"});
    let t0 = "2026-11-10T10:00:00Z";
    let t1 = "2026-11-11T10:00:00Z";
    let mut superseded = e(
        "en-00000000000m",
        "name",
        part("middle", "Quentin"),
        "valid",
        "said",
        t0,
    );
    superseded["superseded_by"] = json!("en-00000000000n");
    let mut successor = e(
        "en-00000000000n",
        "name",
        part("middle", "Peter"),
        "valid",
        "said",
        t1,
    );
    successor["supersedes"] = json!("en-00000000000m");
    let mut expired = e(
        "en-00000000000x",
        "clarification",
        ask_("Expired question?"),
        "valid",
        "said",
        t0,
    );
    expired["expires_at"] = json!("2020-01-01T00:00:00Z");
    let rec = Record {
        subject: SUBJECT,
        kind: "agent",
        display_name: "Jonas",
        mx: json!({}),
        disclosure: vec![("*", "share", "*")],
        entries: vec![
            e(
                "en-00000000000f",
                "name",
                part("first", "Jonas"),
                "valid",
                "said",
                t0,
            ),
            e(
                "en-00000000000l",
                "name",
                part("last", "Berg"),
                "hypothesis",
                "said",
                t0,
            ),
            e(
                "en-00000000000k",
                "name",
                part("nickname", "Bello"),
                "valid",
                "interpreted",
                t0,
            ),
            superseded,
            successor,
            // revoked by a later status row of the same id
            e(
                "en-00000000000z",
                "name",
                part("nickname", "Zed"),
                "valid",
                "said",
                t0,
            ),
            e(
                "en-00000000000z",
                "name",
                part("nickname", "Zed"),
                "revoked",
                "said",
                t1,
            ),
            e(
                "en-0000000000k1",
                "core",
                json!({"text": "Speaks softly."}),
                "valid",
                "interpreted",
                t0,
            ),
            e(
                "en-0000000000k2",
                "core",
                json!({"text": "Maybe shy."}),
                "hypothesis",
                "set",
                t0,
            ),
            e(
                "en-0000000000k3",
                "core",
                json!({"text": "Answers in German."}),
                "confirmed",
                "set",
                t0,
            ),
            e(
                "en-0000000000q1",
                "clarification",
                ask_("Hypo question?"),
                "hypothesis",
                "said",
                t0,
            ),
            e(
                "en-0000000000q2",
                "clarification",
                ask_("Reading question?"),
                "valid",
                "interpreted",
                t0,
            ),
            e(
                "en-0000000000q3",
                "clarification",
                ask_("Real question?"),
                "valid",
                "said",
                t0,
            ),
            expired,
            // an internal class: the judge's alone, whatever `*` releases
            e(
                "en-0000000000r1",
                "marker",
                json!({"text": "Marker words.", "kind": "warmth", "count": 3}),
                "valid",
                "measured",
                t0,
            ),
        ],
    };
    // `brain` travels apart from `identity`/`identity_short`: one pack refuses
    // both (`slots_conflict`, GH #488), so the brain view is its own request.
    let ans = brief(
        &rec,
        json!([
            "identity",
            "identity_short",
            "peer",
            "channel",
            "relationship",
            "hints"
        ]),
    );
    let brain = brief(&rec, json!(["brain"]));
    let all = format!("{ans}{brain}");
    for hidden in [
        "Berg",
        "Bello",
        "Quentin",
        "Zed",
        "Speaks softly.",
        "Maybe shy.",
        "Hypo question?",
        "Reading question?",
        "Expired question?",
        "Marker words.",
        "warmth",
    ] {
        assert!(
            !all.contains(hidden),
            "`{hidden}` must reach no slot: {all}"
        );
    }
    let pack = structure(&ans);
    assert_eq!(
        pack["identity"],
        json!({"names": {"first": "Jonas", "middle": "Peter"}, "kind": "agent",
               "core": ["Answers in German."]}),
        "{pack}"
    );
    assert_eq!(
        ans["hints"],
        json!([{"question": "Real question?", "answer": "after lunch", "class": "time"}]),
        "{ans}"
    );
    let brain_pack = structure(&brain);
    assert_eq!(
        brain_pack["persona"]["self"]["text"], "Answers in German.",
        "the brain view takes the one shown core entry: {brain_pack}"
    );
}

#[test]
fn hints_come_from_clarifications_of_the_round() {
    if !shipped() {
        return;
    }
    let hint = |id: &str, value: Value, round: &[&str], at: &str| {
        entry(
            id,
            SUBJECT,
            "clarification",
            value,
            Fate {
                status: "valid",
                origin: "said",
            },
            Some(round),
            at,
        )
    };
    let mut rec = Record::person();
    rec.entries = vec![
        hint(
            "en-0000000000h1",
            json!({"text": "What does later mean?", "answer": "after lunch", "class": "time"}),
            &[ASKER, SUBJECT],
            "2026-11-12T10:00:00Z",
        ),
        // said in a wider round: this round is a subset of it
        hint(
            "en-0000000000h2",
            json!({"text": "Which Anna?", "question": "Which Anna do you mean?",
                   "answer": "the neighbour", "class": "person"}),
            &[ASKER, SUBJECT, "member:colA/org1/anna/-"],
            "2026-11-11T10:00:00Z",
        ),
        // said with the asker alone: not in front of Jonas
        hint(
            "en-0000000000h3",
            json!({"text": "Hidden question?", "answer": "no", "class": "x"}),
            &[ASKER],
            "2026-11-13T10:00:00Z",
        ),
        // another person's entry
        entry(
            "en-0000000000h4",
            "entity:other",
            "clarification",
            json!({"text": "Other question?", "answer": "no", "class": "x"}),
            Fate {
                status: "valid",
                origin: "said",
            },
            Some(&[ASKER, SUBJECT]),
            "2026-11-13T10:00:00Z",
        ),
    ];
    // the hints alone: no disclosure row needed, no `proposals` read (the
    // double panics on one)
    let ans = brief(&rec, json!(["hints"]));
    assert_eq!(
        ans["hints"],
        json!([
            {"question": "What does later mean?", "answer": "after lunch", "class": "time"},
            {"question": "Which Anna do you mean?", "answer": "the neighbour", "class": "person"}
        ]),
        "{ans}"
    );
    let all = ans.to_string();
    assert!(!all.contains("Hidden question?"), "{all}");
    assert!(!all.contains("Other question?"), "{all}");
}

#[test]
fn the_peer_view_has_names_peer_and_trust_only() {
    if !shipped() {
        return;
    }
    let mut rec = Record::person();
    rec.disclosure = vec![("*", "share", "*")];
    rec.mx = json!({
        "peer": {"name": "colB", "url": "https://b.example/colB", "token": "never"},
        "channel_personas": {CHANNEL: "warm and brief"},
        "relations": []
    });
    rec.entries = vec![
        name(
            "en-000000000001",
            SUBJECT,
            "first",
            "Jonas",
            Some(&[ASKER, SUBJECT]),
        ),
        entry(
            "en-000000000009",
            SUBJECT,
            "hint",
            json!({"text": "likes the choir"}),
            Fate {
                status: "valid",
                origin: "said",
            },
            Some(&[ASKER, SUBJECT]),
            "2026-11-10T10:00:00Z",
        ),
    ];
    let ans = brief(&rec, json!(["identity", "peer", "channel", "relationship"]));
    let pack = structure(&ans);
    assert_eq!(
        keys(&pack["peer"]),
        vec!["address", "names", "subject", "trust_level", "trust_rank"],
        "{pack}"
    );
    assert_eq!(pack["peer"]["names"], json!({"first": "Jonas"}), "{pack}");
    assert_eq!(
        pack["peer"]["address"],
        json!({"name": "colB", "url": "https://b.example/colB"}),
        "{pack}"
    );
    assert_eq!(pack["peer"]["trust_level"], "known", "{pack}");
    assert_eq!(keys(&pack["identity"]), vec!["kind", "names"], "{pack}");
    assert_eq!(
        pack["channel"],
        json!({"channel": CHANNEL, "persona": "warm and brief"}),
        "{pack}"
    );
    let all = ans.to_string();
    for gone in [
        "origin_story",
        "motivations",
        "capabilities",
        "interests",
        "psychology",
        "linguistics",
        "likes the choir",
        "never",
    ] {
        assert!(
            !all.contains(gone),
            "`{gone}` belongs to no slot any more: {all}"
        );
    }
}

#[test]
fn the_brain_view_takes_the_persona_from_core_entries() {
    if !shipped() {
        return;
    }
    let me = "agent:aiden";
    let subject = "entity:aiden";
    let core = |id: &str, text: &str, status: &str, at: &str| {
        entry(
            id,
            subject,
            "core",
            json!({"text": text}),
            Fate {
                status,
                origin: "set",
            },
            Some(&[me]),
            at,
        )
    };
    let mut rec = Record {
        subject,
        kind: "agent",
        display_name: "Aiden",
        mx: json!({"brain": {
            "persona": {"self": "Old self text.", "member": "You talk to Mara."},
            "instructions": {"reply": "Be brief."}
        }}),
        disclosure: vec![("mx.brain", "share", me), ("entry:core", "share", me)],
        // handed over newest first: the persona keeps the seed order
        entries: vec![
            core(
                "en-0000000000k2",
                "Never guess a date.",
                "valid",
                "2026-11-10T10:00:02Z",
            ),
            core(
                "en-0000000000k1",
                "Answer in two sentences.",
                "valid",
                "2026-11-10T10:00:01Z",
            ),
            core(
                "en-0000000000k3",
                "Maybe shy.",
                "hypothesis",
                "2026-11-10T10:00:03Z",
            ),
        ],
    };
    let ans = ask(&rec, me, json!({"slots": ["brain"]}), &[me]);
    let pack = structure(&ans);
    assert_eq!(
        pack["persona"],
        json!({"self": {"text": "Answer in two sentences.\nNever guess a date."},
               "member": {"text": "You talk to Mara."}}),
        "persona.self is the agent's valid core entries in seed order: {pack}"
    );
    assert_eq!(
        pack["instructions"],
        json!({"reply": {"text": "Be brief."}}),
        "the rest of mx.brain stays as it was: {pack}"
    );
    assert_eq!(ans["system"]["persona"], pack["persona"], "{ans}");
    let all = ans.to_string();
    assert!(!all.contains("Old self text."), "{all}");
    assert!(!all.contains("Maybe shy."), "{all}");

    // no valid core entry yet: the text mx.brain holds stays (OR-W45-P-12)
    rec.entries.retain(|e| e["status"] == "hypothesis");
    let ans = ask(&rec, me, json!({"slots": ["brain"]}), &[me]);
    let pack = structure(&ans);
    assert_eq!(
        pack["persona"]["self"],
        json!({"text": "Old self text."}),
        "{pack}"
    );

    // a person has no core: its persona is never made of entries
    rec.kind = "person";
    rec.entries = vec![core(
        "en-0000000000k1",
        "Answer in two sentences.",
        "valid",
        "2026-11-10T10:00:01Z",
    )];
    let ans = ask(&rec, me, json!({"slots": ["brain"]}), &[me]);
    assert!(
        !ans.to_string().contains("Answer in two sentences."),
        "{ans}"
    );
}
