//! GH #1727 (review A2-2) -- a note for the generation reaches each curator's
//! intake with half its budget to spare.
//!
//! WHY this file exists: a note travels at the end of a long trace. In the run
//! of the finding a person's turn went through the sidecar, the record's
//! proposal, its ack, `entry_changed`, a delivery's `entries_query` of four store
//! round trips and back, and the note it made reached the generation on
//! `in_note` with 8 and `talky/curator/intake` with 5 (twice in one run). Two
//! read phases more on that way and the held line is lost as `ttl_expired`,
//! while the entry it states is written.
//!
//! The fix is a door (`docs/meclaw-overview.md` § Edge model, the seam table):
//! the three `in_note` edges from the generation's level into its brains
//! (`./talky`, `./talky-chat`, `./cogny`) restore the budget. Two locks:
//!
//! - the member road (the shipped generation, every `llm` cell on a stub): a
//!   note handed to the generation with the budget of the finding reaches the
//!   intake of each of the three curators with at least half the colony budget;
//! - the restored budget cannot loop: the three are the only restoring `in_note`
//!   edges, all from the level itself, no edge of the generation carries a note
//!   back to its level, and the generation emits no `in_note` on its rim -- a note is
//!   written and answered by nobody (the lane's contract), so only a new note
//!   from outside crosses the door again.
//!
//! Free of a real provider by construction. Guarded like every template-reading
//! test (GH #49).

// harness_fold: #[path = "mock_openai.rs"]
#[allow(unused_imports)]
use crate::mock_openai; // harness_fold: mod mock_openai;
// harness_fold: #[path = "support/gh929_member_road.rs"]
#[allow(unused_imports)]
use crate::road; // harness_fold: mod road;

use meclaw_core::serde_json::{Value, json};
use meclaw_core::{Body, MESSAGE_DEFAULT_TTL, Message, MessageBuilder, Path};
use mock_openai::{MockOpenAI, canned_chat_completion};
use road::{
    BACKGROUND_REPLY, GENERATION, Stubs, as_map, boot, build_member, dead_letters, deliveries,
    read_json, repo, shipped,
};
use std::collections::HashMap;

/// The budget the note reaches the generation with in the run of the finding.
const NOTE_TTL: u32 = 8;

/// What every intake has to receive: half the colony budget.
const HALF: i64 = (MESSAGE_DEFAULT_TTL / 2) as i64;

/// The three brains the level hands a note to.
const BRAINS: [&str; 3] = ["talky", "talky-chat", "cogny"];

fn note() -> Message {
    MessageBuilder::new(Path::new(GENERATION))
        .hop(as_map(&json!({"route": "in_note"})))
        .context(as_map(&json!({"assistant": "scribe"})))
        .body(Body::Inline(json!({"notes": [
            {"id": "n-1727", "source": "record", "text": "Speak plainly.", "scope": "standing"}]})))
        .ttl(NOTE_TTL)
        .build()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_late_note_reaches_every_curator_with_half_its_budget() {
    if !shipped() {
        eprintln!("gh1727: the member road is not in this tree, skipped (GH #49)");
        return;
    }
    let background =
        MockOpenAI::start(vec![canned_chat_completion(BACKGROUND_REPLY, "stop")]).await;
    let stubs = Stubs {
        scripted: HashMap::new(),
        background: background.base_url.clone(),
    };
    let td = tempfile::TempDir::new().expect("tempdir");
    build_member(&td, &stubs);
    let (h, _ports) = boot(&td).await;
    h.send(note()).await;
    let root = td.path().to_path_buf();
    let rr = &root;
    let outcome = meclaw_testing::wait::until_some(
        "the note reached the three intakes, or died on its budget",
        || async move {
            let at_intake: Vec<(String, i64)> = deliveries(rr)
                .into_iter()
                .filter(|d| d.route == "in_note" && d.to.ends_with("/curator/intake"))
                .map(|d| (d.to, d.ttl))
                .collect();
            if at_intake.len() >= BRAINS.len() {
                return Some(Ok(at_intake));
            }
            let died: Vec<(String, String, String)> = dead_letters(rr)
                .into_iter()
                .filter(|(_, _, c)| c == "ttl_expired")
                .collect();
            (!died.is_empty()).then_some(Err((died, at_intake)))
        },
    )
    .await;
    let at_intake = match outcome {
        Ok(v) => v,
        Err((died, seen)) => {
            panic!("the note died on its budget: {died:?}; intakes reached {seen:?}")
        }
    };
    for brain in BRAINS {
        let prefix = format!("{GENERATION}/{brain}/");
        assert!(
            at_intake.iter().any(|(to, _)| to.starts_with(&prefix)),
            "no note at the intake of {brain}: {at_intake:?}"
        );
    }
    let short: Vec<&(String, i64)> = at_intake.iter().filter(|(_, t)| *t < HALF).collect();
    assert!(
        short.is_empty(),
        "a note reached an intake with less than half the budget ({HALF}): {short:?}"
    );
    h.shutdown().await;
}

/// The door cannot become a loop: the three are the only restoring `in_note`
/// edges of the generation and all leave its level, no edge of the generation
/// carries a note back to its level, and its rim emits no `in_note`.
#[test]
fn the_restored_ttl_cannot_loop() {
    if !shipped() {
        return;
    }
    let cfg = read_json(&repo("templates/assistant/config.json"));
    let edges = cfg["params"]["graph"]["edges"]
        .as_array()
        .cloned()
        .expect("the generation's edges");
    let restoring: Vec<(String, String)> = edges
        .iter()
        .filter(|e| e["modifier"]["restore_ttl"] == json!(true))
        .filter(|e| {
            e["condition"]
                .as_str()
                .is_some_and(|c| c.contains("in_note"))
        })
        .map(|e| {
            (
                e["from"].as_str().unwrap_or_default().to_string(),
                e["to"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect();
    let doors: Vec<(String, String)> = BRAINS
        .iter()
        .map(|b| (".".to_string(), format!("./{b}")))
        .collect();
    assert_eq!(restoring, doors, "the note's doors, and no other");
    let back: Vec<String> = edges
        .iter()
        .filter(|e| e["to"] == "." && e["from"] != ".")
        .filter(|e| {
            e["condition"]
                .as_str()
                .is_some_and(|c| c.contains("in_note"))
                || e["modifier"]["set_hop"]["route"]
                    .as_str()
                    .is_some_and(|r| r.contains("in_note"))
        })
        .map(|e| e.to_string())
        .collect();
    assert!(back.is_empty(), "a note leads back to the level: {back:?}");
    let rim: Vec<&Value> = cfg["params"]["contract"]["emits"]
        .as_array()
        .map(|l| l.iter().filter(|e| e["route"] == "in_note").collect())
        .unwrap_or_default();
    assert!(rim.is_empty(), "the generation emits in_note: {rim:?}");
}
