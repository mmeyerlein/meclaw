//! GH #1727 -- a dream pass whose embedding backfill makes many store round
//! trips still reaches the store.
//!
//! WHY this file exists: the nightly pass of `./dream-glue` is one trace from
//! the clock strike (a source, a fresh budget) to its books, and every store
//! round trip spends two routing decisions of it. A night with a judge round
//! reached its `closed` bundle with 12 of 63 decisions left; the embedding
//! backfill that leaves in that bundle needs up to nine more store round trips
//! (the queue, the owners, the texts, the send) before `./embed` takes the
//! batch, and the store's answer to the last one died as `ttl_expired`. The
//! queued rows stayed `queued`, night after night.
//!
//! The fix is a door (`docs/meclaw-overview.md` § Edge model, the seam table):
//! the backfill enters the store on a lane of its own, `dbackfill`, and that
//! edge restores the budget. Two locks:
//!
//! - the booted hive (shipped files, a real store, a real `code` embedder, a
//!   loopback provider): the store's answer to `change-expired` reaches
//!   `./dream-glue` with the budget such a night has left, and both queued rows
//!   -- a fact and an episode, the longest backfill there is -- turn `ready`;
//! - the restored budget cannot loop: the door is the only restoring edge into
//!   the store, nothing on the way back restores, and the shipped script walked
//!   from the door to the embed call is a path -- every phase once, none of
//!   them sends `dbackfill` again. The embed call ends the chain; the only way
//!   back to the door is the next night, a new source.
//!
//! Free of a real provider by construction. Guarded like every template-reading
//! test (GH #49).

// harness_fold: #[path = "support/memory_hive_subject.rs"]
#[allow(unused_imports)]
use crate::support; // harness_fold: mod support;

use meclaw_core::serde_json::{self, Value, json};
use meclaw_core::{Body, Message, MessageBuilder, Path};
use meclaw_testing::mock_http::{MockResponse, start_mock_server_capturing};
use support::*;

const GLUE: &str = "/memory-hive/dream-glue";
const RUN: &str = "r-1727";
const NIGHT: &str = "2026-12-03T01:00:00Z";
const LAST_NIGHT: &str = "2026-12-02T01:00:00Z";
const AUDIENCE: &str = r#"["agent:a","member:e"]"#;
const FACT: &str = "f-1727";
const EPISODE: &str = "ep-1727";

/// The budget the answer arrives with: the night of the finding sent its
/// `closed` bundle, the backfill with it, with 12 left, so the answer that
/// triggers that bundle is handed over with one more.
const LATE_TTL: u32 = 13;

/// The budget the strike of [`a_worked_night_reaches_its_closing_bundle_with_budget_to_spare`]
/// is handed in with: the colony budget less the six decisions the night of
/// the finding spent beyond this test's night (the change gate's second read
/// and the judge round). Measured without the dreamer's door: this night spends
/// 45 decisions from the strike to its closing bundle, the finding's 51.
const STRIKE_TTL: u32 = 57;

/// What a segment of the seam table leaves at its end: `message_default_ttl`
/// less the segment cap 47 (`docs/meclaw-overview.md` § Edge model, the seams
/// of `restore_ttl`; `gh929_every_budget_segment_fits_its_reserve`).
const RESERVE: i64 = meclaw_core::MESSAGE_DEFAULT_TTL as i64 - 47;

/// The backfill's phases in the order a store with one queued fact row and one
/// queued episode row walks them: nine store round trips before the embed call.
const BACKFILL: [&str; 9] = [
    "embed-backfill",
    "embed-facts",
    "embed-owners",
    "embed-merge",
    "embed-episodes",
    "embed-ep-owners",
    "embed-merge-ep",
    "embed-emit",
    "embed-send",
];

fn embedding_reply(n: usize) -> MockResponse {
    let v: Vec<f64> = (0..1024)
        .map(|i| if i % 2 == 0 { 0.5 } else { -0.5 })
        .collect();
    let data: Vec<Value> = (0..n)
        .map(|i| json!({"index": i, "embedding": v.clone()}))
        .collect();
    MockResponse::ok_json(
        json!({"data": data, "usage": {"prompt_tokens": 2}})
            .to_string()
            .as_bytes(),
    )
}

fn write_pretty(p: &std::path::Path, v: &Value) {
    std::fs::write(p, serde_json::to_string_pretty(v).expect("json")).expect("write");
}

/// The store's own seed file for `table`: the declared schema, then the rows.
fn seed(store: &std::path::Path, table: &str, rows: &[Value]) {
    let schema = read_json(&store.join("config.json"))["params"]["schema"][table].clone();
    let body: String = std::iter::once(json!({ "schema": schema }))
        .chain(rows.iter().cloned())
        .map(|r| serde_json::to_string(&r).expect("serialise") + "\n")
        .collect();
    std::fs::write(store.join(format!("seed/{table}.jsonl")), body).expect("seed");
}

/// The hive of [`build`] with one queued fact row and one queued episode
/// row, the embedder on the loopback provider. The hive is unsealed for the
/// test (no `ports` key, `docs/config.md` § `params.contract`): the
/// answer is handed to `./dream-glue` the way the store hands it, with the
/// budget a long night leaves -- no edge of the hive is touched.
fn a_late_night(td: &tempfile::TempDir, endpoint: &str) {
    build(
        td,
        &[fact(FACT, "the garden", "the garden", AUDIENCE, LAST_NIGHT)],
    );
    let main = td.path().join("main");
    let hive = main.join("memory-hive/config.json");
    let mut cfg = read_json(&hive);
    cfg["params"]
        .as_object_mut()
        .expect("params")
        .remove("ports");
    write_pretty(&hive, &cfg);
    let store = main.join("memory-hive/store");
    seed(
        &store,
        "episodes",
        &[
            json!({"id": EPISODE, "session_id": "s-1727", "turn_id": "s-1727#1",
                 "sender": "user", "speaker": "member:e", "channel": "c-1727",
                 "audience_set": AUDIENCE, "content": "The beans are up.",
                 "happened_at": LAST_NIGHT, "recorded_at": LAST_NIGHT}),
        ],
    );
    seed(
        &store,
        "embeddings",
        &[
            json!({"id": "emb-f", "owner_table": "facts", "owner_id": FACT,
                   "model_id": "", "dim": 0, "binarization_version": "", "blob": "",
                   "status": "queued", "created_at": LAST_NIGHT}),
            json!({"id": "emb-e", "owner_table": "episodes", "owner_id": EPISODE,
                   "model_id": "", "dim": 0, "binarization_version": "", "blob": "",
                   "status": "queued", "created_at": LAST_NIGHT}),
        ],
    );
    let env = td.path().join(".env");
    let vars: String = std::fs::read_to_string(&env)
        .expect("the env file build wrote")
        .lines()
        .map(|l| {
            if l.starts_with("MEMORY_EMBED_ENDPOINT=") {
                format!("MEMORY_EMBED_ENDPOINT={endpoint}\n")
            } else {
                format!("{l}\n")
            }
        })
        .collect();
    std::fs::write(&env, vars).expect("rewrite the env file");
}

/// The store's answer to the second change gate: nothing expired since the
/// last night, so the night closes without a model and sends its backfill.
fn change_expired_answer(ttl: u32) -> Message {
    MessageBuilder::new(Path::new(GLUE))
        .hop(as_map(&json!({"operation": "select", "rows_affected": 0})))
        .context(as_map(
            &json!({"store_origin": "dream", "mem_phase": "change-expired",
                                "dream_run": RUN, "dream_to": NIGHT,
                                "dream_from": LAST_NIGHT}),
        ))
        .body(Body::Inline(json!({"messages": [
            {"origin": "tool", "type": "tool_result", "id": "d", "text": "[]"}]})))
        .ttl(ttl)
        .build()
}

/// A night that reaches its backfill with 12 decisions left still writes the
/// vectors: both queued rows turn `ready`, and no message of the pass dies on
/// its budget.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_dream_pass_with_backfill_round_trips_reaches_the_store() {
    if !shipped() {
        eprintln!("gh1727: the memory hive is not in this tree, skipped (GH #49)");
        return;
    }
    let (addr, _server, capture) = start_mock_server_capturing(vec![embedding_reply(2)]).await;
    let td = tempfile::TempDir::new().expect("tempdir");
    a_late_night(&td, &format!("http://{addr}/v1/embeddings"));
    let (h, _rx) = boot(&td).await;
    let db = db(&td);

    h.send(change_expired_answer(LATE_TTL)).await;

    let (hr, dbr) = (&h, &db);
    let outcome = meclaw_testing::wait::until_some(
        "the backfill's rows turn ready, or its chain dies on the budget",
        || async move {
            let got = if dbr.exists() {
                rows(
                    dbr,
                    "SELECT owner_table, status FROM embeddings ORDER BY owner_table",
                )
            } else {
                Vec::new()
            };
            if got.len() == 2 && got.iter().all(|r| r[1] == "ready") {
                return Some(Ok(got));
            }
            let died: Vec<String> = hr
                .drain_dead_letters()
                .await
                .iter()
                .filter(|d| d.reason.as_code() == "ttl_expired")
                .map(|d| {
                    format!(
                        "{} -> {} (mem_phase {:?})",
                        d.sender_path.as_str(),
                        d.resolved_target.as_str(),
                        d.message.headers.context.get("mem_phase")
                    )
                })
                .collect();
            (!died.is_empty()).then_some(Err(died))
        },
    )
    .await;
    let ready = match outcome {
        Ok(ready) => ready,
        Err(died) => {
            panic!("the backfill died on its budget before the store wrote the vectors: {died:?}")
        }
    };
    assert_eq!(
        ready,
        vec![
            vec!["episodes".to_string(), "ready".to_string()],
            vec!["facts".to_string(), "ready".to_string()],
        ],
        "both queued rows got their vector"
    );
    assert_eq!(
        capture.lock().await.len(),
        1,
        "one embed call for the night's queue"
    );
    // GH #1727 review M2: not only arrival -- every op of the backfill reaches
    // the store with half the colony budget to spare, so a longer backfill
    // shows here long before it dies.
    let at_store = store_ttls(&h, &BACKFILL).await;
    assert_eq!(
        at_store.len(),
        BACKFILL.len(),
        "every phase of the backfill reached the store: {at_store:?}"
    );
    let short: Vec<&(String, i64)> = at_store.iter().filter(|(_, t)| *t < HALF).collect();
    assert!(
        short.is_empty(),
        "a backfill op reached the store with less than half the budget ({HALF}): {short:?} of {at_store:?}"
    );
    h.shutdown().await;
}

/// Half the colony budget: what a pinned chain keeps to spare at its target.
const HALF: i64 = (meclaw_core::MESSAGE_DEFAULT_TTL / 2) as i64;

/// `(mem_phase, ttl)` of every logged delivery into the store whose phase is
/// one of `phases`, in log order.
async fn store_ttls(h: &meclaw_testing::ColonyHandle, phases: &[&str]) -> Vec<(String, i64)> {
    h.read_log(meclaw_colony::api_dto::MessageLogFilter::default())
        .await
        .iter()
        .filter(|r| r.to_path == "/memory-hive/store")
        .filter_map(|r| {
            let head: Value = serde_json::from_str(&r.headers_json).ok()?;
            let phase = head["context"]["mem_phase"].as_str()?.to_string();
            phases.contains(&phase.as_str()).then_some((phase, r.ttl))
        })
        .collect()
}

// ───────────────────────────────────────────────────── the night's own segment

/// The phases of a night's closing bundle: the run's books, the backfill and
/// the sweeps leave together (`close_run`, `embed_backfill_op`, `sweep_scratch`).
const CLOSED: &str = "closed";

fn dreamer_reply(content: &str) -> MockResponse {
    MockResponse::ok_json(
        json!({"id": "c-1727", "object": "chat.completion", "model": "no-model",
               "choices": [{"index": 0, "finish_reason": "stop",
                            "message": {"role": "assistant", "content": content}}],
               "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2}})
        .to_string()
        .as_bytes(),
    )
}

/// The hive of [`build`] with one fact of the window, unsealed like
/// [`a_late_night`], the dreamer on the loopback provider.
fn a_worked_night(td: &tempfile::TempDir, base_url: &str) {
    build(
        td,
        &[fact(FACT, "the garden", "the garden", AUDIENCE, LAST_NIGHT)],
    );
    let main = td.path().join("main");
    let hive = main.join("memory-hive/config.json");
    let mut cfg = read_json(&hive);
    cfg["params"]
        .as_object_mut()
        .expect("params")
        .remove("ports");
    write_pretty(&hive, &cfg);
    let dreamer = main.join("memory-hive/dreamer/config.json");
    let mut cfg = read_json(&dreamer);
    cfg["params"]["base_url"] = json!(base_url);
    write_pretty(&dreamer, &cfg);
}

/// The clock's strike as the edge `./clock -> ./dream-glue` stamps it.
fn strike(ttl: u32) -> Message {
    MessageBuilder::new(Path::new(GLUE))
        .hop(as_map(&json!({"schedule_name": "nightly-dream"})))
        .context(as_map(
            &json!({"store_origin": "dream", "mem_phase": "window",
                                "dream_run": RUN, "dream_to": NIGHT}),
        ))
        .body(Body::Inline(json!({"messages": [
            {"origin": "assistant", "type": "text", "text": "{}"}]})))
        .ttl(ttl)
        .build()
}

/// GH #1727 review M4: the segment from the strike to the closing bundle
/// spent 51 of 63 decisions in the night of the finding, over the cap 47 of
/// the seam table. The dreamer's call is the door that cuts it: a worked night
/// whose strike comes with the budget of the finding's longer night still
/// reaches its closing bundle with the reserve to spare.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_worked_night_reaches_its_closing_bundle_with_budget_to_spare() {
    if !shipped() {
        eprintln!("gh1727: the memory hive is not in this tree, skipped (GH #49)");
        return;
    }
    let (addr, _server, capture) =
        start_mock_server_capturing(vec![dreamer_reply(r#"{"beliefs": []}"#)]).await;
    let td = tempfile::TempDir::new().expect("tempdir");
    a_worked_night(&td, &format!("http://{addr}/v1"));
    let (h, _rx) = boot(&td).await;

    h.send(strike(STRIKE_TTL)).await;

    let hr = &h;
    let outcome = meclaw_testing::wait::until_some(
        "the night sends its closing bundle, or its chain dies on the budget",
        || async move {
            let closed = store_ttls(hr, &[CLOSED]).await;
            if !closed.is_empty() {
                return Some(Ok(closed));
            }
            let died: Vec<String> = hr
                .drain_dead_letters()
                .await
                .iter()
                .filter(|d| d.reason.as_code() == "ttl_expired")
                .map(|d| {
                    format!(
                        "{} -> {} (mem_phase {:?})",
                        d.sender_path.as_str(),
                        d.resolved_target.as_str(),
                        d.message.headers.context.get("mem_phase")
                    )
                })
                .collect();
            (!died.is_empty()).then_some(Err(died))
        },
    )
    .await;
    let trail = night_trail(&h).await;
    let closed = match outcome {
        Ok(closed) => closed,
        Err(died) => panic!("the night died on its budget: {died:?}\n{trail}"),
    };
    assert_eq!(capture.lock().await.len(), 1, "one dreamer call: {trail}");
    let short: Vec<&(String, i64)> = closed.iter().filter(|(_, t)| *t < RESERVE).collect();
    assert!(
        short.is_empty(),
        "the closing bundle reached the store with less than the seam reserve ({RESERVE}): {closed:?}\n{trail}"
    );
    h.shutdown().await;
}

/// The night's deliveries in log order, `ttl from -> to phase` -- the
/// diagnosis a red run prints.
async fn night_trail(h: &meclaw_testing::ColonyHandle) -> String {
    h.read_log(meclaw_colony::api_dto::MessageLogFilter::default())
        .await
        .iter()
        .filter(|r| r.to_path.starts_with("/memory-hive"))
        .map(|r| {
            let head: Value = serde_json::from_str(&r.headers_json).unwrap_or(Value::Null);
            format!(
                "{:3} {} -> {} {}",
                r.ttl,
                r.from_path,
                r.to_path,
                head["context"]["mem_phase"].as_str().unwrap_or_default()
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// ─────────────────────────────────────────────────────── the restored budget

fn run_glue(doc: Value) -> Vec<Value> {
    let out = meclaw_testing::run_shipped_script(
        &meclaw_testing::shipped_script(DREAM_GLUE),
        &meclaw_testing::code_stdin(&doc).to_string(),
    );
    assert!(
        out.status.success(),
        "dream-glue: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("a message array")
}

fn route(m: &Value) -> &str {
    m["header"]["route"].as_str().unwrap_or_default()
}

/// The store op one emission carries.
fn args(m: &Value) -> Value {
    serde_json::from_str(m["messages"][0]["text"].as_str().expect("args text"))
        .expect("store args are JSON")
}

/// One store answer into the night, the shape `rows_of` reads.
fn answer(phase: &str, op: &str, rows: Value) -> Value {
    json!({
        "header": {"context": {"store_origin": "dream", "mem_phase": phase,
                               "dream_run": RUN, "dream_to": NIGHT,
                               "dream_from": LAST_NIGHT},
                   "hop": {"operation": op, "rows_affected": 1}},
        "messages": [{"origin": "tool", "type": "tool_result", "id": "d",
                      "text": rows.to_string()}]
    })
}

/// What a store holding one queued fact row and one queued episode row
/// answers to an op of the backfill (an insert answers no rows).
fn store_answer(op: &Value) -> Value {
    let queue = json!([
        {"id": "emb-f", "owner_table": "facts", "owner_id": FACT},
        {"id": "emb-e", "owner_table": "episodes", "owner_id": EPISODE}
    ]);
    match (op["operation"].as_str(), op["table"].as_str()) {
        (Some("select"), Some("embeddings")) => queue,
        (Some("select"), Some("facts")) => json!([{"id": FACT, "claim": "note f-1727"}]),
        (Some("select"), Some("episodes")) => {
            json!([{"id": EPISODE, "content": "The beans are up."}])
        }
        (Some("select"), Some("scratch")) => json!([
            {"key": RUN, "kind": "embed-queue", "payload": queue.to_string()},
            {"key": RUN, "kind": "embed-claims",
             "payload": json!({FACT: "note f-1727"}).to_string()},
            {"key": RUN, "kind": "embed-claims-ep",
             "payload": json!({EPISODE: "The beans are up."}).to_string()}
        ]),
        _ => json!([]),
    }
}

/// The door cannot become a loop. In the shipped graph it is the one
/// restoring edge into the store, and neither the store's way back nor the
/// embedder restores or leads back to the night. In the shipped script a night
/// sends `dbackfill` once, and the chain behind it is a path: every phase of
/// the backfill once, in order, none of them sends `dbackfill` again, and the
/// last one leaves for `./embed`.
#[test]
fn the_restored_ttl_cannot_loop() {
    if !shipped() {
        eprintln!("gh1727: the memory hive is not in this tree, skipped (GH #49)");
        return;
    }
    let edges = read_json(&repo("templates/memory-hive/config.json"))["params"]["graph"]["edges"]
        .as_array()
        .cloned()
        .expect("the hive's edges");
    let restoring = |e: &&Value| e["modifier"]["restore_ttl"] == json!(true);
    let field = |e: &Value, k: &str| e[k].as_str().unwrap_or_default().to_string();
    let into_store: Vec<(String, String)> = edges
        .iter()
        .filter(restoring)
        .filter(|e| e["to"] == "./store")
        .map(|e| (field(e, "from"), field(e, "condition")))
        .collect();
    assert_eq!(
        into_store,
        vec![(
            "./dream-glue".to_string(),
            "has(hop.route) && hop.route == 'dbackfill'".to_string()
        )],
        "the backfill's door is the one restoring edge into the store"
    );
    let way_back: Vec<String> = edges
        .iter()
        .filter(|e| e["from"] == "./store" || e["from"] == "./embed")
        .filter(|e| restoring(e) || e["to"] == "./dream-glue" && e["from"] == "./embed")
        .map(|e| e.to_string())
        .collect();
    assert!(
        way_back.is_empty(),
        "the way back from the store or the embedder restores or returns to the night: {way_back:?}"
    );

    let night = run_glue(answer("change-expired", "select", json!([])));
    let doors: Vec<&Value> = night.iter().filter(|m| route(m) == "dbackfill").collect();
    assert_eq!(
        doors.len(),
        1,
        "a night sends its backfill through the door once: {night:?}"
    );
    let mut next = doors[0].clone();
    let mut walked: Vec<String> = Vec::new();
    let end = loop {
        let phase = next["header"]["phase"]
            .as_str()
            .expect("a store op names its phase")
            .to_string();
        assert!(
            !walked.contains(&phase) && walked.len() < BACKFILL.len(),
            "the backfill came back to {phase} after {walked:?}"
        );
        walked.push(phase.clone());
        let op = args(&next);
        let out = run_glue(answer(
            &phase,
            op["operation"].as_str().expect("an op"),
            store_answer(&op),
        ));
        assert_eq!(out.len(), 1, "one step at a time: {phase} -> {out:?}");
        assert_ne!(
            route(&out[0]),
            "dbackfill",
            "the answer to {phase} goes through the door again"
        );
        if route(&out[0]) != "dstore" {
            break out[0].clone();
        }
        next = out[0].clone();
    };
    assert_eq!(walked, BACKFILL, "the backfill is a path, every phase once");
    assert_eq!(route(&end), "embed", "the chain ends at the embedder");
}

/// GH #1727 review M4: the dreamer's door cannot become a loop. In the
/// shipped graph it is the one restoring edge into `./dreamer` that comes from
/// the night, and the dreamer's answer goes back without restoring. In the
/// shipped script the call leaves on `dream` at one place only, in front of the
/// verdict, and nothing behind the verdict reads the scope again or calls the
/// dreamer: a night calls it once, and only the next strike opens the door again.
#[test]
fn the_dreamers_door_cannot_loop() {
    if !shipped() {
        eprintln!("gh1727: the memory hive is not in this tree, skipped (GH #49)");
        return;
    }
    let edges = read_json(&repo("templates/memory-hive/config.json"))["params"]["graph"]["edges"]
        .as_array()
        .cloned()
        .expect("the hive's edges");
    let restoring = |e: &&Value| e["modifier"]["restore_ttl"] == json!(true);
    let field = |e: &Value, k: &str| e[k].as_str().unwrap_or_default().to_string();
    let from_the_night: Vec<(String, String)> = edges
        .iter()
        .filter(restoring)
        .filter(|e| e["to"] == "./dreamer" && e["from"] == "./dream-glue")
        .map(|e| (field(e, "from"), field(e, "condition")))
        .collect();
    assert_eq!(
        from_the_night,
        vec![(
            "./dream-glue".to_string(),
            "has(hop.route) && hop.route == 'dream'".to_string()
        )],
        "the dreamer's door is the night's one restoring edge into it"
    );
    let back: Vec<String> = edges
        .iter()
        .filter(restoring)
        .filter(|e| e["from"] == "./dreamer")
        .map(|e| e.to_string())
        .collect();
    assert!(back.is_empty(), "the dreamer's answer restores: {back:?}");

    let script = meclaw_testing::shipped_script(DREAM_GLUE);
    let (before, after) = script
        .split_once("\nif phase == \"verdict\":")
        .expect("the script reads the dreamer's verdict");
    assert_eq!(
        before.matches("\"route\": \"dream\"").count(),
        1,
        "the night calls the dreamer at one place"
    );
    assert!(
        !after.contains("\"route\": \"dream\""),
        "behind the verdict the night calls the dreamer again"
    );
    // `sup_scope_op()` behind the verdict is the supersession read, not the
    // scope read the dreamer is fed from.
    assert_eq!(
        after.matches("scope_op()").count(),
        after.matches("sup_scope_op()").count(),
        "behind the verdict the night reads the dreamer's scope again"
    );
}
