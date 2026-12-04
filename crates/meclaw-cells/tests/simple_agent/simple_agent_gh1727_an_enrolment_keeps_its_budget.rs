//! GH #1727 (review A2-1) -- an enrolment of `simple-agent@3` ends with half its
//! budget to spare.
//!
//! WHY this file exists: `./enrol` writes the agent's entity, its identity
//! entries, its disclosures and its subscription one step after the
//! acknowledgement of the one before, all in the trace of ONE commit receipt
//! with ONE budget. In the run of the finding the receipt reached
//! `agent/enrol` with 56, every step spent 7 to 12 routing decisions on its
//! way to the colony's affinity and back, and the last ack came home with 6:
//! one level more between the agent and the affinity, or one read phase more
//! in the affinity's gate, and `subscribe` dies as `ttl_expired` -- without the
//! `enrol_refused` that hangs on an ack which never comes.
//!
//! The fix is a door (`docs/meclaw-overview.md` § Edge model, the seam table):
//! the ack of an enrolment step enters `./enrol` over `. -> ./enrol`
//! (`in_propose_ack` with `context.sa_enrol`), and that edge restores the budget.
//! Two locks:
//!
//! - the booted colony (the shipped agent, the colony's affinity and access,
//!   the edges the root draws): a receipt with the budget of the finding, and
//!   every ack of the enrolment, the subscription's included, reaches
//!   `./enrol` with at least half the colony budget;
//! - the restored budget cannot loop: the door is the one restoring edge into
//!   `./enrol`, nothing that leaves `./enrol` restores, and the shipped script
//!   walked ack by ack only moves forward -- upsert, the entries of each class,
//!   the disclosures, the subscription, then nothing; a refused ack leaves on
//!   `error` and writes nothing more. Only a new receipt starts it again.

// harness_fold: #[path = "mock_openai.rs"]
#[allow(unused_imports)]
use crate::mock_openai; // harness_fold: mod mock_openai;
#[allow(unused_imports)]
use crate::simple_agent_loop; // harness_fold: mod simple_agent_loop;

use meclaw_core::serde_json::{self, Value, json};
use meclaw_core::{Body, MESSAGE_DEFAULT_TTL, Message, MessageBuilder, Path};
use mock_openai::canned_chat_completion;
use simple_agent_loop::{AGENT_ID, as_map, boot, read_json, repo, shipped};

/// The budget the receipt reaches the agent's rim with: in the run of the
/// finding `agent -> agent/enrol` was logged with 56.
const RECEIPT_TTL: u32 = 57;

/// What every ack has to bring home: half the colony budget.
const HALF: i64 = (MESSAGE_DEFAULT_TTL / 2) as i64;

/// The steps of one enrolment with the default disclosures, in order.
const STEPS: [&str; 6] = [
    "upsert",
    "entries:name",
    "entries:core",
    "disclose:0:2",
    "disclose:1:2",
    "subscribe",
];

fn overlay() -> Value {
    json!({"door": {"agent_id": AGENT_ID},
           "enrol": {"agent_id": AGENT_ID,
                     "identity_entries":
                         simple_agent_loop::identity_entries("Keeps the lighthouse.")}})
}

/// The boot receipt at the agent's rim, with the budget of the finding.
fn receipt() -> Message {
    MessageBuilder::new(Path::new("/agent"))
        .hop(as_map(
            &json!({"route": "mutation_committed", "form": "boot",
                            "scope": "/", "outcome": "committed", "changes": []}),
        ))
        .context(as_map(&json!({})))
        .body(Body::Inline(json!({"messages": []})))
        .ttl(RECEIPT_TTL)
        .build()
}

/// `(step, ttl)` of every ack the colony delivered to `./enrol`.
async fn acks_at_enrol(h: &meclaw_testing::ColonyHandle) -> Vec<(String, i64)> {
    h.read_log(meclaw_colony::api_dto::MessageLogFilter::default())
        .await
        .iter()
        .filter(|r| r.to_path == "/agent/enrol")
        .filter_map(|r| {
            let head: Value = serde_json::from_str(&r.headers_json).ok()?;
            (head["hop"]["route"] == "in_propose_ack").then(|| {
                (
                    head["context"]["sa_enrol"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                    r.ttl,
                )
            })
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_enrolment_ends_with_half_its_budget_to_spare() {
    if !shipped() {
        return;
    }
    let (_td, _stubs, h, _ports) =
        boot(vec![canned_chat_completion("I am Ava.", "stop")], overlay()).await;
    h.send(receipt()).await;
    let hr = &h;
    let outcome = meclaw_testing::wait::until_some(
        "every step of the enrolment is acknowledged, or one dies on the budget",
        || async move {
            let acks = acks_at_enrol(hr).await;
            if acks.iter().any(|(s, _)| s == "subscribe") {
                return Some(Ok(acks));
            }
            let died: Vec<String> = hr
                .drain_dead_letters()
                .await
                .iter()
                .filter(|d| d.reason.as_code() == "ttl_expired")
                .map(|d| {
                    format!(
                        "{} -> {}",
                        d.sender_path.as_str(),
                        d.resolved_target.as_str()
                    )
                })
                .collect();
            (!died.is_empty()).then_some(Err((died, acks)))
        },
    )
    .await;
    let acks = match outcome {
        Ok(acks) => acks,
        Err((died, acks)) => {
            panic!("the enrolment died on its budget: {died:?}; acks so far {acks:?}")
        }
    };
    let steps: Vec<&str> = acks.iter().map(|(s, _)| s.as_str()).collect();
    for step in STEPS {
        assert!(steps.contains(&step), "no ack of {step}: {acks:?}");
    }
    let short: Vec<&(String, i64)> = acks.iter().filter(|(_, t)| *t < HALF).collect();
    assert!(
        short.is_empty(),
        "an ack reached ./enrol with less than half the budget ({HALF}): {short:?} of {acks:?}"
    );
    h.shutdown().await;
}

// ─────────────────────────────────────────────────────── the restored budget

fn enrol(hop: Value, ctx: Value) -> Vec<Value> {
    meclaw_testing::emit_all(
        &meclaw_testing::shipped_script(
            repo("templates/simple-agent/enrol/config.json")
                .to_str()
                .expect("a utf-8 path"),
        ),
        &json!({"target": "/agent/enrol", "header": {"hop": hop, "context": ctx},
                "ttl": 64, "messages": [],
                "params": {"agent_id": AGENT_ID,
                           "identity_entries":
                               simple_agent_loop::identity_entries("Keeps the lighthouse."),
                           "charter": {"purpose": "keeps the light"}}}),
    )
}

fn step_of(m: &Value) -> String {
    m["header"]["sa_enrol"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

fn accepted(step: &str) -> Vec<Value> {
    enrol(
        json!({"route": "in_propose_ack", "propose_outcome": "ack", "outcome": "accepted"}),
        json!({"sa_enrol": step}),
    )
}

/// The door cannot become a loop. In the shipped graph it is the one
/// restoring edge into `./enrol`, and nothing that leaves `./enrol` restores.
/// In the shipped script every ack moves the enrolment forward: walked ack by
/// ack from the receipt, no step is written twice, every write leaves on
/// `affinity_propose`, the subscriptions' acks end it, and a refused ack
/// leaves on `error` alone.
#[test]
fn the_restored_ttl_cannot_loop() {
    if !shipped() {
        return;
    }
    let edges = read_json(&repo("templates/simple-agent/config.json"))["params"]["graph"]["edges"]
        .as_array()
        .cloned()
        .expect("the agent's edges");
    let restoring = |e: &&Value| e["modifier"]["restore_ttl"] == json!(true);
    let into_enrol: Vec<String> = edges
        .iter()
        .filter(restoring)
        .filter(|e| e["to"] == "./enrol")
        .map(|e| {
            format!(
                "{} [{}]",
                e["from"].as_str().unwrap_or_default(),
                e["condition"].as_str().unwrap_or_default()
            )
        })
        .collect();
    assert_eq!(
        into_enrol,
        vec![
            ". [has(hop.route) && hop.route == 'in_propose_ack' && \
             has(context.sa_enrol) && context.sa_enrol != '']"
                .to_string()
        ],
        "the ack's door is the one restoring edge into ./enrol"
    );
    let out_of_enrol: Vec<String> = edges
        .iter()
        .filter(restoring)
        .filter(|e| e["from"] == "./enrol")
        .map(|e| e.to_string())
        .collect();
    assert!(
        out_of_enrol.is_empty(),
        "a write of ./enrol restores: {out_of_enrol:?}"
    );

    let mut open: Vec<Value> = enrol(
        json!({"route": "mutation_committed", "form": "boot", "scope": "/",
               "outcome": "committed", "changes": []}),
        json!({}),
    );
    let mut written: Vec<String> = Vec::new();
    while let Some(m) = open.pop() {
        assert_eq!(
            m["header"]["route"], "affinity_propose",
            "a step of the enrolment leaves for the affinity: {m}"
        );
        let step = step_of(&m);
        assert!(
            !written.contains(&step),
            "the enrolment wrote {step} twice: {written:?}"
        );
        assert!(
            written.len() < 16,
            "the enrolment does not end: {written:?}"
        );
        written.push(step.clone());
        open.extend(accepted(&step));
    }
    // With a charter: a third disclosure (`mx.brain`) and a second subscription.
    let whole = [
        "upsert",
        "entries:name",
        "entries:core",
        "disclose:0:3",
        "disclose:1:3",
        "disclose:2:3",
        "subscribe",
        "subscribe_brain",
    ];
    let mut sorted = written.clone();
    sorted.sort();
    let mut expected: Vec<String> = whole.iter().map(|s| s.to_string()).collect();
    expected.sort();
    assert_eq!(sorted, expected, "the whole enrolment, each step once");
    for step in ["subscribe", "subscribe_brain"] {
        assert!(accepted(step).is_empty(), "the ack of {step} ends it");
    }
    let refused = enrol(
        json!({"route": "in_propose_ack", "propose_outcome": "error",
               "outcome": "rejected", "reason_code": "not_allowed"}),
        json!({"sa_enrol": "entries:name"}),
    );
    let routes: Vec<&Value> = refused.iter().map(|m| &m["header"]["route"]).collect();
    assert_eq!(routes, vec!["error"], "a refused ack leaves on error alone");
}

/// GH #1728: the gate answers a write only once the store took it, and a
/// release of an entry class reads its class first, so two disclosures that
/// leave together are not acknowledged in the order they left -- and the ack
/// of the last one opened the subscription while the first was still on its
/// way (an enrolment whose `subscribe` came home before `disclose:0:2`).
/// A disclosure leaves on the ack of the one before, like every other step;
/// the ack of the last one opens the subscriptions.
#[test]
fn a_disclosure_leaves_on_the_ack_of_the_one_before() {
    if !shipped() {
        return;
    }
    let steps = |out: Vec<Value>| out.iter().map(step_of).collect::<Vec<String>>();
    assert_eq!(
        steps(accepted("entries:core")),
        vec!["disclose:0:3"],
        "the identity classes open the first disclosure alone"
    );
    assert_eq!(steps(accepted("disclose:0:3")), vec!["disclose:1:3"]);
    assert_eq!(steps(accepted("disclose:1:3")), vec!["disclose:2:3"]);
    assert_eq!(
        steps(accepted("disclose:2:3")),
        vec!["subscribe", "subscribe_brain"],
        "the ack of the last disclosure opens the subscriptions"
    );
}
