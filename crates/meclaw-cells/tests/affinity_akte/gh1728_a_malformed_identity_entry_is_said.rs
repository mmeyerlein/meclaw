//! GH #1728 -- a malformed identity entry is said, not dropped without a word.
//!
//! WHY: `enrol` dropped every malformed entry of `identity_entries` (an unknown
//! class, a name without its part, a value without a text) and said nothing.
//! With every entry malformed the agent enrolled nothing at all; with its one
//! name entry malformed `replace_entries name` left empty and wiped the name
//! the affinity held. Now a dropped entry is counted and said -- one line on
//! stderr and one `error` on the rim (`enrol_refused`, step `entries`, reason
//! `identity_entry_invalid`). A mistake never costs what the affinity holds: a
//! class with a dropped entry is not replaced (its well-formed rest waits for the
//! corrected manifest), and a dropped name entry sends no `upsert_entity`, whose
//! `display_name` would fall back to the agent id. The other classes enrol as
//! before.

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::{repo, run_cell};
use serde_json::{Value, json};

const ENROL: &str = "templates/simple-agent/enrol/config.json";

/// One enrolment from the boot receipt on, every proposal acknowledged:
/// the ops that left, the errors on the rim and the stderr of the receipt run.
fn enrol(entries: Value) -> (Vec<Value>, Vec<Value>, String) {
    let over = [("agent_id", json!("aiden")), ("identity_entries", entries)];
    let boot = json!({"header": {"hop": {"route": "mutation_committed", "form": "boot"},
                                 "context": {}},
                      "messages": []});
    let (mut pending, stderr) = run_cell(ENROL, &over, boot);
    let (mut ops, mut errors) = (Vec::new(), Vec::new());
    for _ in 0..64 {
        if pending.is_empty() {
            return (ops, errors, stderr);
        }
        let msg = pending.remove(0);
        if msg["header"]["route"] == "error" {
            errors.push(msg);
            continue;
        }
        assert_eq!(msg["header"]["route"], "affinity_propose", "{msg}");
        let step = msg["header"]["sa_enrol"]
            .as_str()
            .expect("sa_enrol")
            .to_string();
        ops.push(serde_json::from_str(msg["messages"][0]["text"].as_str().unwrap()).unwrap());
        let ack = json!({"header": {"hop": {"route": "in_propose_ack", "outcome": "accepted"},
                                    "context": {"sa_enrol": step}},
                         "messages": []});
        pending.extend(run_cell(ENROL, &over, ack).0);
    }
    panic!("the enrolment never ended: {ops:?}");
}

fn replaced(ops: &[Value], class: &str) -> Vec<Value> {
    ops.iter()
        .filter(|o| o["op"] == "replace_entries" && o["class"] == class)
        .cloned()
        .collect()
}

fn the_error(errors: &[Value], dropped: u64, held: &[&str]) {
    assert_eq!(errors.len(), 1, "one error on the rim: {errors:?}");
    let e = &errors[0];
    assert_eq!(e["header"]["sa_rim"], "out", "{e}");
    assert_eq!(e["error"]["error_code"], "enrol_refused", "{e}");
    assert_eq!(e["error"]["step"], "entries", "{e}");
    assert_eq!(e["error"]["reason_code"], "identity_entry_invalid", "{e}");
    assert_eq!(e["error"]["dropped"].as_u64(), Some(dropped), "{e}");
    // The trace names the classes held back until the manifest is corrected.
    assert_eq!(e["error"]["held"], json!(held), "{e}");
}

#[test]
fn gh1728_a_malformed_identity_entry_is_said_and_the_rest_enrols() {
    if !repo(ENROL).is_file() {
        return;
    }
    let (ops, errors, stderr) = enrol(json!([
        {"class": "name", "value": {"part": "first", "text": "Aiden"}},
        {"class": "core", "value": {"text": "Answer in two sentences."}},
        {"class": "core", "value": "a text where an object belongs"}
    ]));
    the_error(&errors, 1, &["core"]);
    assert!(
        stderr.contains("identity_entry_invalid"),
        "the drop is named on stderr: {stderr}"
    );
    // The name is whole: the entity and the name class enrol, the releases and
    // the subscription follow.
    let upsert: Vec<&Value> = ops.iter().filter(|o| o["op"] == "upsert_entity").collect();
    assert_eq!(upsert.len(), 1, "{ops:?}");
    assert_eq!(upsert[0]["display_name"], "Aiden", "{ops:?}");
    assert_eq!(
        replaced(&ops, "name")[0]["entries"][0]["value"]["text"],
        "Aiden",
        "{ops:?}"
    );
    // The core class lost an entry: it is not replaced, its well-formed entry
    // waits for the corrected manifest.
    assert!(replaced(&ops, "core").is_empty(), "{ops:?}");
    assert!(ops.iter().any(|o| o["op"] == "subscribe"), "{ops:?}");
}

#[test]
fn gh1728_a_class_whose_entries_were_all_dropped_keeps_what_it_holds() {
    if !repo(ENROL).is_file() {
        return;
    }
    // The one name entry names no part: the name class is not replaced (an
    // empty list would wipe the name the affinity holds), no record leaves with
    // the agent id for its name, the core class is replaced.
    let (ops, errors, _) = enrol(json!([
        {"class": "name", "value": {"text": "Aiden"}},
        {"class": "core", "value": {"text": "Answer in two sentences."}}
    ]));
    the_error(&errors, 1, &["name"]);
    assert!(replaced(&ops, "name").is_empty(), "{ops:?}");
    assert!(!ops.iter().any(|o| o["op"] == "upsert_entity"), "{ops:?}");
    assert_eq!(replaced(&ops, "core").len(), 1, "{ops:?}");

    // A class the manifest leaves empty on purpose is still replaced empty.
    let (ops, errors, _) = enrol(json!([
        {"class": "name", "value": {"part": "nickname", "text": "Ade"}}
    ]));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(replaced(&ops, "core")[0]["entries"], json!([]), "{ops:?}");
}

#[test]
fn gh1728_an_identity_of_malformed_entries_only_is_said() {
    if !repo(ENROL).is_file() {
        return;
    }
    let (ops, errors, stderr) = enrol(json!([
        {"class": "nme", "value": {"part": "first", "text": "Aiden"}},
        {"class": "core", "value": {"text": "  "}}
    ]));
    the_error(&errors, 2, &["core"]);
    assert!(stderr.contains("identity_entry_invalid"), "{stderr}");
    assert!(ops.is_empty(), "nothing to enrol: {ops:?}");
}
