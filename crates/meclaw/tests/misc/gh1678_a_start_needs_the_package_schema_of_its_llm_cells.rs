//! GH #1678 (R-W3-4, K ruling B): a start reads the schema file of the model
//! package from its template tree (`llm-registry/package-schema.json` under
//! `--templates`), and there is no silent fallback.
//!
//! Pin (c): a colony with an llm cell and no file in its tree does not start
//! (`llm_package_schema_missing`), neither `--validate` nor the daemon; a
//! broken file stops any start (`llm_package_schema_invalid`, naming the
//! file). Pin (d): a colony without an llm cell starts without the file.

use std::path::Path;
use std::process::{Command, Stdio};

fn write(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

const HIVE: &str = r#"{"cell":{"type":"hive"},"params":{"graph":{"edges":[]}}}"#;
const LLM: &str = r#"{"cell":{"type":"llm"},"params":{"provider":"openai","model":"m","api_key":"k"},"contract":{"version":"0.1.0","settings":{},"consumes":{}}}"#;
/// A colony without an llm cell: a hive under the root hive.
const NO_LLM: &str = r#"{"cell":{"type":"hive"},"params":{"graph":{"edges":[]}}}"#;

/// A root under `<td>/root` with one cell, and an empty library `<td>/lib`.
fn colony(td: &Path, cell: &str) {
    write(&td.join("root/main/config.json"), HIVE);
    write(&td.join("root/main/one/config.json"), cell);
    std::fs::create_dir_all(td.join("lib")).unwrap();
}

/// `meclaw --root <td>/root --templates <td>/lib <mode>`, to its end.
fn start(td: &Path, mode: &[&str]) -> (bool, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_meclaw"));
    cmd.arg("--root")
        .arg(td.join("root"))
        .arg("--templates")
        .arg(td.join("lib"))
        .args(mode)
        .arg("--log-stderr")
        .arg("off")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let child = cmd.spawn().expect("spawn meclaw");
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    let out = match rx.recv_timeout(meclaw_testing::deadline::BOOT_HANG) {
        Ok(out) => out.expect("meclaw ran"),
        Err(_) => {
            // A start that does not refuse runs on: stop it (its own PID), then fail.
            let _ = Command::new("kill").arg(pid.to_string()).status();
            panic!("the start did not end within the hang mark");
        }
    };
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// Pin (c): no file and an llm cell -- `--validate` refuses with the code.
#[test]
fn validate_refuses_an_llm_cell_without_the_schema_file() {
    let td = tempfile::TempDir::new().unwrap();
    colony(td.path(), LLM);
    let (ok, stderr) = start(td.path(), &["--validate"]);
    assert!(!ok, "{stderr}");
    assert!(stderr.contains("llm_package_schema_missing"), "{stderr}");
    assert!(stderr.contains("package-schema.json"), "{stderr}");
}

/// Pin (c): the same colony as a daemon does not boot either.
#[test]
fn the_daemon_does_not_boot_an_llm_cell_without_the_schema_file() {
    let td = tempfile::TempDir::new().unwrap();
    colony(td.path(), LLM);
    let (ok, stderr) = start(td.path(), &["--daemon"]);
    assert!(!ok, "{stderr}");
    assert!(stderr.contains("llm_package_schema_missing"), "{stderr}");
}

/// Pin (c): a broken file is a start error naming the file, llm cell or not.
#[test]
fn a_broken_schema_file_stops_the_start_and_names_itself() {
    for cell in [LLM, NO_LLM] {
        let td = tempfile::TempDir::new().unwrap();
        colony(td.path(), cell);
        write(&td.path().join("lib/llm-registry/package-schema.json"), "{");
        let (ok, stderr) = start(td.path(), &["--validate"]);
        assert!(!ok, "{stderr}");
        assert!(stderr.contains("llm_package_schema_invalid"), "{stderr}");
        assert!(
            stderr.contains("llm-registry/package-schema.json"),
            "{stderr}"
        );
    }
}

/// Pin (d): a colony without an llm cell starts without the file.
#[test]
fn a_colony_without_an_llm_cell_starts_without_the_schema_file() {
    let td = tempfile::TempDir::new().unwrap();
    colony(td.path(), NO_LLM);
    let (ok, stderr) = start(td.path(), &["--validate"]);
    assert!(ok, "{stderr}");
}
