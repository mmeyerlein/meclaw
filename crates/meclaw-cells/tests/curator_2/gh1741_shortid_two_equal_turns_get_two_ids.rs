//! GH #1741 (w4 Fable review voll-4c, N5 / 1b ii) -- two equal blocks in the
//! window carry two ids, and a release of one leaves the other standing.
//!
//! WHY this file exists: the short id of a window block was the first twelve
//! hex digits of its content hash (`curator/policy` `short_id`). In the
//! soul2me run w4-voll-4c (K5, turn 3) the person said "Ja." twice; both rows
//! showed `#434a8fa36735`. A `release` (or a shortening) of that id hid
//! both, the history tool could not tell them apart, and the window hygiene
//! text told the model that an id names one block. Now the first occurrence
//! of a content keeps the hash id and every later copy on the round's wall
//! gets the hash id and its four hex digits of occurrence -- stable while the
//! block stands, within the 12 to 16 hex digits every exit's id filter takes.
//! Filter: `test(/gh1741_shortid/)`.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;
use meclaw_core::serde_json::{Value, json};

/// The overrides a composite puts on its curator (`override_params`), as
/// `(cell, param, value)` for `Hive::with`.
fn talky() -> Hive {
    let marker = read_json(&repo("templates/talky/curator/config.json"));
    let mut over: Vec<(String, String, Value)> = Vec::new();
    for (cell, params) in marker["override_params"]
        .as_object()
        .cloned()
        .unwrap_or_default()
    {
        for (k, v) in params.as_object().cloned().unwrap_or_default() {
            over.push((cell.clone(), k, v));
        }
    }
    let over: Vec<(&str, &str, Value)> = over
        .iter()
        .map(|(c, k, v)| (c.as_str(), k.as_str(), v.clone()))
        .collect();
    Hive::with(&over).reporting_composite("talky")
}

const YES: &str = "Yes.";

/// The ids the window of `call` shows in front of the person's `words`, in
/// window order.
fn ids_of(call: &Msg, words: &str) -> Vec<String> {
    let tail = format!("] {words}");
    texts(call)
        .iter()
        .filter(|t| t.starts_with("[#") && t.ends_with(&tail))
        .map(|t| t[2..t.len() - tail.len()].to_string())
        .collect()
}

fn released(i: &str) -> String {
    format!("[#{i} released \u{2014} history_read(\"#{i}\")]")
}

/// Two turns of the same words: two ids, the first the hash id, the second
/// one of its own -- and a release of the second hides it alone, while the
/// first stays whole.
#[test]
fn gh1741_shortid_two_equal_turns_get_two_ids_and_a_release_hits_one() {
    if !shipped() {
        return;
    }
    let mut h = talky();
    let c1 = h.curate("s1", "t1", 0, json!([user(YES)]), mode("x"));
    h.tap(&c1, "stop", json!({}), json!([said("Shall I forget it?")]));
    let c2 = h.curate("s1", "t2", 0, json!([user(YES)]), mode("x"));
    h.tap(&c2, "stop", json!({}), json!([said("Done.")]));
    let c3 = h.curate("s1", "t3", 0, json!([user("next")]), mode("x"));
    let ids = ids_of(&c3, YES);
    assert_eq!(
        ids.len(),
        2,
        "both turns show their words: {:?}",
        texts(&c3)
    );
    assert_eq!(ids[0], short_id(&user(YES)), "the first keeps the hash id");
    assert_ne!(ids[0], ids[1], "one id per occurrence: {:?}", texts(&c3));
    assert!(
        (12..=16).contains(&ids[1].len())
            && ids[1]
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "the second id is 12 to 16 lower-case hex digits: {}",
        ids[1]
    );
    h.tap(
        &c3,
        "stop",
        json!({"cache_expires_at": "2099-01-01T00:00:00Z"}),
        json!([said("three")]),
    );
    h.section(&c3, "window", json!({"release": [format!("#{}", ids[1])]}));
    let c4 = h.curate("s1", "t4", 0, json!([user("fourth")]), mode("x"));
    assert_eq!(ids_of(&c4, YES), ids, "the ids hold over the rounds");
    h.tap(
        &c4,
        "stop",
        json!({"cache_expires_at": "2099-01-01T00:01:00Z"}),
        json!([said("four")]),
    );
    h.fire(&last_add(&h));
    // At the next rebuild: the second one line, the first whole.
    let c5 = h.curate("s1", "t5", 0, json!([user("fifth")]), mode("x"));
    let t5 = texts(&c5);
    assert_eq!(
        ids_of(&c5, YES),
        vec![ids[0].clone()],
        "the first stays raw under its id: {t5:?}"
    );
    assert!(
        t5.contains(&released(&ids[1])),
        "the second is one line: {t5:?}"
    );
    assert!(
        !t5.contains(&released(&ids[0])),
        "the release did not reach the first: {t5:?}"
    );
    assert_eq!(h.plan()["released"], json!([ids[1].clone()]));
}

/// The twin read of the window (`w-twin`) refused twice: the call goes, the
/// ids are counted over the rows the window read itself, and the hop says
/// what is missing -- a cut `ids` naming the leg -- never silently.
#[test]
fn gh1741_shortid_a_twin_read_refused_twice_is_a_cut() {
    if !shipped() {
        return;
    }
    let mut h = talky();
    h.ledger_may_refuse = true;
    let c1 = h.curate("s1", "t1", 0, json!([user(YES)]), mode("x"));
    h.tap(&c1, "stop", json!({}), json!([said("Shall I forget it?")]));
    let c2 = h.curate("s1", "t2", 0, json!([user(YES)]), mode("x"));
    h.tap(&c2, "stop", json!({}), json!([said("Done.")]));
    h.refuse_phase = Some("win".to_string());
    h.refuse_legs = vec![("w-twin".to_string(), "store_error".to_string())];
    let c3 = h.curate("s1", "t3", 0, json!([user("next")]), mode("x"));
    assert!(h.refuse_phase.is_none(), "the window read was refused");
    assert!(h.refuse_legs.is_empty(), "the read again was refused");
    let cuts: Vec<Value> = c3
        .hop
        .get("cuts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c["what"] == "ids")
        .collect();
    assert_eq!(cuts.len(), 1, "one cut of the ids: {:?}", c3.hop);
    assert_eq!(cuts[0]["legs"], json!(["w-twin"]), "{cuts:?}");
    assert_eq!(cuts[0]["error_code"], "store_error", "{cuts:?}");
    let ids = ids_of(&c3, YES);
    assert_eq!(
        ids,
        vec![
            short_id(&user(YES)),
            format!("{}0001", short_id(&user(YES)))
        ],
        "both rows stand in the window read, so they are still counted"
    );
}
