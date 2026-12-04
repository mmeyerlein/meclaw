//! GH #1714 (w4 einantwort, OR-W45-P-2) -- one answer per turn beside a
//! waited call.
//!
//! A model that writes a sentence beside a tool call whose result the round
//! waits for gets that sentence sent out as an interim answer (GH #378); the
//! answer after the result is the second message of the turn. The dispatcher
//! knob `interim` knows on (shipped) and off (GH #539: no channel, the
//! sentence never leaves). The fast way's bridge hangs on the round's stamp
//! `context.interim` "1" (GH #1260).
//!
//! The contract this file pins:
//!
//! 1. a third value `stamped`: beside a waited call a sentence leaves only
//!    when the round carries the bridge's stamp; without it, it is dropped --
//!    not to the channel, not into the window of the next round. Text beside
//!    calls nobody waits for stays the final answer, as today.
//! 2. a dropped sentence leaves a mark with turn and length, never the text.
//! 3. delegated rounds (telephone) behave as today.
//! 4. shipped, the dispatcher is byte-identical: the value is a knob only a
//!    set turns.
//!
//! No provider is called: the only thing that runs here is the shipped
//! `params.script_inline`.

use std::io::Write;
use std::process::{Command, Stdio};

use meclaw_core::serde_json::{self, Value, json};

const DISPATCHER: &str = "../../templates/dispatcher/config.json";

const SENTENCE: &str = "I am checking the official fares now.";

fn script() -> String {
    let raw = std::fs::read_to_string(DISPATCHER).expect("dispatcher config");
    let v: Value = serde_json::from_str(&raw).expect("config json");
    v["params"]["script_inline"]
        .as_str()
        .expect("script_inline")
        .to_string()
}

/// What the cell printed: stdout as it came (the bytes a message array is
/// read from) and stderr (where the cell says what it did not send).
struct Run {
    stdout: String,
    stderr: String,
}

impl Run {
    fn out(&self) -> Vec<Value> {
        serde_json::from_str(&self.stdout)
            .unwrap_or_else(|e| panic!("output is not a message array ({e}): {}", self.stdout))
    }
}

/// The shipped script over a real stdin document; the program travels on
/// stdin (GH #279), as in the GH #539 file.
fn run(doc: Value) -> Run {
    let stdin_doc = meclaw_testing::code_stdin(&doc).to_string();
    let src = format!(
        concat!(
            "import sys, io\n",
            "_script = {}\n",
            "sys.stdin = io.StringIO({})\n",
            "exec(compile(_script, 'cell', 'exec'), globals())\n"
        ),
        serde_json::to_string(&script()).unwrap(),
        serde_json::to_string(&stdin_doc).unwrap(),
    );
    let mut child = Command::new("python3")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("python3");
    let mut sink = child.stdin.take().expect("stdin");
    sink.write_all(src.as_bytes()).expect("write program");
    drop(sink);
    let out = child.wait_with_output().expect("wait");
    assert!(
        out.status.success(),
        "dispatcher exited non-zero: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Run {
        stdout: String::from_utf8_lossy(&out.stdout).trim().to_string(),
        stderr: String::from_utf8_lossy(&out.stderr).to_string(),
    }
}

fn call_turn(name: &str) -> Value {
    json!({"origin": "assistant", "type": "tool_call", "id": "c1",
           "text": json!({"name": name, "arguments": "{}"}).to_string()})
}

fn said() -> Value {
    json!({"origin": "assistant", "type": "text", "text": SENTENCE})
}

/// A model answer as the edge from the splitter delivers it: `ctx` is laid
/// over the round's context (the stamp, a delegation), `params` is the
/// cell's own configuration -- the surface a `ref` marker configures.
fn doc(finish: &str, params: Value, ctx: Value, messages: Vec<Value>) -> Value {
    let mut context = json!({"session_id": "s1", "turn_id": "t1", "iter": "0"});
    if let (Some(c), Some(extra)) = (context.as_object_mut(), ctx.as_object()) {
        for (k, v) in extra {
            c.insert(k.clone(), v.clone());
        }
    }
    json!({
        "header": {"context": context, "hop": {"finish_reason": finish}},
        "params": params,
        "messages": messages
    })
}

fn waited(params: Value, ctx: Value) -> Run {
    run(doc(
        "tool_calls",
        params,
        ctx,
        vec![call_turn("web_search"), said()],
    ))
}

fn route_of(msg: &Value) -> &str {
    msg["header"]["route"].as_str().unwrap_or_default()
}

fn answers(out: &[Value]) -> Vec<&Value> {
    out.iter().filter(|m| route_of(m) == "answer").collect()
}

const STAMP: fn() -> Value = || json!({"interim": "1"});
const NO_STAMP: fn() -> Value = || json!({});
const STAMPED_KNOB: fn() -> Value = || json!({"interim": "stamped"});

#[test]
fn text_beside_a_waited_call_is_dropped_unless_the_round_is_stamped() {
    // Without the stamp: the sentence does not leave, the round is untouched.
    let out = waited(STAMPED_KNOB(), NO_STAMP()).out();
    assert!(
        answers(&out).is_empty(),
        "knob stamped, no stamp: the sentence beside a waited call must not leave: {out:?}"
    );
    assert_eq!(out.len(), 2, "calls and the call itself: {out:?}");
    assert_eq!(route_of(&out[0]), "calls", "PLAIN order is unchanged");
    assert_eq!(route_of(&out[1]), "tool");

    // With the stamp: the bridge leaves, marked interim.
    let out = waited(STAMPED_KNOB(), STAMP()).out();
    let a = answers(&out);
    assert_eq!(
        a.len(),
        1,
        "knob stamped, stamped round: the bridge leaves: {out:?}"
    );
    assert_eq!(a[0]["header"]["interim"].as_str(), Some("1"), "{out:?}");
}

#[test]
fn a_stamped_round_still_bridges() {
    // Under `stamped` the bridge of the fast way leaves in both shapes it
    // takes: beside its required call, and alone (finish stop, GH #1260).
    let out = waited(STAMPED_KNOB(), STAMP()).out();
    assert_eq!(answers(&out).len(), 1, "beside the call: {out:?}");
    let out = run(doc("stop", STAMPED_KNOB(), STAMP(), vec![said()])).out();
    assert_eq!(out.len(), 1, "alone: {out:?}");
    assert_eq!(route_of(&out[0]), "answer");
    assert_eq!(out[0]["header"]["interim"].as_str(), Some("1"), "{out:?}");

    // Today's fact, kept: with the knob OFF (cogny, simple-agent) the stamped
    // bridge does not leave either -- in neither shape (GH #539, #1260 M-2).
    let off = || json!({"interim": ""});
    let out = waited(off(), STAMP()).out();
    assert!(answers(&out).is_empty(), "off, beside the call: {out:?}");
    let r = run(doc("stop", off(), STAMP(), vec![said()]));
    assert!(r.out().is_empty(), "off, alone: {}", r.stdout);
    assert!(
        r.stderr
            .contains("marked interim on a cell without a channel"),
        "off, alone, said on stderr: {}",
        r.stderr
    );
}

#[test]
fn text_beside_calls_nobody_waits_for_stays_the_answer() {
    // GH #378 under every value of the knob: every call async and none a
    // handoff -- nothing is waited for and the sentence IS the turn's answer.
    for knob in ["1", "", "stamped"] {
        let r = run(doc(
            "tool_calls",
            json!({"interim": knob, "async_tools": ["remember"]}),
            NO_STAMP(),
            vec![call_turn("remember"), said()],
        ));
        let out = r.out();
        let a = answers(&out);
        assert_eq!(
            a.len(),
            1,
            "knob {knob:?}: the sentence still leaves: {out:?}"
        );
        assert!(
            a[0]["header"].get("interim").is_none(),
            "knob {knob:?}: as the FINAL answer it is: {out:?}"
        );
        assert!(
            !r.stderr.contains("interim_dropped"),
            "knob {knob:?}: nothing was dropped: {}",
            r.stderr
        );
    }
}

#[test]
fn a_dropped_sentence_leaves_a_mark_and_no_window_row() {
    let r = waited(STAMPED_KNOB(), NO_STAMP());
    let out = r.out();
    // No window row: the answer lane is the only way a sentence beside a
    // bundle enters the collector's round (the fan-in drops the text of the
    // `calls` lane on the ground that the answer lane wrote it, GH #539).
    assert!(answers(&out).is_empty(), "no answer, so no row: {out:?}");
    // The mark: one stderr line with the turn and the length, never the text.
    let len = SENTENCE.chars().count();
    let mark: Vec<&str> = r
        .stderr
        .lines()
        .filter(|l| l.contains("interim_dropped"))
        .collect();
    assert_eq!(mark.len(), 1, "exactly one mark: {}", r.stderr);
    assert!(
        mark[0].contains("turn t1"),
        "the mark names the turn: {}",
        mark[0]
    );
    assert!(
        mark[0].contains(&format!("length {len}")),
        "the mark names the length: {}",
        mark[0]
    );
    assert!(
        !r.stderr.contains(SENTENCE) && !r.stdout.contains("interim_dropped"),
        "the mark never carries the text, and the text never the mark: {}",
        r.stderr
    );
}

#[test]
fn a_delegated_round_behaves_as_before() {
    // Today's fact: the dispatcher reads no delegation key at all -- a round
    // of a duplex delegation (`context.delegation_id`, `engine`) is
    // dispatched byte for byte like any other, the interim sentence included.
    let delegated = || json!({"delegation_id": "d1", "engine": "duplex"});
    let today = waited(json!({}), NO_STAMP());
    let r = waited(json!({}), delegated());
    assert_eq!(
        r.stdout, today.stdout,
        "shipped knob: as an undelegated round"
    );
    assert_eq!(answers(&r.out()).len(), 1, "the interim still leaves");
    // And it stays so under the new value: a delegated round is not dropped
    // for lacking the bridge's stamp -- it behaves as the shipped talky does.
    let r = waited(STAMPED_KNOB(), delegated());
    assert_eq!(r.stdout, today.stdout, "knob stamped: as today");
    assert!(!r.stderr.contains("interim_dropped"), "{}", r.stderr);
}

/// The shipped bytes of every shape this strand touches, knob absent: taken
/// from dispatcher@1.6.5 at e35ef4d566, before `stamped` existed.
const SHIPPED_WAITED: &str = r#"[{"header": {"route": "calls", "call_count": "1", "async_calls": "", "handoff_calls": ""}, "messages": [{"id": "c1", "origin": "assistant", "text": "{\"arguments\":\"{}\",\"name\":\"web_search\"}", "type": "tool_call"}, {"origin": "assistant", "text": "I am checking the official fares now.", "type": "text"}]}, {"header": {"route": "answer", "finish_reason": "tool_calls", "interim": "1"}, "messages": [{"origin": "assistant", "text": "I am checking the official fares now.", "type": "text"}]}, {"header": {"route": "tool", "tool_name": "web_search", "tool_call_id": "c1"}, "messages": [{"origin": "assistant", "type": "tool_call", "id": "c1", "text": "{}"}]}]"#;
const SHIPPED_ASYNC_ONLY: &str = r#"[{"header": {"route": "calls", "call_count": "1", "async_calls": "c1", "handoff_calls": ""}, "messages": [{"id": "c1", "origin": "assistant", "text": "{\"arguments\":\"{}\",\"name\":\"remember\"}", "type": "tool_call"}, {"origin": "assistant", "text": "I am checking the official fares now.", "type": "text"}]}, {"header": {"route": "answer", "finish_reason": "tool_calls"}, "messages": [{"origin": "assistant", "text": "I am checking the official fares now.", "type": "text"}]}, {"header": {"route": "tool", "tool_name": "remember", "tool_call_id": "c1", "async": "1", "consult_id": "c1", "consult_eta": ""}, "messages": [{"origin": "assistant", "type": "tool_call", "id": "c1", "text": "{}"}]}]"#;
const SHIPPED_FINAL: &str = r#"[{"header": {"route": "answer", "finish_reason": "stop"}, "messages": [{"origin": "assistant", "text": "I am checking the official fares now.", "type": "text"}]}]"#;
const SHIPPED_STAMPED_STOP: &str = r#"[{"header": {"route": "answer", "finish_reason": "stop", "interim": "1"}, "messages": [{"origin": "assistant", "text": "I am checking the official fares now.", "type": "text"}]}]"#;

#[test]
fn shipped_the_dispatcher_is_byte_identical() {
    // The knob ships "1" and only a set turns it: the template, the talky
    // ref (no override) and the two cells without a channel (off) as before.
    let read = |rel: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(format!("../../{rel}")).unwrap()).unwrap()
    };
    let tpl = read("templates/dispatcher/config.json");
    assert_eq!(
        tpl["params"]["interim"].as_str(),
        Some("1"),
        "shipped value"
    );
    let talky = read("templates/talky/dispatcher/config.json");
    assert!(
        talky.get("override_params").is_none(),
        "talky keeps the default: {talky}"
    );
    for rel in [
        "templates/cogny/dispatcher/config.json",
        "templates/simple-agent/dispatcher/config.json",
    ] {
        let v = read(rel);
        assert_eq!(
            v["override_params"][""]["interim"].as_str(),
            Some(""),
            "{rel}: off stays off"
        );
    }

    // The bytes, knob absent.
    let r = waited(json!({}), NO_STAMP());
    assert_eq!(r.stdout, SHIPPED_WAITED, "beside a waited call");
    let r = run(doc(
        "tool_calls",
        json!({"async_tools": ["remember"]}),
        NO_STAMP(),
        vec![call_turn("remember"), said()],
    ));
    assert_eq!(r.stdout, SHIPPED_ASYNC_ONLY, "beside an async-only call");
    let r = run(doc("stop", json!({}), NO_STAMP(), vec![said()]));
    assert_eq!(r.stdout, SHIPPED_FINAL, "a final answer");
    let r = run(doc("stop", json!({}), STAMP(), vec![said()]));
    assert_eq!(r.stdout, SHIPPED_STAMPED_STOP, "a stamped bridge alone");
    assert!(!r.stderr.contains("interim_dropped"), "{}", r.stderr);
}
