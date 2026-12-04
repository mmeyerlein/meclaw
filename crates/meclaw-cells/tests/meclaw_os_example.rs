//! meclaw-os -- `examples/meclaw-os` really grows into an agent.
//!
//! The example makes one claim, and it is the claim the whole idea stands on:
//! an EMPTY folder plus a template library plus ONE declaration is a working
//! agent. A README cannot hold that claim; only a run can. So this file takes
//! the shipped seed and the shipped `grow.json` verbatim -- no inlined copy, no
//! paraphrase -- boots the one, applies the other, and drives a turn all the way
//! through:
//!
//!   HTTP turn -> door -> firewall screen -> talky keeper -> seam ->
//!   curator -> brain(mock) -> split -> seam -> answer
//!
//! (The curator stands between the seam and the brain since GH #889.)
//!
//! Fourteen cells, and NOBODY wrote a single one of them here: one comes from
//! `door@1`, two from `firewall@1`, ten from `talky`, one from
//! `terminal@1`. What is checked in is two config files -- a colony default and
//! a hive with an empty graph.
//!
//! Then the second declaration, on the colony that is already up and answering:
//! `grow-cogny.json` adds the thinking core, five more cells and three edges,
//! without a restart.
//!
//! The two templates this example brought into the library -- `door@1` and
//! `terminal@1` -- are pinned here rather than in files of their own. They are
//! single `code` cells with no wiring semantics of their own (unlike `retry`'s
//! counter or `firewall`'s rules), they exist FOR this example, and their colony
//! half would be a copy of the run below: the turn enters through the door and
//! two lanes end in the terminal -- the two that are genuinely undecided, since
//! GH #284 took the `reject` and the `error` edge out of the declaration and
//! left them to the dead-letter queue. What the E2E cannot show -- the door's
//! channel fallback, the terminal's empty emission -- is pinned against the
//! shipped `script_inline` directly, in the shape `retry_template.rs` uses.
//!
//! Free of a real provider by construction: every `llm` cell of both composites
//! talks to the mock OpenAI wire, everything else is a `code`/`store`/`timer`
//! cell. The file spends nothing.

#[path = "support/curator_llm.rs"]
mod curator_llm;
#[path = "mock_openai.rs"]
mod mock_openai;

use meclaw_cells::LlmCellFactory;
use meclaw_cells::code::CodeCellFactory;
use meclaw_cells::store::StoreCellFactory;
use meclaw_cells::timer::TimerCellFactory;
use meclaw_colony::{CellFactory, CellFactoryRegistry, ColonyMsg, bootstrap_from_filesystem};
use meclaw_core::serde_json::{Value, json};
use meclaw_core::{Body, Message, MessageBuilder, Path};
use meclaw_testing::ColonyHandle;
use meclaw_testing::topologies::phase_3a::CaptureCell;
use mock_openai::{MockOpenAI, canned_chat_completion};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

// ─────────────────────────────────────────────────────── the shipped example

fn repo_path(rel: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

fn example_path(rel: &str) -> std::path::PathBuf {
    repo_path("examples/meclaw-os").join(rel)
}

/// The templates `grow.json` names, each next to the path this test really
/// reads, in the order the declaration names them. All four are part of the
/// public distribution, so the file runs in the open clone exactly as it does
/// here -- and the paths are spelled out rather than formatted, so the export's
/// R2b check can read the names off them (GH #9: a runtime path a gate cannot
/// see is the whole defect class).
const GROWN_FROM: [(&str, &str); 5] = [
    ("door", "templates/door"),
    ("firewall", "templates/firewall"),
    ("talky", "templates/talky"),
    ("access", "templates/access"),
    ("terminal", "templates/terminal"),
];

/// GH #1061 (#801): the provider key is a vault grant now. The seed carries the
/// grant half of `./access` (hive marker, store with its seeded grants, vault
/// config) and the test deposits a key COLD, before the first boot, exactly as
/// `scripts/start.sh` does.
const VAULT_CELL: &str = "/main/access/vault";
const VAULT_PASSPHRASE: &[u8] = b"meclaw-os-example-passphrase";

/// The files the seed carries since GH #1061: the two it always had plus the
/// grant half of the access hive.
const SEED_FILES: [&str; 7] = [
    "colony.json",
    "main/access/config.json",
    "main/access/store/config.json",
    "main/access/store/seed/grant_events.jsonl",
    "main/access/store/seed/grants.jsonl",
    "main/access/vault/config.json",
    "main/config.json",
];

/// The second declaration names exactly one template, and it ships too.
const GROWN_FROM_COGNY: [(&str, &str); 1] = [("cogny", "templates/cogny")];

/// GH #277: `talky` REFERENCES its sub-units instead of carrying copies
/// of them, so the library the colony scans has to hold them next to it. They
/// are NOT `grow.json` entries -- the mutation still names `talky` alone, and
/// the registry resolves the rest. The `summarizer` left the set with
/// `talky@4.3.0` (GH #447). GH #889: the fourth is `curator`, the hive that
/// stands between the collector and the brain in `talky` and in `cogny` alike.
/// GH #1474: the fifth is `lead`, the hive `talky` wires beside its curator.
const REFERENCED_SUB_UNITS: [(&str, &str); 5] = [
    ("collector", "templates/collector"),
    ("session-keeper", "templates/session-keeper"),
    ("dispatcher", "templates/dispatcher"),
    ("curator", "templates/curator"),
    ("lead", "templates/lead"),
];

/// One cell from `door@1`, FOUR from `firewall@2` (the third is the transfer
/// lane's `porter`, GH #471, the fourth the hold pile's `warden`,
/// `firewall@2.2.0`, GH #450), twelve from `talky` (the tenth
/// is the sidecar `splitter`, `talky@4.1.0`, GH #379; the summarizer's two left
/// with `talky@4.3.0`, GH #447; the eleventh is the keeper's own `porter`,
/// `session-keeper@2.1.0`, GH #471; the twelfth is `schemas`, which declares the
/// sidecar sections that agent asks its own model for, GH #783), one from
/// `terminal@1`. The collector's
/// `menu-clock` was a thirteenth between `collector@3.3.0` (GH #464) and
/// `collector@4.0.0` (GH #553), which asks the menu on the mutation receipt
/// instead. MEASURED. GH #889 adds six more to `talky`: its `curator`
/// (`intake`, `policy`, `writer`, `ledger`, `summarizer`, `clock`), so eighteen
/// became twenty-four. GH #892: the curator answers the menu question with a
/// seventh cell of its own (`schemas`), so twenty-five. MEASURED. GH #893 adds
/// an eighth (`history`): twenty-six. GH #895 a ninth (`push`, the recall
/// push): twenty-seven. GH #896 a tenth (`handover`): twenty-eight.
/// MEASURED. GH #926 an eleventh (`stats`, the read-only counting lane):
/// 1 + 4 + 23 + 1 = twenty-nine. MEASURED. GH #949 a twelfth (`reader`, an
/// app's read of its own round): 1 + 4 + 24 + 1 = thirty. MEASURED.
/// GH #1061: the access hive's six
/// (`store`, `vault`, `invoke`, `policy`, `sweep`, `clock`) -- thirty-six.
/// GH #1247: talky's route stamp (`route`, `decide`) -- thirty-eight. MEASURED.
/// GH #1248: talky's quick voice (`quick`) -- thirty-nine. MEASURED.
/// GH #1279: talky's screen judge and its model (`screen_judge`,
/// `screen_model`) -- forty-one. MEASURED.
/// #1398: the quick voice's siblings (`quick_spec`, `quick_bridge`) --
/// forty-three. MEASURED (43 against 41 in the strand's gate).
/// GH #1447: the curator's lead and its store (`lead`, `lead_state`) --
/// forty-five. MEASURED (45 against 43 in the strand's gate). GH #1474 moves
/// the two into a hive of their own beside the curator (`lead`, `state`):
/// still forty-five.
/// D54g (GH #1506): talky's second judge (`second_judge`), the model that
/// sharpens an unsure route stamp -- forty-six. COMPUTED in the strand from
/// the shipped tree (one `llm` cell more under `templates/talky/`, one
/// `talky` in this example: 45 + 1); no run there, the first run measures it.
/// d58-3 ballast (GH #1528): the curator's ballast judge (`curator/relevance`),
/// a model cell beside the summarizer -- forty-seven. MEASURED (47 against 46
/// in the strand's run).
/// D54g (GH #1564): the collector's clock (`collector/clock`), the one-shot
/// that ends the wait for the route stamp -- forty-eight. MEASURED (48 against
/// 47 in the strand's gate).
/// GH #1584: the speculation's cell (`quick_spec`) leaves talky --
/// forty-seven.
/// GH #1659 (wandtraeger): the curator's porter (`curator/porter`), the
/// transfer of its wall across a rebirth -- forty-eight. MEASURED (48 against
/// 47 in the strand's gate).
/// w4 schirmrichter (#1719): talky's screen judge and its model
/// (`screen_judge`, `screen_model`) leave -- forty-six. COMPUTED in the strand
/// from the shipped tree (two cells fewer under `templates/talky/`, one
/// `talky` in this example: 48 - 2). GH #1718 (zweitrichter): the second judge
/// leaves too -- forty-five (48 - 2 - 1), measured on the stack.
const CELLS_AFTER_GROW: usize = 45;

/// Plus five from `cogny`: the brain, the cell that declares the core's own
/// errand (`cogny@4.4.0`, GH #528), the two collector cells and the split. The
/// lookup lane's brain was one until 4.4.0 and `./schemas` took its place in the
/// count, which is a coincidence of arithmetic and not a swap: one is an `llm`,
/// the other a `code` cell answering a menu question. The collector's menu clock
/// was a sixth until GH #553. MEASURED, and it moves with
/// [`CELLS_AFTER_GROW`] -- `talky`'s twelfth cell (`schemas`, GH #783) is in
/// this total too. GH #889: `cogny` carries a curator of its own, six cells more,
/// so the core adds eleven. GH #892: the core grew the talky's `splitter`, and
/// its curator a seventh cell (`schemas`), so it adds thirteen -- on top of the
/// talky's curator cell counted in [`CELLS_AFTER_GROW`]. MEASURED. GH #893
/// gives its curator an eighth (`history`): fourteen, and one more in
/// [`CELLS_AFTER_GROW`] -- forty. GH #895 a ninth (`push`): fifteen, and one
/// more in [`CELLS_AFTER_GROW`] -- forty-two. GH #896 a tenth (`handover`):
/// sixteen, and one more in [`CELLS_AFTER_GROW`] -- forty-four. MEASURED. GH #894:
/// and `./ask`, which turns the core's `ask_requester` call into its question
/// back, so the core adds seventeen -- forty-five. GH #926 gives its curator an
/// eleventh (`stats`): eighteen, and one more in [`CELLS_AFTER_GROW`] --
/// 29 + 18 = forty-seven. MEASURED. GH #949 gives each curator a twelfth
/// (`reader`): nineteen, and one more in [`CELLS_AFTER_GROW`] -- 30 + 19 =
/// forty-nine. Measured in the strand gate (50 with the probe, against 48).
/// GH #1061: plus the access hive's six cells in both counts (the checked-in
/// store and vault, and the four the instantiation grows around them).
/// GH #1247: talky's route stamp (`route`, `decide`) is in [`CELLS_AFTER_GROW`]
/// and so in this total too; `cogny` grows neither -- fifty-seven. Measured in
/// the strand's test run (58 with the probe, against 56).
/// GH #1248: talky's quick voice is in [`CELLS_AFTER_GROW`] and so in this
/// total too -- fifty-eight.
/// GH #1279: talky's screen judge and its model are in
/// [`CELLS_AFTER_GROW`] and so in this total too; `cogny` grows neither --
/// sixty. Measured in the strand's test run (61 with the probe, against 59).
/// #1398: talky's quick-voice siblings are in [`CELLS_AFTER_GROW`] too --
/// sixty-two. Measured in the strand's test run (63 with the probe, against 61).
/// GH #1447: the curator's lead and its store, in talky's curator and in
/// cogny's -- sixty-six. Measured in the strand's test run (67 with the probe,
/// against 63).
/// GH #1474: the lead leaves the curator for a hive of its own that only
/// talky wires; cogny runs without one and loses its two (`lead`,
/// `lead_state`) -- sixty-four. Measured in the strand's test run (65 with
/// the probe, against 67).
/// D54g (GH #1506): talky's second judge is in [`CELLS_AFTER_GROW`] and so in
/// this total too; `cogny` grows none -- sixty-five. COMPUTED in the strand
/// (64 + 1); no run there, the first run measures it.
/// d58-3 ballast (GH #1528): the ballast judge (`curator/relevance`) grows in
/// every curator -- talky's in [`CELLS_AFTER_GROW`], cogny's (a reference to
/// the same `curator` template) one more -- sixty-seven. COMPUTED in the
/// strand (65 + 2); the run behind the first assertion measures it.
/// D54g (GH #1564): the collector's clock (`collector/clock`) grows in every
/// collector -- talky's in [`CELLS_AFTER_GROW`], cogny's one more: +2 = the
/// clock cell of the talky and the cogny collector -- sixty-nine (70 with the
/// probe).
/// GH #1584: talky's `quick_spec` leaves, in [`CELLS_AFTER_GROW`] and so in
/// this total too -- sixty-eight.
/// GH #1659 (wandtraeger): the curator's porter grows in every curator --
/// talky's in [`CELLS_AFTER_GROW`], cogny's one more -- seventy.
/// GH #1718 (zweitrichter): talky's second judge leaves, in
/// [`CELLS_AFTER_GROW`] and so in this total too -- sixty-nine. COMPUTED in
/// the strand (70 - 1); the run behind the first assertion measures it.
/// Stack pruef: w4 schirmrichter (#1719) took talky's screen judge and its
/// model out as well -- sixty-seven (70 - 2 - 1), measured on the stack (68
/// cells with the probe against 70).
const CELLS_AFTER_COGNY: usize = 67;

fn read_json(p: &std::path::Path) -> Value {
    let raw = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    meclaw_core::serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// Copy a directory tree verbatim -- template seeds (`rules.jsonl`) travel too.
fn copy_tree(src: &std::path::Path, dst: &std::path::Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_tree(&from, &to);
        } else {
            std::fs::copy(&from, &to).unwrap();
        }
    }
}

fn patch(p: &std::path::Path, f: impl FnOnce(&mut Value)) {
    let mut v = read_json(p);
    f(&mut v);
    std::fs::write(p, meclaw_core::serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

// ═════════════════════════════════════════════════════ 1. the seed IS empty

/// The premise, measured rather than asserted in prose: what is checked in is a
/// colony config and a hive with an EMPTY graph. Not one cell, not one edge.
#[test]
fn the_seed_carries_two_files_and_not_one_cell() {
    let mut files: Vec<String> = Vec::new();
    fn walk(dir: &std::path::Path, base: &std::path::Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).expect("seed dir").flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, base, out);
            } else {
                out.push(
                    p.strip_prefix(base)
                        .expect("under seed")
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    let seed = example_path("seed");
    walk(&seed, &seed, &mut files);
    files.sort();
    assert_eq!(
        files,
        SEED_FILES.iter().map(|f| f.to_string()).collect::<Vec<_>>(),
        "the seed grew a file -- either it belongs in a template or the README lies"
    );
    let access = read_json(&seed.join("main/access/config.json"));
    assert_eq!(
        access["params"]["graph"]["edges"],
        json!([]),
        "the access marker draws NO edge: the instantiation draws the hive's own"
    );

    let hive = read_json(&seed.join("main/config.json"));
    assert_eq!(hive["cell"]["type"], json!("hive"));
    assert_eq!(
        hive["params"]["graph"]["edges"],
        json!([]),
        "the seed draws NO edge: every edge of this colony is in grow.json"
    );
}

fn assert_declaration_ships(file: &str, expected_from: &[(&str, &str)]) {
    let grow = read_json(&example_path(file));
    let named: Vec<&str> = grow["diff"]["add_nodes"]
        .as_array()
        .expect("add_nodes")
        .iter()
        .map(|n| n["template"].as_str().expect("template"))
        .collect();
    let expected: Vec<&str> = expected_from.iter().map(|(name, _)| *name).collect();
    assert_eq!(named, expected, "{file} grew a template: {named:?}");
    for (name, dir) in expected_from {
        assert!(
            repo_path(dir).join("template.json").is_file(),
            "{name}@1 is missing from the tree this test runs in"
        );
    }
}

/// `grow.json` names only templates that ship publicly -- otherwise the example
/// is a promise the open clone cannot keep.
#[test]
fn grow_json_only_names_templates_that_ship() {
    assert_declaration_ships("grow.json", &GROWN_FROM);
}

/// The same for the second step: `cogny@1` went public on 2026-08-15, so the
/// thinking core is a regular grow step and no longer a shape to look at.
#[test]
fn grow_cogny_json_only_names_templates_that_ship() {
    assert_declaration_ships("grow-cogny.json", &GROWN_FROM_COGNY);
}

/// GH #298, ruling Q11: `memory-drain` left the live stack.
///
/// This example never had a memory behind its episode edge -- the drain was a
/// decomposer feeding a `terminal`. What replaces it is the talky's own
/// per-turn route ending at that same sink: a lane that ends HERE is a decision
/// this example has not made for you, which is what `terminal@1` is for. So no
/// node grows from `memory-drain`, no edge names `./drain`, and the lane that
/// carries what was just said is talky's own `turn_write` -- written by its
/// curator since GH #889, by the collector before, and leaving `./talky` either way.
#[test]
fn grow_json_ends_the_per_turn_route_at_the_terminal() {
    let grow = read_json(&example_path("grow.json"));
    let edges = grow["diff"]["add_edges"].as_array().expect("add_edges");
    assert!(
        !edges
            .iter()
            .any(|e| e["from"] == json!("./drain") || e["to"] == json!("./drain")),
        "an edge still names ./drain -- the drain is back on the live path"
    );

    let turn_write = edges
        .iter()
        .find(|e| {
            e["condition"]
                .as_str()
                .is_some_and(|c| c.contains("hop.route == 'turn_write'"))
        })
        .expect("the per-turn route is not wired at all");
    assert_eq!(turn_write["from"], json!("./talky"));
    assert_eq!(
        turn_write["to"],
        json!("./sink"),
        "the per-turn route ends somewhere other than the terminal"
    );
}

// ════════════════════ 2. the two templates this example put into the library

/// Run a shipped script over a real stdin document, handing the script to
/// python3 **on stdin** instead of in argv.
///
/// A single argv string is capped at 128 KiB (`MAX_ARG_STRLEN`) and the shipped
/// scripts have grown to within a few KB of that line, so `python3 -c <whole
/// script>` is a harness that breaks on size rather than on behaviour (GH #279,
/// precedent 89a522e4). stdin carries the program, so the document rides inside
/// it and is put under `sys.stdin` before the script runs. From there the script
/// executes exactly as `python3 -c` ran it: same `__main__` globals, same
/// stdout, same exit status.
fn run_script_on_stdin(script: &str, stdin_doc: &str) -> std::process::Output {
    let src = format!(
        concat!(
            "import sys, io\n",
            "_script = {}\n",
            "sys.stdin = io.StringIO({})\n",
            "exec(compile(_script, 'cell', 'exec'), globals())\n"
        ),
        serde_json::to_string(script).unwrap(),
        serde_json::to_string(stdin_doc).unwrap(),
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

/// Runs a shipped `params.script_inline` against a real stdin document.
fn run_script(template_dir: &str, doc: Value) -> String {
    let cfg = read_json(&repo_path(template_dir).join("config.json"));
    let script = cfg["params"]["script_inline"]
        .as_str()
        .expect("script_inline")
        .to_string();
    let out = run_script_on_stdin(&script, &meclaw_testing::code_stdin(&doc).to_string());
    assert!(
        out.status.success(),
        "{template_dir} script exited non-zero: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("utf-8 output")
}

fn door_emission(context: Value, hop: Value) -> Value {
    let raw = run_script(
        "templates/door",
        json!({
            "header": {"context": context, "hop": hop},
            "messages": [{"origin": "user", "type": "text", "text": "hi"}],
        }),
    );
    meclaw_core::serde_json::from_str(&raw).expect("door emits json")
}

/// `door@1` does the one thing no edge can do above the first cell: it names the
/// lane. And it carries the channel identity, with a fallback, so a colony
/// without a channel notion needs no special case in its wiring.
#[test]
fn the_door_names_the_lane_and_promotes_the_channel() {
    let with_channel = door_emission(json!({"channel": "chat-1"}), json!({}));
    assert_eq!(with_channel["header"]["route"], json!("turn"));
    assert_eq!(with_channel["header"]["chat_id"], json!("chat-1"));
    assert_eq!(
        with_channel["messages"],
        json!([{"origin": "user", "type": "text", "text": "hi"}]),
        "the door touched the body -- it decides nothing about content"
    );

    let from_hop = door_emission(json!({}), json!({"chat_id": "chat-2"}));
    assert_eq!(from_hop["header"]["chat_id"], json!("chat-2"));

    let bare = door_emission(json!({}), json!({}));
    assert_eq!(
        bare["header"]["chat_id"],
        json!("default"),
        "a request without a channel must still arrive on a named lane"
    );
    assert_eq!(bare["header"]["route"], json!("turn"));
}

/// `terminal@1` swallows, and that is the whole contract: an emission would make
/// it a component, and a missing destination would dead-letter.
#[test]
fn the_terminal_swallows_every_lane() {
    for doc in [
        json!({"header": {"hop": {"route": "answer"}}, "messages": [{"type": "text", "text": "x"}]}),
        json!({"header": {"hop": {"route": "reject"}}, "messages": []}),
        json!({"header": {}, "messages": []}),
    ] {
        let raw = run_script("templates/terminal", doc);
        let out: Value = meclaw_core::serde_json::from_str(&raw).expect("terminal emits json");
        assert_eq!(
            out,
            json!([]),
            "the terminal emitted something: it is a stop, not a component"
        );
    }
}

// ══════════════════════════════════════════ 3. the seed really grows into one

fn factories() -> Vec<(String, Arc<dyn CellFactory>)> {
    vec![
        (
            "code".to_string(),
            Arc::new(CodeCellFactory) as Arc<dyn CellFactory>,
        ),
        ("store".to_string(), Arc::new(StoreCellFactory)),
        ("timer".to_string(), Arc::new(TimerCellFactory)),
        ("llm".to_string(), Arc::new(LlmCellFactory)),
        (
            "vault".to_string(),
            Arc::new(meclaw_cells::vault::VaultCellFactory),
        ),
    ]
}

/// The seed as the reader gets it, plus the template library next to it and the
/// `.env` the README asks for. Only the provider endpoints are bent -- towards
/// the mock wire, so the run costs nothing.
fn build_root(td: &tempfile::TempDir, base_url: &str) {
    let root = td.path();
    copy_tree(&example_path("seed"), root);
    for (name, dir) in GROWN_FROM
        .iter()
        .chain(GROWN_FROM_COGNY.iter())
        .chain(REFERENCED_SUB_UNITS.iter())
    {
        copy_tree(&repo_path(dir), &root.join("templates").join(name));
    }
    // The keeper's nightly close sweep, pushed to a date this run cannot reach.
    // It was a `KEEPER_NIGHT_CRON` line in the `.env` below until GH #138: the
    // schedule is a LITERAL of `session-keeper/night`'s own params now, so such
    // a line is read by nothing at all -- the sweep would fire into this run and
    // close the very generation the walkthrough opens, and nobody would say so.
    meclaw_testing::quiet_keeper_night(&root.join("templates/session-keeper"));
    // GH #889: the curator's summarizer is an `llm` cell too, so it gets the mock
    // wire as well -- the file stays free of a real provider by construction.
    for rel in [
        "templates/talky/brain/config.json",
        "templates/cogny/brain/config.json",
    ] {
        patch(&root.join(rel), |v| {
            v["params"]["base_url"] = json!(base_url)
        });
    }
    // GH #1528: the helper points every `llm` cell of the curator at the mock --
    // the summarizer and the ballast judge alike.
    curator_llm::patch_llm_cells(&root.join("templates/curator"), |v| {
        v["params"]["base_url"] = json!(base_url)
    });
    // GH #1061: the key file the vault opens itself from (0600, as the vault
    // refuses a loose one), named in `.env` by its non-secret token, and the
    // test key deposited COLD -- the vault was never woken, so `add` lays its
    // database down first (GH #1063).
    let key_file = root.join("vault.key");
    std::fs::write(&key_file, VAULT_PASSPHRASE).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&key_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    meclaw_cells::vault::user_channel::add(
        root,
        VAULT_CELL,
        "cred:openrouter",
        b"test-key",
        VAULT_PASSPHRASE,
    )
    .expect("the cold deposit into the checked-in vault");
    std::fs::write(
        root.join(".env"),
        format!(
            "MECLAW_VAULT_KEY_FILE={}\nMODEL_BRAIN=gpt-4o-mock\nMODEL_CORE=gpt-4o-mock\n",
            key_file.display()
        ),
    )
    .unwrap();
}

async fn boot(td: &tempfile::TempDir) -> ColonyHandle {
    let h = ColonyHandle::new_with_factories_at(td, factories());
    let mut registry = CellFactoryRegistry::new();
    for (name, f) in factories() {
        registry.insert(name, f);
    }
    bootstrap_from_filesystem(td.path(), &registry, &h.runtime())
        .await
        .expect("the seed must boot");
    let (ack_tx, ack_rx) = tokio::sync::oneshot::channel();
    h.inbox_tx
        .send(ColonyMsg::RescanTemplates {
            templates_root: td.path().join("templates"),
            ack: ack_tx,
        })
        .await
        .expect("rescan");
    ack_rx
        .await
        .expect("rescan ack")
        .expect("GH #440: the rescan must not have aborted");
    h
}

/// A shipped declaration, applied verbatim -- the file the reader `curl`s at
/// `/colony/mutations` is the file this test hands the colony.
async fn grow(h: &ColonyHandle, file: &str) -> meclaw_colony::mutation::MutationOutcome {
    let (ack_tx, ack_rx) = tokio::sync::oneshot::channel();
    h.inbox_tx
        .send(ColonyMsg::Mutation {
            payload: read_json(&example_path(file)),
            reply_to: None,
            trace_id: meclaw_core::Uuid::now_v7(),
            parent_message_id: meclaw_core::Uuid::now_v7(),
            ack: ack_tx,
        })
        .await
        .expect("send mutation");
    ack_rx.await.expect("mutation ack")
}

fn assert_committed(file: &str, outcome: &meclaw_colony::mutation::MutationOutcome) {
    assert!(
        matches!(
            outcome,
            meclaw_colony::mutation::MutationOutcome::Committed { .. }
        ),
        "{file} was not committed: {outcome:?}"
    );
}

async fn registry_paths(h: &ColonyHandle) -> Vec<String> {
    let (ack_tx, ack_rx) = tokio::sync::oneshot::channel();
    h.inbox_tx
        .send(ColonyMsg::ReadRegistry {
            path: None,
            path_prefix: None,
            cell_type: None,
            active: None,
            limit: 1000,
            ack: ack_tx,
        })
        .await
        .expect("read registry");
    let mut v: Vec<String> = ack_rx
        .await
        .expect("registry ack")
        .entries
        .into_iter()
        .map(|e| e.path)
        .collect();
    v.sort();
    v
}

fn turn(channel: &str, text: &str) -> Message {
    let mut ctx = meclaw_core::serde_json::Map::new();
    ctx.insert("channel".into(), json!(channel));
    MessageBuilder::new(Path::new("/door"))
        .body(Body::Inline(
            json!({"messages": [{"origin": "user", "type": "text", "text": text}]}),
        ))
        .context(ctx)
        .ttl(200)
        .build()
}

fn texts(m: &Message) -> Vec<String> {
    match &m.body {
        Body::Inline(v) => v["messages"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|t| t["text"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        Body::Blob(_) => Vec::new(),
    }
}

/// The whole claim of the example in one run.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_seed_plus_grow_json_is_a_living_agent() {
    let mock = MockOpenAI::start(vec![canned_chat_completion(
        "Berlin, and it is raining.",
        "stop",
    )])
    .await;
    let td = tempfile::TempDir::new().unwrap();
    build_root(&td, &mock.base_url);

    // --- the seed alone: the two checked-in cells of the access hive and
    // nothing else (GH #1061).
    let h = boot(&td).await;
    let before = registry_paths(&h).await;
    assert_eq!(
        before,
        vec!["/access/store".to_string(), "/access/vault".to_string()],
        "the seed booted with more than the grant half of ./access: {before:?}"
    );

    // --- ONE declaration
    let outcome = grow(&h, "grow.json").await;
    assert_committed("grow.json", &outcome);

    // --- ... and the tree is an agent
    let after = registry_paths(&h).await;
    for expected in [
        "/door",
        "/firewall/screen",
        "/firewall/rules",
        "/talky/session-keeper/stamp",
        "/talky/session-keeper/close",
        "/talky/session-keeper/sessions",
        "/talky/session-keeper/night",
        "/talky/collector/assemble",
        "/talky/collector/window",
        "/talky/dispatcher",
        "/talky/brain",
        "/talky/errors",
        "/access/invoke",
        "/access/vault",
        "/sink",
    ] {
        assert!(
            after.iter().any(|p| p == expected),
            "{expected} did not grow: {after:?}"
        );
    }
    // GH #298, ruling Q11: the drain left the live stack, so neither of its two
    // cells grows here any more.
    for gone in ["/drain/drain", "/drain/ledger"] {
        assert!(
            !after.iter().any(|p| p == gone),
            "{gone} still grows: the drain is back on the live path: {after:?}"
        );
    }
    assert_eq!(
        after.len(),
        CELLS_AFTER_GROW,
        "two checked-in cells plus forty-three instantiated ones: {after:?}"
    );

    // --- the liveness proof: one turn, all the way through.
    // The probe is test-only wiring; it watches the reply port the example
    // sends to its terminal, because a terminal that swallows leaves nothing
    // to assert.
    let (probe_tx, mut probe_rx) = mpsc::channel::<Message>(64);
    h.spawn(Path::new("/probe"), move || {
        CaptureCell::new(probe_tx.clone())
    })
    .await;
    h.add_edge(
        meclaw_core::Uuid::now_v7(),
        Path::new("/talky/collector/assemble"),
        Path::new("/probe"),
    )
    .await;

    h.send(turn("chat-1", "Where am I and what is the weather?"))
        .await;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    let mut seen: Vec<String> = Vec::new();
    let answer = loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        assert!(
            !left.is_zero(),
            "no answer reached the reply port: {seen:?}"
        );
        let Ok(Some(m)) = tokio::time::timeout(left, probe_rx.recv()).await else {
            panic!("the reply port went quiet: {seen:?}");
        };
        let t = texts(&m);
        seen.push(format!("{:?}", m.headers.hop.get("route")));
        if t.iter().any(|s| s == "Berlin, and it is raining.") {
            break m;
        }
    };
    assert_eq!(
        answer.headers.hop.get("route").and_then(|v| v.as_str()),
        Some("answer"),
        "the model's words came home on some other lane: {:?}",
        answer.headers.hop
    );
    assert!(
        answer
            .headers
            .hop
            .get("session_id")
            .and_then(|v| v.as_str())
            .is_some_and(|s| !s.is_empty()),
        "the answer carries no session id, so the keeper never stamped it: {:?}",
        answer.headers.hop
    );

    // --- the SECOND declaration, on a colony that is up and has already
    // answered: growing is not a boot-time act.
    let outcome = grow(&h, "grow-cogny.json").await;
    assert_committed("grow-cogny.json", &outcome);
    let with_core = registry_paths(&h).await;
    for expected in [
        "/cogny/brain",
        "/cogny/schemas",
        "/cogny/collector/assemble",
        "/cogny/collector/window",
        "/cogny/dispatcher",
    ] {
        assert!(
            with_core.iter().any(|p| p == expected),
            "{expected} did not grow: {with_core:?}"
        );
    }
    assert_eq!(
        with_core.len(),
        CELLS_AFTER_COGNY + 1,
        "twenty-five plus the core's fourteen (five and its curator's nine), plus the \
         test-only probe: {with_core:?}"
    );

    h.shutdown().await;
}
