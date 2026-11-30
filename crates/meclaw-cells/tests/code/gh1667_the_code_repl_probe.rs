//! GH #1667 (w3 montyprobe): the means before anything is built on it.
//!
//! A resident `code` test cell (`tests/fixtures/repl_probe/`) runs
//! pydantic-monty under the sandbox the curator's window builder gets in
//! takt 2: no network, Landlock, writes only under the repl directory. Each
//! test answers one of the eleven questions of the probe; the report of the
//! strand carries the answer with its number. Time is a verdict nowhere
//! (rule 11): question 9 prints its numbers and asserts only that the dump
//! round-trips; the turn limit of question 8 is SUT configuration.
//!
//! Every test needs the package and starts with `scripts/pydeps.py check`:
//! a machine without the set fails with the sentence that names the script,
//! never a skip.

use meclaw_cells::code::CodeCellFactory;
use meclaw_colony::{CellFactory, CellFactoryRegistry, SpawnedCellKind, plan_bootstrap};
use meclaw_core::serde_json::{Value, json};
use meclaw_core::{Body, CellEmission, MessageBuilder, Path};
use meclaw_testing::EmissionsExt;
use std::sync::Arc;
use tempfile::TempDir;
use tokio::sync::mpsc;

fn fixture(rel: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/repl_probe")
        .join(rel)
}

/// The fixture's config.json with the probe script inlined.
fn probe_config() -> Value {
    let mut cfg: Value = meclaw_core::serde_json::from_str(
        &std::fs::read_to_string(fixture("config.json")).unwrap(),
    )
    .unwrap();
    cfg["params"]["script_inline"] =
        Value::String(std::fs::read_to_string(fixture("probe.py")).unwrap());
    cfg
}

/// The set must be laid; otherwise the last line of the check names the script.
fn the_set_is_laid() {
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/pydeps.py");
    let out = std::process::Command::new("python3")
        .arg("-I")
        .arg(&script)
        .arg("check")
        .output()
        .expect("python3 runs");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let last = stdout.lines().last().unwrap_or("").to_string();
    assert!(out.status.success(), "{last}");
}

struct Probe {
    sender: mpsc::Sender<meclaw_core::Message>,
    orx: mpsc::Receiver<CellEmission>,
    dir: TempDir,
    _cell_dir: TempDir,
}

impl Probe {
    /// Spawn the fixture cell through the production factory; its sandbox
    /// writes only the probe's own directory.
    fn spawn() -> Probe {
        the_set_is_laid();
        let dir = TempDir::new().expect("tempdir");
        let mut params = probe_config()["params"].clone();
        params["sandbox"]["filesystem"]["write"] = json!([dir.path().to_str().unwrap()]);
        params["external_timeout_ms"] = json!(meclaw_testing::deadline::product_wait_ms());
        let (otx, orx) = mpsc::channel(8);
        let cell_dir = TempDir::new().expect("tempdir");
        let (itx, _irx) = mpsc::channel(8);
        let spawned = Arc::new(CodeCellFactory)
            .spawn_cell(
                Path::new("/repl_probe"),
                params,
                otx,
                cell_dir.path().to_path_buf(),
                meclaw_colony::ContractView::default(),
                itx,
                None,
                0,
                None,
                None,
                1000,
            )
            .expect("the probe cell spawns");
        let sender = match spawned {
            SpawnedCellKind::Active { sender, .. } => sender,
            SpawnedCellKind::Dormant { .. } => unreachable!("code spawns Active"),
        };
        Probe {
            sender,
            orx,
            dir,
            _cell_dir: cell_dir,
        }
    }

    /// One op, its raw emission content (no verdict on the exit code).
    async fn ask_raw(&mut self, mut body: Value) -> Value {
        body["messages"] = json!([]);
        body["dir"] = json!(self.dir.path().to_str().unwrap());
        let op = body["op"].as_str().unwrap_or("?").to_string();
        self.sender
            .send(
                MessageBuilder::new(Path::new("/repl_probe"))
                    .body(Body::Inline(body))
                    .reply_to(Path::new("/sink"))
                    .build(),
            )
            .await
            .expect("the cell takes the message");
        let em =
            meclaw_testing::deadline::hang(&format!("op {op} answers"), self.orx.recv_answer())
                .await
                .expect("the cell is alive");
        eprintln!("[repl_probe] {op}: {}", em.content);
        em.content
    }

    /// One op, one answer; the answer is the script's JSON object.
    async fn ask(&mut self, mut body: Value) -> Value {
        body["messages"] = json!([]);
        body["dir"] = json!(self.dir.path().to_str().unwrap());
        let op = body["op"].as_str().unwrap_or("?").to_string();
        self.sender
            .send(
                MessageBuilder::new(Path::new("/repl_probe"))
                    .body(Body::Inline(body))
                    .reply_to(Path::new("/sink"))
                    .build(),
            )
            .await
            .expect("the cell takes the message");
        let em =
            meclaw_testing::deadline::hang(&format!("op {op} answers"), self.orx.recv_answer())
                .await
                .expect("the cell is alive");
        assert_eq!(
            em.content["header"]["exit_code"], 0,
            "op {op}: {}",
            em.content
        );
        eprintln!("[repl_probe] {op}: {}", em.content);
        em.content
    }
}

/// A pid is alive while it exists and is no zombie: the cell reaps its
/// killed child only when it next touches it, and `kill(pid, 0)` succeeds on a
/// zombie (first run of the probe: HANG on a killed, unreaped child).
fn pid_alive(pid: i32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => stat
            .rsplit_once(") ")
            .is_some_and(|(_, rest)| !rest.starts_with('Z')),
        Err(_) => false,
    }
}

/// Kill the harness child and wait until its pid is gone.
async fn kill_child(pid: i32) {
    // SAFETY: the pid is the probe's own harness child, read from its answer.
    unsafe { libc::kill(pid, libc::SIGKILL) };
    meclaw_testing::wait::until("the killed harness child is gone", || async move {
        !pid_alive(pid)
    })
    .await;
}

fn pid_of(v: &Value, key: &str) -> i32 {
    v[key].as_i64().unwrap_or_else(|| panic!("{key} in {v}")) as i32
}

/// Q1: the pool starts under the cell's sandbox, and the sandbox holds
/// (no network, no write beside the repl directory, a write inside it).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn q01_the_pool_starts_under_the_cells_sandbox() {
    assert!(
        meclaw_cells::sandbox::landlock_abi().is_some(),
        "the probe needs Landlock on this host"
    );
    let mut p = Probe::spawn();
    let boot = p.ask(json!({"op": "boot"})).await;
    assert_eq!(boot["value"], 2, "a feed runs in the worker: {boot}");
    assert_eq!(boot["monty"], "1.7.0", "{boot}");
    assert!(
        boot["worker_pid"].is_i64(),
        "a worker process serves the session: {boot}"
    );
    assert_ne!(
        boot["net"], "connected",
        "no network under the sandbox: {boot}"
    );
    assert_eq!(
        boot["write_inside"], "written",
        "the repl directory is writable: {boot}"
    );
    assert_eq!(
        boot["write_outside"], "PermissionError",
        "Landlock refuses a write beside it: {boot}"
    );
}

/// Q2: a session keeps its variables over two feeds.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn q02_a_session_keeps_its_variables_over_two_feeds() {
    let mut p = Probe::spawn();
    p.ask(json!({"op": "boot"})).await;
    p.ask(json!({"op": "run", "code": "x = 40"})).await;
    let second = p.ask(json!({"op": "run", "code": "x + 2"})).await;
    assert_eq!(second["value"], 42, "{second}");
}

/// Q3: a feed stops at the call of an unknown function and goes on with the
/// result the host gives.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn q03_a_feed_stops_at_an_unknown_call_and_goes_on_with_its_result() {
    let mut p = Probe::spawn();
    p.ask(json!({"op": "boot"})).await;
    let snap = p
        .ask(json!({"op": "start", "code": "y = history_read(3) + 1\ny"}))
        .await;
    assert_eq!(snap["kind"], "call", "{snap}");
    assert_eq!(snap["name"], "history_read", "{snap}");
    assert_eq!(snap["args"], json!([3]), "{snap}");
    let done = p.ask(json!({"op": "resume", "value": 30})).await;
    assert_eq!(done["kind"], "complete", "{done}");
    assert_eq!(done["output"], 31, "{done}");
}

/// Q4: the name of a provided function read without a call reaches the host
/// as a name lookup.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn q04_a_provided_name_reaches_the_host_as_a_lookup() {
    let mut p = Probe::spawn();
    p.ask(json!({"op": "boot"})).await;
    let snap = p
        .ask(json!({"op": "start", "code": "limit = recall_budget\nlimit * 2"}))
        .await;
    assert_eq!(snap["kind"], "name_lookup", "{snap}");
    assert_eq!(snap["name"], "recall_budget", "{snap}");
    let done = p.ask(json!({"op": "resume", "value": 21})).await;
    assert_eq!(done["output"], 42, "{done}");
}

/// Q5: a dump in the middle of a feed and one between two feeds both carry
/// over a restart of the child.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn q05_a_dump_mid_feed_and_between_feeds_carries_over_a_restart() {
    let mut p = Probe::spawn();
    let boot = p.ask(json!({"op": "boot"})).await;
    p.ask(json!({"op": "run", "code": "kept = [1, 2]"})).await;
    let idle = p.ask(json!({"op": "dump", "file": "idle.bin"})).await;
    assert_eq!(idle["mid_feed"], false, "{idle}");
    p.ask(json!({"op": "start", "code": "b = fetch(kept[1])\nkept + [b]"}))
        .await;
    let mid = p.ask(json!({"op": "dump", "file": "mid.bin"})).await;
    assert_eq!(mid["mid_feed"], true, "{mid}");
    eprintln!(
        "[repl_probe] q05 dump bytes idle={} mid={}",
        idle["bytes"], mid["bytes"]
    );

    kill_child(pid_of(&boot, "harness_pid")).await;
    // docs/cell-types.md § code (runner modes): a resident child that dies
    // costs at most one message its answer, in the cold form; whether the
    // first message after the kill pays depends on when the cell notices the
    // death (both seen on build01), so either form is the contract.
    let paid = p.ask_raw(json!({"op": "workers"})).await;
    let paid_in_cold_form = paid["header"]["error_code"] == "script_failed";
    let answered_by_a_new_child =
        paid["header"]["exit_code"] == 0 && paid["harness_pid"] != boot["harness_pid"];
    assert!(paid_in_cold_form || answered_by_a_new_child, "{paid}");

    let loaded = p
        .ask(json!({"op": "load", "file": "mid.bin", "mid_feed": true}))
        .await;
    assert_ne!(
        loaded["harness_pid"], boot["harness_pid"],
        "a new child answers: {loaded}"
    );
    assert_eq!(
        loaded["kind"], "call",
        "the held call is announced again: {loaded}"
    );
    assert_eq!(loaded["name"], "fetch", "{loaded}");
    assert_eq!(loaded["args"], json!([2]), "{loaded}");
    let done = p.ask(json!({"op": "resume", "value": 3})).await;
    assert_eq!(done["output"], json!([1, 2, 3]), "{done}");

    p.ask(json!({"op": "load", "name": "idle", "file": "idle.bin"}))
        .await;
    let again = p
        .ask(json!({"op": "run", "name": "idle", "code": "kept + [9]"}))
        .await;
    assert_eq!(again["value"], json!([1, 2, 9]), "{again}");
}

/// Q6: when the child is killed, its worker processes end on their own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn q06_the_workers_end_when_the_child_is_killed() {
    let mut p = Probe::spawn();
    let boot = p.ask(json!({"op": "boot"})).await;
    let w = p.ask(json!({"op": "workers"})).await;
    let workers: Vec<i32> = w["workers"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|v| v.as_i64().unwrap() as i32)
        .collect();
    assert!(
        workers.contains(&pid_of(&boot, "worker_pid")),
        "the session's worker is a child of the harness: {w}"
    );
    kill_child(pid_of(&boot, "harness_pid")).await;
    for pid in workers {
        meclaw_testing::wait::until(
            &format!("worker {pid} ends after its parent was killed"),
            || async move { !pid_alive(pid) },
        )
        .await;
    }
}

/// Q7: a top-level feed gives the table of names (name, kind, size).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn q07_a_top_level_feed_gives_the_table_of_names() {
    let mut p = Probe::spawn();
    p.ask(json!({"op": "boot"})).await;
    p.ask(json!({"op": "run",
        "code": "def f(a):\n    return a\nrows = [1, 2, 3]\nclass K:\n    pass\nword = 'hello'"}))
        .await;
    let names = p.ask(json!({"op": "names"})).await;
    let table = names["value"].as_array().expect("a table");
    let row = |n: &str| {
        table
            .iter()
            .find(|r| r[0] == n)
            .unwrap_or_else(|| panic!("{n} in {names}"))
            .clone()
    };
    assert_eq!(row("f")[1], "function", "{names}");
    assert_eq!(row("rows")[1], "list", "{names}");
    assert_eq!(row("K")[1], "type", "{names}");
    assert_eq!(row("word"), json!(["word", "str", 7]), "{names}");
}

/// Q8: the caps hold (memory, compute per piece, number of suspensions);
/// the script itself sees nothing, the host gets the error, the session
/// stays usable.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn q08_the_caps_hold_and_the_host_gets_the_error() {
    let mut p = Probe::spawn();
    p.ask(json!({"op": "boot"})).await;

    p.ask(json!({"op": "open", "name": "mem", "limits": {"max_memory": 10 * 1024 * 1024}}))
        .await;
    let mem = p
        .ask(json!({"op": "run", "name": "mem",
            "code": "try:\n    x = [0] * (50 * 1024 * 1024)\n    r = 'no cap'\nexcept MemoryError:\n    r = 'caught'\nr"}))
        .await;
    assert_eq!(mem["error"], "MontyRuntimeError", "{mem}");
    assert!(
        mem["message"].as_str().unwrap().contains("MemoryError"),
        "{mem}"
    );
    let after = p
        .ask(json!({"op": "run", "name": "mem", "code": "1 + 1"}))
        .await;
    assert_eq!(after["value"], 2, "the session survives the cap: {after}");

    p.ask(json!({"op": "open", "name": "turn", "limits": {"max_turn_duration_secs": 0.2}}))
        .await;
    let turn = p
        .ask(json!({"op": "run", "name": "turn",
            "code": "try:\n    i = 0\n    while True:\n        i += 1\nexcept TimeoutError:\n    r = 'caught'\nr"}))
        .await;
    assert_eq!(turn["error"], "MontyRuntimeError", "{turn}");
    assert!(
        turn["message"].as_str().unwrap().contains("TimeoutError"),
        "{turn}"
    );

    p.ask(json!({"op": "open", "name": "susp", "limits": {"max_suspensions": 3}}))
        .await;
    let mut snap = p
        .ask(json!({"op": "start", "name": "susp",
            "code": "n = 0\nfor i in range(10):\n    f(i)\n    n += 1\nn"}))
        .await;
    let mut resumes = 0;
    while snap["kind"] == "call" {
        resumes += 1;
        snap = p
            .ask(json!({"op": "resume", "name": "susp", "value": 0}))
            .await;
    }
    assert_eq!(snap["error"], "MontyRuntimeError", "{snap}");
    assert!(
        snap["message"]
            .as_str()
            .unwrap()
            .contains("suspension limit 3"),
        "{snap}"
    );
    let n = p
        .ask(json!({"op": "run", "name": "susp", "code": "n"}))
        .await;
    eprintln!(
        "[repl_probe] q08 suspensions: {resumes} resumes, n after abort = {}",
        n["value"]
    );
    assert_eq!(
        n["value"], 3,
        "the session keeps what ran before the cap: {n}"
    );
}

/// Q9: dump and load at 1, 16 and 64 MiB. The numbers go to the report;
/// the test only asserts that every dump loads back whole.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn q09_dump_and_load_at_1_16_and_64_mib() {
    let mut p = Probe::spawn();
    p.ask(json!({"op": "boot"})).await;
    let t = p.ask(json!({"op": "timing", "mib": [1, 16, 64]})).await;
    for row in t["rows"].as_array().expect("rows") {
        let mib = row["mib"].as_i64().unwrap();
        assert_eq!(row["len_after_load"], mib * 1024 * 1024, "{row}");
        eprintln!(
            "[repl_probe] q09 {mib} MiB: bytes={} dump_ms={} load_ms={}",
            row["bytes"], row["dump_ms"], row["load_ms"]
        );
    }
}

/// Q10: the clock comes only from the host when the session says so
/// (`os_policy.datetime = call_host`); the default reads the worker's clock.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn q10_the_clock_comes_from_the_host_only_when_set() {
    let mut p = Probe::spawn();
    p.ask(json!({"op": "boot"})).await;
    let default = p
        .ask(json!({"op": "start", "code": "import time\ntime.time()"}))
        .await;
    assert_eq!(
        default["kind"], "complete",
        "the default asks no host: {default}"
    );
    p.ask(json!({"op": "open", "name": "host", "os_policy": {"datetime": "call_host"}}))
        .await;
    let ask = p
        .ask(json!({"op": "start", "name": "host", "code": "import time\ntime.time()"}))
        .await;
    assert_eq!(ask["kind"], "os_call", "{ask}");
    assert_eq!(ask["name"], "time.time", "{ask}");
    let done = p
        .ask(json!({"op": "resume", "name": "host", "value": 1234.5}))
        .await;
    assert_eq!(
        done["output"], 1234.5,
        "the script reads the host's value: {done}"
    );
}

fn write(dir: &std::path::Path, rel: &str, body: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, body).unwrap();
}

fn registry() -> CellFactoryRegistry {
    let mut r = CellFactoryRegistry::new();
    r.insert(
        "code".to_string(),
        Arc::new(CodeCellFactory) as Arc<dyn CellFactory>,
    );
    r
}

/// A colony with the probe cell at /repl; `env` is the colony's .env.
fn tree(cfg: &Value, env: &str) -> TempDir {
    let td = TempDir::new().unwrap();
    write(
        td.path(),
        "main/config.json",
        r#"{"cell":{"type":"hive"},"params":{"graph":{"edges":[]}}}"#,
    );
    write(td.path(), "main/repl/config.json", &cfg.to_string());
    std::fs::write(td.path().join(".env"), env).unwrap();
    td
}

/// Q11: the write entry may carry the soft form with a fallback path, so a
/// colony without the variable boots; the hard form does not.
#[test]
fn q11_the_soft_write_entry_boots_without_the_variable() {
    let cfg = probe_config();
    assert_eq!(
        cfg["params"]["sandbox"]["filesystem"]["write"][0],
        "${MECLAW_REPL_DIR:-/var/tmp/meclaw-repl}",
        "the fixture carries the soft form"
    );
    let td = tree(&cfg, "");
    let plan = plan_bootstrap(td.path(), &registry(), &Default::default())
        .expect("a colony without the variable boots");
    let cell = plan
        .cells
        .iter()
        .find(|c| c.path.as_str() == "/repl")
        .expect("the probe cell is planned");
    assert_eq!(
        cell.params["sandbox"]["filesystem"]["write"][0], "/var/tmp/meclaw-repl",
        "without the variable the fallback path is the write entry"
    );

    let td = tree(&cfg, "MECLAW_REPL_DIR=/srv/repl\n");
    let plan = plan_bootstrap(td.path(), &registry(), &Default::default()).expect("boots");
    let cell = plan
        .cells
        .iter()
        .find(|c| c.path.as_str() == "/repl")
        .unwrap();
    assert_eq!(
        cell.params["sandbox"]["filesystem"]["write"][0],
        "/srv/repl"
    );

    let mut hard = cfg.clone();
    hard["params"]["sandbox"]["filesystem"]["write"] = json!(["${MECLAW_REPL_DIR}"]);
    let errs = plan_bootstrap(tree(&hard, "").path(), &registry(), &Default::default())
        .expect_err("the hard form without the variable fails the boot");
    assert!(format!("{errs:?}").contains("env_var_missing"), "{errs:?}");
}
