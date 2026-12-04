//! Wave 5 -- the annotation is an OBLIGATION with two parts (GitHub #299).
//!
//! This file replaces `f9_inline_contract.rs`. That lock held the shipped inline
//! contract against the batched extractor's prompt, in BOTH directions: a
//! discipline the batch lane stated had to be in the inline block, and a
//! discipline the inline block stated had to still be in the batch prompt.
//! Per-turn extraction (GitHub #298) removed the batch lane, so that premise has
//! no second side left -- the prompt it compared against is gone, not weakened.
//! Its disciplines were not dropped with it: five of them are asserted below
//! against the one surface that still carries them, and the sixth ("an empty
//! facts list is a correct answer") was RETRACTED on purpose and is asserted
//! ABSENT here, because the obligation says the same thing from the other end.
//!
//! What is left is one direction, and it is the shape half of #299. The
//! behavioural half -- that a front model actually annotates every turn -- is the
//! harness (wave 6); this file pins only that the block SAYS what the ingress can
//! read, which is the half a prompt rewrite can lose silently.
//!
//! The block is the whole of what the memory tells a model about a turn, it is
//! carried on every single call, and its length is paid for per call. So the
//! assertions are two-sided: the six things that must be in it, the three that
//! were taken out, and a length bound so the prohibition sprawl the rewrite cut
//! (3,302 characters to 1,573) cannot grow back unnoticed.
//!
//! Everything here reads the SHIPPED files -- the contract, `predicate-core.json`
//! and the real `params.script_inline` of `extract-glue` and of the cell that
//! OFFERS the section -- so nothing costs anything and nothing is a copy.
//!
//! GH #606 moved two things and this file followed both. The rules are a SECTION
//! of one shared block now, not a block of their own, so the sentences that named
//! a fence are asserted ABSENT here rather than asserted present: the frame is one
//! preamble the collector writes for every section at once, and a second fence
//! sentence in here would compete with it. And the FORM a model is shown is
//! rendered by that collector out of the offered JSON schema instead of printed
//! into the prose, so the shape assertions read the schema
//! `templates/memory-hive/schemas` offers. What did not move is what this file is
//! for: the rules themselves, held against the ingress that reads them.

use std::io::Write;
use std::process::{Command, Stdio};

const GLUE_CONFIG: &str = "../../templates/memory-hive/extract-glue/config.json";
const INLINE_CONTRACT: &str = "../../templates/memory-hive/inline-contract.md";
const CORE_LIST: &str = "../../templates/memory-hive/predicate-core.json";
const SCHEMAS_CONFIG: &str = "../../templates/memory-hive/schemas/config.json";

/// The block's length bound, in characters.
///
/// A bound rather than a measurement: the wording will keep moving while the
/// harness tunes it, so what is pinned is the ceiling under which that tuning
/// has to stay. Every character in here is re-read by the provider on every
/// turn of every conversation.
///
/// Raised once, deliberately, in W5.7 (GH #379): the block stopped asking for a
/// tool call and started asking for a fenced sidecar, and a delivery the model
/// has to BUILD costs more words than a tool it only has to call -- the
/// paragraph explains the fence, and both shown forms are now fenced the way
/// the answer must fence them. 1,573 characters became 1,878. (The plan
/// estimated 1,700; it had costed the sentence and not the two fences.)
///
/// Raised a second time for R-39-1 (GH #1322): the inline lane may now end a
/// fact the memory showed in the same turn, and the one sentence that says how
/// (`replaces: <id>`, same matter, multi axis only on a correction, in doubt
/// leave it out) costs 183 characters: 1,898 became 2,081.
///
/// Raised a third time for GH #1422: a fact now says how firmly its source
/// holds it (`stance`: asserted, believed, reported, the last with `via`), and
/// the one paragraph that says so, with the one example that tells a hope and
/// a passed-on opinion from a fact about the world, costs 260 characters:
/// 2,081 became 2,341. The rebuttal of the model's own stays out of the turn
/// (the close pass writes it), so nothing else grew.
///
/// Raised a fourth time for GH #1456: the curator's wellbeing line keyed on
/// the predicate `health`, which the sidecar never writes (its predicates are
/// open keys), so the model now classifies the fact itself (`wellbeing:
/// true`). The rule and its two examples -- one fact that says how the person
/// is doing, one that does not -- cost 257 characters: 2,341 became 2,598.
///
/// Raised a fifth time for GH #1724: `subject` was required and explained
/// nowhere, and the rendered example showed it empty, so a model left it out
/// and `extract-glue` refused the fact. The rule and its one example cost 126
/// characters: 2,598 became 2,724.
///
/// Raised a sixth time for GH #1724 (OR-W4-101): with the rule in place a
/// measured model still wrote "Person" for the person it talks to, or left the
/// subject out on the turns about them. One example by name for your person
/// and one line against role words cost 145 characters: 2,724 became 2,869.
const LENGTH_BOUND: usize = 2_875;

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

/// The offer this hive answers a menu question with (GH #606): the section
/// `memory`, its schema and its instruction, read out of the SHIPPED cell by
/// running it, not out of a copy.
///
/// The form a model is shown used to be printed inside the block; since #606 it
/// is RENDERED by the asking collector out of the schema below, so the schema is
/// where the shape assertions have to land. The instruction is the same text
/// `contract_block()` reads from the authority file, and `gh525` is the lock on
/// those two being one text.
fn memory_offer() -> serde_json::Value {
    let raw = std::fs::read_to_string(SCHEMAS_CONFIG).unwrap_or_else(|e| {
        panic!(
            "the hive ships no declaring cell ({SCHEMAS_CONFIG}): {e}. Since \
             GH #606 that cell is what OFFERS the memory section; without it \
             nothing asks a model for an annotation at all."
        )
    });
    let v: serde_json::Value = serde_json::from_str(&raw).expect("schemas config json");
    let script = resolve_vars(
        v["params"]["script_inline"]
            .as_str()
            .expect("script_inline"),
    );
    let doc = serde_json::json!({"body": {"tools": ["*"], "messages": []}});
    let out = run_script_on_stdin(&script, &meclaw_testing::code_stdin_bytes(&doc));
    assert!(
        out.status.success(),
        "the declaring cell exited non-zero: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let answer: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "the answer is not json ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    });
    answer["sidecar"]
        .as_array()
        .and_then(|o| o.iter().find(|o| o["section"] == "memory").cloned())
        .unwrap_or_else(|| panic!("the answer carries no `memory` section offer: {answer}"))
}

/// The item schema of one fact, as the offer declares it.
fn fact_schema() -> serde_json::Value {
    memory_offer()["schema"]["properties"]["facts"]["items"].clone()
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
/// that line).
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

/// The shipped contract file, whole.
fn inline_contract() -> String {
    std::fs::read_to_string(INLINE_CONTRACT).unwrap_or_else(|e| {
        panic!(
            "the hive ships no inline extraction contract ({INLINE_CONTRACT}): {e}. \
             A discipline that lives only in each consumer's persona is a discipline \
             nothing can pin -- GitHub #53."
        )
    })
}

/// The rules a model actually carries: the fenced `text` section of the file.
/// Prose ABOUT a rule is not the rule, so the assertions below read the block and
/// never the page around it.
///
/// FOUR backticks were needed from W5.7 to GH #606, because the text showed two
/// ```` ```memory ```` fences of its own and a three-backtick wrapper would have
/// closed on the first of them. It shows none any more -- the frame is the
/// collector's -- so three backticks are enough again and both forms are read,
/// four first, so a file written either way pins the whole text and never a
/// third of it.
fn contract_block() -> String {
    let raw = inline_contract();
    for (open, close) in [("````text\n", "\n````"), ("```text\n", "\n```")] {
        if let Some((_, tail)) = raw.split_once(open)
            && let Some((block, _)) = tail.split_once(close)
        {
            return block.to_string();
        }
    }
    panic!("the contract file carries no closed ````text fence around the persona block");
}

/// Every run of whitespace collapsed to one space.
///
/// The lock is on the WORDING, never on the wrapping: the block is wrapped to a
/// column and a rule that had to survive a re-wrap intact would be a rule nobody
/// dares reformat. What this still catches is the thing that matters -- a
/// paraphrase, which is where one discipline starts to mean two.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first JSON value that starts at `needle` inside the block.
///
/// The forms in the block are wrapped across lines to fit the column, so they are
/// read with a streaming parser rather than by line: what is asserted is that the
/// bytes a model is shown ARE parseable JSON, which is the whole reason to show a
/// form instead of describing one.
fn json_form(block: &str, needle: &str) -> serde_json::Value {
    let at = block
        .find(needle)
        .unwrap_or_else(|| panic!("the block shows no form starting {needle:?}:\n{block}"));
    serde_json::Deserializer::from_str(&block[at..])
        .into_iter::<serde_json::Value>()
        .next()
        .expect("a value follows")
        .unwrap_or_else(|e| {
            panic!(
                "the form starting {needle:?} is not JSON ({e}):\n{}",
                &block[at..]
            )
        })
}

/// The predicates of one cardinality group, as `predicate-core.json` declares them.
fn core_group(kind: &str) -> Vec<String> {
    let raw = std::fs::read_to_string(CORE_LIST).unwrap_or_else(|e| {
        panic!(
            "the hive ships no curated core vocabulary ({CORE_LIST}): {e}. \
             It is the authority the block below copies."
        )
    });
    let list: serde_json::Value = serde_json::from_str(&raw).expect("core list json");
    let mut out: Vec<String> = list["predicates"]
        .as_array()
        .expect("predicates array")
        .iter()
        .filter(|p| p["cardinality"] == kind)
        .map(|p| p["predicate"].as_str().expect("predicate").to_string())
        .collect();
    out.sort();
    out
}

/// The predicates of one cardinality group, as the BLOCK lists them.
///
/// The list runs on past its own line, so it is read as a token run rather than
/// as a line: everything after the group's colon that still looks like a
/// predicate key, up to and including the token the next sentence is glued to.
fn block_group(block: &str, kind: &str) -> Vec<String> {
    let flat = flat(block);
    let marker = format!("{kind} (");
    let at = flat
        .find(&marker)
        .unwrap_or_else(|| panic!("the block names no {kind:?} group:\n{flat}"));
    let (_, tail) = flat[at..]
        .split_once("): ")
        .unwrap_or_else(|| panic!("the {kind:?} group opens no list:\n{flat}"));
    let mut out = Vec::new();
    for token in tail.split(',') {
        let token = token.trim();
        let key: String = token
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
            .collect();
        if key.is_empty() {
            break;
        }
        let ended = key.len() != token.len();
        out.push(key);
        if ended {
            // The last predicate of the group carries the next sentence behind it.
            break;
        }
    }
    out.sort();
    out
}

/// The conversation the block below is written in.
const SESSION: &str = "s-gh299";

/// The room, and who was present. Not `["*"]` -- a universal set would let the
/// case pass against a write path with no gate at all (#244).
const CHANNEL: &str = "c-gh299";
const AUDIENCE: &str = r#"["member:user","agent:assistant"]"#;

/// One annotation block as the port edge delivers it, with the provenance the
/// gate requires next to it.
fn annotation(payload: &str) -> serde_json::Value {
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

fn store_ops(msgs: &[serde_json::Value]) -> Vec<serde_json::Value> {
    msgs.iter()
        .filter(|m| m["header"]["route"] == "xstore")
        .map(|m| {
            let text = m["messages"][0]["text"].as_str().expect("op text");
            serde_json::from_str::<serde_json::Value>(text).expect("op args")
        })
        .collect()
}

#[test]
fn the_block_obliges_an_annotation_on_every_turn() {
    // (a) The whole change of #299. The old block PERMITTED an empty answer; this
    // one requires one, because a turn nobody annotated is now a turn nobody
    // extracts -- there is no second lane behind it that would have read the turn
    // anyway.
    let block = flat(&contract_block());
    assert!(
        block.contains("ANNOTATE EVERY TURN"),
        "the block states the obligation, not a permission:\n{block}"
    );
    assert!(
        !block.contains("call `remember`"),
        "and the tool call is RETRACTED, not left standing beside it (GH #379): \
         \n{block}"
    );
    assert!(
        block.contains("leaving the section out is a fault"),
        "and says what an absent annotation IS, or the obligation reads as a \
         preference:\n{block}"
    );
    // GH #606 -- THE FRAME LEFT THIS TEXT, and that is asserted as a removal
    // rather than assumed. Until it, these rules opened by naming a fence of
    // their own (`append a fenced block that opens with ```memory`), which is
    // right while exactly one consumer cuts one block out of an answer and is
    // the whole defect the moment a second one wants a section of the same
    // answer. The frame is ONE preamble now, written by the collector for every
    // section at once (`SIDECAR_PREAMBLE` in `templates/collector/assemble`),
    // and a fence sentence left standing here would be a second, competing
    // instruction about how many blocks to write.
    for gone in ["append a fenced block", "```memory", "closes with"] {
        assert!(
            !block.contains(gone),
            "the section names no fence of its own since GH #606 -- {gone:?} is \
             the collector's preamble's business:\n{block}"
        );
    }
}

/// The sentence and the mechanism, in one assertion (development-rules § 2d).
///
/// The key is the whole of a section's identity since GH #606: it is what the
/// model writes inside the one `sidecar` block, what the splitter puts on
/// `hop.section`, and what the member's edge routes to this hive. So the offer
/// has to name `memory` and the forms this text shows have to be keyed under
/// that same word -- a rewording that moved one of the two would leave a model
/// writing a key nothing routes.
///
/// The OTHER end of that sentence -- the marker the splitter looks for -- is
/// pinned where the splitter is, in
/// `gh379_the_splitter_cuts_the_sidecar.rs`. It was asserted here as well while
/// this text named the fence itself; it does not name one any more, so the
/// duplicate is retracted rather than left running against a sentence that is
/// gone.
#[test]
fn the_offered_section_is_the_key_the_forms_are_written_under() {
    let offer = memory_offer();
    assert_eq!(
        offer["section"], "memory",
        "the hive offers the section by the name its ingress is routed on: {offer}"
    );
    assert_eq!(
        offer["required"], true,
        "and REQUIRED -- the obligation of GH #299 is a field of the offer, not \
         only a sentence in the prose: {offer}"
    );
    let block = contract_block();
    let form = json_form(&block, "{\"memory\":{\"nothing_new\"");
    assert!(
        form.get("memory").is_some(),
        "and the form the text shows is written under that key, because the \
         block holds one object with one key per section: {form}"
    );
}

#[test]
fn the_block_names_both_parts_of_the_annotation() {
    // (b) The annotation has two halves and they are not one thing: `facts` is
    // what was worth remembering, `topic` is where the conversation stands. A
    // block that named only the first would leave the topics table with no writer
    // and the close pass with no thread to read.
    let block = flat(&contract_block());
    assert!(
        block.contains("both parts"),
        "the block says the annotation HAS two parts:\n{block}"
    );
    assert!(
        block.contains("`facts`, this turn's delta of world state"),
        "and what the first one is:\n{block}"
    );
    assert!(
        block.contains("`topic`, where the conversation stands"),
        "and what the second one is -- a topic is not a fact: it has no subject \
         and no predicate, and minting it as a claim would open an axis about the \
         conversation next to the axes about the world:\n{block}"
    );
}

#[test]
fn the_nothing_form_is_the_one_the_ingress_actually_parses() {
    // (c) The form the block SHOWS for a turn that carried nothing has to be the
    // form the lane reads as a verdict rather than as a broken block -- otherwise
    // the obligation produces rejects. Read as JSON first (a form a model copies
    // that does not parse is worse than no form), then run through the real
    // script.
    let block = contract_block();
    // The SECTION's payload, which is what the splitter hands on and the ingress
    // reads: the shown form is `{"memory": {...}}` since GH #606 and the object
    // under the key is the annotation itself.
    let form = json_form(&block, "{\"memory\":{\"nothing_new\"")["memory"].clone();
    assert_eq!(
        form["nothing_new"], true,
        "the empty answer says so explicitly -- `is_explicit_nothing` reads the \
         flag as either true or absent: {form}"
    );
    assert_eq!(
        form["facts"].as_array().map(|f| f.len()),
        Some(0),
        "with zero facts: {form}"
    );
    assert!(
        form["topic"]["movement"].is_string(),
        "and the second part anyway -- a turn that carried no world state still \
         moved the conversation somewhere: {form}"
    );

    // The same bytes down the real lane. `episode_id` is added here and ONLY
    // here: the ingress resolves the turn itself (the block names none, by
    // design), and naming it keeps this case to the single hop that measures the
    // verdict rather than re-measuring the binding round trip.
    let mut bound = form.clone();
    bound["episode_id"] = serde_json::json!("e-gh299");
    let msgs = emit(annotation(&bound.to_string()));
    assert!(
        msgs.iter().all(|m| m["header"]["route"] != "reject"),
        "the form the block shows is not a refusal: {msgs:?}"
    );
    let ops = store_ops(&msgs);
    assert_eq!(
        ops.len(),
        1,
        "an explicit nothing writes the coverage op and nothing else: {msgs:?}"
    );
    assert_eq!(ops[0]["table"], "pending_extraction");
    assert_eq!(
        ops[0]["set"]["status"], "nothing",
        "and the turn is booked as annotated-and-empty, not as never looked at: {ops:?}"
    );
}

#[test]
fn the_shown_movements_are_the_ones_the_script_honours() {
    // (d) The `topic.movement` enum of the OFFERED SCHEMA against the branches in
    // the real `params.script_inline`. A fourth value in the schema would be a
    // value the lane silently ignores; a missing one would be a lane nothing can
    // reach. Since GH #606 the alternatives are shown to a model by the
    // collector, which renders an enum as its values joined by `|` -- so the
    // schema is the source and the rendering is the collector's own lock.
    let offer = memory_offer();
    let enumerated = offer["schema"]["properties"]["topic"]["properties"]["movement"]["enum"]
        .as_array()
        .cloned()
        .unwrap_or_else(|| panic!("the offer enumerates the movements: {offer}"));
    let shown: Vec<&str> = enumerated.iter().filter_map(|v| v.as_str()).collect();
    assert_eq!(
        shown,
        vec!["start", "continue", "end"],
        "the three movements, in the order the section explains them"
    );

    let script = glue_script();
    let mut branches: Vec<String> = Vec::new();
    let mut rest = script.as_str();
    while let Some(at) = rest.find("movement == \"") {
        let tail = &rest[at + "movement == \"".len()..];
        let (value, after) = tail.split_once('"').expect("closed literal");
        branches.push(value.to_string());
        rest = after;
    }
    branches.sort();
    assert_eq!(
        branches,
        vec!["end".to_string(), "start".to_string()],
        "`start` and `end` are the two the lane WRITES for; anything else in the \
         script is a movement the block never offered"
    );
    // `continue` is the deliberate fall-through: most turns continue the thread
    // they are in, and a row per turn would make the topics table a second
    // episode log. It is in the block because a model needs a value to send, not
    // because it writes anything.
    assert!(
        shown.contains(&"continue"),
        "the ordinary case still needs a name a model can send"
    );
}

#[test]
fn the_shown_fact_shape_is_the_one_the_validator_accepts() {
    // (d), the other half: the fact form. Every key the offer declares has to be
    // a key `validate()` reads -- a shown key nobody reads is a token paid for on
    // every turn for nothing -- and the `fact_kind` alternatives have to be the
    // tuple the validator checks against, or a well-formed fact is dropped
    // individually and silently.
    //
    // REQUIRED is what decides what a model is shown (GH #606): the collector
    // renders the required properties of an object and leaves the rest out, which
    // is what keeps `nothing_new` off the ordinary form while the empty form in
    // the prose still shows it.
    let fact = fact_schema();
    let required: Vec<&str> = fact["required"]
        .as_array()
        .map(|r| r.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    for key in [
        "subject",
        "predicate",
        "claim",
        "fact_kind",
        "valid_from",
        "quote",
    ] {
        assert!(
            fact["properties"].get(key).is_some(),
            "the fact schema declares {key:?}: {fact}"
        );
        assert!(
            required.contains(&key),
            "and shows it -- an optional property is not rendered into the \
             example a model copies: {fact}"
        );
    }

    let script = glue_script();
    let kinds_line = script
        .lines()
        .find(|l| l.starts_with("KINDS = "))
        .expect("the validator declares the kinds it accepts");
    let kinds: Vec<&str> = kinds_line.split('"').skip(1).step_by(2).collect();
    let shown: Vec<&str> = fact["properties"]["fact_kind"]["enum"]
        .as_array()
        .map(|k| k.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_else(|| panic!("the offer enumerates the fact kinds: {fact}"));
    assert_eq!(
        shown, kinds,
        "the kinds the section offers are the kinds `validate()` accepts -- a fact \
         on any other one is dropped, on its own, without a word"
    );
    // And the flag the ordinary form must NOT carry: the ingress reads it as
    // either true or absent (`is_explicit_nothing`), so a `false` printed on
    // every content block would read as a field that has to be got right on the
    // turns where it means nothing.
    let section = memory_offer();
    let top_required: Vec<&str> = section["schema"]["required"]
        .as_array()
        .map(|r| r.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    assert!(
        section["schema"]["properties"].get("nothing_new").is_some(),
        "the flag is declared: {section}"
    );
    assert!(
        !top_required.contains(&"nothing_new"),
        "and is NOT required, which is what keeps it out of the rendered \
         example: {section}"
    );
}

#[test]
fn the_block_carries_the_speech_act_rule() {
    // GitHub #67's living half. `plans_to_beat`, `wants_to_move_to` and
    // `hopes_to_visit` are not relations, they are sentences ABOUT relations this
    // memory already has, and a value that lands on one of them is invisible to
    // every question about the matter it updates (the currency question groups by
    // `(canonical_subject, canonical_predicate)`).
    //
    // The rule cannot be repaired afterwards: a `plans_to_*` key cannot be aliased
    // into subject-matter form generically, because the matter varies per
    // statement while an alias is per predicate. It is prevention, it used to be
    // carried by the batch prompt alone, and with that prompt gone this block is
    // the only place a model is ever told.
    let block = flat(&contract_block());
    assert!(
        block.contains("A PREDICATE NAMES THE SUBJECT MATTER, NEVER THE SPEECH ACT"),
        "the block states the subject-matter rule (#67):\n{block}"
    );
    assert!(
        block.contains("fact_kind: foresight"),
        "and where the intention goes instead -- the marker the tier-0 foresight \
         leg has always filtered on, so a plan and the fact it is about share an \
         axis:\n{block}"
    );
}

#[test]
fn the_block_carries_the_core_list_split_by_cardinality() {
    // (e) The drift lock `predicate-core.json` needs. That file is the authority
    // and the block is its copy; a persona cannot import a JSON file at prompt
    // time, so this comparison is the only thing that keeps the two from
    // diverging silently. The cardinality split travels with it because it is
    // what the chain arithmetic is derived from (ruling Q4): `single` replaces,
    // `multi` enumerates, and a relation on the wrong side of that line either
    // loses values or keeps dead ones.
    let block = contract_block();
    assert_eq!(
        block_group(&block, "single"),
        core_group("single"),
        "the block's single-valued group drifted from predicate-core.json"
    );
    assert_eq!(
        block_group(&block, "multi"),
        core_group("multi"),
        "the block's multivalued group drifted from predicate-core.json"
    );
    assert!(
        block.contains("snake_case"),
        "and the style rule itself is stated, not only shown by example:\n{block}"
    );
}

#[test]
fn the_three_retracted_sentences_are_gone() {
    // (f) The removals, asserted as removals. Each of the three was in the block
    // before this wave and each was taken out for a reason that survives being
    // read back:
    //
    // * "an empty facts list is a correct answer" -- a PERMISSION, replaced by the
    //   obligation, which says the same thing from the end that can be checked.
    //   Permission was never the problem.
    // * "CANDIDATE, not a verdict" -- it told the model that something better
    //   informed would redo its work. Nothing does, since #298. A model that
    //   believes it is writing a first draft writes like one.
    // * `valid_until` as an EMITTED field -- a validity taken from the range a
    //   question asks about closes the fact on arrival: invisible to the as-of
    //   leg, visible to keyword and semantic. Measured in a running colony.
    let block = flat(&contract_block());
    for gone in [
        "an empty facts list is a correct answer",
        "CANDIDATE, not a verdict",
        "valid_until",
    ] {
        assert!(
            !block.contains(gone),
            "the block carries {gone:?} again -- it was retracted, not mislaid:\n{block}"
        );
    }
    // The same rule one field over, and for the same reason it was never in the
    // tool schema: an `episodes.id` is a uuid the hive mints while the answer is
    // being generated, so a model that names one names somebody else's turn.
    assert!(
        !block.contains("episode_id"),
        "the block asks for no turn id -- the ingress resolves the turn:\n{block}"
    );
}

#[test]
fn the_block_stays_under_its_length_bound() {
    // (g) A bound, not a measurement. This block was the longest tool description
    // the agent carried and it is carried on EVERY turn, so its length is paid for
    // once per call, forever. The rewrite cut it from 3,302 characters to 1,573 by
    // dropping the run of prohibition paragraphs; without a ceiling the next
    // careful addition and the one after it put them back one sentence at a time.
    let block = contract_block();
    let len = block.chars().count();
    assert!(
        len < LENGTH_BOUND,
        "the contract block is {len} characters, over its {LENGTH_BOUND} bound. \
         Cut something before adding something -- what is in here is what the \
         ingress can actually read, and nothing else."
    );
}

/// GH #1422: the contract names the three stances, the offer declares them,
/// and both are the tuple `validate()` accepts.
///
/// A hope ("I hope the knee gets better") and a passed-on opinion ("the doctor
/// says it is harmless") are not facts about the world, and the only place a
/// model is ever told so is this block. A value the block names that the
/// validator does not know is a fact dropped with a receipt; a value the
/// validator knows that the block never names is a stance nobody sends. So the
/// three are read from all three places and compared.
///
/// The other half is what the block must NOT say: `answers` is written by the
/// close pass alone (`answers_not_inline` refuses it here), so neither the
/// rules nor the offered schema name it, and `agent:self` stays the model's
/// own promise and nothing else.
#[test]
fn the_contract_names_the_three_stances() {
    let script = glue_script();
    let stances_line = script
        .lines()
        .find(|l| l.starts_with("STANCES = "))
        .expect("the validator declares the stances it accepts");
    let accepted: Vec<&str> = stances_line.split('"').skip(1).step_by(2).collect();
    assert_eq!(
        accepted,
        ["asserted", "believed", "reported"],
        "the validator's tuple: {stances_line}"
    );

    let block = flat(&contract_block());
    assert!(
        block.contains("`stance` is how firmly the source holds it"),
        "the block says what a stance IS:\n{block}"
    );
    for value in &accepted {
        assert!(
            block.contains(&format!("`{value}`")),
            "the block names the stance {value:?}:\n{block}"
        );
    }
    assert!(
        block.contains("named verbatim in `via`"),
        "and that a reported fact names whom it passes on, verbatim:\n{block}"
    );
    assert!(
        block.contains(
            "\"The doctor says it is harmless\" is reported via \"the doctor\", \
             never a fact about the knee."
        ),
        "and shows the one case that tells a passed-on opinion from a fact:\n{block}"
    );

    let fact = fact_schema();
    let offered: Vec<&str> = fact["properties"]["stance"]["enum"]
        .as_array()
        .map(|k| k.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_else(|| panic!("the offer enumerates the stances: {fact}"));
    assert_eq!(
        offered, accepted,
        "the stances the section offers are the ones `validate()` accepts: {fact}"
    );
    assert!(
        fact["properties"].get("via").is_some(),
        "and declares `via`: {fact}"
    );
    let required: Vec<&str> = fact["required"]
        .as_array()
        .map(|r| r.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    for optional in ["stance", "via"] {
        assert!(
            !required.contains(&optional),
            "{optional:?} is optional -- a missing stance reads as asserted, so the \
             rendered example stays the one every turn already copies: {fact}"
        );
    }

    assert!(
        !block.contains("answers") && fact["properties"].get("answers").is_none(),
        "the turn never offers `answers` -- the rebuttal is the close pass's:\n{block}\n{fact}"
    );
    assert!(
        block.contains("`agent:self`, your promise;"),
        "and `agent:self` stays the model's own promise:\n{block}"
    );
}

#[test]
fn the_contract_file_points_at_its_consumers() {
    // The one discipline of `f9_inline_contract.rs` that is not about the block's
    // wording, kept because it is the reason the file stays current: an authority
    // file that does not say who reads it becomes a file nobody updates. Same rule
    // `predicate-core.json` follows.
    let raw = inline_contract();
    assert!(
        raw.contains("extract-glue"),
        "the contract names the lane that validates what it asks for"
    );
    assert!(
        raw.contains("gh299_the_contract_asks_for_both_parts.rs"),
        "and the drift lock that holds it -- this file, since the two-lane lock \
         it replaces lost its second lane with the batch prompt (#298)"
    );
}

// ───────────────────────── the quote a fact rests on (GH #1079)
//
// Every fact the offer asks for carries `quote`: the person's words it rests
// on, copied exactly. The ingress does not check those words against the turn
// -- it never sees the turn's text in the same phase (the bind reads columns
// without `text`) -- the asking side does, where the turn is still in hand.
// What the ingress CAN hold is the presence: with `require_quote` on, a fact
// that names no words of anybody is dropped on its own, with a receipt, and the
// rest of the block is filed. Off (the shipped default) is byte-for-byte the
// lane as it was. Either way the quote is evidence for the asker and is never
// a column: the parked fact carries exactly the keys it carried before.

/// A fact that names the words it rests on.
fn quoted_fact() -> serde_json::Value {
    serde_json::json!({"subject": "user", "predicate": "friend_of", "claim": "Werner",
                       "fact_kind": "world", "valid_from": null,
                       "quote": "I miss Werner's patient ways"})
}

/// The same block as the splitter hands it on (GH #607): the section object
/// parsed under `payload`, with the provenance the gate requires (#244).
fn memory_section(
    facts: serde_json::Value,
    params: serde_json::Value,
    close: bool,
) -> serde_json::Value {
    let mut ctx = serde_json::json!({"store_origin": "inline", "mem_phase": "inline",
                                     "session_id": SESSION,
                                     "audience_set": AUDIENCE, "channel": CHANNEL});
    let mut payload = serde_json::json!({"facts": facts, "topic": {"movement": "continue"}});
    if close {
        ctx["close_pass"] = serde_json::json!("1");
        payload["audience_set"] = serde_json::json!(["member:user", "agent:assistant"]);
    }
    serde_json::json!({
        "header": {"context": ctx, "hop": {"route": "sidecar", "section": "memory"}},
        "section": "memory",
        "payload": payload,
        "messages": [],
        "params": params
    })
}

/// The facts a block parked in `scratch` on its way to the bind.
fn parked_facts(msgs: &[serde_json::Value]) -> Vec<serde_json::Value> {
    let ops = store_ops(msgs);
    let park = ops
        .iter()
        .find(|o| o["operation"] == "insert" && o["table"] == "scratch")
        .unwrap_or_else(|| panic!("the block was not parked: {msgs:?}"));
    let payload: serde_json::Value =
        serde_json::from_str(park["row"]["payload"].as_str().expect("payload text"))
            .expect("parked payload json");
    payload["facts"].as_array().expect("parked facts").clone()
}

fn rejects(msgs: &[serde_json::Value]) -> Vec<&serde_json::Value> {
    msgs.iter()
        .filter(|m| m["header"]["route"] == "reject")
        .collect()
}

/// Every message this cell emits is checked against its own declared `emits`
/// in-cell, so a reason the contract does not list would turn the receipt --
/// and every op emitted beside it -- into a contract violation.
fn assert_within_contract(msgs: &[serde_json::Value]) {
    let raw = std::fs::read_to_string(GLUE_CONFIG).expect("extract-glue config");
    let cfg: meclaw_core::serde_json::Value =
        meclaw_core::serde_json::from_str(&raw).expect("config json");
    let emits: meclaw_core::EmitsBlock =
        meclaw_core::serde_json::from_value(cfg["contract"]["emits"].clone()).expect("emits");
    let compiled = meclaw_core::CompiledEmits::compile(&emits).expect("compile emits");
    for m in msgs {
        let m: meclaw_core::serde_json::Value =
            meclaw_core::serde_json::from_str(&m.to_string()).expect("message json");
        meclaw_core::validate_emits(&m, &compiled)
            .unwrap_or_else(|e| panic!("extract-glue emits outside its contract: {e}\n{m}"));
    }
}

#[test]
fn inline_fact_without_quote_rejected_when_required() {
    let facts = serde_json::json!([
        quoted_fact(),
        {"subject": "user", "predicate": "lives_in", "claim": "Lisbon",
         "fact_kind": "world", "valid_from": null},
        {"subject": "user", "predicate": "likes", "claim": "jazz",
         "fact_kind": "world", "valid_from": null, "quote": "   "}
    ]);
    let msgs = emit(memory_section(
        facts,
        serde_json::json!({"require_quote": "1"}),
        false,
    ));
    let parked = parked_facts(&msgs);
    assert_eq!(
        parked
            .iter()
            .map(|f| f["claim"].clone())
            .collect::<Vec<_>>(),
        [serde_json::json!("Werner")],
        "only the fact that names its words is filed; the rest of the block stays: {msgs:?}"
    );
    let refused = rejects(&msgs);
    assert_eq!(refused.len(), 1, "one receipt for the block: {msgs:?}");
    assert_eq!(
        refused[0]["header"]["reject_reason"], "quote_missing",
        "{msgs:?}"
    );
    let text = refused[0]["messages"][0]["text"]
        .as_str()
        .unwrap_or_default();
    assert!(
        text.contains('2'),
        "the receipt counts the dropped facts: {text}"
    );
    assert!(
        !text.contains("Lisbon") && !text.contains("jazz"),
        "and never echoes what they said: {text}"
    );
    assert_within_contract(&msgs);

    // A block whose every fact names no words files nothing: write-free, the
    // turn keeps its `pending` row, and the refusal says why.
    let bare = serde_json::json!([{"subject": "user", "predicate": "lives_in",
                                   "claim": "Lisbon", "fact_kind": "world",
                                   "valid_from": null}]);
    let msgs = emit(memory_section(
        bare,
        serde_json::json!({"require_quote": "1"}),
        false,
    ));
    assert!(store_ops(&msgs).is_empty(), "nothing is written: {msgs:?}");
    let refused = rejects(&msgs);
    assert_eq!(refused.len(), 1, "{msgs:?}");
    assert_eq!(
        refused[0]["header"]["reject_reason"], "quote_missing",
        "{msgs:?}"
    );
    assert_within_contract(&msgs);
}

#[test]
fn inline_fact_without_quote_kept_when_not_required() {
    let facts = serde_json::json!([
        quoted_fact(),
        {"subject": "user", "predicate": "lives_in", "claim": "Lisbon",
         "fact_kind": "world", "valid_from": null}
    ]);
    // The shipped default and an explicit "0" are the lane as it was.
    for params in [
        serde_json::json!({}),
        serde_json::json!({"require_quote": "0"}),
    ] {
        let msgs = emit(memory_section(facts.clone(), params.clone(), false));
        let parked = parked_facts(&msgs);
        assert_eq!(parked.len(), 2, "{params}: both facts are filed: {msgs:?}");
        assert!(rejects(&msgs).is_empty(), "{params}: no receipt: {msgs:?}");
        assert!(
            parked.iter().all(|f| f.get("quote").is_none()),
            "{params}: the quote is evidence for the asker, never a column: {parked:?}"
        );
    }
    // The close pass writes its own fact form (close-glue) and asks for no
    // quote, so the switch is the per-turn contract's and not the pass's.
    let bare = serde_json::json!([{"subject": "user", "predicate": "lives_in",
                                   "claim": "Lisbon", "fact_kind": "world",
                                   "valid_from": null}]);
    let msgs = emit(memory_section(
        bare,
        serde_json::json!({"require_quote": "1"}),
        true,
    ));
    assert_eq!(
        parked_facts(&msgs).len(),
        1,
        "the close pass files it: {msgs:?}"
    );
    assert!(rejects(&msgs).is_empty(), "{msgs:?}");
}

/// The knob is a switch, and it reads like one. The composites that turn it on
/// write `require_quote: true`, and a reading that only knew the string "1"
/// took that for "off" without a word -- the operator believed the lane held
/// the quote, and it filed every fact as before. On is `true`, `"true"`, `1`
/// and `"1"`; off is `false`, `"false"`, `0`, `"0"`, a blanked line and null.
/// Anything else is a typo, and the lane refuses to run on it rather than run
/// as if it were off.
#[test]
fn require_quote_is_a_switch_and_a_typo_stops_the_lane() {
    let bare = serde_json::json!([{"subject": "user", "predicate": "lives_in",
                                   "claim": "Lisbon", "fact_kind": "world",
                                   "valid_from": null}]);
    for on in [
        serde_json::json!(true),
        serde_json::json!("true"),
        serde_json::json!("True"),
        serde_json::json!(1),
        serde_json::json!("1"),
        serde_json::json!(" 1 "),
    ] {
        let msgs = emit(memory_section(
            bare.clone(),
            serde_json::json!({ "require_quote": on }),
            false,
        ));
        assert!(
            store_ops(&msgs).is_empty(),
            "{on} is on: nothing is written: {msgs:?}"
        );
        let refused = rejects(&msgs);
        assert_eq!(refused.len(), 1, "{on} is on: {msgs:?}");
        assert_eq!(
            refused[0]["header"]["reject_reason"], "quote_missing",
            "{on} is on: {msgs:?}"
        );
    }
    for off in [
        serde_json::json!(false),
        serde_json::json!("false"),
        serde_json::json!(0),
        serde_json::json!("0"),
        serde_json::json!(""),
        serde_json::Value::Null,
    ] {
        let msgs = emit(memory_section(
            bare.clone(),
            serde_json::json!({ "require_quote": off }),
            false,
        ));
        assert_eq!(parked_facts(&msgs).len(), 1, "{off} is off: {msgs:?}");
        assert!(rejects(&msgs).is_empty(), "{off} is off: {msgs:?}");
    }
    for typo in [
        serde_json::json!("yes"),
        serde_json::json!("ture"),
        serde_json::json!("on"),
        serde_json::json!(2),
        serde_json::json!(1.5),
        serde_json::json!(["1"]),
        serde_json::json!({}),
    ] {
        let doc = memory_section(
            bare.clone(),
            serde_json::json!({ "require_quote": typo }),
            false,
        );
        let out = run_script_on_stdin(&glue_script(), &meclaw_testing::code_stdin_bytes(&doc));
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{typo} is neither on nor off, and the lane must not run as if it were off: {}",
            String::from_utf8_lossy(&out.stdout)
        );
        assert!(
            err.contains("require_quote"),
            "{typo}: the refusal names the knob: {err}"
        );
    }
}

#[test]
fn every_reject_reason_the_ingress_emits_is_declared_in_its_contract() {
    // The `code` cell checks each emission against its own `contract.emits`
    // and drops the WHOLE output on one violation (`contract_violation`), so a
    // receipt whose reason the enum does not list takes every op emitted beside
    // it down with it. `unknown_source` and `ambiguous_speaker` (GH #849) were
    // emitted next to the stage op of a sourced block and listed nowhere, which
    // turned a block with one unbindable fact into a block with none filed.
    let raw = std::fs::read_to_string(GLUE_CONFIG).expect("extract-glue config");
    let cfg: serde_json::Value = serde_json::from_str(&raw).expect("config json");
    let script = cfg["params"]["script_inline"].as_str().expect("script");
    let declared: Vec<&str> = cfg["contract"]["emits"]["hop"]["reject_reason"]["values"]
        .as_array()
        .expect("declared reject reasons")
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    let mut emitted = Vec::new();
    for (open, close) in [
        ("\"reject_reason\": \"", "\""),
        ("source_note(\n            \"", "\""),
        ("source_note(\"", "\""),
    ] {
        for (at, _) in script.match_indices(open) {
            let tail = &script[at + open.len()..];
            emitted.push(tail[..tail.find(close).expect("closing quote")].to_string());
        }
    }
    // `inline_reject(text, "<reason>")`: the reason is the last literal before
    // the call closes.
    for (at, _) in script.match_indices("inline_reject(") {
        let call = &script[at..at + script[at..].find("\")\n").map_or(0, |e| e + 1)];
        if let Some((_, reason)) = call.rsplit_once(",\n") {
            let reason = reason.trim().trim_matches('"');
            if !reason.is_empty() && reason.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
                emitted.push(reason.to_string());
            }
        }
    }
    for want in [
        "quote_missing",
        "unknown_source",
        "ambiguous_speaker",
        "missing_channel",
    ] {
        assert!(
            emitted.iter().any(|e| e == want),
            "the scan finds the emitted reason {want:?}: {emitted:?}"
        );
    }
    for reason in &emitted {
        assert!(
            declared.contains(&reason.as_str()),
            "extract-glue emits reject_reason {reason:?} but its contract declares only \
             {declared:?} -- the cell would drop the whole output as contract_violation"
        );
    }
}
