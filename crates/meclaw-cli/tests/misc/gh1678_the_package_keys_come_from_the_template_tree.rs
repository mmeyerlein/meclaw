//! GH #1678 (R-W3-4, K ruling B): the key lists of the model package are read
//! at start from the colony's template tree, so a new package field is a line
//! in `llm-registry/package-schema.json` and needs no new build.
//!
//! Pin (b): a start whose `--templates` tree carries a changed schema file
//! takes the new key -- the lists the llm cell reads afterwards are the file's,
//! not the ones the crate was built with.

use meclaw_cli::{Cli, run};
use meclaw_core::serde_json::{self, Value, json};
use std::path::{Path, PathBuf};

fn write(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn repo(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

fn validate_cli(root: &Path, templates: &Path) -> Cli {
    Cli {
        root: root.into(),
        log: None,
        log_level: "warn".into(),
        log_filter: None,
        log_stderr: meclaw_cli::LogSink::Auto,
        log_file: meclaw_cli::LogSink::Auto,
        env: None,
        templates: Some(templates.into()),
        rescan_templates: false,
        api: None,
        daemon: false,
        validate: true,
        validate_strict: false,
        env_report: false,
        apply: None,
        blobs: None,
        tokio_console: false,
        tokio_console_port: 6669,
        sandbox_probe: false,
        vault: None,
        vault_add: None,
        vault_status: false,
        vault_revoke: None,
        vault_key_source: "auto".to_string(),
        vault_key_file: None,
        stdio_format: meclaw_cli::StdioFormat::Text,
        command: None,
    }
}

/// Pin (b): `length_continuations` is a param of the llm cell but no package
/// key in the shipped file; a template tree whose file names it makes it one
/// at start, with no line of Rust and no build in between.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_new_package_key_is_taken_from_the_file_in_the_template_tree() {
    let td = tempfile::TempDir::new().unwrap();
    let root = td.path().join("root");
    let lib = td.path().join("lib");
    write(
        &root.join("main/config.json"),
        r#"{"cell":{"type":"hive"},"params":{"graph":{"edges":[]}}}"#,
    );
    write(
        &root.join("main/brain/config.json"),
        r#"{"cell":{"type":"llm"},"params":{"provider":"openai","model":"m","api_key":"k"},"contract":{"version":"0.1.0","settings":{},"consumes":{}}}"#,
    );
    let shipped =
        std::fs::read_to_string(repo("templates/llm-registry/package-schema.json")).unwrap();
    let mut schema: Value = serde_json::from_str(&shipped).unwrap();
    schema["model_package_keys"]
        .as_array_mut()
        .unwrap()
        .push(json!("length_continuations"));
    write(
        &lib.join("llm-registry/package-schema.json"),
        &serde_json::to_string_pretty(&schema).unwrap(),
    );

    let keys = &meclaw_cells::llm::params::MODEL_PACKAGE_KEYS;
    assert!(
        !keys.contains(&"length_continuations"),
        "the shipped lists do not name the key"
    );
    run(validate_cli(&root, &lib)).await.unwrap();
    assert!(
        keys.contains(&"length_continuations"),
        "the start took the key from the template tree's file: {:?}",
        keys.to_vec()
    );
    assert!(keys.contains(&"model"), "and kept the file's other keys");
}
