//! GH #1292 -- `templates/simple-agent`, the file: a plain agent in hive form
//! (contract V-T, the turn door; V-A, the identity in its own affinity).
//!
//! What the file alone decides, without a colony: the rim lanes are exactly the
//! turn door's, the hive is sealed and drains what its memory insists on, one
//! brain thinks and every model cell names the app, the tools hive ships six
//! families and no build pair, the file tools are rooted per instance, and the
//! grants name this template only. The loop itself is pinned in
//! `simple_agent_loop.rs`.
//!
//! Guarded like every template-reading test (GH #49): a tree that does not
//! carry the template or one of its refs is skipped, never judged.

use meclaw_colony::config::{EdgeSpec, HiveParams};
use meclaw_colony::edge_table::{Edge, EdgeTable};
use meclaw_colony::mutation::required_drains::{check_required_drains, collect_required_drains};
use meclaw_colony::mutation::subtree::{check_override_params, parse_subtree};
use meclaw_colony::templates::TemplatesRegistry;
use meclaw_core::serde_json::{Value, json};
use meclaw_core::{Path, Uuid};
use meclaw_testing::override_params_on_disk;

const AGENT: &str = "/agent";

/// The model cells of the tree.
const MODEL_CELLS: [&str; 7] = [
    "brain",
    "curator/summarizer",
    "memory-hive/closer",
    "memory-hive/dialectic",
    "memory-hive/dreamer",
    "memory-hive/judge",
    "memory-hive/embed",
];

/// The six tool families the agent owns (R-SA-7).
const OWN_TOOLS: [&str; 6] = ["bash", "file", "edit", "web_fetch", "web_search", "weather"];

// ─────────────────────────────────────────────────────────────── the tree

fn repo(rel: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

fn shipped() -> bool {
    [
        "simple-agent",
        "collector",
        "curator",
        "dispatcher",
        "memory-hive",
        "access",
        "tools",
        "affinity",
    ]
    .iter()
    .all(|t| repo(&format!("templates/{t}/config.json")).is_file())
}

fn read_json(p: &std::path::Path) -> Value {
    let raw = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    meclaw_core::serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("{} does not parse: {e}", p.display()))
}

/// The template laid out the way instantiation lays it out: a `ref` directory
/// is replaced by the referenced template, its `override_params` applied
/// (GH #140, #277), and what the ref directory carries beside its marker (the
/// grants seeded under `access/store/seed`) laid over it.
fn copy_resolved(src: &std::path::Path, dst: &std::path::Path, depth: usize) {
    assert!(depth < 8, "ref chain does not end at {}", src.display());
    let marker = src.join("config.json");
    if marker.is_file() {
        let cfg = read_json(&marker);
        if cfg["cell"]["type"] == "ref" {
            let reference = cfg["cell"]["template"]
                .as_str()
                .expect("a ref names a template");
            // A pinned copy (`simple-agent@1.1.4`) is its own directory.
            let name = reference.split('@').next().unwrap_or_default();
            let pinned = repo("templates").join(reference);
            let target = if pinned.join("config.json").is_file() {
                pinned
            } else {
                repo("templates").join(name)
            };
            assert!(
                target.join("config.json").is_file(),
                "{}: `{reference}` resolves to no template in this tree",
                marker.display()
            );
            copy_resolved(&target, dst, depth + 1);
            if let Some(over) = cfg["override_params"].as_object() {
                for (cell, params) in over {
                    override_params_on_disk(&dst.join(cell), params);
                }
            }
            overlay_seed(src, dst);
            return;
        }
    }
    std::fs::create_dir_all(dst).expect("mkdir");
    for entry in std::fs::read_dir(src).expect("readable") {
        let entry = entry.expect("entry");
        let from = entry.path();
        let name = entry.file_name();
        if from.is_dir() {
            copy_resolved(&from, &dst.join(name), depth);
        } else if name == "config.json" || is_seed_row_file(src, &from) {
            std::fs::copy(&from, dst.join(name)).expect("copy");
        }
    }
}

fn is_seed_row_file(dir: &std::path::Path, file: &std::path::Path) -> bool {
    dir.file_name().is_some_and(|d| d == "seed") && file.extension().is_some_and(|e| e == "jsonl")
}

fn overlay_seed(src: &std::path::Path, dst: &std::path::Path) {
    for entry in std::fs::read_dir(src).expect("readable") {
        let from = entry.expect("entry").path();
        if from.is_dir() {
            let to = dst.join(from.file_name().expect("a name"));
            std::fs::create_dir_all(&to).expect("mkdir");
            overlay_seed(&from, &to);
        } else if is_seed_row_file(src, &from) {
            std::fs::copy(&from, dst.join(from.file_name().expect("a name"))).expect("copy");
        }
    }
}

fn configs_under(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("readable") {
        let p = entry.expect("entry").path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != "seed") {
                configs_under(&p, out);
            }
        } else if p.file_name().is_some_and(|n| n == "config.json") {
            out.push(p);
        }
    }
}

/// `(path relative to the agent, config)` of every cell of the instantiated tree.
fn cells_of(agent: &std::path::Path) -> Vec<(String, Value)> {
    let mut files = Vec::new();
    configs_under(agent, &mut files);
    let mut out: Vec<(String, Value)> = files
        .into_iter()
        .map(|f| {
            let rel = f
                .parent()
                .expect("a cell directory")
                .strip_prefix(agent)
                .expect("under the agent")
                .to_string_lossy()
                .replace('\\', "/");
            (rel, read_json(&f))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn agent_config() -> Value {
    read_json(&repo("templates/simple-agent/config.json"))
}

fn instantiated() -> (tempfile::TempDir, std::path::PathBuf) {
    instantiated_from("templates/simple-agent")
}

fn instantiated_from(template: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let td = tempfile::TempDir::new().expect("tempdir");
    let agent = td.path().join("main/agent");
    copy_resolved(&repo(template), &agent, 0);
    (td, agent)
}

fn routes(lanes: &Value) -> Vec<String> {
    lanes
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|l| l["route"].as_str().map(str::to_string))
        .collect()
}

/// The single-quoted routes a condition names in `hop.route == '<r>'`.
fn named_routes(condition: &str) -> Vec<String> {
    condition
        .split("hop.route == '")
        .skip(1)
        .filter_map(|s| s.split('\'').next().map(str::to_string))
        .collect()
}

fn abs(base: &str, endpoint: &str) -> String {
    match endpoint {
        "." => base.to_string(),
        other => format!("{base}/{}", other.trim_start_matches("./")),
    }
}

fn table_of(base: &str, specs: &[EdgeSpec]) -> EdgeTable {
    let mut t = EdgeTable::new();
    for spec in specs {
        t.insert(Edge {
            id: Uuid::now_v7(),
            from: Path::new(&abs(base, &spec.from)),
            to: Path::new(&abs(base, &spec.to)),
            condition: spec.condition.as_ref().map(|src| {
                meclaw_colony::cel_eval::parse_condition(src)
                    .unwrap_or_else(|e| panic!("condition {src:?}: {e}"))
            }),
            modifier: spec.modifier.as_ref().map(|m| {
                meclaw_colony::cel_eval::parse_modifier(m)
                    .unwrap_or_else(|(k, e)| panic!("modifier {k}: {e}"))
            }),
            is_default: spec.is_default,
            lane: spec.lane.clone(),
            tap: spec.tap,
        });
    }
    t
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

// ═══════════════════════════════════════════════════════ the file

#[test]
fn simple_agent_is_sealed_and_speaks_the_turn_door() {
    if !shipped() {
        return;
    }
    let cfg = agent_config();
    let params = &cfg["params"];
    assert_eq!(params["ports"], json!([]), "the agent is sealed");
    let accepts = routes(&params["contract"]["accepts"]);
    let emits = routes(&params["contract"]["emits"]);
    assert_eq!(
        sorted(accepts.clone()),
        sorted(
            [
                "turn",
                "tool_result",
                "close",
                "in_pack",
                "in_model",
                // GH #1353: a params-only update for one cell of the agent.
                "in_params",
                "mutation_committed",
                "in_sealed",
                "in_briefing",
                "in_propose_ack",
                "in_conversations",
                "in_note"
            ]
            .map(str::to_string)
            .to_vec()
        ),
        "accepts exactly the turn door (V-T) and the colony's lanes (@2)"
    );
    assert_eq!(
        sorted(emits.clone()),
        sorted(
            [
                "answer",
                "calls",
                "close_report",
                "model_refused",
                "error",
                "credential_request",
                "pack_ack",
                "brief",
                "affinity_propose",
                "conversations",
                // D58 note (GH #1477): the curator's answer to a note's sender.
                "note_receipt",
                // GH #1353: the answer of the cell an `in_params` update named.
                "params_applied",
                "params_refused",
            ]
            .map(str::to_string)
            .to_vec()
        ),
        "emits exactly the turn door (V-T) and the colony's lanes (@2)"
    );
    let hp: HiveParams =
        meclaw_core::serde_json::from_value(params.clone()).expect("the agent's params parse");
    for e in &hp.graph.edges {
        let named = named_routes(e.condition.as_deref().unwrap_or(""));
        if e.from == "." {
            for r in &named {
                assert!(
                    accepts.contains(r),
                    "the door {} -> {} opens the undeclared lane {r}",
                    e.from,
                    e.to
                );
            }
        }
        if e.to == "." {
            let leaves: Vec<String> = e
                .modifier
                .as_ref()
                .and_then(|m| m.set_hop.get("route"))
                .map(|r| vec![r.trim_matches('\'').to_string()])
                .unwrap_or(named);
            for r in &leaves {
                assert!(
                    emits.contains(r),
                    "the exit {} -> . carries the undeclared lane {r}",
                    e.from
                );
            }
        }
    }
    // Every accepts lane names a drain, and every lane the agent draws into
    // its memory hive is drained.
    let drained: Vec<String> = params["required_drains"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|d| d["accepts"].as_str().map(str::to_string))
        .collect();
    for lane in ["turn", "tool_result", "close", "in_model", "in_pack"] {
        assert!(drained.contains(&lane.to_string()), "a drain for {lane}");
    }
    let (td, _agent) = instantiated();
    std::fs::write(
        td.path().join("main/config.json"),
        r#"{"cell":{"type":"hive"}}"#,
    )
    .expect("root");
    let hives = [
        Path::new("/agent"),
        Path::new("/agent/memory-hive"),
        Path::new("/agent/tools"),
    ];
    let reqs = collect_required_drains(td.path(), hives.iter());
    assert!(!reqs.is_empty(), "the hives declare their drains");
    let table = table_of(AGENT, &hp.graph.edges);
    if let Err(e) = check_required_drains(&reqs, &table) {
        panic!("the agent leaves a lane undrained: {e:?}");
    }
}

#[test]
fn simple_agent_has_one_thinking_llm_and_app_id_on_every_model_cell() {
    if !shipped() {
        return;
    }
    let (_td, agent) = instantiated();
    let cells = cells_of(&agent);
    let thinking: Vec<String> = cells
        .iter()
        .filter(|(rel, cfg)| {
            cfg["cell"]["type"] == "llm"
                && !rel.starts_with("curator/")
                && !rel.starts_with("memory-hive/")
        })
        .map(|(rel, _)| rel.clone())
        .collect();
    assert_eq!(
        thinking,
        vec!["brain".to_string(), "strong".to_string()],
        "the brain and its second (`strong`, plan A2), nothing else thinks"
    );
    let mut wrong = Vec::new();
    let llms: Vec<&(String, Value)> = cells
        .iter()
        .filter(|(_, c)| c["cell"]["type"] == "llm")
        .collect();
    assert!(
        llms.len() >= 6,
        "the brain, the summarizer, four memory cells"
    );
    for (rel, cfg) in &llms {
        for key in ["x_title", "http_referer"] {
            if !cfg["params"][key].as_str().is_some_and(|v| !v.is_empty()) {
                wrong.push(format!("{rel}: {key} = {}", cfg["params"][key]));
            }
        }
    }
    let embed = cells
        .iter()
        .find(|(rel, _)| rel == "memory-hive/embed")
        .expect("the memory's embedder");
    let script = embed.1["params"]["script_inline"].as_str().unwrap_or("");
    for header in ["\"X-Title\"", "\"HTTP-Referer\""] {
        if !script.contains(header) {
            wrong.push(format!("memory-hive/embed sends no {header}"));
        }
    }
    assert!(wrong.is_empty(), "attribution:\n{}", wrong.join("\n"));
}

#[test]
fn simple_agent_ships_the_six_tool_families_and_no_build_pair() {
    if !shipped() {
        return;
    }
    let collector = read_json(&repo("templates/simple-agent/collector/config.json"));
    let asked: Vec<String> = collector["override_params"]["assemble"]["tools"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    assert!(
        !asked.contains(&"*".to_string()),
        "`*` brings the build pair: {asked:?}"
    );
    for build in ["build_topology", "apply_manifest"] {
        assert!(
            !asked.contains(&build.to_string()),
            "the menu never asks for {build}: {asked:?}"
        );
    }
    for t in OWN_TOOLS {
        assert!(asked.contains(&t.to_string()), "the menu asks for {t}");
    }
    let cfg = agent_config();
    let hp: HiveParams =
        meclaw_core::serde_json::from_value(cfg["params"].clone()).expect("params parse");
    let mut served = Vec::new();
    for e in &hp.graph.edges {
        let cond = e.condition.as_deref().unwrap_or("");
        for build in ["build_topology", "apply_manifest", "in_build_result"] {
            assert!(!cond.contains(build), "no edge for {build}: {cond}");
        }
        if e.from == "./dispatcher" && e.to == "./tool_gate" {
            served.extend(
                cond.split("hop.tool_name == '")
                    .skip(1)
                    .filter_map(|s| s.split('\'').next().map(str::to_string)),
            );
        }
        if e.to == "./tools" || e.from == "./tools" {
            assert!(
                !e.is_default,
                "no default edge into or out of the tools hive"
            );
        }
    }
    assert_eq!(
        sorted(served),
        sorted(OWN_TOOLS.map(str::to_string).to_vec()),
        "the dispatcher sends exactly the six families to the tools hive, through the gate"
    );
}

#[test]
fn simple_agent_roots_files_in_its_own_tools_workspace() {
    if !shipped() {
        return;
    }
    // Two instances: the root of each is a directory of ITS tools hive.
    let (_ta, a) = instantiated();
    let (_tb, b) = instantiated();
    let root_of = |agent: &std::path::Path| -> Vec<std::path::PathBuf> {
        ["file", "edit"]
            .iter()
            .map(|c| {
                let cfg = read_json(&agent.join("tools").join(c).join("config.json"));
                let base = cfg["params"]["base_path"]
                    .as_str()
                    .expect("a base path")
                    .to_string();
                assert!(
                    !base.is_empty()
                        && !std::path::Path::new(&base).is_absolute()
                        && !base.contains(".."),
                    "{c}: the shipped root stays inside the tools hive: {base:?}"
                );
                agent.join("tools").join(base)
            })
            .collect()
    };
    let (ra, rb) = (root_of(&a), root_of(&b));
    assert_eq!(ra[0], ra[1], "file and edit share one root");
    assert_ne!(ra[0], rb[0], "two instances, two roots");
    // An instance moves the root through `tools/file` and `tools/edit`: the
    // nested cells of the ref are addressable, the param is admitted.
    let registry = TemplatesRegistry::from_entries(Vec::new());
    let parsed = parse_subtree(&a, &registry).expect("the agent parses");
    let version = read_json(&repo("templates/simple-agent/template.json"))["version"]
        .as_str()
        .expect("a version")
        .to_string();
    for c in ["tools/file", "tools/edit"] {
        let cell = parsed
            .cells
            .iter()
            .find(|x| x.rel_path == c)
            .unwrap_or_else(|| panic!("a cell {c}"));
        check_override_params(
            cell,
            Some(c),
            &format!("simple-agent@{version}"),
            &json!({"base_path": "elsewhere"}),
        )
        .unwrap_or_else(|why| panic!("{c}.base_path is admitted: {why:?}"));
        override_params_on_disk(&a.join(c), &json!({"base_path": "elsewhere"}));
    }
    let moved = root_of(&a);
    assert_eq!(moved[0], moved[1], "both moved together");
    assert_ne!(moved[0], ra[0], "the override moved the root");
}

/// `simple-agent@1` only (R-SA-37): the frozen `@1.1.4` seeds its own
/// grants. `@2` names none (`simple_agent_2_colony.rs`).
#[test]
fn simple_agent_1_grants_name_only_template_simple_agent() {
    if !shipped() || !repo("templates/simple-agent@1.1.4/config.json").is_file() {
        return;
    }
    let (_td, agent) = instantiated_from("templates/simple-agent@1.1.4");
    let cells = cells_of(&agent);
    let grants = std::fs::read_to_string(agent.join("access/store/seed/grants.jsonl"))
        .expect("the agent seeds its grants");
    let mut wrong = Vec::new();
    for line in grants.lines().skip(1) {
        let row: Value = meclaw_core::serde_json::from_str(line).expect("a grant row");
        let id = row["grant_id"].as_str().unwrap_or("");
        let who = row["requester"].as_str().unwrap_or("");
        if !id.starts_with("grant:openrouter@template-simple-agent/")
            || !who.starts_with("agent:simple-agent/")
            || row["subject"] != "template:simple-agent"
        {
            wrong.push(format!("foreign grant row: {line}"));
        }
    }
    for cell in MODEL_CELLS {
        let (_, cfg) = cells
            .iter()
            .find(|(rel, _)| rel == cell)
            .unwrap_or_else(|| panic!("no cell {cell}"));
        let grant = cfg["params"]["credential_grant_id"].as_str().unwrap_or("");
        if grant.is_empty() || !grants.contains(&format!("\"grant_id\": \"{grant}\"")) {
            wrong.push(format!("{cell}: grant {grant:?} not seeded"));
        }
    }
    // The requester an edge stamps is the one the grant names.
    let cfg = read_json(&repo("templates/simple-agent@1.1.4/config.json"));
    for e in cfg["params"]["graph"]["edges"].as_array().expect("edges") {
        if let Some(req) = e["modifier"]["set_context"]["requester"].as_str() {
            let req = req.trim_matches('\'');
            if !grants.contains(&format!("\"requester\": \"{req}\"")) {
                wrong.push(format!("edge {} stamps unknown requester {req}", e["from"]));
            }
        }
    }
    let raw =
        std::fs::read_to_string(repo("templates/simple-agent@1.1.4/config.json")).expect("raw");
    for foreign in ["template-npc", "agent:npc/"] {
        if raw.contains(foreign) {
            wrong.push(format!("the hive names {foreign}"));
        }
    }
    assert!(wrong.is_empty(), "grants:\n{}", wrong.join("\n"));
}

#[test]
fn the_door_knows_the_tools_the_collector_asks_for() {
    if !shipped() {
        return;
    }
    let names = |v: &Value| -> Vec<String> {
        let mut out: Vec<String> = v
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        out.sort();
        out
    };
    let collector = read_json(&repo("templates/simple-agent/collector/config.json"));
    let door = read_json(&repo("templates/simple-agent/door/config.json"));
    assert_eq!(
        names(&door["params"]["own_tools"]),
        names(&collector["override_params"]["assemble"]["tools"]),
        "one list: the door drops exactly the names the menu asks for"
    );
}

/// The code cells of the agent that run rarely and keep no child between
/// their messages (GH #1292, R-SA-10): the schema answers the collector asks
/// once at boot, the night's close, dream and entity passes, the operator
/// reads. A warm child of each would stand 30 minutes after its last job (GH
/// #1276). Two are turn cells elsewhere and go `cold` here through the ref
/// markers (`MARKED_COLD`); the other six run rarely everywhere and ship
/// `cold` from their own template since GH #1294. The README names all eight.
/// `@2` carries no affinity and no access (R-SA-37): their rare cells are the
/// colony's.
/// The rare cells a ref marker sets cold here; the tool cells are the
/// families `tools_enabled` leaves off by default (`weather`) or this agent
/// never offers (the build pair, R-SA-18).
const MARKED_COLD: [&str; 5] = [
    "memory-hive/close-glue",
    "memory-hive/entity-glue",
    "tools/weather",
    "tools/build-draft",
    "tools/build-apply",
];
const COLD_RARE: [&str; 11] = [
    "curator/schemas",
    "curator/stats",
    "memory-hive/close-glue",
    "memory-hive/dream-glue",
    "memory-hive/entity-glue",
    "memory-hive/recur",
    "memory-hive/schemas",
    "tools/schemas",
    "tools/weather",
    "tools/build-draft",
    "tools/build-apply",
];

#[test]
fn simple_agent_runs_its_rare_code_cells_cold_and_its_turn_road_as_shipped() {
    if !shipped() {
        return;
    }
    let (_td, agent) = instantiated();
    let code: Vec<(String, Value)> = cells_of(&agent)
        .into_iter()
        .filter(|(_, cfg)| cfg["cell"]["type"] == "code")
        .collect();
    let mode = |cfg: &Value| {
        cfg["params"]["runner_mode"]
            .as_str()
            .unwrap_or("cold")
            .to_string()
    };
    for cell in COLD_RARE {
        let (_, cfg) = code
            .iter()
            .find(|(rel, _)| rel == cell)
            .unwrap_or_else(|| panic!("{cell}: a code cell of the agent"));
        assert_eq!(
            mode(cfg),
            "cold",
            "{cell}: a rare cell runs cold in the agent"
        );
    }
    let shipped = |rel: &str| -> (String, Value) {
        if rel == "door" || rel == "splitter" || rel == "tool_gate" || rel == "enrol" {
            let row = format!("simple-agent/{rel}");
            let cfg = read_json(&repo(&format!("templates/{row}/config.json")));
            (row, cfg)
        } else {
            let cfg = read_json(&repo(&format!("templates/{rel}/config.json")));
            (rel.to_string(), cfg)
        }
    };
    // GH #1294: a marker sets only a cell its own template ships warm; the
    // eight that run rarely everywhere ship cold and carry no marker here.
    for cell in COLD_RARE {
        let (_, shipped_cfg) = shipped(cell);
        assert_eq!(
            mode(&shipped_cfg) != "cold",
            MARKED_COLD.contains(&cell),
            "{cell}: a ref marker sets it cold exactly when its template ships it warm"
        );
    }
    // Each cold cell has its written reason (RUNNER-MODES.md: `cold` only with
    // a reason) in the README's runner-mode section.
    let readme = std::fs::read_to_string(repo("templates/simple-agent/README.md")).expect("README");
    let section = readme
        .split("## Runner modes")
        .nth(1)
        .and_then(|s| s.split("\n## ").next())
        .expect("a `## Runner modes` section");
    // Every other code cell keeps the mode its own template ships: the turn
    // road (door, splitter, collector, dispatcher, curator, recall, embed, the
    // credential door) never starts a child per message; a cold one runs
    // rarely and the README's runner-mode section names it.
    for (rel, cfg) in &code {
        if COLD_RARE.contains(&rel.as_str()) {
            continue;
        }
        let (_, shipped_cfg) = shipped(rel);
        assert_eq!(
            mode(cfg),
            mode(&shipped_cfg),
            "{rel}: keeps its shipped mode"
        );
        if mode(cfg) == "cold" {
            assert!(
                section.contains(&format!("`{rel}`")),
                "{rel}: no turn-road cell runs cold"
            );
        }
    }
    for cell in COLD_RARE {
        assert!(
            section.contains(&format!("`{cell}`")),
            "{cell}: the README's runner-mode section names it and why"
        );
    }
}

/// GH #1564, OR-54g-275 (A): the clock that wakes a turn short of its route
/// stamp hands back `speaker` and `turn_round`, so it declares
/// `contract.parks_context` -- a privilege no app may carry (OR-NL-187), and
/// apps embed simple-agent. simple-agent therefore pins the collector without
/// the clock (`collector@7.0.1`, frozen beside the living one): its turns never
/// wait for a stamp, so nothing has to wake them.
#[test]
fn simple_agent_keeps_the_collector_without_the_wake() {
    if !shipped() {
        return;
    }
    let (_td, agent) = instantiated();
    let cells = cells_of(&agent);
    let assemble = cells
        .iter()
        .find(|(rel, _)| rel == "collector/assemble")
        .map(|(_, cfg)| cfg)
        .expect("collector/assemble: a cell of the agent");
    assert_eq!(
        assemble["params"]["route_wait_ms"],
        json!(0),
        "collector/assemble: a turn of simple-agent never waits for its route stamp"
    );
    assert!(
        !cells.iter().any(|(rel, _)| rel == "collector/clock"),
        "simple-agent carries no `collector/clock`"
    );
    let hive = cells
        .iter()
        .find(|(rel, _)| rel == "collector")
        .map(|(_, cfg)| cfg)
        .expect("collector: the hive of the agent");
    let edges = hive["params"]["graph"]["edges"]
        .as_array()
        .expect("the collector hive draws edges");
    let on_clock: Vec<&Value> = edges
        .iter()
        .filter(|e| e["from"] == "./clock" || e["to"] == "./clock")
        .collect();
    assert!(
        on_clock.is_empty(),
        "simple-agent's collector draws no edge at a clock: {on_clock:?}"
    );
    let privileged: Vec<&String> = cells
        .iter()
        .filter(|(_, cfg)| cfg["contract"]["parks_context"] == json!(true))
        .map(|(rel, _)| rel)
        .collect();
    assert!(
        privileged.is_empty(),
        "no cell of simple-agent declares `contract.parks_context` (OR-NL-187): {privileged:?}"
    );
}

// ───────────────────────────── the frozen affinity (W4 abnehmer, GH #1713)

/// The frozen affinity the frozen `simple-agent@1.1.4` keeps (affinity 4.0.0
/// takes entries instead of a whole document; the 1.x door still enrols with
/// `upsert_entity` and an `aieos` document).
const FROZEN_AFFINITY: &str = "affinity@3.13.0";

/// W4 abnehmer (#1713): `simple-agent@1.1.4` pins `affinity@3.13.0`, the tree
/// ships that number as a frozen directory, and the instantiated agent resolves
/// its `./affinity` there -- a gate that still takes the whole-document
/// `upsert_entity` the frozen door sends -- not at the living line.
#[test]
fn the_frozen_simple_agent_still_enrols_at_its_frozen_affinity() {
    if !shipped() || !repo("templates/simple-agent@1.1.4/config.json").is_file() {
        return;
    }
    let pin = read_json(&repo("templates/simple-agent@1.1.4/affinity/config.json"));
    assert_eq!(
        pin["cell"]["template"], FROZEN_AFFINITY,
        "the frozen simple-agent stays on its frozen affinity"
    );
    let frozen = repo(&format!("templates/{FROZEN_AFFINITY}"));
    let decl = read_json(&frozen.join("template.json"));
    assert_eq!(
        (decl["name"].as_str(), decl["version"].as_str()),
        (
            Some("affinity"),
            FROZEN_AFFINITY.split_once('@').map(|(_, number)| number)
        ),
        "the frozen directory declares its own name and number"
    );
    let door = std::fs::read_to_string(repo("templates/simple-agent@1.1.4/door/config.json"))
        .expect("the frozen door");
    assert!(
        door.contains("upsert_entity") && door.contains("aieos"),
        "the frozen door enrols with a whole document"
    );
    let (_td, agent) = instantiated_from("templates/simple-agent@1.1.4");
    for cell in ["gate", "store", "brief", "push", "porter"] {
        let mut got = read_json(&agent.join("affinity").join(cell).join("config.json"));
        let mut want = read_json(&frozen.join(cell).join("config.json"));
        // The ref's `override_params` (runner_mode) is the only difference.
        got["params"]["runner_mode"] = Value::Null;
        want["params"]["runner_mode"] = Value::Null;
        assert_eq!(got, want, "affinity/{cell} resolves to {FROZEN_AFFINITY}");
    }
    let gate = std::fs::read_to_string(frozen.join("gate/config.json")).expect("gate");
    assert!(
        gate.contains("upsert_entity"),
        "the frozen gate takes the document"
    );
}

/// W4 abnehmer (#1713): the cascade never raises a pin that names a frozen
/// number (`scripts/pipeline/versions.py`), so every live pin on
/// `affinity@3.13.0` is raised by hand. Outside the frozen directories, every
/// `"affinity@<x.y.z>"` in `templates/` and `examples/` names the living
/// affinity, and none names the frozen one. Red until the living affinity is
/// 4.0.0 (the merge of the akte bundle gives that number).
#[test]
fn no_live_pin_is_left_on_the_frozen_affinity() {
    if !shipped() || !repo("templates").is_dir() || !repo("examples").is_dir() {
        eprintln!("SKIP: templates/ or examples/ is not in this tree");
        return;
    }
    let living = read_json(&repo("templates/affinity/template.json"))["version"]
        .as_str()
        .expect("a version")
        .to_string();
    let frozen = read_json(&repo(&format!("templates/{FROZEN_AFFINITY}/template.json")))["version"]
        .as_str()
        .expect("a frozen version")
        .to_string();
    fn jsons(dir: &std::path::Path, top: bool, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("readable") {
            let p = entry.expect("entry").path();
            if p.is_dir() {
                // A frozen version directory keeps its pins (`<name>@<x.y.z>`).
                if top
                    && p.file_name()
                        .is_some_and(|n| n.to_string_lossy().contains('@'))
                {
                    continue;
                }
                jsons(&p, false, out);
            } else if p.extension().is_some_and(|e| e == "json") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    jsons(&repo("templates"), true, &mut files);
    jsons(&repo("examples"), false, &mut files);
    let needle = "\"affinity@";
    let mut wrong = Vec::new();
    let mut seen = 0;
    for f in files {
        let raw = std::fs::read_to_string(&f).expect("a json file");
        for (at, _) in raw.match_indices(needle) {
            let ver: String = raw[at + needle.len()..]
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            seen += 1;
            if ver != living || ver == frozen {
                wrong.push(format!("{}: affinity@{ver}", f.display()));
            }
        }
    }
    assert!(seen > 0, "the member and the example pin affinity");
    assert!(
        wrong.is_empty(),
        "live pins not on the living affinity@{living}:\n{}",
        wrong.join("\n")
    );
}

/// Strang abnehmer (#1713, affinity 4.0.0) -- the answer of affinity's `list`
/// keeps its form across the move from a document to entries.
///
/// `presenter/stage` reads the screen topic `people` off that answer and is
/// not rebuilt for affinity 4: its candidates ask `{"op": "list"}`, take the
/// rows under `people`, bind `$.name` per row and `people.0` as the card
/// (`person.name`). So the answer is `{op: "list", ok: true, people: [{name}]}`
/// -- one key per person, the name made of the released `name` entries.
///
/// Driven through the SHIPPED `affinity/brief` over stdin, one phase per run,
/// against a store double that answers every read generically and holds no
/// `aieos` column (a read of one fails, the way the real store refuses an
/// unknown column). The person is invented.
mod list_shape {
    use meclaw_core::serde_json::{self, Value, json};
    use meclaw_testing::{emit_all, shipped_script};

    const BRIEF: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../templates/affinity/brief/config.json"
    );
    const STAGE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../templates/presenter/stage/config.json"
    );

    const ASKER: &str = "agent:sam";
    const SUBJECT: &str = "entity:jonas";

    fn read(path: &str) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).expect("readable")).expect("json")
    }

    fn params() -> Value {
        let mut p = read(BRIEF)["params"].clone();
        p.as_object_mut().expect("params").remove("script_inline");
        p
    }

    /// The store: one person, its name entries, a release of `entry:name`.
    fn tables() -> Vec<(&'static str, Vec<Value>)> {
        let name = |id: &str, part: &str, text: &str| {
            json!({"id": id, "entity_ref": SUBJECT, "class": "name",
               "value": json!({"part": part, "text": text}).to_string(),
               "origin": "said", "status": "valid",
               "audience_set": json!([ASKER]).to_string(),
               "release": "companion", "purpose": json!(["conduct"]).to_string(),
               "supersedes": "", "superseded_by": "", "valid_from": "",
               "valid_until": "", "expires_at": "",
               "recorded_at": "2026-11-10T10:00:00Z"})
        };
        vec![
            (
                "entities",
                vec![
                    json!({"entity_id": SUBJECT, "kind": "person", "display_name": "Jonas Berg",
                        "status": "active", "mx": "{}",
                        "recorded_at": "2026-11-01T00:00:00Z"}),
                ],
            ),
            (
                "disclosure",
                vec![
                    json!({"id": "d1", "entity_id": SUBJECT, "field_path": "entry:name",
                        "mode": "share", "decided_at": "2026-11-01T00:00:00Z",
                        "audience": "*", "audience_set": null}),
                ],
            ),
            (
                "entries",
                vec![
                    name("en-000000000001", "first", "Jonas"),
                    name("en-000000000002", "last", "Berg"),
                ],
            ),
            ("trust", vec![]),
        ]
    }

    fn matches(row: &Value, filter: &Value) -> bool {
        let Some(filter) = filter.as_object() else {
            return true;
        };
        filter.iter().all(|(col, want)| {
            let have = row.get(col).cloned().unwrap_or(Value::Null);
            match want.get("in").and_then(Value::as_array) {
                Some(any) => any.contains(&have),
                None => &have == want,
            }
        })
    }

    /// A generic read: filter and project; a column the table lacks fails.
    fn answer(op: &Value) -> Value {
        if op["operation"] == "traverse" {
            return json!([]);
        }
        assert_eq!(op["operation"], "select", "an unexpected store call: {op}");
        let table = op["table"].as_str().unwrap_or_default();
        let rows = tables()
            .into_iter()
            .find(|(t, _)| *t == table)
            .unwrap_or_else(|| panic!("the list read an unknown table: {op}"))
            .1;
        let cols: Vec<String> = op["columns"]
            .as_array()
            .map(|c| {
                c.iter()
                    .filter_map(|c| c.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        Value::Array(
            rows.into_iter()
                .filter(|r| matches(r, &op["where"]))
                .map(|r| {
                    if cols.is_empty() {
                        return r;
                    }
                    let mut out = json!({});
                    for c in &cols {
                        out[c] = r
                            .get(c)
                            .unwrap_or_else(|| panic!("`{table}` holds no column `{c}`: {op}"))
                            .clone();
                    }
                    out
                })
                .collect(),
        )
    }

    /// `{"op": "list"}` on `in_brief`, run to its answer.
    fn list() -> Value {
        let mut doc = json!({
            "target": "/m/affinity/brief", "ttl": 64, "params": params(),
            "header": {"hop": {"route": "in_brief"},
                       "context": {"asker": ASKER, "audience_set": json!([ASKER]).to_string()}},
            "messages": [{"origin": "assistant", "type": "tool_call", "id": "c1",
                          "text": "{\"op\": \"list\"}"}],
        });
        for _ in 0..16 {
            let out = emit_all(&shipped_script(BRIEF), &doc);
            if let Some(a) = out.iter().find(|m| m["header"]["route"] == "answer") {
                return a.clone();
            }
            let asked: Vec<&Value> = out
                .iter()
                .filter(|m| {
                    m["header"]["route"] == "astore"
                        && m["header"]["phase"].as_str() != Some("audit")
                })
                .collect();
            assert_eq!(asked.len(), 1, "one store read per phase: {out:#?}");
            let h = &asked[0]["header"];
            let op: Value = serde_json::from_str(
                asked[0]["messages"][0]["text"]
                    .as_str()
                    .expect("a store op"),
            )
            .expect("json");
            doc = json!({
                "target": "/m/affinity/brief", "ttl": 64, "params": params(),
                "header": {"hop": {"route": "result", "operation": op["operation"]},
                           "context": {"affinity_origin": "brief", "aff_phase": h["phase"],
                                       "aff_subject": h["subject"], "aff_audience": h["audience"],
                                       "aff_channel": h["channel"], "aff_slots": h["slots"],
                                       "aff_carry": h["carry"], "aff_subscriber": h["subscriber"]}},
                "messages": [{"origin": "tool", "type": "tool_result", "id": "s",
                              "text": answer(&op).to_string()}],
            });
        }
        panic!("the list never answered");
    }

    /// Every candidate of the screen topic `people`, wherever the stage lists it.
    fn people_candidates(v: &Value, out: &mut Vec<Value>) {
        match v {
            Value::Object(o) => {
                if o.get("topic").and_then(Value::as_str) == Some("people")
                    && let Some(c) = o.get("candidates").and_then(Value::as_array)
                {
                    out.extend(c.iter().cloned());
                }
                o.values().for_each(|x| people_candidates(x, out));
            }
            Value::Array(a) => a.iter().for_each(|x| people_candidates(x, out)),
            _ => {}
        }
    }

    #[test]
    fn the_list_answer_keeps_its_shape() {
        if !std::path::Path::new(BRIEF).is_file() || !std::path::Path::new(STAGE).is_file() {
            return;
        }
        // The reader's half: what the stage takes from the answer.
        let mut candidates = Vec::new();
        people_candidates(&read(STAGE), &mut candidates);
        assert!(!candidates.is_empty(), "the stage shows `people`");
        for c in &candidates {
            let source = &c["source"];
            assert_eq!(source["read"], "affinity", "{c}");
            assert_eq!(
                source["body"]["messages"][0]["text"], "{\"op\": \"list\"}",
                "{c}"
            );
            match c["key"].as_str() {
                Some("known") => {
                    assert_eq!(source["rows"], "people", "{c}");
                    assert_eq!(c["children"][0]["bind"]["k"], "$.name", "{c}");
                }
                Some("person") => {
                    assert_eq!(source["value"], "people.0", "{c}");
                    assert_eq!(c["bind"]["title"], "person.name", "{c}");
                }
                other => panic!("a candidate the pin does not know: {other:?} {c}"),
            }
        }
        // The writer's half: the answer the brief gives on entries.
        let a = list();
        assert_eq!(a["op"], "list", "{a:#}");
        assert_eq!(a["ok"], true, "{a:#}");
        assert_eq!(a["people"], json!([{"name": "Jonas Berg"}]), "{a:#}");
    }
}
