//! #1417 -- the screen form is told by what the person asks for.
//!
//! WHY this file exists (live-2 T5, round 2b: form 0.80 under the 0.85 bar): the
//! set's json_schema `description` of `screen_form` told each form by the
//! REQUEST (asks to be shown / asks about entries of their own / asks about the
//! world / asks for nothing to look up), while the core's screen judge told
//! `referring` by the RESULT ("a list or a plan too long to read aloud") and
//! called "anything personal" `none`. The two texts in one call contradicted
//! each other.
//!
//! w4 #1719 (contract moved): the screen judge and its model are gone; the form
//! is the product choice `screen_form` that `./route` asks in the decider's one
//! call. The core keeps no text of its own for the forms, so there is nothing
//! left to contradict: the pin now holds that the product's words reach the
//! decider unchanged (was: the screen judge's instructions, byte for byte, and
//! their shape).
//!
//! 1. The question and the four forms the product writes are the decider's
//!    question and options, byte for byte.
//! 2. The core adds no form text of its own: whatever forms a product writes
//!    are the decider's whole question (fix round 1, review B M3: the request
//!    wording itself is the set's, pinned in the set's tests).

// harness_fold: #[path = "support/assemble_cell.rs"]
#[allow(unused_imports)]
use crate::assemble_cell; // harness_fold: mod assemble_cell;

use assemble_cell::{lane, run_cell};
use serde_json::{Value, json};

const ROUTE: &str = "templates/talky/route/config.json";

const QUESTION: &str = "How does the screen beside the spoken answer take part in it?";

fn forms() -> Value {
    json!({
        "active": "the person asks to see something or to be shown it (show me ...): the screen is the answer and takes the focus",
        "accompanying": "the person asks about the world (the weather, a price, a place, a timer): the voice answers by itself and the screen adds a picture beside it",
        "referring": "the person asks about entries of their own (their appointments, their free time, their tasks, their lists): the voice says the gist or the next one and the screen holds them all",
        "none": "the person asks for nothing to look up or keep: talk that wants something felt, told or shared"
    })
}

fn asked() -> Value {
    let choice = json!({"screen_form": {"question": QUESTION, "options": forms(),
                                        "fallback": "unknown"}});
    let turn = lane(
        "in_turn",
        json!({}),
        json!({"turn_id": "c-1", "channel": "tg:1", "audience_set": "[\"m-1\"]"}),
        json!([{"origin": "user", "type": "text", "text": "What is on tomorrow?"}]),
    );
    let out = run_cell(ROUTE, &[("choices", choice)], turn).0;
    assert_eq!(out.len(), 1, "{out:?}");
    out[0]["decide"]["questions"]["choices.screen_form"].clone()
}

#[test]
fn the_screen_form_choice_reaches_the_decider_as_written() {
    let q = asked();
    assert_eq!(q["kind"], "choice", "{q}");
    assert_eq!(q["instructions"], QUESTION, "{q}");
    assert_eq!(q["options"], forms(), "{q}");
}

/// Fix round 1 (w4 #1719, review B M3; was: the forms the test itself wrote
/// are told by the request -- a property of the fixture, not of the core): the
/// core adds no form text of its own. Whatever the product writes -- here
/// forms that say nothing of a request -- is the decider's whole question, no
/// key and no word beside it.
#[test]
fn the_core_adds_no_form_text_of_its_own() {
    let own = json!({
        "first": "form one",
        "second": "form two -- a list or a plan too long to read aloud",
        "third": "form three"
    });
    let choice = json!({"screen_form": {"question": "Pick one.", "options": own.clone(),
                                        "fallback": "unknown"}});
    let turn = lane(
        "in_turn",
        json!({}),
        json!({"turn_id": "c-1", "channel": "tg:1", "audience_set": "[\"m-1\"]"}),
        json!([{"origin": "user", "type": "text", "text": "What is on tomorrow?"}]),
    );
    let out = run_cell(ROUTE, &[("choices", choice)], turn).0;
    assert_eq!(out.len(), 1, "{out:?}");
    let q = &out[0]["decide"]["questions"]["choices.screen_form"];
    assert_eq!(
        q,
        &json!({"kind": "choice", "instructions": "Pick one.", "options": own}),
        "the product's words and nothing else"
    );
}
