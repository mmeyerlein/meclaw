//! GH #1089 -- German writes every noun with a capital; a capital is no name.
//!
//! The locks, with invented people only. GH #1663 (w3, "no word lists"): no
//! cell of the hive holds a list of words that are never a name any more; the
//! statements stay, their means changed -- a name is what the extraction model
//! named (the subject of a stored fact, an entity, an alias row), never a guess
//! from a capital:
//! - recall: the anchors it reads off claims and the value stems it reads off
//!   a fact are the same for a sentence and for its lower-cased twin
//!   (`a_german_noun_is_no_part_of_a_name`);
//! - recall anchors at the word runs of the question and at the names the
//!   store holds, a claim run is only a key to look up
//!   (`an_anchor_is_a_stored_name_or_the_questions_words`);
//! - neither recall nor entity-glue declares or reads `entity_stop_lang`, and
//!   the curator push holds none (`no_cell_of_the_hive_holds_a_word_list`).
//!
//! entity-glue:
//! - a word window of a claim is a name only when the store holds it as a
//!   subject (`a_name_is_what_the_model_named`);
//! - the windows entity-glue looks up do not depend on capitals, and a
//!   capitalised run no fact holds masks nothing
//!   (`a_capital_letter_alone_makes_no_name`);
//! - a mention is a spelling of a known entity, a proper name only with its
//!   capital, and no list decides it (`a_noun_spelled_like_a_name_is_no_mention`).

// harness_fold: #[path = "support/memory_hive_subject.rs"]
#[allow(unused_imports)]
use crate::support; // harness_fold: mod support;

use meclaw_core::serde_json::{self, Value, json};
use meclaw_testing::{emit_all, shipped_script};
use std::io::Write;
use support::*;

const ENTITY: &str = "../../templates/memory-hive/entity-glue/config.json";
const PUSH: &str = "../../templates/curator/push/config.json";

const DE: [&str; 3] = [
    "Am Montag hat Herrn Beckers Tochter Anna den Termin beim Hausarzt Doktor Weber abgesagt.",
    "Die Bank hat wegen der Überweisung an Frau Müller angerufen, Montag Vormittag.",
    "Der Garten Blumen Duft war schön, sagt die Nachbarin Rose.",
];
fn config(path: &str) -> Value {
    let path = format!("{}/{}", env!("CARGO_MANIFEST_DIR"), path);
    serde_json::from_str(&std::fs::read_to_string(&path).expect("config")).expect("json")
}

/// A Python program on stdin (the scripts are larger than one argument).
fn py(src: &str) -> Value {
    let mut child = std::process::Command::new("python3")
        .arg("-I")
        .arg("-")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("python3");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(src.as_bytes())
        .expect("write");
    let out = child.wait_with_output().expect("python3");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_str(String::from_utf8_lossy(&out.stdout).trim()).expect("json out")
}

fn lit(v: &Value) -> String {
    serde_json::to_string(&v.to_string()).expect("literal")
}

/// entity-glue as a library (`_ENTITY_LIB_ONLY`) with the params `p`, then `tail`.
fn entity(p: Value, tail: &str) -> Value {
    py(&format!(
        "import json\nP = json.loads({})\n_ENTITY_LIB_ONLY = True\nexec(compile(json.loads({}), 'entity-glue', 'exec'))\n{tail}\n",
        lit(&p),
        lit(&json!(shipped_script(ENTITY))),
    ))
}

const AUD: &str = r#"["member:m"]"#;

/// recall run whole on a parked hop asking `query` with `params` (the stop
/// words of the keyword leg beside them), then `tail` in its globals.
fn recall(query: &str, params: Value, tail: &str) -> Value {
    let mut p = json!({"stopwords_lang": config(RECALL)["params"]["stopwords_lang"].clone()});
    for (k, v) in params.as_object().expect("params") {
        p[k] = v.clone();
    }
    let doc = meclaw_testing::code_stdin(&json!({
        "header": {"context": {"mem_phase": "-", "recall_id": "r", "recall_query": query,
                               "audience_now": AUD, "channel": "tg:private"},
                   "hop": {}},
        "messages": [],
        "params": p,
    }));
    py(&format!(
        "import sys, io, json\n\
         sys.stdin = io.StringIO({})\n\
         _real = sys.stdout; sys.stdout = io.StringIO()\n\
         try:\n    exec(compile(json.loads({}), 'recall', 'exec'), globals())\n\
         except SystemExit:\n    pass\n\
         sys.stdout = _real\n\
         {tail}\n",
        lit(&doc),
        lit(&json!(shipped_script(RECALL))),
    ))
}

/// GH #1663 (was: recall's capital runs cut at the language lists): German
/// writes every noun with a capital, so recall reads no name off a capital.
/// The anchors it takes from a claim are the same for a sentence and for its
/// lower-cased twin, and the value a fact states -- the stems that seat "moved
/// from Bremen to Salzburg" behind "lives in Bremen" -- comes from the stored
/// fact's own words past its subject and predicate, so the lower-cased twin
/// seats the same facts.
#[test]
fn a_german_noun_is_no_part_of_a_name() {
    let got = recall(
        "In which city does the flatmate of my grandson live now?",
        json!({}),
        &format!(
            "xs = json.loads({})\n\
             blind = [bool(name_anchors('', [x])) and {{a.lower() for a in name_anchors('', [x])}} \
             == {{a.lower() for a in name_anchors('', [x.lower()])}} for x in xs]\n\
             facts = [\n\
               {{'id': 'x1', 'claim': 'Peer said they had potato soup for lunch.', 'valid_from': '2025-07-01'}},\n\
               {{'id': 'x2', 'claim': 'Frieda Quastberg lives in Bremen.', 'valid_from': '2025-02-02'}},\n\
               {{'id': 'x3', 'claim': 'Peer said pigeons nest on the balcony.', 'valid_from': '2025-06-30'}},\n\
               {{'id': 'x4', 'claim': 'Frieda Quastberg moved from Bremen to Salzburg.', 'valid_from': '2025-05-22'}},\n\
               {{'id': 'x5', 'claim': 'Peer said the tram driver waited.', 'valid_from': '2025-06-29'}},\n\
             ]\n\
             low = [dict(f, claim=f['claim'].lower()) for f in facts]\n\
             print(json.dumps({{'blind': blind, \
             'values': [r['id'] for r in rank_node_facts(facts, query, 2)], \
             'values_lower': [r['id'] for r in rank_node_facts(low, query, 2)]}}))",
            lit(&json!(DE))
        ),
    );
    assert_eq!(
        got,
        json!({"blind": [true, true, true], "values": ["x2", "x4"], "values_lower": ["x2", "x4"]}),
        "{got}"
    );
}

/// GH #1663: a word window of a claim is a name when the model named it -- a
/// stored fact holds it as its subject -- whatever its capitals. "de la
/// Fuente" opens with no capital, so no capital run found it, and the entity
/// "Fuente" inside it was a mention of the wrong person; held by the store it
/// masks "Fuente", and it is a subject key to look up. Not held, it masks nothing.
#[test]
fn a_name_is_what_the_model_named() {
    let got = entity(
        json!({}),
        "f = {'subject': 'Anna Holt', 'canonical_subject': 'anna holt', \
         'claim': 'Anna Holt met de la Fuente.'}\n\
         t = Spellings(); t['fuente'] = ('fuente', True); t['anna holt'] = ('anna holt', True); t.width = 2\n\
         keys = count_keys([f], {}, {})\n\
         print(json.dumps({'held': sorted(mentions(f['claim'], t, fact_masks(f, {}, {'de la fuente'}))), \
         'not_held': sorted(mentions(f['claim'], t, fact_masks(f, {}, set()))), \
         'keys': [k for k in ['anna holt', 'de la fuente'] if k in keys]}))",
    );
    assert_eq!(
        got,
        json!({
            "held": ["anna holt"],
            "not_held": ["anna holt", "fuente"],
            "keys": ["anna holt", "de la fuente"]
        }),
        "{got}"
    );
}

/// GH #1663: German writes every noun with a capital, so a capital names
/// nothing. The windows entity-glue looks up are the same for a sentence and
/// for its lower-cased twin, and a capitalised run no stored fact holds
/// ("Moritz Mahler") hides no entity inside it.
#[test]
fn a_capital_letter_alone_makes_no_name() {
    let got = entity(
        json!({}),
        &format!(
            "xs = json.loads({})\n\
             t = Spellings(); t['mahler'] = ('mahler', True)\n\
             f = {{'subject': 'Anna Holt', 'canonical_subject': 'anna holt', 'claim': 'Anna Holt called Moritz Mahler.'}}\n\
             print(json.dumps({{'blind': [bool(name_windows(x)) and name_windows(x) == name_windows(x.lower()) for x in xs], \
             'unheld_run': sorted(mentions(f['claim'], t, fact_masks(f, {{}}, set())))}}))",
            lit(&json!(DE))
        ),
    );
    assert_eq!(
        got,
        json!({"blind": [true, true, true], "unheld_run": ["mahler"]}),
        "{got}"
    );
}

/// GH #1663 (was `a_name_spelled_like_a_noun_is_no_mention_on_its_capital`,
/// which cut at the list): a mention is a spelling of a known entity, a
/// proper name only with its capital -- "Rose" the neighbour, never "a
/// rose"; a capitalised noun no entity spells ("Bank") is none. entity-glue
/// declares no word list, and a list handed in as a param decides nothing.
#[test]
fn a_noun_spelled_like_a_name_is_no_mention() {
    let found = entity(
        json!({}),
        "t = Spellings(); t['rose'] = ('rose', True); t['anna'] = ('anna', True)\n\
         print(json.dumps([sorted(mentions(x, t)) for x in \
         ['The Bank called.', 'Anna bought a rose.', 'Rose called.', 'the anna called.']]))",
    );
    assert_eq!(found, json!([[], ["anna"], ["rose"], []]), "{found}");
    let cfg = config(ENTITY);
    assert!(
        cfg["params"].get("entity_stop_lang").is_none(),
        "entity-glue: params.entity_stop_lang"
    );
    assert!(
        cfg["contract"]["settings"]
            .get("entity_stop_lang")
            .is_none(),
        "entity-glue: contract.settings.entity_stop_lang"
    );
    let ignored = entity(
        json!({"entity_stop_lang": {"de": ["Anna"]}}),
        "t = Spellings(); t['anna'] = ('anna', True)\n\
         print(json.dumps(sorted(mentions('Anna called.', t))))",
    );
    assert_eq!(
        ignored,
        json!(["anna"]),
        "a list param decides nothing: {ignored}"
    );
}

/// GH #1663 (was `one_list_of_words_that_are_never_a_name`, the one copy of
/// the list in recall, its default and its fixture): no cell of the hive holds
/// a list of words that are never a name. Neither recall nor entity-glue
/// declares `entity_stop_lang` (param or contract setting), no script of the
/// hive reads it, the curator push holds none, and a list handed to recall
/// as a param cuts nothing ("Anna Alt" stays an anchor).
#[test]
fn no_cell_of_the_hive_holds_a_word_list() {
    let hive = format!("{}/../../templates/memory-hive", env!("CARGO_MANIFEST_DIR"));
    let mut cells = 0;
    for entry in std::fs::read_dir(&hive).expect("the hive") {
        let path = entry.expect("entry").path().join("config.json");
        if !path.is_file() {
            continue;
        }
        cells += 1;
        let raw = std::fs::read_to_string(&path).expect("config");
        let cfg: Value = serde_json::from_str(&raw).expect("json");
        let name = path.display();
        assert!(
            cfg["params"].get("entity_stop_lang").is_none(),
            "{name}: params.entity_stop_lang"
        );
        assert!(
            cfg["contract"]["settings"]
                .get("entity_stop_lang")
                .is_none(),
            "{name}: contract.settings.entity_stop_lang"
        );
        assert!(
            !raw.contains("entity_stop_lang"),
            "{name}: a script reads entity_stop_lang"
        );
    }
    assert!(cells >= 7, "{cells} cells in {hive}");
    // GH #1523: the curator push asks with the names the model named
    // (`gh_d583_wort_push_holds_no_word_list`).
    assert!(
        config(PUSH)["params"].get("entity_stop_lang").is_none(),
        "the push carries no copy of the list"
    );
    let anchors = recall(
        "x",
        json!({"entity_stop_lang": {"de": ["Anna"]}}),
        "print(json.dumps(sorted(a for a in name_anchors('', ['Anna Alt rief an.']) if a.lower() == 'anna alt')))",
    );
    assert_eq!(
        anchors,
        json!(["Anna Alt", "anna alt"]),
        "a list param cuts nothing: {anchors}"
    );
}

/// GH #1663: recall anchors at the word runs of the question -- whatever their
/// capitals -- and at the names the store holds. The runs of a keyword hit's
/// claim are only keys for the entity join to look up, so the cut
/// (`tier1_graph_anchors`) keeps the question's words and the hits' stored
/// subjects before them: twenty hits with long claims keep all twenty subjects.
#[test]
fn an_anchor_is_a_stored_name_or_the_questions_words() {
    let got = recall(
        "x",
        json!({}),
        "q = sorted(a for a in name_anchors('where does frieda quastberg live now', []) if 'quastberg' in a)\n\
         names, rank, stored = set(), {}, set()\n\
         for i in range(20):\n    \
             s = 'Person%02d Example' % i\n    \
             own = name_anchors('', [s + ' said the old garden behind the red house by the river needs water again.']) | {s}\n    \
             names |= own\n    \
             [rank.setdefault(n.lower(), i + 1) for n in own]\n    \
             stored.add(s.lower())\n\
         kept = anchor_order(names, rank, stored)[:96]\n\
         print(json.dumps({'question': q, 'more_than_the_cut': len(names) > 96, \
         'subjects_kept': sum(1 for i in range(20) if 'Person%02d Example' % i in kept)}))",
    );
    assert_eq!(
        got,
        json!({
            "question": ["does frieda quastberg", "frieda quastberg", "frieda quastberg live",
                         "quastberg live", "quastberg live now"],
            "more_than_the_cut": true,
            "subjects_kept": 20
        }),
        "{got}"
    );
}

/// Fix round 1 (review I3): a name in the claim of a LATER keyword hit is
/// looked up, whatever the alphabet says. Twenty hits with long claims carry
/// hundreds of word runs, more than `tier1_graph_anchors` holds; "Greta
/// Grimmbach" stands only in the claim of the third hit ("each other's
/// flatmates", the gh1057 case), and the entity join still looks her up by key.
#[test]
fn a_name_in_a_later_hits_claim_is_looked_up() {
    let mut hits = vec![
        (
            "Jonas Example".to_string(),
            "My grandson Jonas Example studies medicine in Leipzig since last autumn.".to_string(),
        ),
        (
            "Jonas Example".to_string(),
            "Jonas Example said his old bicycle was stolen at the station.".to_string(),
        ),
        (
            "Frieda Quastberg".to_string(),
            "Frieda Quastberg and Greta Grimmbach are each other's flatmates in Leipzig."
                .to_string(),
        ),
    ];
    for i in 0..17 {
        let s = format!("Person{i:02} Example");
        hits.push((
            s.clone(),
            format!("{s} said the old garden behind the red house needs water."),
        ));
    }
    let rows: Vec<Value> = hits
        .iter()
        .enumerate()
        .map(|(i, (s, claim))| {
            json!({"id": format!("f{i:02}"), "episode_id": format!("e{i:02}"), "session_id": "s-x",
                   "subject": s, "canonical_subject": s.to_lowercase(), "predicate": "said",
                   "canonical_predicate": "said", "claim": claim,
                   "valid_from": "2025-01-01T00:00:00Z", "valid_until": null, "expired_at": null,
                   "recorded_at": format!("2025-01-01T00:00:{i:02}Z"), "fact_kind": "world",
                   "channel": "direct:e", "audience_set": ROUND_EA, "source": "",
                   "rank": -1.0})
        })
        .collect();
    let context = |phase: &str| {
        json!({"mem_phase": phase, "recall_id": "r1", "memory_tier": "1",
               "recall_query": "Where does the flatmate of my grandson live now?",
               "recall_as_of": "2026-03-02T00:00:00Z", "recall_window_from": "",
               "recall_window_to": "", "audience_now": ["agent:a", "member:e"],
               "channel": "direct:e", "session_id": "s-y"})
    };
    let answer = |phase: &str, legs: Vec<(&str, Value)>| {
        json!({"params": config(RECALL)["params"].clone(),
               "header": {"context": context(phase),
                          "hop": {"operation": "bundle", "rows_affected": 2, "bundle_errors": 0}},
               "messages": legs.iter().map(|(id, rows)| json!(
                   {"origin": "tool", "type": "tool_result", "id": id,
                    "text": rows.to_string()})).collect::<Vec<_>>(),
               "results": legs.iter().map(|(id, _)| json!(
                   {"tool_call_id": id, "operation": "select"})).collect::<Vec<_>>()})
    };
    let script = shipped_script(RECALL);
    let ops = |out: &[Value]| -> Vec<(String, Value)> {
        out.iter()
            .flat_map(|m| m["messages"].as_array().cloned().unwrap_or_default())
            .filter_map(|m| {
                let op = serde_json::from_str::<Value>(m["text"].as_str()?).ok()?;
                Some((m["id"].as_str()?.to_string(), op))
            })
            .collect()
    };
    let fan = ops(&emit_all(
        &script,
        &answer(
            "t1-fan",
            vec![
                ("r-fan-kw-ep", json!([])),
                ("r-fan-kw-fact", Value::Array(rows)),
                ("r-fan-temporal", json!([])),
                ("r-fan-mutes", json!([])),
                ("r-fan-session", json!([])),
                ("r-fan-model", json!([])),
            ],
        ),
    ));
    let parked = fan
        .iter()
        .find(|(_, op)| op["table"] == "recall_scratch" && op["row"]["leg"] == "legs")
        .map(|(_, op)| op["row"]["payload"].clone())
        .unwrap_or_else(|| panic!("the fan parks its legs: {fan:?}"));
    // The rendezvous with a dead embedder: the anchors alone go to the join.
    let read = json!([
        {"request_id": "r1", "leg": "legs", "payload": parked, "fired": 0},
        {"request_id": "r1", "leg": "qvec", "fired": 0,
         "payload": json!({"vector": null, "degraded": true}).to_string()}
    ]);
    let join = ops(&emit_all(
        &script,
        &answer("t1-park", vec![("r-t1-park-read", read)]),
    ));
    let keys = join
        .iter()
        .find(|(id, _)| id == "r-join-anchor-key")
        .map(|(_, op)| op["where"]["subject_key"]["in"].clone())
        .unwrap_or_else(|| panic!("the join looks the anchors up by key: {join:?}"));
    assert!(
        keys.as_array()
            .is_some_and(|k| k.contains(&json!("greta grimmbach"))),
        "the name of the third hit's claim is looked up: {keys}"
    );
}
