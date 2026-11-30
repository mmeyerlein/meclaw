//! GH #1665 (wave w3, strand merkmal2; R-34-3) -- the package line names
//! the provider of its catalogue row.
//!
//! WHY this file exists: what a decider is, the catalogue row of the target
//! says (provider `decisions`), never a name and never a list (review I1 of
//! the strand rang). The curator learns the row over the `package` lane; until
//! now the line carried the window keys only, so a reader had to believe what
//! an asker claimed about its target. The line carries `provider` now, also
//! when `model` is still empty (a decider as shipped). It changes nothing on
//! the wire to the provider.
//!
//! Free of a paid call by construction: no message here is a turn.

use meclaw_cells::llm::params::LlmParams;
use meclaw_cells::llm::{LlmCell, PACKAGE_LINE_KEYS, PACKAGE_ROUTE};
use meclaw_colony::DbConn;
use meclaw_colony::stateful_cell::StatefulCell;
use meclaw_core::serde_json::{Value, json};
use meclaw_core::{Body, CellEmission, MessageBuilder, OutputSink, Path, Uuid};
use tempfile::TempDir;
use tokio::sync::mpsc;

async fn ask(own: &str, raw: Value) -> Value {
    let params = LlmParams::parse(&raw).expect("the params parse");
    let td = TempDir::new().unwrap();
    let conn = meclaw_colony::persist::open_or_create_cell_db(&td.path().join("cell.db")).unwrap();
    let mut db = DbConn::wrap(conn, None);
    let mut cell = LlmCell::new(params, reqwest::Client::builder().build().unwrap());
    let (tx, mut rx) = mpsc::channel::<CellEmission>(8);
    let sink = OutputSink::new(
        tx,
        Path::new(own),
        Uuid::now_v7(),
        Uuid::now_v7(),
        32,
        meclaw_core::Headers::new(),
        None,
    );
    let msg = MessageBuilder::new(Path::new(own))
        .body(Body::Inline(json!({"system": {}, "params": {}})))
        .build();
    cell.handle(msg, &sink, &mut db).await;
    drop(sink);
    let mut out = Vec::new();
    while let Some(e) = rx.recv().await {
        out.push(e.content);
    }
    assert_eq!(out.len(), 1, "one line: {out:?}");
    let line = out.remove(0);
    assert_eq!(line["header"]["route"], PACKAGE_ROUTE, "{line}");
    line
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_package_line_names_its_provider() {
    meclaw_testing::install_repo_package_schema(meclaw_cells::llm::package_schema::install_from);
    assert!(PACKAGE_LINE_KEYS.contains(&"provider"));
    // A decider under a name that says nothing about it ...
    let judge = ask(
        "/g/talky/screen_verdict",
        json!({"provider": "decisions", "model": "vendor/decider-a", "api_key": "k",
               "base_url": "http://127.0.0.1:9/v1", "package_line": true}),
    )
    .await;
    assert_eq!(judge["package"]["provider"], "decisions", "{judge}");
    // ... and a cell named `decide` whose row is a chat model.
    let decide = ask(
        "/g/talky/decide",
        json!({"provider": "openai", "model": "vendor/chat-b", "api_key": "k",
               "base_url": "http://127.0.0.1:9/v1", "package_line": true}),
    )
    .await;
    assert_eq!(decide["package"]["provider"], "openai", "{decide}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_line_without_a_model_still_names_its_provider() {
    meclaw_testing::install_repo_package_schema(meclaw_cells::llm::package_schema::install_from);
    // A decider as shipped (templates/talky/decide): no model yet.
    let line = ask(
        "/g/talky/decide",
        json!({"provider": "decisions", "model": "", "api_key": "",
               "base_url": "", "package_line": true}),
    )
    .await;
    assert_eq!(line["package"]["model"], "", "{line}");
    assert_eq!(line["package"]["provider"], "decisions", "{line}");
}
