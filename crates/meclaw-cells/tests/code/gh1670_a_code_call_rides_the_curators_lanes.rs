//! GH #1670 (D78 code mode, R-78-3 Nr. 2, R-W3-2) -- the roads of the `code`
//! tool and of the calls a script makes from inside the curator, as the
//! shipped edges draw them.
//!
//! The tool `code` belongs to the curator. The dispatcher hands a call of that
//! name to the curator over an edge of its own (the `history_*` pattern), the
//! curator's `./policy` runs the script, and every call the script makes
//! leaves `./policy` as an INNER call: route `tool`, the flat name of the
//! operation on `hop.tool_name`, its own id on `hop.tool_call_id`, and the mark
//! `hop.code_mark` (the id of the `code` call it belongs to). The composite's
//! exit edge lifts the mark into the context; past that rim the call travels
//! the road of any other call, so the level above stamps the CALLER: a script
//! of talky calls as talky, one of cogny as cogny. The result comes home under
//! its mark to the curator (`in_code_result`), never to the collector. An inner
//! `history_*` call never leaves the curator hive.
//!
//! What is measured here is the WIRING, statically, through the colony's own
//! two-phase `apply_edges` over the shipped graphs (the walk of
//! `gh823_no_recall_key_leaves_the_memory_hive.rs`): the script that runs in
//! `./policy` is not this file's subject -- every pin starts at the message
//! `./policy` (or a tool) emits and follows it to where the edges take it.

use meclaw_colony::config::{EdgeSpec, HiveParams};
use meclaw_colony::edge_table::{Edge, EdgeTable, apply_edges};
use meclaw_core::serde_json::{Map, Value};
use meclaw_core::{Headers, Path, Uuid};

const GEN: &str = "/m/assistants/scribe";

fn repo(rel: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

fn read_json(rel: &str) -> Value {
    let p = repo(rel);
    let raw = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    meclaw_core::serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn hive_edges(rel: &str) -> Vec<EdgeSpec> {
    let params = read_json(rel)
        .get("params")
        .cloned()
        .unwrap_or_else(|| panic!("{rel}: no params"));
    let params: HiveParams = meclaw_core::serde_json::from_value(params)
        .unwrap_or_else(|e| panic!("{rel}: params: {e}"));
    params.graph.edges
}

fn abs(base: &str, endpoint: &str) -> String {
    match endpoint {
        "." => base.to_string(),
        other => format!("{base}/{}", other.trim_start_matches("./")),
    }
}

fn add_edges(table: &mut EdgeTable, base: &str, rel: &str) {
    for spec in hive_edges(rel) {
        let condition = spec.condition.as_ref().map(|src| {
            meclaw_colony::cel_eval::parse_condition(src)
                .unwrap_or_else(|e| panic!("{rel}: condition {src:?}: {e}"))
        });
        let modifier = spec.modifier.as_ref().map(|m| {
            meclaw_colony::cel_eval::parse_modifier(m)
                .unwrap_or_else(|(k, e)| panic!("{rel}: modifier {k}: {e}"))
        });
        table.insert(Edge {
            id: Uuid::now_v7(),
            from: Path::new(&abs(base, &spec.from)),
            to: Path::new(&abs(base, &spec.to)),
            condition,
            modifier,
            is_default: spec.is_default,
            lane: spec.lane.clone(),
            tap: spec.tap,
        });
    }
}

/// One generation as the assistant template draws it: its own level, the
/// surface (`talky`) and the core (`cogny`), and the curator hive of each.
fn shipped_table() -> EdgeTable {
    let mut t = EdgeTable::new();
    add_edges(&mut t, GEN, "templates/assistant/config.json");
    for c in ["talky", "cogny"] {
        add_edges(
            &mut t,
            &format!("{GEN}/{c}"),
            &format!("templates/{c}/config.json"),
        );
        add_edges(
            &mut t,
            &format!("{GEN}/{c}/curator"),
            "templates/curator/config.json",
        );
    }
    t
}

fn headers(context: &[(&str, &str)], hop: &[(&str, &str)]) -> Headers {
    let map = |pairs: &[(&str, &str)]| -> Map<String, Value> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), Value::String((*v).to_string())))
            .collect()
    };
    Headers::from_parts(map(context), map(hop))
}

fn hop_of(h: &Headers, key: &str) -> Option<String> {
    h.hop.get(key).and_then(|v| v.as_str()).map(str::to_string)
}

fn ctx_of(h: &Headers, key: &str) -> Option<String> {
    h.context
        .get(key)
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

/// Every delivery one message makes until nothing takes it further, as
/// `(receiver, headers it received)`, every branch followed.
fn deliveries(table: &EdgeTable, from: &str, start: Headers) -> Vec<(String, Headers)> {
    let mut seen = Vec::new();
    let mut frontier = vec![(Path::new(from), start)];
    for _ in 0..24 {
        let mut next = Vec::new();
        for (here, hs) in frontier {
            for d in apply_edges(table, &here, &hs) {
                seen.push((d.target.as_str().to_string(), d.headers_out.clone()));
                next.push((d.target, d.headers_out));
            }
        }
        if next.is_empty() {
            return seen;
        }
        frontier = next;
    }
    panic!("the walk did not settle in 24 hops: {seen:?}");
}

fn receivers(walk: &[(String, Headers)]) -> Vec<String> {
    walk.iter()
        .map(|(to, h)| format!("{to} [{}]", hop_of(h, "route").unwrap_or_default()))
        .collect()
}

/// The round a call belongs to, as the context carries it into the curator.
const ROUND: [(&str, &str); 4] = [
    ("audience_set", "person:ana,person:ben"),
    ("session_id", "s-1670"),
    ("turn_id", "s-1670#t-1"),
    ("channel", "chat"),
];

/// The id of the `code` call, and the mark every inner call of it carries.
const CODE_ID: &str = "call-1670-code";
/// The id of one inner call (the script's first call out).
const INNER_ID: &str = "call-1670-code:1.1";

fn node(c: &str, rest: &str) -> String {
    if rest.is_empty() {
        format!("{GEN}/{c}")
    } else {
        format!("{GEN}/{c}/{rest}")
    }
}

/// The inner call `./policy` emits for the script's call of `name`.
fn inner_call(table: &EdgeTable, c: &str, name: &str) -> Vec<(String, Headers)> {
    deliveries(
        table,
        &node(c, "curator/policy"),
        headers(
            &ROUND,
            &[
                ("route", "tool"),
                ("tool_name", name),
                ("tool_call_id", INNER_ID),
                ("code_mark", CODE_ID),
            ],
        ),
    )
}

fn arrival<'a>(walk: &'a [(String, Headers)], to: &str) -> Option<&'a Headers> {
    walk.iter().find(|(r, _)| r == to).map(|(_, h)| h)
}

#[test]
fn a_code_call_reaches_the_curator_not_the_tools() {
    let t = shipped_table();
    for c in ["talky", "cogny"] {
        let walk = deliveries(
            &t,
            &node(c, "dispatcher"),
            headers(
                &ROUND,
                &[
                    ("route", "tool"),
                    ("tool_name", "code"),
                    ("tool_call_id", CODE_ID),
                ],
            ),
        );
        let at = arrival(&walk, &node(c, "curator/policy")).unwrap_or_else(|| {
            panic!(
                "{c}: a `code` call never reaches ./curator/policy: {:?}",
                receivers(&walk)
            )
        });
        assert_eq!(
            hop_of(at, "route").as_deref(),
            Some("in_code_call"),
            "{c}: its lane"
        );
        assert_eq!(
            hop_of(at, "tool_call_id").as_deref(),
            Some(CODE_ID),
            "{c}: its id"
        );
        let elsewhere: Vec<String> = walk
            .iter()
            .filter(|(r, _)| !r.starts_with(&node(c, "curator")))
            .map(|(r, _)| r.clone())
            .collect();
        assert!(
            elsewhere.is_empty(),
            "{c}: a `code` call goes to the curator and nowhere else (not to the tools, not \
             past the composite): {elsewhere:?}"
        );
    }
}

#[test]
fn an_inner_call_leaves_with_the_callers_stamp() {
    let t = shipped_table();
    for c in ["talky", "cogny"] {
        let walk = inner_call(&t, c, "web_search");
        let at = arrival(&walk, &format!("{GEN}/tools")).unwrap_or_else(|| {
            panic!(
                "{c}: an inner call never reaches ./tools: {:?}",
                receivers(&walk)
            )
        });
        assert_eq!(
            ctx_of(at, "tool_caller").as_deref(),
            Some(c),
            "{c}: the caller's stamp"
        );
        assert_eq!(
            ctx_of(at, "called_tool").as_deref(),
            Some("web_search"),
            "{c}: its name"
        );
        assert_eq!(
            hop_of(at, "route").as_deref(),
            Some("tool_call"),
            "{c}: the tools lane"
        );
        assert_eq!(
            hop_of(at, "tool_name").as_deref(),
            Some("web_search"),
            "{c}: flat name"
        );
        assert_eq!(
            hop_of(at, "tool_call_id").as_deref(),
            Some(INNER_ID),
            "{c}: its own id"
        );
        assert_eq!(
            ctx_of(at, "code_mark").as_deref(),
            Some(CODE_ID),
            "{c}: the mark rides"
        );
        assert_eq!(
            hop_of(at, "code_mark"),
            None,
            "{c}: the mark left the hop at the rim"
        );
        assert!(
            arrival(&walk, &node(c, "collector")).is_none()
                && arrival(&walk, &node(c, "dispatcher")).is_none(),
            "{c}: an inner call passes neither collector nor dispatcher: {:?}",
            receivers(&walk)
        );
    }
}

/// The result of an inner call, as `./tools` answers it to the generation.
fn inner_result(table: &EdgeTable, c: &str, mark: Option<&str>) -> Vec<(String, Headers)> {
    let mut ctx: Vec<(&str, &str)> = ROUND.to_vec();
    ctx.push(("tool_caller", c));
    ctx.push(("called_tool", "web_search"));
    if let Some(m) = mark {
        ctx.push(("code_mark", m));
    }
    deliveries(
        table,
        &format!("{GEN}/tools"),
        headers(
            &ctx,
            &[
                ("route", "tool_result"),
                ("tool_call_id", INNER_ID),
                ("tool_name", "web_search"),
            ],
        ),
    )
}

/// The result of a `history_*` call, as `./history` answers it.
fn history_result(table: &EdgeTable, c: &str, mark: Option<&str>) -> Vec<(String, Headers)> {
    let mut ctx: Vec<(&str, &str)> = ROUND.to_vec();
    if let Some(m) = mark {
        ctx.push(("code_mark", m));
    }
    deliveries(
        table,
        &node(c, "curator/history"),
        headers(
            &ctx,
            &[
                ("route", "tool_result"),
                ("tool_call_id", INNER_ID),
                ("tool_name", "history_search"),
            ],
        ),
    )
}

#[test]
fn an_inner_result_returns_to_the_curator_by_its_mark() {
    let t = shipped_table();
    for c in ["talky", "cogny"] {
        let walk = inner_result(&t, c, Some(CODE_ID));
        let at = arrival(&walk, &node(c, "curator/policy")).unwrap_or_else(|| {
            panic!(
                "{c}: a marked result never reaches ./curator/policy: {:?}",
                receivers(&walk)
            )
        });
        assert_eq!(
            hop_of(at, "route").as_deref(),
            Some("in_code_result"),
            "{c}: its lane"
        );
        assert_eq!(
            ctx_of(at, "code_mark").as_deref(),
            Some(CODE_ID),
            "{c}: by its mark"
        );
        assert_eq!(
            hop_of(at, "tool_call_id").as_deref(),
            Some(INNER_ID),
            "{c}: its id"
        );

        // An inner `history_*` call stays in the curator hive both ways.
        let out = inner_call(&t, c, "history_search");
        let h = arrival(&out, &node(c, "curator/history")).unwrap_or_else(|| {
            panic!(
                "{c}: an inner history call never reaches ./history: {:?}",
                receivers(&out)
            )
        });
        assert_eq!(
            hop_of(h, "route").as_deref(),
            Some("in_history_call"),
            "{c}: history lane"
        );
        assert_eq!(
            ctx_of(h, "code_mark").as_deref(),
            Some(CODE_ID),
            "{c}: history mark"
        );
        let left: Vec<String> = out
            .iter()
            .filter(|(r, _)| !r.starts_with(&node(c, "curator/")))
            .map(|(r, _)| r.clone())
            .collect();
        assert!(
            left.is_empty(),
            "{c}: an inner history call left the hive: {left:?}"
        );
        let back = history_result(&t, c, Some(CODE_ID));
        let p = arrival(&back, &node(c, "curator/policy")).unwrap_or_else(|| {
            panic!(
                "{c}: a marked history result never reaches ./policy: {:?}",
                receivers(&back)
            )
        });
        assert_eq!(
            hop_of(p, "route").as_deref(),
            Some("in_code_result"),
            "{c}: history back"
        );
    }
}

#[test]
fn no_inner_result_reaches_the_collector() {
    let t = shipped_table();
    for c in ["talky", "cogny"] {
        let collector = node(c, "collector");
        for (what, walk) in [
            ("a tool's", inner_result(&t, c, Some(CODE_ID))),
            ("a history", history_result(&t, c, Some(CODE_ID))),
        ] {
            assert!(
                arrival(&walk, &collector).is_none(),
                "{c}: {what} inner result reached the collector: {:?}",
                receivers(&walk)
            );
        }
        // The positive probe: the same results without the mark are an
        // ordinary round's, and those do reach the collector on `in_tool`.
        for (what, walk) in [
            ("a tool's", inner_result(&t, c, None)),
            ("a history", history_result(&t, c, None)),
        ] {
            let at = arrival(&walk, &collector).unwrap_or_else(|| {
                panic!(
                    "{c}: {what} ordinary result missed the collector: {:?}",
                    receivers(&walk)
                )
            });
            assert_eq!(
                hop_of(at, "route").as_deref(),
                Some("in_tool"),
                "{c}: {what} lane"
            );
            assert!(
                arrival(&walk, &node(c, "curator/policy")).is_none(),
                "{c}: {what} ordinary result reached ./policy: {:?}",
                receivers(&walk)
            );
        }
    }
}

/// The one surface the file space lets write (`WRITER` in its tool adapter).
fn file_writer() -> String {
    let cfg = read_json("templates/file-space/tools/config.json");
    let script = cfg["params"]["script_inline"]
        .as_str()
        .expect("the adapter's script");
    let line = script
        .lines()
        .find(|l| l.starts_with("WRITER = "))
        .expect("the adapter names its writer");
    line.trim_start_matches("WRITER = ")
        .trim_matches('"')
        .to_string()
}

#[test]
fn talkys_script_may_not_write_what_talky_may_not() {
    let t = shipped_table();
    let writer = file_writer();
    for c in ["talky", "cogny"] {
        let walk = inner_call(&t, c, "file_create");
        let at = arrival(&walk, GEN).unwrap_or_else(|| {
            panic!(
                "{c}: an inner file call never leaves the generation: {:?}",
                receivers(&walk)
            )
        });
        let stamp = ctx_of(at, "tool_caller");
        assert_eq!(
            stamp.as_deref(),
            Some(c),
            "{c}: the file space sees the script's caller"
        );
        assert_eq!(
            stamp.as_deref() == Some(writer.as_str()),
            c == "cogny",
            "{c}: the file space lets the script write exactly when it lets {c} write \
             (writer {writer:?})"
        );
    }
}

#[test]
fn an_inner_call_carries_the_rounds_audience() {
    let t = shipped_table();
    for c in ["talky", "cogny"] {
        for (name, to) in [
            ("web_search", format!("{GEN}/tools")),
            ("memory_recall", GEN.to_string()),
            ("history_search", node(c, "curator/history")),
        ] {
            let walk = inner_call(&t, c, name);
            let at = arrival(&walk, &to).unwrap_or_else(|| {
                panic!(
                    "{c}: inner {name} never reaches {to}: {:?}",
                    receivers(&walk)
                )
            });
            for (k, v) in ROUND {
                assert_eq!(
                    ctx_of(at, k).as_deref(),
                    Some(v),
                    "{c}: inner {name} carries {k}"
                );
            }
        }
    }
}

#[test]
fn the_code_calls_answer_reaches_the_collector_without_the_mark() {
    let t = shipped_table();
    for c in ["talky", "cogny"] {
        let mut ctx: Vec<(&str, &str)> = ROUND.to_vec();
        ctx.push(("code_mark", CODE_ID));
        let walk = deliveries(
            &t,
            &node(c, "curator/policy"),
            headers(
                &ctx,
                &[
                    ("route", "tool_result"),
                    ("tool_call_id", CODE_ID),
                    ("tool_name", "code"),
                ],
            ),
        );
        let at = arrival(&walk, &node(c, "collector")).unwrap_or_else(|| {
            panic!(
                "{c}: the answer of a `code` call never reaches the collector: {:?}",
                receivers(&walk)
            )
        });
        assert_eq!(
            hop_of(at, "route").as_deref(),
            Some("in_tool"),
            "{c}: its lane"
        );
        assert_eq!(
            hop_of(at, "tool_call_id").as_deref(),
            Some(CODE_ID),
            "{c}: its id"
        );
        assert_eq!(
            ctx_of(at, "code_mark"),
            None,
            "{c}: the mark ends at the curator's rim, or the round's next ordinary call \
             would come home to the curator"
        );
    }
}
