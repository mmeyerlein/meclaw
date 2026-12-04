//! Wave 5 -- the inline ingress records the MOVEMENT of the conversation
//! (GitHub #298).
//!
//! Per-turn extraction gives the front model one annotation block per turn, and
//! the block says two things at once: what was worth remembering (`facts`) and
//! where the conversation stands (`topic`). The second half is new. It is not a
//! fact -- "we are talking about the sailing trip" is not a claim about the
//! world, it has no subject and no predicate and it would poison the axes if it
//! were minted as one -- so it gets its own table (`topics`, wave 5 task 1) and
//! its own op.
//!
//! Three movements, at most one op each:
//!
//! * `start` opens a row on the turn the block speaks for, with `closed_at`
//!   empty -- that emptiness IS what "open" means in this table;
//! * `end` closes the row this session still holds open under that name. The
//!   model names the topic it ends, so no round trip is needed to find it. A
//!   name that matches nothing updates no row and leaves the topic open, which
//!   is the safe direction: a topic wrongly still open costs a later close, a
//!   topic wrongly closed loses the thread of the conversation;
//! * `continue` -- and an absent, malformed or unknown `topic` -- writes
//!   nothing.
//!
//! And the property that outranks all three: the topic op travels **next to**
//! the fact lane, never instead of it. Coverage (GitHub #52) already had to
//! learn that rule; a block that opens a topic still stages its facts, and a
//! block whose topic is garbage still stages them too.
//!
//! Everything here runs the REAL `params.script_inline` of `extract-glue`
//! against injected replies, so nothing costs anything.

use std::io::Write;
use std::process::{Command, Stdio};

const GLUE_CONFIG: &str = "../../templates/memory-hive/extract-glue/config.json";

/// `${VAR:-default}` becomes the default, a bare `${VAR}` becomes the empty string --
/// the same substitution the colony performs when it instantiates the template.
fn resolve_vars(script: &str) -> String {
    let mut out = String::with_capacity(script.len());
    let mut rest = script;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let tail = &rest[start + 2..];
        let end = tail
            .find('}')
            .expect("unterminated ${...} in script_inline");
        if let Some((_, default)) = tail[..end].split_once(":-") {
            out.push_str(default);
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

fn glue_script() -> String {
    let raw = std::fs::read_to_string(GLUE_CONFIG).expect("extract-glue config");
    let v: serde_json::Value = serde_json::from_str(&raw).expect("config json");
    resolve_vars(
        v["params"]["script_inline"]
            .as_str()
            .expect("script_inline"),
    )
}

/// Run a shipped script over a real stdin document, handing the script to
/// python3 **on stdin** instead of in argv (GH #279: a single argv string is
/// capped at 128 KiB and the shipped scripts have grown to within a few KB of
/// that line, so `python3 -c <whole script>` breaks on size rather than on
/// behaviour). From stdin the script executes exactly as `python3 -c` ran it:
/// same `__main__` globals, same stdout, same exit status.
fn run_script_on_stdin(script: &str, stdin_doc: &[u8]) -> std::process::Output {
    let src = format!(
        concat!(
            "import sys, io\n",
            "_script = {}\n",
            "sys.stdin = io.StringIO({})\n",
            "exec(compile(_script, 'cell', 'exec'), globals())\n"
        ),
        serde_json::to_string(script).unwrap(),
        serde_json::to_string(&String::from_utf8_lossy(stdin_doc).to_string()).unwrap(),
    );
    let mut child = Command::new("python3")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("python3");
    // Dropped, not merely borrowed: python reads until EOF.
    let mut sink = child.stdin.take().expect("stdin");
    sink.write_all(src.as_bytes()).expect("write program");
    drop(sink);
    child.wait_with_output().expect("wait")
}

/// Run the real script with a real stdin document and return the emitted messages.
fn emit(doc: serde_json::Value) -> Vec<serde_json::Value> {
    let out = run_script_on_stdin(&glue_script(), &meclaw_testing::code_stdin_bytes(&doc));
    assert!(
        out.status.success(),
        "extract-glue exited non-zero: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "output is not a message array ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

/// The conversation these blocks are written in. A topic lives in a session --
/// it is the thread of ONE conversation -- so the session is in every context
/// here, exactly as the seam edge promotes it in a real colony.
const SESSION: &str = "s-gh298";

/// The room the blocks are written in.
const CHANNEL: &str = "c-gh298";

/// Who was present: the person whose turn is annotated and the agent that
/// annotated it. Not `["*"]` -- a universal set would let every case here pass
/// against a write path with no gate at all (#244).
const AUDIENCE: &str = r#"["member:user","agent:assistant"]"#;

/// One annotation block as the port edge delivers it: the two keys the
/// `inline-extraction` port prescribes, the session the turn belongs to, and the
/// provenance the gate requires next to them.
fn annotation(payload: &str) -> serde_json::Value {
    let section: serde_json::Value =
        serde_json::from_str(payload).expect("the block under test is json");
    serde_json::json!({
        "header": {
            "context": {"store_origin": "inline", "mem_phase": "inline",
                        "session_id": SESSION,
                        "audience_set": AUDIENCE, "channel": CHANNEL},
            "hop": {"route": "in_remember", "section": "memory"}
        },
        "messages": [],
        "section": "memory",
        "payload": section
    })
}

/// The SAME block in the shape this lane read until GH #607: the fence's own
/// text in the first turn of `messages[]`, no `payload`, no section. It is still
/// delivered while a colony is mid-rebuild, and it still has to work.
fn legacy_annotation(payload: &str) -> serde_json::Value {
    serde_json::json!({
        "header": {
            "context": {"store_origin": "inline", "mem_phase": "inline",
                        "session_id": SESSION,
                        "audience_set": AUDIENCE, "channel": CHANNEL},
            "hop": {}
        },
        "messages": [{"origin": "user", "type": "text", "text": payload}]
    })
}

fn args_of(msg: &serde_json::Value) -> serde_json::Value {
    let text = msg["messages"][0]["text"].as_str().expect("op text");
    serde_json::from_str(text).expect("op args")
}

fn store_ops(msgs: &[serde_json::Value]) -> Vec<serde_json::Value> {
    msgs.iter()
        .filter(|m| m["header"]["route"] == "xstore")
        .map(args_of)
        .collect()
}

/// The one op this block wrote about the movement of the conversation, or
/// `None` if it wrote none.
fn topic_op(msgs: &[serde_json::Value]) -> Option<serde_json::Value> {
    let ops: Vec<serde_json::Value> = store_ops(msgs)
        .into_iter()
        .filter(|a| a["table"] == "topics")
        .collect();
    assert!(
        ops.len() <= 1,
        "at most ONE topic op per annotation, got {ops:?}"
    );
    ops.into_iter().next()
}

/// The payload the lane staged for the dedup phase -- the fact lane's own op.
fn staged(msgs: &[serde_json::Value]) -> Option<serde_json::Value> {
    store_ops(msgs)
        .into_iter()
        .find(|a| a["table"] == "scratch" && a["row"]["kind"] == "payload")
}

/// An annotation block in the wave-5 shape: one fact about the turn `episode`,
/// plus whatever the model said about the thread.
fn block(episode: &str, topic: serde_json::Value) -> String {
    serde_json::json!({
        "episode_id": episode,
        "nothing_new": false,
        "facts": [{"episode_id": episode, "subject": "user", "predicate": "favorite_color",
                   "claim": "Blau", "fact_kind": "world", "confidence": 90}],
        "topic": topic
    })
    .to_string()
}

/// The name of the thread, verbatim as a model would write it -- spaces, capital
/// and umlaut included. Nothing normalises it: a topic name is a label the model
/// wrote, not a retrieval axis (wave 5 task 1 declared it without `fts` and
/// without `canonical` for exactly that reason).
const NAME: &str = "Segeltörn in Kroatien";

/// GH #607 -- the two shapes are ONE ingress.
///
/// The `memory` section of a sidecar block and the block-in-a-turn this lane
/// read before it carry the same object, so everything the lane emits about it
/// has to be the same: the topic op, the staged payload and the coverage op
/// alike. Compared as store OPS rather than as raw messages, because the batch
/// key and the ingest instant are minted per run and are the only two things
/// that may legitimately differ.
#[test]
fn the_older_block_in_a_turn_reaches_the_same_ops_as_the_sidecar_section() {
    let payload = block(
        "e-both",
        serde_json::json!({"movement": "start", "name": NAME}),
    );

    let strip = |msgs: &[serde_json::Value]| -> Vec<serde_json::Value> {
        store_ops(msgs)
            .into_iter()
            .map(|mut a| {
                // the two per-run values: the scratch key the lane mints and the
                // instant it stamps on what it writes
                if let Some(row) = a["row"].as_object_mut() {
                    row.remove("key");
                    row.remove("created_at");
                    row.remove("id");
                    row.remove("opened_at");
                }
                a
            })
            .collect()
    };

    let sidecar = emit(annotation(&payload));
    let older = emit(legacy_annotation(&payload));

    assert!(
        topic_op(&sidecar).is_some(),
        "the sidecar section is read at all: {sidecar:?}"
    );
    assert_eq!(
        strip(&sidecar),
        strip(&older),
        "one annotation, two deliveries, two different sets of ops. The section \
         IS the block -- one level down inside the fence and already parsed -- \
         so the lane must not be able to tell which shape it was handed. A \
         difference here means a colony mid-rebuild writes two memories"
    );
}

/// GH #607 -- a section that is not this lane's is refused, and refused
/// WRITE-FREE.
///
/// The member's edge only sends `memory` here, so this is a mis-drawn edge
/// rather than a model's mistake — which is exactly why the refusal says so in
/// its own words instead of borrowing the "not JSON" line. What it must not do
/// is write: the turn keeps its `pending` row and stays visible as one nobody
/// annotated.
#[test]
fn a_sidecar_section_that_is_not_memory_is_refused_and_writes_nothing() {
    let doc = serde_json::json!({
        "header": {
            "context": {"store_origin": "inline", "mem_phase": "inline",
                        "session_id": SESSION,
                        "audience_set": AUDIENCE, "channel": CHANNEL},
            "hop": {"route": "in_remember", "section": "display"}
        },
        "messages": [],
        "section": "display",
        "payload": {"kind": "fact", "title": "the weather", "data": "warm"}
    });
    let msgs = emit(doc);
    assert!(
        store_ops(&msgs).is_empty(),
        "a foreign section writes nothing at all: {msgs:?}"
    );
    let refusals: Vec<&serde_json::Value> = msgs
        .iter()
        .filter(|m| m["header"]["route"] == "reject")
        .collect();
    assert_eq!(refusals.len(), 1, "exactly one refusal: {msgs:?}");
    assert_eq!(refusals[0]["header"]["reject_reason"], "inline_invalid");
    let text = refusals[0]["messages"][0]["text"]
        .as_str()
        .expect("the refusal says why");
    assert!(
        text.contains("display") && text.contains("memory"),
        "the refusal names the section it was handed and the one this lane \
         answers for, so an operator can tell a mis-drawn edge from a model \
         that wrote nonsense: {text}"
    );
}

#[test]
fn a_started_topic_is_opened_on_the_turn_the_block_covers() {
    // (a) The row the conversation gets a thread from. `opened_episode_id` is
    // the turn the block speaks for -- the same turn coverage takes out of the
    // queue -- because a topic that cannot be read back to a turn cannot be
    // read back at all.
    let msgs = emit(annotation(&block(
        "e1",
        serde_json::json!({"movement": "start", "name": NAME}),
    )));
    let op = topic_op(&msgs).expect("a started topic opens a row");
    assert_eq!(op["operation"], "insert");
    assert_eq!(op["row"]["opened_episode_id"], "e1");
    assert_eq!(op["row"]["name"], NAME, "the name travels byte for byte");
    assert_eq!(op["row"]["session_id"], SESSION);
    assert_eq!(
        op["row"]["closed_at"], "",
        "an empty closed_at IS what open means in this table"
    );
    // #244: a topic carries a room and a cast, or the porter refuses the part.
    // The cast is the NORMALISED set (deduplicated, sorted) the whole hive
    // speaks -- an ordering difference between a write and the gate that reads
    // it is a difference nobody can see.
    assert_eq!(op["row"]["channel"], CHANNEL);
    assert_eq!(
        op["row"]["audience_set"], r#"["agent:assistant", "member:user"]"#,
        "the cast of the turn, in the set form the affinity gate normalises to"
    );
}

#[test]
fn an_ended_topic_closes_the_row_this_session_still_holds_open() {
    // (b) The close needs no round trip: the model names the topic it ends, so
    // the `where` is the name plus the session plus the openness. A name that
    // matches nothing affects no row and the topic stays open -- the safe
    // direction, and the one the nightly close pass can still repair.
    let msgs = emit(annotation(&block(
        "e2",
        serde_json::json!({"movement": "end", "name": NAME}),
    )));
    let op = topic_op(&msgs).expect("an ended topic closes its row");
    assert_eq!(op["operation"], "update");
    assert_eq!(op["where"]["name"], NAME, "the model names what it ends");
    assert_eq!(op["where"]["session_id"], SESSION);
    assert_eq!(
        op["where"]["closed_at"], "",
        "only a topic that is still open can be closed"
    );
    assert_eq!(op["set"]["closed_episode_id"], "e2");
    assert_eq!(
        op["set"]["closure_source"], "turn:e2",
        "the closure names the turn that ended the thread"
    );
    assert_ne!(
        op["set"]["closed_at"], "",
        "and it stamps the instant, or the row stays open by its own definition"
    );
}

#[test]
fn a_continued_topic_writes_nothing_about_topics() {
    // (c) The common case, and the one that must stay free: most turns continue
    // the thread they are in. A row per turn would make the table a second
    // episode log.
    let msgs = emit(annotation(&block(
        "e3",
        serde_json::json!({"movement": "continue", "name": NAME}),
    )));
    assert!(
        topic_op(&msgs).is_none(),
        "a continued topic is a topic nothing happened to: {msgs:?}"
    );
}

#[test]
fn a_topic_the_lane_cannot_read_writes_nothing_about_topics() {
    // Same silence for everything that is not one of the three movements: a
    // missing `topic`, a `topic` that is not an object, an unknown movement and
    // a movement without a name. The block is model-written and the store is
    // not the place to find out what a model meant.
    for topic in [
        serde_json::Value::Null,
        serde_json::json!("Segeltörn"),
        serde_json::json!({"movement": "pause", "name": NAME}),
        serde_json::json!({"movement": "start", "name": ""}),
        serde_json::json!({"name": NAME}),
    ] {
        let msgs = emit(annotation(&block("e4", topic.clone())));
        assert!(
            topic_op(&msgs).is_none(),
            "no op for topic {topic}: {msgs:?}"
        );
    }
}

#[test]
fn the_fact_lane_is_untouched_whatever_the_movement_is() {
    // (d) The rule the topic op must never break. The annotation is ONE block
    // with two halves and the halves are not alternatives: the facts are the
    // memory, the topic is bookkeeping about the conversation, and a lane that
    // dropped the first to write the second would have traded the whole point
    // of per-turn extraction for a label.
    for movement in ["start", "continue", "end"] {
        let msgs = emit(annotation(&block(
            "e5",
            serde_json::json!({"movement": movement, "name": NAME}),
        )));
        assert!(
            staged(&msgs).is_some(),
            "the validated payload is still staged on `{movement}`: {msgs:?}"
        );
        assert!(
            store_ops(&msgs)
                .iter()
                .any(|a| a["table"] == "pending_extraction"),
            "and the turn is still taken out of the queue on `{movement}`: {msgs:?}"
        );
    }
}

// ------------------------------------------------------- the tool form (W10b)

/// The `remember`/annotation call that names no turn: a `tool_call` whose text
/// is the raw arguments string. The hive binds it to the newest `user` episode
/// of the session, so its ops -- coverage, facts AND topic -- are emitted one
/// round trip later, in `inline-apply`, where the episode id exists.
fn tool_call(arguments: &str) -> serde_json::Value {
    serde_json::json!({
        "header": {
            "context": {"store_origin": "inline", "mem_phase": "inline",
                        "session_id": SESSION,
                        "audience_set": AUDIENCE, "channel": CHANNEL},
            "hop": {"route": "tool", "tool_name": "remember", "async": "1"}
        },
        "messages": [{"origin": "assistant", "type": "tool_call", "id": "call-1",
                      "text": arguments}]
    })
}

/// A store answer on the inline chain: the phase it answers for, the batch key
/// it carries and the provenance that rides along the whole round trip (the
/// store echoes the context it was called with; only `mem_phase` and `batch_id`
/// are re-stamped by the edge).
fn echo(phase: &str, batch_id: &str, operation: &str, rows: &str) -> serde_json::Value {
    serde_json::json!({
        "header": {
            "context": {"store_origin": "extract", "mem_phase": phase,
                        "batch_id": batch_id, "session_id": SESSION,
                        "audience_set": AUDIENCE, "channel": CHANNEL},
            "hop": {"operation": operation, "rows_affected": 1}
        },
        "messages": [{"origin": "tool", "type": "tool_result", "id": "r", "text": rows}]
    })
}

fn batch_id_of(msgs: &[serde_json::Value]) -> String {
    msgs.iter()
        .find(|m| m["header"]["route"] == "xstore")
        .and_then(|m| m["header"]["batch_id"].as_str())
        .expect("every store op of this lane names its batch")
        .to_string()
}

#[test]
fn a_bound_block_opens_its_topic_on_the_turn_it_was_bound_to() {
    // The form that names no turn. Its topic cannot be written in the `inline`
    // phase for the same reason its facts cannot: there is no episode id yet.
    // It is parked with the payload and emitted where the id exists -- and it
    // opens on exactly the turn the facts hang on, or the thread and the memory
    // would disagree about which turn they came from.
    let arguments = serde_json::json!({
        "nothing_new": false,
        "facts": [{"subject": "user", "predicate": "favorite_color", "claim": "Blau",
                   "fact_kind": "world", "confidence": 90}],
        "topic": {"movement": "start", "name": NAME}
    })
    .to_string();

    let first = emit(tool_call(&arguments));
    let bid = batch_id_of(&first);
    assert!(
        topic_op(&first).is_none(),
        "nothing is written before the turn is known: {first:?}"
    );

    let second = emit(echo("inline-turn", &bid, "insert", "[]"));
    let bid2 = batch_id_of(&second);

    let rows = serde_json::json!([
        {"id": "ep-77", "turn_id": format!("{SESSION}#0"), "session_id": SESSION,
         "sender": "user", "recorded_at": "2026-08-23T09:00:00.000000Z"}
    ])
    .to_string();
    let third = emit(echo("inline-bind", &bid2, "select", &rows));
    let bid3 = batch_id_of(&third);

    let parked = serde_json::json!([{"key": bid, "kind": "inline",
                                     "payload": parked_payload(&first)}])
    .to_string();
    let fourth = emit(echo("inline-apply", &bid3, "select", &parked));

    let op = topic_op(&fourth).expect("the bound block opens its topic");
    assert_eq!(op["operation"], "insert");
    assert_eq!(
        op["row"]["opened_episode_id"], "ep-77",
        "the thread opens on the turn the facts were bound to"
    );
    assert_eq!(op["row"]["name"], NAME);
    assert_eq!(op["row"]["closed_at"], "");
    assert!(
        staged(&fourth).is_some(),
        "and the fact lane is untouched here too: {fourth:?}"
    );
}

/// The block the lane parked while it resolves the turn, as the store would
/// hand it back.
fn parked_payload(msgs: &[serde_json::Value]) -> String {
    store_ops(msgs)
        .into_iter()
        .find(|a| a["table"] == "scratch" && a["row"]["kind"] == "inline")
        .map(|a| {
            a["row"]["payload"]
                .as_str()
                .expect("parked string")
                .to_string()
        })
        .expect("the block is parked while its turn is resolved")
}

// ------------------------------------- the subject of the speaker (GH #1724)

/// A one-to-one round: the person `hanna` and the agent. One `member:`, so
/// the member who speaks can be told from the round alone.
const ROUND_1724: &str = r#"["agent:assistant","member:hanna"]"#;

/// A block of one fact about the person's own pills, in a round of the
/// caller's choosing; `subject` exactly as given (`None`: the key is absent).
fn pills(round: &str, subject: Option<&str>) -> serde_json::Value {
    let mut fact = serde_json::json!({
        "episode_id": "e1724", "predicate": "takes_medication",
        "claim": "takes pills in the morning", "quote": "my pills",
        "fact_kind": "world", "source": "person", "valid_from": null
    });
    if let Some(s) = subject {
        fact["subject"] = serde_json::json!(s);
    }
    let payload = serde_json::json!({
        "episode_id": "e1724", "facts": [fact],
        "topic": {"movement": "continue", "source": "person"}
    });
    let mut doc = annotation(&payload.to_string());
    doc["header"]["context"]["audience_set"] = serde_json::json!(round);
    doc
}

/// The one fact the lane staged, or a panic naming what it emitted instead.
fn staged_fact(msgs: &[serde_json::Value]) -> serde_json::Value {
    let op = staged(msgs).unwrap_or_else(|| panic!("nothing staged: {msgs:?}"));
    let payload: serde_json::Value =
        serde_json::from_str(op["row"]["payload"].as_str().expect("payload text"))
            .expect("staged json");
    payload["facts"][0].clone()
}

fn refused_as_invalid(msgs: &[serde_json::Value]) -> bool {
    msgs.iter()
        .any(|m| m["header"]["reject_reason"] == "inline_invalid")
}

#[test]
fn a_fact_without_a_subject_takes_the_member_who_speaks() {
    // (a) + (d) Measured on Haiku (GH #1724): two facts in five came without a
    // subject, both about the person themselves, and both were refused. The
    // round names exactly one member and the fact says it rests on your
    // person's turn, so who it is about needs no guess: the member, with the
    // origin of the value said on the fact itself.
    let msgs = emit(pills(ROUND_1724, None));
    assert!(!refused_as_invalid(&msgs), "not refused: {msgs:?}");
    let fact = staged_fact(&msgs);
    assert_eq!(fact["subject"], "hanna", "{fact}");
    assert_eq!(fact["subject_origin"], "speaker_default", "{fact}");
}

#[test]
fn an_empty_or_blank_subject_takes_the_member_who_speaks() {
    // (b) + (d) Empty and only-whitespace are the same absence as a missing key.
    for blank in ["", "   "] {
        let msgs = emit(pills(ROUND_1724, Some(blank)));
        assert!(
            !refused_as_invalid(&msgs),
            "{blank:?} not refused: {msgs:?}"
        );
        let fact = staged_fact(&msgs);
        assert_eq!(fact["subject"], "hanna", "{blank:?}: {fact}");
        assert_eq!(
            fact["subject_origin"], "speaker_default",
            "{blank:?}: {fact}"
        );
    }
}

#[test]
fn a_written_subject_stays_as_the_model_wrote_it() {
    // (c) Any value that is not empty is the model's, a name the hive has never
    // heard included: a new person is a legitimate entity, and the code judges
    // no word. No origin is written beside a subject nobody filled in.
    for name in ["Hanna", "Bertram Okonkwo"] {
        let fact = staged_fact(&emit(pills(ROUND_1724, Some(name))));
        assert_eq!(fact["subject"], name, "{fact}");
        assert!(fact.get("subject_origin").is_none(), "{fact}");
    }
}

#[test]
fn a_round_of_two_members_fills_in_nobody() {
    // No guess: with two members in the round the speaker cannot be told from
    // it, so a fact without a subject is refused as it always was.
    let round = r#"["agent:assistant","member:hanna","member:rita"]"#;
    let msgs = emit(pills(round, None));
    assert!(refused_as_invalid(&msgs), "refused as before: {msgs:?}");
}

#[test]
fn the_fact_row_says_where_its_subject_came_from() {
    // The visible place: the row the apply phase inserts carries the origin in
    // its own column, so a reader of the store can tell a filled-in subject
    // from a written one.
    let op = staged(&emit(pills(ROUND_1724, None))).expect("staged");
    let bid = op["row"]["key"].as_str().expect("batch key").to_string();
    let eps = serde_json::json!({"e1724": {"happened_at": "2026-12-03T09:00:00Z",
                                           "session_id": SESSION, "channel": CHANNEL,
                                           "audience_set": ROUND_1724, "source": ""}});
    let rows = serde_json::json!([
        {"key": bid, "kind": "payload", "payload": op["row"]["payload"]},
        {"key": bid, "kind": "known", "payload": "[]"},
        {"key": bid, "kind": "episodes", "payload": eps.to_string()}
    ])
    .to_string();
    let applied = emit(echo("apply", &bid, "select", &rows));
    let row = store_ops(&applied)
        .into_iter()
        .find(|a| a["table"] == "facts" && a["operation"] == "insert")
        .unwrap_or_else(|| panic!("no fact written: {applied:?}"))["row"]
        .clone();
    assert_eq!(row["subject"], "hanna", "{row}");
    assert_eq!(row["subject_origin"], "speaker_default", "{row}");
}

// ------------------------------------ a part of a block falls, visibly (GH #1724)

/// A block of the given facts in the 1:1 round, on the turn `e1724`.
fn facts_block(round: &str, facts: serde_json::Value) -> serde_json::Value {
    let payload = serde_json::json!({
        "episode_id": "e1724", "facts": facts,
        "topic": {"movement": "continue", "source": "person"}
    });
    let mut doc = annotation(&payload.to_string());
    doc["header"]["context"]["audience_set"] = serde_json::json!(round);
    doc
}

/// One fact of the block, `subject` and `source` as given.
fn fact_of(subject: &str, source: &str) -> serde_json::Value {
    serde_json::json!({
        "episode_id": "e1724", "subject": subject, "predicate": "likes",
        "claim": "likes the garden", "quote": "the garden",
        "fact_kind": "world", "source": source, "valid_from": null
    })
}

/// Every fact the lane staged.
fn staged_facts(msgs: &[serde_json::Value]) -> Vec<serde_json::Value> {
    let op = staged(msgs).unwrap_or_else(|| panic!("nothing staged: {msgs:?}"));
    let payload: serde_json::Value =
        serde_json::from_str(op["row"]["payload"].as_str().expect("payload text"))
            .expect("staged json");
    payload["facts"].as_array().cloned().unwrap_or_default()
}

/// The text of the one receipt with this reason, or a panic naming what came.
fn receipt(msgs: &[serde_json::Value], reason: &str) -> String {
    let hits: Vec<&serde_json::Value> = msgs
        .iter()
        .filter(|m| m["header"]["route"] == "reject" && m["header"]["reject_reason"] == reason)
        .collect();
    assert_eq!(hits.len(), 1, "one `{reason}` receipt: {msgs:?}");
    hits[0]["messages"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

#[test]
fn a_block_with_one_valid_and_one_invalid_item_stores_one_and_reports_one() {
    // Until now a block that kept one item said nothing about the one it lost:
    // no receipt, no journal line, no count. The valid item is filed, the lost
    // one is reported with its reason, never with its words.
    let mut broken = fact_of("Hanna", "person");
    broken.as_object_mut().unwrap().remove("claim");
    let msgs = emit(facts_block(
        ROUND_1724,
        serde_json::json!([fact_of("Hanna", "person"), broken]),
    ));
    assert_eq!(
        staged_facts(&msgs).len(),
        1,
        "the valid one is filed: {msgs:?}"
    );
    let text = receipt(&msgs, "inline_partial");
    assert!(
        text.contains("dropped 1") && text.contains("claim_missing"),
        "count and reason: {text}"
    );
    assert!(
        !refused_as_invalid(&msgs),
        "not a refusal of the block: {msgs:?}"
    );
}

#[test]
fn an_empty_subject_in_a_round_of_two_members_is_reported_not_silent() {
    let round = r#"["agent:assistant","member:hanna","member:rita"]"#;
    let msgs = emit(facts_block(
        round,
        serde_json::json!([fact_of("Hanna", "person"), fact_of("", "person")]),
    ));
    assert_eq!(staged_facts(&msgs).len(), 1, "{msgs:?}");
    assert!(
        receipt(&msgs, "inline_partial").contains("subject_missing"),
        "{msgs:?}"
    );
    // And alone in its block it is refused with the same reason named.
    let alone = emit(facts_block(
        round,
        serde_json::json!([fact_of("", "person")]),
    ));
    assert!(
        receipt(&alone, "inline_invalid").contains("subject_missing"),
        "{alone:?}"
    );
}

#[test]
fn a_peer_or_agent_fact_without_a_subject_takes_no_member() {
    // Review M1: only your person's turn is the member's. A peer's or the
    // agent's fact with an empty subject is not filed under the member.
    for source in ["peer:a8e021ae", "agent:self"] {
        let msgs = emit(facts_block(
            ROUND_1724,
            serde_json::json!([fact_of("Hanna", "person"), fact_of("", source)]),
        ));
        let facts = staged_facts(&msgs);
        assert_eq!(facts.len(), 1, "{source}: {msgs:?}");
        assert!(
            facts[0].get("subject_origin").is_none(),
            "{source}: {facts:?}"
        );
        assert!(
            receipt(&msgs, "inline_partial").contains("subject_missing"),
            "{source}: {msgs:?}"
        );
    }
}

/// A round of two members: the speaker cannot be told from it.
const ROUND_TWO_1728: &str = r#"["agent:assistant","member:hanna","member:rita"]"#;

/// A close-pass block of the given facts: the round on its context is the one
/// that ASKED for the close; `group` is the group audience the block carries
/// (`None`: the block carries none).
fn close_block(asked: &str, group: Option<&str>, facts: serde_json::Value) -> serde_json::Value {
    let mut doc = facts_block(asked, facts);
    doc["header"]["context"]["close_pass"] = serde_json::json!("1");
    if let Some(g) = group {
        doc["payload"]["audience_set"] = serde_json::json!(g);
    }
    doc
}

#[test]
fn a_fact_without_subject_and_without_source_takes_the_member() {
    // GH #1728 (OR-W4-101 c): a fact that names no source parks as the
    // person's statement (it binds like `person` at the apply phase), so a
    // missing subject on it is the member who speaks, exactly as with an
    // explicit `source: person`.
    let mut bare = fact_of("", "person");
    let obj = bare.as_object_mut().unwrap();
    obj.remove("subject");
    obj.remove("source");
    let msgs = emit(facts_block(ROUND_1724, serde_json::json!([bare])));
    assert!(!refused_as_invalid(&msgs), "not refused: {msgs:?}");
    let fact = staged_fact(&msgs);
    assert_eq!(fact["subject"], "hanna", "{fact}");
    assert_eq!(fact["subject_origin"], "speaker_default", "{fact}");
    assert!(
        fact.get("source").is_none(),
        "parks without a source: {fact}"
    );
}

#[test]
fn a_close_pass_fact_without_subject_takes_the_one_member() {
    // GH #1728: a close-pass block carries its group audience explicitly; with
    // exactly one member in it, the member is the one the fact is about. The
    // round that asked for the close (two members here) is never read.
    let msgs = emit(close_block(
        ROUND_TWO_1728,
        Some(ROUND_1724),
        serde_json::json!([fact_of("Hanna", "person"), fact_of("", "person")]),
    ));
    let facts = staged_facts(&msgs);
    assert_eq!(facts.len(), 2, "{msgs:?}");
    assert_eq!(facts[1]["subject"], "hanna", "{facts:?}");
    assert_eq!(facts[1]["subject_origin"], "speaker_default", "{facts:?}");
    assert!(
        !msgs
            .iter()
            .any(|m| m["header"]["reject_reason"] == "inline_partial"),
        "nothing dropped: {msgs:?}"
    );
}

#[test]
fn a_close_pass_fact_without_subject_and_two_members_is_dropped_visibly() {
    // GH #1728: two members in the block's group audience -- no guess, the fact
    // falls with its reason named, beside what the block could file. The one
    // member of the round that ASKED for the close does not count (GH #933).
    let msgs = emit(close_block(
        ROUND_1724,
        Some(ROUND_TWO_1728),
        serde_json::json!([fact_of("Hanna", "person"), fact_of("", "person")]),
    ));
    assert_eq!(staged_facts(&msgs).len(), 1, "{msgs:?}");
    assert!(
        receipt(&msgs, "inline_partial").contains("facts[1] subject_missing"),
        "{msgs:?}"
    );
    let alone = emit(close_block(
        ROUND_1724,
        Some(ROUND_TWO_1728),
        serde_json::json!([fact_of("", "person")]),
    ));
    assert!(
        receipt(&alone, "inline_invalid").contains("subject_missing"),
        "{alone:?}"
    );
}

#[test]
fn a_close_pass_never_takes_the_member_from_the_round_that_asked() {
    // Review M1 of #1724, narrowed by GH #1728: the round that asked for a
    // close is never a source (GH #933). A close-pass block that carries no
    // group audience of its own names nobody for a fact that names nobody,
    // even when the asking round holds exactly one member -- and says so.
    let msgs = emit(close_block(
        ROUND_1724,
        None,
        serde_json::json!([fact_of("Hanna", "person"), fact_of("", "person")]),
    ));
    let facts = staged_facts(&msgs);
    assert_eq!(facts.len(), 1, "{msgs:?}");
    assert!(facts[0].get("subject_origin").is_none(), "{facts:?}");
    assert!(
        receipt(&msgs, "inline_partial").contains("subject_missing"),
        "{msgs:?}"
    );
}

/// A one-member round with a peer in it: the shape of gh849's group rounds.
const ROUND_PEER_1728: &str = r#"["agent:assistant","member:hanna","peer:a8e021ae"]"#;

/// A fact about nobody by nobody: neither `subject` nor `source`.
fn bare_fact() -> serde_json::Value {
    let mut bare = fact_of("", "person");
    let obj = bare.as_object_mut().unwrap();
    obj.remove("subject");
    obj.remove("source");
    bare
}

/// The apply phase of a staged block, its turn `e1724` spoken as `turn` says
/// (`source` and `sender` as the episode page derives them).
fn applied_on(
    staged_msgs: &[serde_json::Value],
    turn: serde_json::Value,
) -> Vec<serde_json::Value> {
    let op = staged(staged_msgs).unwrap_or_else(|| panic!("nothing staged: {staged_msgs:?}"));
    let bid = op["row"]["key"].as_str().expect("batch key").to_string();
    let mut ep = serde_json::json!({"happened_at": "2026-12-03T09:00:00Z",
                                    "session_id": SESSION, "channel": CHANNEL,
                                    "audience_set": ROUND_PEER_1728});
    for (k, v) in turn.as_object().expect("turn fields") {
        ep[k] = v.clone();
    }
    let eps = serde_json::json!({ "e1724": ep });
    let rows = serde_json::json!([
        {"key": bid, "kind": "payload", "payload": op["row"]["payload"]},
        {"key": bid, "kind": "known", "payload": "[]"},
        {"key": bid, "kind": "episodes", "payload": eps.to_string()}
    ])
    .to_string();
    emit(echo("apply", &bid, "select", &rows))
}

fn fact_rows(msgs: &[serde_json::Value]) -> Vec<serde_json::Value> {
    store_ops(msgs)
        .into_iter()
        .filter(|a| a["table"] == "facts" && a["operation"] == "insert")
        .map(|a| a["row"].clone())
        .collect()
}

#[test]
fn a_fact_without_source_on_a_peer_turn_takes_no_member() {
    // GH #1728 fix round b: a fact that names no source hangs on the turn the
    // block answered, and that turn may be a peer's. The member is who a
    // subject-less fact is about only on your person's own turn; on a peer's
    // turn the fact is dropped, visibly, never filed as "hanna ..." from sam.
    let turn = serde_json::json!({"source": "a8e021ae", "sender": "peer"});
    let per_turn = emit(facts_block(
        ROUND_PEER_1728,
        serde_json::json!([bare_fact()]),
    ));
    let close = emit(close_block(
        ROUND_1724,
        Some(ROUND_PEER_1728),
        serde_json::json!([bare_fact()]),
    ));
    for (road, staged_msgs) in [("per-turn", per_turn), ("close pass", close)] {
        assert_eq!(
            staged_facts(&staged_msgs)[0]["subject_origin"],
            "speaker_default",
            "{road}: staged as the member's: {staged_msgs:?}"
        );
        let applied = applied_on(&staged_msgs, turn.clone());
        assert!(fact_rows(&applied).is_empty(), "{road}: {applied:?}");
        assert!(
            receipt(&applied, "subject_missing").contains("dropped 1"),
            "{road}: {applied:?}"
        );
    }
}

#[test]
fn a_fact_without_source_on_an_agent_turn_takes_no_member() {
    // The agent's own answers carry no source either (GH #849), so the turn's
    // sender is what tells them from your person's: the episode page carries
    // it, and a filled-in subject on an agent's turn is dropped the same way.
    let page = serde_json::json!([
        {"id": "e1724", "happened_at": "2026-12-03T09:00:00Z", "session_id": SESSION,
         "channel": CHANNEL, "audience_set": ROUND_1724, "sender": "assistant", "speaker": ""}
    ])
    .to_string();
    let parked = store_ops(&emit(echo("known-eps", "b1728", "select", &page)))
        .into_iter()
        .find(|a| a["table"] == "scratch")
        .unwrap_or_else(|| panic!("the episode page is parked"));
    let eps: serde_json::Value =
        serde_json::from_str(parked["row"]["payload"].as_str().expect("payload")).expect("json");
    assert_eq!(eps["e1724"]["sender"], "assistant", "{eps}");
    let staged_msgs = emit(facts_block(ROUND_1724, serde_json::json!([bare_fact()])));
    let applied = applied_on(&staged_msgs, eps["e1724"].clone());
    assert!(fact_rows(&applied).is_empty(), "{applied:?}");
    receipt(&applied, "subject_missing");
    // And on your person's own turn the member stays (the positive side).
    let own = applied_on(
        &staged_msgs,
        serde_json::json!({"source": "", "sender": "user", "audience_set": ROUND_1724}),
    );
    let rows = fact_rows(&own);
    assert_eq!(rows.len(), 1, "{own:?}");
    assert_eq!(rows[0]["subject"], "hanna", "{rows:?}");
}

/// Delta review M1: an item the stance screen took out before `validate` must
/// not shift the place a later dropped item is reported at.
#[test]
fn a_dropped_item_is_named_by_its_place_in_the_block() {
    let mut unsure = fact_of("Hanna", "person");
    unsure["stance"] = serde_json::json!("maybe");
    let mut broken = fact_of("Hanna", "person");
    broken.as_object_mut().unwrap().remove("claim");
    let msgs = emit(facts_block(
        ROUND_1724,
        serde_json::json!([unsure, fact_of("Hanna", "person"), broken]),
    ));
    assert_eq!(staged_facts(&msgs).len(), 1, "{msgs:?}");
    let text = receipt(&msgs, "inline_partial");
    assert!(
        text.contains("facts[2] claim_missing"),
        "the place in the block the model wrote: {text}"
    );
    receipt(&msgs, "stance_unknown");
}

/// Delta review M2: a block refused whole keeps every receipt -- the stance
/// screen's count leaves next to the refusal, not only in the journal.
#[test]
fn a_refused_block_keeps_every_receipt() {
    let mut unsure = fact_of("Hanna", "person");
    unsure["stance"] = serde_json::json!("maybe");
    let mut broken = fact_of("Hanna", "person");
    broken.as_object_mut().unwrap().remove("claim");
    let msgs = emit(facts_block(ROUND_1724, serde_json::json!([unsure, broken])));
    assert!(
        receipt(&msgs, "inline_invalid").contains("facts[1] claim_missing"),
        "{msgs:?}"
    );
    receipt(&msgs, "stance_unknown");
}
