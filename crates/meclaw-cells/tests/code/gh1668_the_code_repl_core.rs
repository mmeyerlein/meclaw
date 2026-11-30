//! GH #1668 (w3 replkern, orders 1 to 3): the REPL core as a closed block in the
//! test cell, before takt 2 sets it into `./policy`.
//!
//! `tests/fixtures/repl_probe/repl_block.py` is the block (one top-level
//! name, standard library and pydantic_monty only); `repl_cell.py` plays the
//! inserter: caps from `params.repl`, the clock from the message. Each answer
//! is one of three forms: done (value, output), waits (calls with name, args
//! and id), failed (kind, line, text). No time is a verdict here (rule 11):
//! the clock is a value the test hands in.
//!
//! Every test needs the package and starts with `scripts/pydeps.py check`.

use meclaw_cells::code::CodeCellFactory;
use meclaw_colony::{CellFactory, SpawnedCellKind};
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

struct Repl {
    sender: mpsc::Sender<meclaw_core::Message>,
    orx: mpsc::Receiver<CellEmission>,
    /// The content of the last answer (the harness pid rides there).
    last: Value,
    _dir: Option<TempDir>,
    _cell_dir: TempDir,
}

impl Repl {
    /// Spawn the fixture cell with the block and the inserter inlined, through
    /// the production factory; `repl` becomes `params.repl`.
    fn spawn(repl: Value) -> Repl {
        let dir = TempDir::new().expect("tempdir");
        let mut r = Repl::spawn_at(repl, dir.path());
        r._dir = Some(dir);
        r
    }

    /// Spawn the fixture cell writing its dumps to `dir` (two cells may share
    /// one directory: the second is a new child of the same session files).
    fn spawn_at(mut repl: Value, dir: &std::path::Path) -> Repl {
        the_set_is_laid();
        repl["dump_dir"] = json!(dir.to_str().unwrap());
        let mut cfg: Value = meclaw_core::serde_json::from_str(
            &std::fs::read_to_string(fixture("config.json")).unwrap(),
        )
        .unwrap();
        let script = format!(
            "{}\n{}",
            std::fs::read_to_string(fixture("repl_block.py")).unwrap(),
            std::fs::read_to_string(fixture("repl_cell.py")).unwrap()
        );
        let params = cfg["params"].as_object_mut().expect("params");
        params.insert("script_inline".into(), Value::String(script));
        params.insert("repl".into(), repl);
        params.insert(
            "external_timeout_ms".into(),
            json!(meclaw_testing::deadline::product_wait_ms()),
        );
        let mut params = Value::Object(params.clone());
        params["sandbox"]["filesystem"]["write"] = json!([dir.to_str().unwrap()]);
        let (otx, orx) = mpsc::channel(8);
        let cell_dir = TempDir::new().expect("tempdir");
        let (itx, _irx) = mpsc::channel(8);
        let spawned = Arc::new(CodeCellFactory)
            .spawn_cell(
                Path::new("/repl"),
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
            .expect("the repl cell spawns");
        let sender = match spawned {
            SpawnedCellKind::Active { sender, .. } => sender,
            SpawnedCellKind::Dormant { .. } => unreachable!("code spawns Active"),
        };
        Repl {
            sender,
            orx,
            last: Value::Null,
            _dir: None,
            _cell_dir: cell_dir,
        }
    }

    /// One op, its raw emission content (no verdict on the exit code).
    async fn ask_raw(&mut self, mut body: Value) -> Value {
        body["messages"] = json!([]);
        let op = body["op"].as_str().unwrap_or("?").to_string();
        self.sender
            .send(
                MessageBuilder::new(Path::new("/repl"))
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
        eprintln!("[repl] {op} raw: {}", em.content);
        em.content
    }

    /// Kill the harness child; the next message meets a new child. A dead
    /// resident child costs at most one message its answer, in the cold form
    /// (docs/cell-types.md § code, runner modes; montyprobe Q5): a ping pays.
    async fn kill(&mut self) {
        let pid = self.last["harness_pid"]
            .as_i64()
            .unwrap_or_else(|| panic!("harness_pid in {}", self.last)) as i32;
        kill_pid(pid).await;
        let paid = self.ask_raw(json!({"op": "ping"})).await;
        let paid_in_cold_form = paid["header"]["error_code"] == "script_failed";
        let answered_by_a_new_child =
            paid["header"]["exit_code"] == 0 && paid["harness_pid"] != json!(pid);
        assert!(paid_in_cold_form || answered_by_a_new_child, "{paid}");
    }

    /// The worker pid each live session holds, and how often the block rebuilt.
    async fn workers(&mut self) -> Value {
        self.ask(json!({"op": "workers"})).await
    }

    /// One op, the block's result.
    async fn ask(&mut self, mut body: Value) -> Value {
        body["messages"] = json!([]);
        let op = body["op"].as_str().unwrap_or("?").to_string();
        self.sender
            .send(
                MessageBuilder::new(Path::new("/repl"))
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
        eprintln!("[repl] {op}: {}", em.content["result"]);
        self.last = em.content.clone();
        em.content["result"].clone()
    }

    async fn feed(&mut self, session: &str, source: &str) -> Value {
        self.ask(json!({"op": "feed", "session": session, "source": source}))
            .await
    }

    async fn resume(&mut self, session: &str, call_id: &Value, value: Value) -> Value {
        self.ask(json!({"op": "resume", "session": session, "call_id": call_id, "value": value}))
            .await
    }
}

/// A pid is alive while it exists and is no zombie (`kill(pid, 0)` succeeds
/// on a zombie; montyprobe's first run hung on that).
fn pid_alive(pid: i32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => stat
            .rsplit_once(") ")
            .is_some_and(|(_, rest)| !rest.starts_with('Z')),
        Err(_) => false,
    }
}

/// Kill a process of this test (a harness child or one of its workers) and
/// wait until it is gone.
async fn kill_pid(pid: i32) {
    // SAFETY: the pid is the test's own harness child or its worker, read from
    // the cell's answer.
    unsafe { libc::kill(pid, libc::SIGKILL) };
    meclaw_testing::wait::until(
        "the killed process is gone",
        || async move { !pid_alive(pid) },
    )
    .await;
}

/// The open call of a wait with this name.
fn call<'a>(wait: &'a Value, name: &str, args: Value) -> &'a Value {
    assert_eq!(wait["state"], "waits", "{wait}");
    wait["calls"]
        .as_array()
        .expect("calls")
        .iter()
        .find(|c| c["name"] == name && c["args"] == args)
        .unwrap_or_else(|| panic!("open call {name}{args} in {wait}"))
}

/// A name bound by one feed is there for the next feed of the same session,
/// and only there: another conversation session has its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_variable_outlives_its_feed() {
    let mut r = Repl::spawn(json!({}));
    let first = r.feed("s1", "x = 40").await;
    assert_eq!(first["state"], "done", "{first}");
    let second = r.feed("s1", "x + 2").await;
    assert_eq!(
        second,
        json!({"state": "done", "feed": 2, "value": 42, "output": ""})
    );
    let other = r.feed("s2", "x").await;
    assert_eq!(other["state"], "failed", "{other}");
    assert_eq!(other["kind"], "NameError", "{other}");
    assert_eq!(other["line"], 1, "{other}");
}

/// A feed stops at its first call out with name, args and id, and goes on
/// with the host's answer: a value, or an exception the script can catch.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_feed_waits_at_its_first_call_and_goes_on_with_the_result() {
    let mut r = Repl::spawn(json!({}));
    let wait = r
        .feed("s1", "print('a')\ny = fetch(3) + 1\nprint('b')\ny")
        .await;
    let c = call(&wait, "fetch", json!([3])).clone();
    assert_eq!(wait["calls"].as_array().unwrap().len(), 1, "{wait}");
    let done = r.resume("s1", &c["call_id"], json!(30)).await;
    assert_eq!(
        done,
        json!({"state": "done", "feed": 1, "value": 31, "output": "a\nb\n"})
    );

    let wait = r
        .feed(
            "s1",
            "try:\n    fetch(1)\nexcept ValueError as e:\n    r = str(e)\nr",
        )
        .await;
    let c = call(&wait, "fetch", json!([1])).clone();
    let done = r
        .ask(
            json!({"op": "resume", "session": "s1", "call_id": c["call_id"],
            "error": {"type": "ValueError", "message": "nope"}}),
        )
        .await;
    assert_eq!(
        done["value"], "nope",
        "the script catches the host's exception: {done}"
    );
}

/// Two gathered calls are open at once; the host answers them by their ids
/// in any order, and each answer reaches its own call.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_open_calls_are_answered_by_their_ids() {
    let mut r = Repl::spawn(json!({"async_names": ["fetch"]}));
    let wait = r
        .feed(
            "s1",
            "import asyncio\na, b = await asyncio.gather(fetch(1), fetch(2))\na - b",
        )
        .await;
    assert_eq!(wait["calls"].as_array().unwrap().len(), 2, "{wait}");
    let one = call(&wait, "fetch", json!([1]))["call_id"].clone();
    let two = call(&wait, "fetch", json!([2]))["call_id"].clone();
    assert_ne!(one, two, "{wait}");
    let rest = r.resume("s1", &two, json!(3)).await;
    assert_eq!(rest["calls"].as_array().unwrap().len(), 1, "{rest}");
    assert_eq!(call(&rest, "fetch", json!([1]))["call_id"], one, "{rest}");
    let done = r.resume("s1", &one, json!(10)).await;
    assert_eq!(
        done["value"], 7,
        "a = 10 from call one, b = 3 from call two: {done}"
    );
}

/// The memory cap of a session fails the feed that breaks it, as a cap the
/// script cannot catch; the session stays with what it held before.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_script_over_its_memory_fails_and_the_session_stays() {
    let mut r = Repl::spawn(json!({"caps": {"max_memory": 10 * 1024 * 1024}}));
    r.feed("s1", "kept = 5").await;
    let over = r
        .feed(
            "s1",
            "try:\n    big = [0] * (50 * 1024 * 1024)\nexcept MemoryError:\n    big = 'caught'",
        )
        .await;
    assert_eq!(over["state"], "failed", "{over}");
    assert_eq!(over["kind"], "memory_cap", "{over}");
    assert_eq!(over["line"], 2, "{over}");
    let after = r.feed("s1", "kept + 1").await;
    assert_eq!(after["value"], 6, "the session stays: {after}");
}

/// Every clock of the script reads the host's value; without one the clock
/// call fails in the script, the worker's clock never answers.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_clock_is_the_hosts() {
    let mut r = Repl::spawn(json!({}));
    let src = "import time\ntime.time()";
    let a = r
        .ask(json!({"op": "feed", "session": "s1", "source": src, "now": 1234.5}))
        .await;
    assert_eq!(a["value"], 1234.5, "{a}");
    let b = r
        .ask(json!({"op": "feed", "session": "s1", "source": "import datetime\ndatetime.datetime.now().year", "now": 0.0}))
        .await;
    assert_eq!(b["value"], 1970, "{b}");
    let none = r.feed("s1", src).await;
    assert_eq!(none["state"], "failed", "{none}");
    assert_eq!(none["kind"], "RuntimeError", "{none}");
    assert_eq!(none["text"], "no host clock", "{none}");
}

/// A feed that meets a held wait of its session waits behind it in the
/// queue, naming the feed it waits for and that feed's calls; when the held
/// feed ends, the queued one runs and rides along under "then".
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_second_feed_waits_for_the_first() {
    let mut r = Repl::spawn(json!({}));
    let wait = r.feed("s1", "a = fetch(1)").await;
    let queued = r.feed("s1", "a * 2").await;
    assert_eq!(queued["state"], "waits", "{queued}");
    assert_eq!(queued["feed"], 2, "{queued}");
    assert_eq!(queued["behind"], wait["feed"], "{queued}");
    let c = call(&queued, "fetch", json!([1]))["call_id"].clone();
    let done = r.resume("s1", &c, json!(21)).await;
    assert_eq!(done["state"], "done", "{done}");
    assert_eq!(done["feed"], 1, "{done}");
    assert_eq!(
        done["then"],
        json!([{"state": "done", "feed": 2, "value": 42, "output": ""}]),
        "the queued feed ran after the first: {done}"
    );
}

/// A child killed while its session waits (with a feed queued behind) is
/// replaced; the new child loads the dump at first access, takes the answer
/// to the held call and runs the queue.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_killed_child_goes_on_from_its_dump() {
    let mut r = Repl::spawn(json!({}));
    r.feed("s1", "x = 40").await;
    let wait = r.feed("s1", "y = fetch(2)").await;
    let c = call(&wait, "fetch", json!([2]))["call_id"].clone();
    r.feed("s1", "x + y").await;
    let before = r.last["harness_pid"].clone();
    r.kill().await;
    let done = r.resume("s1", &c, json!(2)).await;
    assert_ne!(r.last["harness_pid"], before, "a new child answers");
    assert_eq!(done["state"], "done", "{done}");
    assert_eq!(
        done["then"][0]["value"], 42,
        "the queue outlived the kill: {done}"
    );
}

/// A dump written by another runtime version is not loaded: the block
/// rebuilds the session by replaying its recorded feeds with the recorded
/// answers and clock readings, so no call reaches the host again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_dump_of_another_version_is_rebuilt_without_calling_a_tool() {
    let dir = TempDir::new().expect("tempdir");
    let mut old = Repl::spawn_at(json!({"version": "old"}), dir.path());
    let wait = old.feed("s1", "x = fetch(3) + 1").await;
    let c = call(&wait, "fetch", json!([3]))["call_id"].clone();
    old.resume("s1", &c, json!(30)).await;
    old.ask(json!({"op": "feed", "session": "s1", "source": "import time\nt = time.time()", "now": 5.0}))
        .await;
    old.feed("s1", "import random\nr = random.random()").await;
    let r = old.feed("s1", "r").await["value"].clone();
    assert!(r.is_f64(), "a draw of the old version: {r}");
    let wait = old.feed("s1", "y = fetch(4)").await;
    let c = call(&wait, "fetch", json!([4]))["call_id"].clone();

    let mut new = Repl::spawn_at(json!({"version": "new"}), dir.path());
    let done = new.resume("s1", &c, json!(2)).await;
    assert_eq!(
        done["state"], "done",
        "no recorded call is asked again: {done}"
    );
    let all = new
        .ask(json!({"op": "feed", "session": "s1", "source": "[x, t, y, r]", "now": 99.0}))
        .await;
    // The rebuild draws from the session's own seed (its file), so a draw
    // replays to the value the old version drew (review I2: it drew from the
    // worker's entropy, 0.0311 then 0.6963).
    assert_eq!(all["value"], json!([31, 5.0, 2, r]), "{all}");
    assert_eq!(new.workers().await["rebuilt"], 1, "the session was rebuilt");
}

/// A wait the host left unanswered past stale_secs (host clock) is ended by
/// the next feed with a TimeoutError in the script, before that feed runs;
/// a feed within the time queues instead.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stale_wait_ends_with_an_exception_in_the_script() {
    let mut r = Repl::spawn(json!({"caps": {"stale_secs": 60}}));
    let src = "try:\n    v = fetch(1)\nexcept TimeoutError as e:\n    v = str(e)";
    let wait = r
        .ask(json!({"op": "feed", "session": "s1", "source": src, "now": 0.0}))
        .await;
    assert_eq!(wait["state"], "waits", "{wait}");
    let queued = r
        .ask(json!({"op": "feed", "session": "s1", "source": "v", "now": 30.0}))
        .await;
    assert_eq!(
        queued["behind"], 1,
        "within the time the feed queues: {queued}"
    );
    let next = r
        .ask(json!({"op": "feed", "session": "s1", "source": "v + '!'", "now": 100.0}))
        .await;
    assert_eq!(next["value"], "stale wait!", "{next}");
    assert_eq!(next["then"][0]["feed"], 1, "{next}");
    assert_eq!(
        next["then"][0]["state"], "done",
        "the script caught it: {next}"
    );
    assert_eq!(next["then"][1]["value"], "stale wait", "{next}");
}

/// A worker killed under a waiting feed fails that feed only: the other
/// session's feed goes on, and the session stands on the dump of its last
/// end (what the lost feed bound is gone).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_crashed_worker_fails_one_feed_only() {
    let mut r = Repl::spawn(json!({}));
    r.feed("s1", "a = 1").await;
    let w1 = r.feed("s1", "b = fetch(1)").await;
    let w2 = r.feed("s2", "z = fetch(2)").await;
    let held = r.workers().await;
    let pid = held["held"]["s1"]
        .as_i64()
        .unwrap_or_else(|| panic!("worker of s1 in {held}")) as i32;
    kill_pid(pid).await;
    let c1 = call(&w1, "fetch", json!([1]))["call_id"].clone();
    let crashed = r.resume("s1", &c1, json!(5)).await;
    assert_eq!(crashed["state"], "failed", "{crashed}");
    assert_eq!(crashed["kind"], "worker_crashed", "{crashed}");
    let c2 = call(&w2, "fetch", json!([2]))["call_id"].clone();
    let other = r.resume("s2", &c2, json!(3)).await;
    assert_eq!(other["state"], "done", "the other session goes on: {other}");
    let after = r.feed("s1", "a + 1").await;
    assert_eq!(after["value"], 2, "{after}");
    let lost = r.feed("s1", "b").await;
    assert_eq!(lost["kind"], "NameError", "{lost}");
}

/// A worker belongs to a running or waiting feed only; a resting session is
/// its dump. With one worker, a second waiting session sends the first to
/// rest, and both still go on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_resting_session_holds_no_worker() {
    let mut r = Repl::spawn(json!({"caps": {"workers": 1}}));
    r.feed("s1", "x = 1").await;
    assert_eq!(
        r.workers().await["held"],
        json!({}),
        "resting after its end"
    );
    let w1 = r.feed("s1", "y = fetch(1)").await;
    let held = r.workers().await;
    assert!(
        held["held"]["s1"].is_i64(),
        "a waiting feed holds one: {held}"
    );
    let w2 = r.feed("s2", "z = fetch(2)").await;
    let held = r.workers().await;
    let names: Vec<&String> = held["held"].as_object().expect("held").keys().collect();
    assert_eq!(names, vec!["s2"], "one worker is the cap: {held}");
    let c1 = call(&w1, "fetch", json!([1]))["call_id"].clone();
    assert_eq!(r.resume("s1", &c1, json!(4)).await["state"], "done");
    let c2 = call(&w2, "fetch", json!([2]))["call_id"].clone();
    assert_eq!(r.resume("s2", &c2, json!(5)).await["state"], "done");
    assert_eq!(r.feed("s1", "x + y").await["value"], 5);
    assert_eq!(r.workers().await["held"], json!({}), "{}", r.last);
}

/// The row of a name in a table, if the table has one.
fn row<'a>(table: &'a Value, name: &str) -> Option<&'a Value> {
    table["names"]
        .as_array()
        .unwrap_or_else(|| panic!("names in {table}"))
        .iter()
        .find(|r| r["name"] == name)
}

/// After a feed the block knows the session's names (kind, size, a one-line
/// preview, a function's signature) and what changed against the table
/// before.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_table_names_what_a_feed_bound_and_changed() {
    let mut r = Repl::spawn(json!({}));
    r.feed(
        "s1",
        "x = 1\nrows = [1, 2]\ndef f(a, b=2):\n    return a + b",
    )
    .await;
    let t = r.ask(json!({"op": "names", "session": "s1"})).await;
    assert_eq!(
        row(&t, "x"),
        Some(&json!({"name": "x", "kind": "int", "size": 1, "preview": "1"})),
        "{t}"
    );
    let rows = row(&t, "rows").unwrap_or_else(|| panic!("rows in {t}"));
    assert_eq!(
        (&rows["size"], &rows["preview"]),
        (&json!(6), &json!("[1, 2]")),
        "{t}"
    );
    let f = row(&t, "f").unwrap_or_else(|| panic!("f in {t}"));
    assert_eq!(
        (&f["kind"], &f["signature"]),
        (&json!("function"), &json!("f(a, b=2)")),
        "{t}"
    );
    assert_eq!(
        t["changes"],
        json!({"bound": ["f", "rows", "x"], "changed": [], "released": []}),
        "{t}"
    );
    r.feed("s1", "x = 5\ny = 'w'").await;
    let t = r.ask(json!({"op": "names", "session": "s1"})).await;
    assert_eq!(
        t["changes"],
        json!({"bound": ["y"], "changed": ["x"], "released": []}),
        "{t}"
    );
    assert_eq!(
        row(&t, "x").map(|x| &x["preview"]),
        Some(&json!("5")),
        "{t}"
    );
}

/// Monty has no del: a name the script sets to None is released, it leaves
/// the table and the change names it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_name_set_to_none_is_released() {
    let mut r = Repl::spawn(json!({}));
    r.feed("s1", "x = 1\ny = 2").await;
    r.feed("s1", "x = None").await;
    let t = r.ask(json!({"op": "names", "session": "s1"})).await;
    assert_eq!(row(&t, "x"), None, "{t}");
    assert!(row(&t, "y").is_some(), "{t}");
    assert_eq!(
        t["changes"],
        json!({"bound": [], "changed": [], "released": ["x"]}),
        "{t}"
    );
}

/// A name the script does not bind is the host's to answer: a host function
/// sends its calls out, a value binds, any other name is undefined in the
/// script.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unknown_name_is_asked_of_the_host() {
    let mut r = Repl::spawn(json!({"names": {"fetch": {"call": true}, "limit": {"value": 5}}}));
    let wait = r.feed("s1", "fetch(limit)").await;
    let c = call(&wait, "fetch", json!([5]))["call_id"].clone();
    assert_eq!(r.resume("s1", &c, json!(7)).await["value"], 7);
    let no = r.feed("s1", "x = 1\nnothere(1)").await;
    assert_eq!(no["state"], "failed", "{no}");
    assert_eq!(no["kind"], "NameError", "{no}");
    assert_eq!(no["line"], 2, "{no}");
    assert_eq!(no["text"], "name 'nothere' is not defined", "{no}");
    let v = r
        .feed(
            "s1",
            "try:\n    v = other\nexcept NameError as e:\n    v = str(e)\n[limit + 1, v]",
        )
        .await;
    assert_eq!(v["value"], json!([6, "name 'other' is not defined"]), "{v}");
}

/// The ops of one stream: a queue behind a wait, the host clock, two
/// gathered calls answered out of order. The block's own call ids make the
/// stream fixed in advance.
fn stream() -> Vec<Value> {
    vec![
        json!({"op": "feed", "session": "s1", "source": "x = 40"}),
        json!({"op": "feed", "session": "s1", "source": "def f(a, b=2):\n    return a + b\nimport time\nt = time.time()\ny = fetch(x)", "now": 7.0}),
        json!({"op": "feed", "session": "s1", "source": "x + y"}),
        json!({"op": "resume", "session": "s1", "call_id": "2.1", "value": 2}),
        json!({"op": "feed", "session": "s2", "source": "import asyncio\na, b = await asyncio.gather(pull(1), pull(2))\na - b"}),
        json!({"op": "resume", "session": "s2", "call_id": "1.2", "value": 3}),
        json!({"op": "resume", "session": "s2", "call_id": "1.1", "value": 10}),
        json!({"op": "feed", "session": "s1", "source": "[x, y, t]"}),
    ]
}

/// The same stream gives the same answers and the same name tables whether
/// the child lives through it or is killed before every op (review I1: a
/// function defined in a held feed lost its signature over a kill).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_same_stream_with_a_kill_gives_the_same_answers() {
    let mut straight = Repl::spawn(json!({"async_names": ["pull"]}));
    let mut a = Vec::new();
    let mut tables = Vec::new();
    for op in stream() {
        let session = op["session"].clone();
        a.push(straight.ask(op).await);
        tables.push(
            straight
                .ask(json!({"op": "names", "session": session}))
                .await,
        );
    }
    assert_eq!(a[6]["value"], 7, "{}", a[6]);
    assert_eq!(a[7]["value"], json!([40, 2, 7.0]), "{}", a[7]);
    let f = tables[3]["names"]
        .as_array()
        .expect("names")
        .iter()
        .find(|row| row["name"] == "f")
        .unwrap_or_else(|| panic!("f in {}", tables[3]))
        .clone();
    assert_eq!(f["signature"], "f(a, b=2)", "{}", tables[3]);

    let mut killed = Repl::spawn(json!({"async_names": ["pull"]}));
    killed.ask(json!({"op": "ping"})).await;
    for (i, op) in stream().into_iter().enumerate() {
        killed.kill().await;
        let session = op["session"].clone();
        let b = killed.ask(op).await;
        assert_eq!(b, a[i], "op {i} after a kill");
        let table = killed.ask(json!({"op": "names", "session": session})).await;
        assert_eq!(table, tables[i], "the table after op {i} and a kill");
    }
}
