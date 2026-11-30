//! GH #1665 (wave w3, strand merkmal; R-78-4, R-W3-3) -- a model's catalogue
//! row says whether the model writes its tool calls as code.
//!
//! The new package key `tool_form` (value `code`; absent = the classic form)
//! is a key of the llm cell's package (`MODEL_PACKAGE_KEYS`) and of the package
//! line the cell tells its curator (`PACKAGE_LINE_KEYS`). What is claimed here:
//!
//! 1. The registry's `hand` pushes the key with the model from the row's
//!    `package` json, and the llm cell takes it.
//! 2. The cell's package line carries it to the curator's catalogue.
//! 3. It never reaches the provider: no request body names it.
//! 4. A line without it is classic: the key is there and `null`, and the core
//!    seed sets it on no row (the colony's set does).
//! 5. A push onto a row without it resets it, so no form of the model before
//!    survives a model change.
//!
//! Free of a paid call by construction: the only provider is the in-process
//! mock. **R2b guard (GH #49 form).** A tree without the template skips.

// harness_fold: #[path = "mock_openai.rs"]
#[allow(unused_imports)]
use crate::mock_openai; // harness_fold: mod mock_openai;

use meclaw_cells::llm::params::{LlmParams, MODEL_PACKAGE_KEYS, ToolForm};
use meclaw_cells::llm::{LlmCell, PACKAGE_LINE_KEYS, PACKAGE_ROUTE};
use meclaw_cells::params_overlay::apply_update_over_start;
use meclaw_colony::DbConn;
use meclaw_colony::stateful_cell::StatefulCell;
use meclaw_core::serde_json::{Map, Value, json};
use meclaw_core::{Body, CellEmission, MessageBuilder, OutputSink, Path, Uuid};
use meclaw_testing::code_wire::{run_shipped_script, shipped_script};
use mock_openai::{MockOpenAI, canned_chat_completion};
use tempfile::TempDir;
use tokio::sync::mpsc;

const OWN: &str = "/g/talky/brain";

fn hand() -> Option<String> {
    let cfg = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../templates/llm-registry/hand/config.json");
    cfg.exists()
        .then(|| shipped_script(cfg.to_str().expect("utf-8 path")))
}

fn run(script: &str, envelope: Value, body: Value) -> Vec<Value> {
    let doc = json!({"envelope": envelope, "body": body, "params": {}});
    let out = run_shipped_script(script, &doc.to_string());
    assert!(
        out.status.success(),
        "the script exited non-zero: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    match meclaw_core::serde_json::from_slice(&out.stdout).expect("json out") {
        Value::Array(a) => a,
        other => vec![other],
    }
}

/// The params slot the hand pushes to `OWN` when an override moves it onto
/// `model` -- one row with the form, one without.
fn push_to(hand: &str, model: &str) -> Value {
    let models = json!([
        {"model_id": "test/coder", "status": "active", "wire_dialect": "chat_completions",
         "base_url": "https://llm.example/v1", "cost_in": 4, "cost_out": 8,
         "context_window": 32000, "package": {"tool_form": "code"}},
        {"model_id": "test/classic", "status": "active", "wire_dialect": "chat_completions",
         "base_url": "https://llm.example/v1", "cost_in": 4, "cost_out": 8,
         "context_window": 32000}
    ]);
    let subscribers = json!([
        {"cell_path": OWN, "tier": "", "pinned": 0, "start_model": "test/classic",
         "package_hash": "", "model_id": "test/classic", "rank": "start",
         "reason": "start_value", "since": "t", "protocol": ""}
    ]);
    let cmd = json!({"op": "override_set", "tier": "", "model_id": model, "reason": "",
                     "scope": "target", "match": "/g", "id": "", "cell_path": "",
                     "start_model": "", "pinned": null, "announce": false,
                     "entries": [], "actor": "operator", "call_id": "c1"});
    let results = [
        models,
        json!([]),
        json!([]),
        subscribers,
        json!([]),
        json!([{"cell_path": OWN}]),
    ];
    let messages: Vec<Value> = results
        .iter()
        .map(|r| json!({"origin": "tool", "type": "tool_result", "id": "x", "text": r.to_string()}))
        .collect();
    let out = run(
        hand,
        json!({"header": {"hop": {"route": "rstore", "operation": "bundle"},
                          "context": {"registry_origin": "hand", "lr_phase": "world",
                                      "lr_carry": json!({"cmd": cmd}).to_string()}}}),
        json!({"messages": messages}),
    );
    out.iter()
        .filter(|m| m["header"]["route"] == "update" && m["header"]["subscriber"] == OWN)
        .map(|m| m["params"].clone())
        .find(|p| p["model"] == model)
        .unwrap_or_else(|| panic!("the cell is moved onto {model}: {out:?}"))
}

/// The ack of a `model_upsert` of a chat row with `package`: its reason code
/// when refused.
fn upsert(hand: &str, package: Value) -> Option<String> {
    let cmd = json!({"op": "model_upsert",
                     "model": {"model_id": "test/coder", "wire_dialect": "chat_completions",
                               "package": package}});
    let out = run(
        hand,
        json!({"header": {"hop": {"route": "in_hand"}, "context": {"actor": "operator"}}}),
        json!({"messages": [{"origin": "assistant", "type": "tool_call", "id": "c1",
                             "text": cmd.to_string()}]}),
    );
    out.iter()
        .find(|m| m["header"]["route"] == "ack" && m["header"]["outcome"] == "rejected")
        .map(|m| {
            m["header"]["reason_code"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
}

fn start() -> Value {
    json!({"provider": "openai", "model": "test/classic", "api_key": "k",
           "base_url": "https://llm.example/v1"})
}

fn cell(base_url: &str, extra: Value) -> (LlmCell, DbConn, TempDir) {
    let td = TempDir::new().unwrap();
    let mut raw = json!({"provider": "openai", "model": "start/model", "api_key": "sk-test",
                         "base_url": base_url, "package_line": true});
    for (k, v) in extra.as_object().cloned().unwrap_or_default() {
        raw[k] = v;
    }
    let params = LlmParams::parse(&raw).expect("params must parse");
    let conn = meclaw_colony::persist::open_or_create_cell_db(&td.path().join("cell.db")).unwrap();
    (
        LlmCell::new(params, reqwest::Client::builder().build().unwrap()),
        DbConn::wrap(conn, None),
        td,
    )
}

/// One message with `body`; every emission it produced.
async fn send(cell: &mut LlmCell, db: &mut DbConn, body: Value) -> Vec<Value> {
    let (tx, mut rx) = mpsc::channel::<CellEmission>(8);
    let sink = OutputSink::new(
        tx,
        Path::new(OWN),
        Uuid::now_v7(),
        Uuid::now_v7(),
        32,
        meclaw_core::Headers::new(),
        None,
    );
    let msg = MessageBuilder::new(Path::new(OWN))
        .reply_to(Path::new("/observer"))
        .body(Body::Inline(body))
        .build();
    cell.handle(msg, &sink, db).await;
    drop(sink);
    let mut out = Vec::new();
    while let Some(e) = rx.recv().await {
        out.push(e.content);
    }
    out
}

/// The package of the one line a params-only message got.
fn line_package(out: &[Value]) -> Map<String, Value> {
    assert_eq!(out.len(), 1, "one package line: {out:?}");
    assert_eq!(out[0]["header"]["route"], PACKAGE_ROUTE, "{}", out[0]);
    out[0]["package"]
        .as_object()
        .cloned()
        .expect("package is an object")
}

#[test]
fn a_models_line_says_it_writes_tool_code() {
    meclaw_testing::install_repo_package_schema(meclaw_cells::llm::package_schema::install_from);
    assert!(MODEL_PACKAGE_KEYS.contains(&"tool_form"));
    let Some(hand) = hand() else {
        return;
    };
    let there = push_to(&hand, "test/coder");
    assert_eq!(
        there["tool_form"], "code",
        "the hand pushes the form: {there}"
    );
    let update = there.as_object().cloned().expect("a params object");
    let moved = apply_update_over_start::<LlmParams>(&start(), &Map::new(), &update)
        .unwrap_or_else(|e| panic!("the cell takes the pushed package: {e:?}"));
    assert_eq!(moved.merged.model, "test/coder");
    assert_eq!(moved.merged.tool_form, Some(ToolForm::Code));
    // Only the one value: the catalogue takes `code` and refuses another
    // form, which the cell would refuse by name.
    assert_eq!(upsert(&hand, json!({"tool_form": "code"})), None);
    assert_eq!(
        upsert(&hand, json!({"tool_form": "python"})).as_deref(),
        Some("invalid_model_field")
    );
    let mut bad = start();
    bad["tool_form"] = json!("python");
    let err = LlmParams::parse(&bad).expect_err("an unknown form is refused");
    assert!(err.contains("tool_form"), "{err}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_tool_form_reaches_the_curators_catalog() {
    meclaw_testing::install_repo_package_schema(meclaw_cells::llm::package_schema::install_from);
    assert!(PACKAGE_LINE_KEYS.contains(&"tool_form"));
    let (mut c, mut db, _td) = cell("http://127.0.0.1:9/v1", json!({}));
    let out = send(
        &mut c,
        &mut db,
        json!({"system": {}, "params": {"model": "test/coder", "tool_form": "code"}}),
    )
    .await;
    let package = line_package(&out);
    assert_eq!(package["model"], "test/coder");
    assert_eq!(package["tool_form"], "code", "{package:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_tool_form_never_reaches_the_wire() {
    let mock = MockOpenAI::start(vec![canned_chat_completion("hi back", "stop")]).await;
    let (mut c, mut db, _td) = cell(
        &format!("{}/v1", mock.base_url),
        json!({"tool_form": "code"}),
    );
    let out = send(
        &mut c,
        &mut db,
        json!({"messages": [{"origin": "user", "type": "text", "text": "Hi"}]}),
    )
    .await;
    let reqs = mock.recorded_requests().await;
    assert_eq!(reqs.len(), 1, "the turn reached the model: {out:?}");
    let wire = reqs[0].body.to_string();
    assert!(
        !wire.contains("tool_form"),
        "the form went to the provider: {wire}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_line_without_it_is_classic() {
    meclaw_testing::install_repo_package_schema(meclaw_cells::llm::package_schema::install_from);
    let (mut c, mut db, _td) = cell("http://127.0.0.1:9/v1", json!({}));
    let out = send(&mut c, &mut db, json!({"system": {}, "params": {}})).await;
    let package = line_package(&out);
    assert!(package.contains_key("tool_form"), "{package:?}");
    assert!(package["tool_form"].is_null(), "{package:?}");
    assert_eq!(LlmParams::parse(&start()).unwrap().tool_form, None);
    // The core seed sets the form on no row: the colony's set does.
    let seed = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../templates/llm-registry/store/seed/models.jsonl");
    if !seed.exists() {
        println!("SKIP: templates/llm-registry does not travel");
        return;
    }
    let text = std::fs::read_to_string(&seed).expect("the seed reads");
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let row: Value = meclaw_core::serde_json::from_str(line).expect("a JSON row");
        assert!(
            row["package"].get("tool_form").is_none(),
            "{}: the core seed sets tool_form",
            row["model_id"]
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reset_takes_the_tool_form_back() {
    meclaw_testing::install_repo_package_schema(meclaw_cells::llm::package_schema::install_from);
    // The cell: a reset of the key leaves the line classic again.
    let (mut c, mut db, _td) = cell("http://127.0.0.1:9/v1", json!({}));
    let out = send(
        &mut c,
        &mut db,
        json!({"system": {}, "params": {"tool_form": "code"}}),
    )
    .await;
    assert_eq!(line_package(&out)["tool_form"], "code");
    let out = send(
        &mut c,
        &mut db,
        json!({"system": {}, "params": {"$reset": ["tool_form"]}}),
    )
    .await;
    assert!(line_package(&out)["tool_form"].is_null(), "{out:?}");

    // The registry: a push onto a row without the form resets it.
    let Some(hand) = hand() else {
        return;
    };
    let there = push_to(&hand, "test/coder");
    let moved = apply_update_over_start::<LlmParams>(
        &start(),
        &Map::new(),
        there.as_object().expect("a params object"),
    )
    .unwrap_or_else(|e| panic!("the cell takes the pushed package: {e:?}"));
    let back = push_to(&hand, "test/classic");
    assert!(back.get("tool_form").is_none(), "{back}");
    assert!(
        back["$reset"]
            .as_array()
            .is_some_and(|a| a.iter().any(|k| k == "tool_form")),
        "a row without the form resets it: {back}"
    );
    let returned = apply_update_over_start::<LlmParams>(
        &start(),
        &moved.overlay,
        back.as_object().expect("a params object"),
    )
    .unwrap_or_else(|e| panic!("the cell takes the pushed package: {e:?}"));
    assert_eq!(returned.merged.model, "test/classic");
    assert_eq!(returned.merged.tool_form, None, "no form survives the move");
}
