//! GH #391 (§ 2d drift lock) — the countable claims on `talky`'s public
//! surface are derived from the shipped template tree, not from the diff that
//! last changed it.
//!
//! W5.7 added the sidecar `splitter` (GH #379) and three shipped documents kept
//! describing the composite as it stood before: one of them carried a cell
//! count that had been true two waves earlier. No test was red, because no test
//! ever read the sentence — the exact failure mode
//! `docs/development-rules.md` § 2d exists for.
//!
//! Both halves, per § 2d: the sentences are read out of the shipped README
//! (prose), and every number in them is derived from `templates/talky/` and the
//! templates it references (mechanism). Adding a cell or an edge without moving
//! the prose is red here; so is rewording the prose away from the mechanism.
//!
//! A `ref` cell is expanded, because a reader counting cells in a running
//! colony counts what the registry holds, and the registry holds the referenced
//! sub-units (GH #277) — `talky` names three of them and carries copies of none.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn repo_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

/// The shipped template, or `None` in a tree that does not carry it. The public
/// clone does carry `templates/`, so this normally resolves; the guard is here
/// so the test skips instead of failing where the library was not exported.
fn shipped_talky() -> Option<PathBuf> {
    let root = repo_path("templates/talky");
    root.join("config.json").exists().then_some(root)
}

/// Every `config.json` under `dir`, in path order.
fn config_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            out.extend(config_files(&p));
        } else if p.file_name().is_some_and(|n| n == "config.json") {
            out.push(p);
        }
    }
    out
}

fn read_json(p: &Path) -> serde_json::Value {
    let text = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{} reads: {e}", p.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{} parses: {e}", p.display()))
}

/// What one template directory contributes, with `ref` cells expanded into the
/// template they name. Returns (cells, hive markers).
fn count_nodes(dir: &Path) -> (usize, usize) {
    let (mut cells, mut hives) = (0usize, 0usize);
    for p in config_files(dir) {
        let v = read_json(&p);
        match v["cell"]["type"].as_str() {
            Some("hive") => hives += 1,
            Some("ref") => {
                // `collector@3.0.0` — the registry resolves the name, this test
                // resolves the directory beside it.
                let target = v["cell"]["template"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{} is a ref without a template", p.display()));
                let name = target.split('@').next().unwrap_or(target);
                let (c, h) = count_nodes(&repo_path(&format!("templates/{name}")));
                cells += c;
                hives += h;
            }
            Some(_) => cells += 1,
            None => panic!("{} declares no cell type", p.display()),
        }
    }
    (cells, hives)
}

/// The edges `talky`'s own `params.graph` draws, split the way the README
/// splits them: an edge with `.` at either end is the hive boundary, everything
/// else is a round inside it.
fn count_edges(root: &Path) -> (usize, usize, usize, usize) {
    let v = read_json(&root.join("config.json"));
    let edges = v["params"]["graph"]["edges"]
        .as_array()
        .expect("talky draws a graph");
    let mut internal = 0;
    let mut from_door = 0;
    let mut to_door = 0;
    for e in edges {
        let from = e["from"].as_str().unwrap_or_default();
        let to = e["to"].as_str().unwrap_or_default();
        match (from, to) {
            (".", _) => from_door += 1,
            (_, ".") => to_door += 1,
            _ => internal += 1,
        }
    }
    (edges.len(), internal, from_door, to_door)
}

/// The number words the README writes. Small on purpose: a count that outgrows
/// this table is a count the prose should stop spelling out.
fn word(n: usize) -> &'static str {
    let table: BTreeMap<usize, &'static str> = [
        (3, "three"),
        (4, "four"),
        (5, "five"),
        (6, "six"),
        (7, "seven"),
        (8, "eight"),
        (9, "nine"),
        (10, "ten"),
        (11, "eleven"),
        (12, "twelve"),
        (13, "thirteen"),
        (14, "fourteen"),
        (15, "fifteen"),
        (16, "sixteen"),
        (17, "seventeen"),
        (18, "eighteen"),
        (19, "nineteen"),
        (20, "twenty"),
        (21, "twenty-one"),
        (22, "twenty-two"),
        // GH #926: the curator's `stats` cell takes a grown talky to
        // twenty-three cells.
        (23, "twenty-three"),
        (24, "twenty-four"),
        (25, "twenty-five"),
        (26, "twenty-six"),
        (27, "twenty-seven"),
        (28, "twenty-eight"),
        (29, "twenty-nine"),
        (30, "thirty"),
        (31, "thirty-one"),
        (32, "thirty-two"),
        (34, "thirty-four"),
        (35, "thirty-five"),
        (36, "thirty-six"),
        (37, "thirty-seven"),
        // GH #1247 (T4-11): the curator's consult takes the boundary to thirty-eight.
        (38, "thirty-eight"),
        // GH #889: the curator between collector and brain took talky's graph
        // to thirty-nine edges.
        (39, "thirty-nine"),
        // GH #892: the curator takes its sections off the splitter, answers the
        // menu question and passes the memory section on -- forty-three; GH #893:
        // it serves the model's wall, one edge in from the dispatcher and one
        // result back to the collector -- forty-five; GH #895: the memory ask
        // through the curator and a gap's way back -- forty-eight.
        (45, "forty-five"),
        (48, "forty-eight"),
        // GH #896: the renewed duplex call reaches the curator on its own lane
        // -- forty-nine.
        (49, "forty-nine"),
        // GH #916: another hive's pin reaches the curator on `in_pin` -- fifty.
        (50, "fifty"),
        // GH #926: an observer's question reaches the curator on `in_stats` and
        // its answer leaves on `stats` -- fifty-two.
        (52, "fifty-two"),
        // GH #949: a push candidate and an app's ledger read reach the curator
        // (`in_candidate`, `in_read`), and `thing_seen`, `candidate_ack` and
        // `read` leave it -- fifty-six.
        (56, "fifty-six"),
        // GH #953: the curator's `turn_write` also reaches the session keeper
        // as its answer receipt (`in_answered`) -- fifty-seven.
        (57, "fifty-seven"),
        (58, "fifty-eight"),
        // GH #1247: the route cell and its decider take the graph to sixty-four.
        (59, "fifty-nine"),
        (60, "sixty"),
        (61, "sixty-one"),
        (62, "sixty-two"),
        (63, "sixty-three"),
        (64, "sixty-four"),
        // GH #1247 (T4-11): the curator's consult leaves the composite.
        (65, "sixty-five"),
        // GH #1247 (T4-11): the consult's departure reaches the collector.
        (66, "sixty-six"),
        // GH #1248 (T4-09): the quick voice -- its model door, the curator's
        // edge onto it, its answer, tap, error and refused push; the boundary
        // grows to forty.
        (40, "forty"),
        (72, "seventy-two"),
        // GH #1255: the sent answer leaves the splitter for its declared
        // checker on `answer_check` -- seventy-three, the boundary forty-one.
        (41, "forty-one"),
        (73, "seventy-three"),
        // GH #1303: another hive's notes reach the curator on `in_note` --
        // seventy-four, the boundary forty-two.
        (42, "forty-two"),
        (74, "seventy-four"),
        // GH #1304: the route stamp's read of the wall (`./route -> ./curator`
        // and back) and its rim copy `stamp` -- seventy-seven, thirty-four of round,
        // the boundary forty-three, twenty-four leaving.
        (43, "forty-three"),
        (77, "seventy-seven"),
        // GH #1306: a check that asks for the words it answered goes through
        // the curator -- one edge of round in from the splitter, one leaving
        // to the rim: seventy-nine, thirty-five of round, the boundary
        // forty-four, twenty-five leaving.
        (35, "thirty-five"),
        (44, "forty-four"),
        (79, "seventy-nine"),
        (47, "forty-seven"),
        (82, "eighty-two"),
        (25, "twenty-five"),
        // GH #1320 (K-13): the brain's and the quick voice's round each split
        // into a person's and an inner turn's edge -- eighty-four, thirty-seven
        // of round, the boundary unchanged.
        (37, "thirty-seven"),
        (84, "eighty-four"),
        // GH #1275: a speculative quick answer's lane into the curator
        // and a kept one's release to the splitter -- eighty-six, thirty-nine
        // of round, the boundary unchanged.
        (86, "eighty-six"),
        // GH #1279: a partial's decide pair and stamp, the screen judge's
        // five edges of round, five doors and five exits -- one hundred and
        // four, forty-seven of round, the boundary fifty-seven.
        (104, "one hundred and four"),
        // GH #1279: the rim exit `verdict` out of `./route` -- one
        // hundred and five, the boundary fifty-eight, thirty-three leaving.
        (33, "thirty-three"),
        (105, "one hundred and five"),
        // live-2 (#1369): the end of a call's door `in_call_end` into
        // `./curator` and its answer `call_facts` out -- one hundred and seven,
        // the boundary sixty, twenty-six doors, thirty-four leaving.
        (107, "one hundred and seven"),
        // #1398: the quick voice's two siblings `quick_spec` and `quick_bridge`
        // -- two model doors, four curator edges onto them, the spec's lane back
        // and the bridge's splitter, curator and error edges, two refused pushes:
        // one hundred and nineteen, fifty-five of round, the boundary sixty-four,
        // twenty-eight doors, thirty-six leaving.
        (55, "fifty-five"),
        (119, "one hundred and nineteen"),
        // GH #1401: the call end's door into `./session-keeper` beside the
        // curator's -- one hundred and twenty, the boundary sixty-five,
        // twenty-nine doors.
        (120, "one hundred and twenty"),
        // GH #1411: the `partial` exits of `./brain` and `./quick` -- one
        // hundred and twenty-two, the boundary sixty-seven, thirty-eight leaving.
        (67, "sixty-seven"),
        (122, "one hundred and twenty-two"),
        // GH #1411 A1 (GH #1415): the speculation's partial road
        // `./quick_spec -> ./curator` and its exit `./curator -> .` -- one
        // hundred and twenty-four, fifty-six of round, the boundary
        // sixty-eight, thirty-nine leaving.
        (68, "sixty-eight"),
        (124, "one hundred and twenty-four"),
        // GH #1440: the role's self summary `./brain -> ./curator` on
        // `in_summary_self` -- one hundred and twenty-five, fifty-seven of
        // round, the boundary unchanged.
        (125, "one hundred and twenty-five"),
        // GH #1449: the package lines of `./brain`, `./quick`, `./quick_spec`
        // and `./quick_bridge` on `in_catalog` -- one hundred and twenty-nine,
        // sixty-one of round, the boundary unchanged.
        (129, "one hundred and twenty-nine"),
        // GH #1450: the catalog question `./curator -> ./brain|quick|
        // quick_spec|quick_bridge` on `catalog_ask` -- one hundred and
        // thirty-three, sixty-five of round, the boundary unchanged.
        (133, "one hundred and thirty-three"),
        // D58 target (OR-d58-2.target.15): the curator's ask without a handle
        // `./curator -> ./brain|quick|quick_spec|quick_bridge` on `catalog_ask`
        // without `hop.catalog_for` -- one hundred and thirty-seven, sixty-nine
        // of round, the boundary unchanged.
        (69, "sixty-nine"),
        (137, "one hundred and thirty-seven"),
        // D58 lead (GH #1474): the curator's three lanes to its lead
        // `./curator -> ./lead` and the verdict home `./lead -> ./curator` --
        // seventy-one of round, the boundary unchanged. D58 note (GH #1477):
        // the curator's receipt `./curator -> .` on `note_receipt` -- the
        // boundary sixty-nine, forty leaving. Both together: one hundred and
        // forty.
        (71, "seventy-one"),
        (140, "one hundred and forty"),
        // D58 feed (GH #1481): an order to feed a running session, the door
        // `in_feed` into `./curator` -- one hundred and forty-one (with D58
        // note's exit `note_receipt`), the boundary seventy, thirty doors.
        (70, "seventy"),
        (141, "one hundred and forty-one"),
        // D58 moveout (GH #1476): the lead's orders to the curator
        // `./lead -> ./curator` on `in_feed` (the early interrupt) -- one
        // hundred and forty-two, seventy-two of round, the boundary unchanged.
        (72, "seventy-two"),
        (142, "one hundred and forty-two"),
        // D54g (GH #1506): the second judge of the route stamp -- its
        // `view_ask`, its view home, the call and the verdict, the model door,
        // the exit of a refused subscriber and the hold to the collector --
        // one hundred and forty-nine, seventy-seven of round, the boundary
        // seventy-two (thirty-one doors, forty-one leaving).
        (149, "one hundred and forty-nine"),
        // GH #1526 (d58-3 grenzen, OR-583.grenzen.15): the package line of
        // `./decide` into `./curator` on `in_limits_row` and the curator's two
        // asks for it `./curator -> ./decide` on `catalog_ask` (named and
        // without a handle) -- one hundred and fifty-two, eighty of round, the
        // boundary unchanged.
        (80, "eighty"),
        (152, "one hundred and fifty-two"),
        // D54g b3err (GH #1536), merged in d58-3 stapel: the failed bridge
        // call of a delegated turn `./quick_bridge -> ./errors` -- one
        // hundred and fifty-four with GH #1528's model door of the ballast
        // judge, eighty-one of round, the boundary seventy-three (thirty-two
        // doors, forty-one leaving).
        (81, "eighty-one"),
        (154, "one hundred and fifty-four"),
        // d54s abbruch (GH #1587): the door `in_delegation_cancel` into
        // `./curator` -- one hundred and forty-three after specaus, the
        // boundary seventy-one (thirty-two doors, thirty-nine leaving).
        (143, "one hundred and forty-three"),
        // w1 fehlerwort (GH #1619): the exit `answer` out of `./errors` --
        // one hundred and forty-four, the boundary seventy-two (thirty-two
        // doors, forty leaving).
        (144, "one hundred and forty-four"),
        // w2 tuerskript (GH #1353): the params door `in_params` -- ten door edges
        // (six cells, four inner hives) and sixteen edges of the way back: one
        // hundred and seventy, the boundary ninety-eight (forty-two doors,
        // fifty-six leaving), the round unchanged.
        (98, "ninety-eight"),
        (170, "one hundred and seventy"),
        // w3 anstoss (GH #1658): the keeper's turn into `./curator` on
        // `in_round_open` -- one hundred and seventy-one, seventy-three of round,
        // the boundary unchanged (the memory leg's way back replaced the
        // collector's `recall` edge one for one).
        (171, "one hundred and seventy-one"),
        // w3 heard turn (GH #1555), stacked on anstoss: the silent call's
        // sections reach the curator by the policy's stamp, `./splitter ->
        // ./curator` on `in_section` -- one hundred and seventy-two,
        // seventy-four of round, the boundary unchanged.
        (172, "one hundred and seventy-two"),
        // GH #1670: the model's `code` call `./dispatcher ->
        // ./curator`, its inner calls `./curator -> .` and their results back
        // `. -> ./curator` -- one hundred and seventy-four, seventy-four of
        // round, the boundary one hundred (forty-three doors, fifty-seven
        // leaving).
        (100, "one hundred"),
        (174, "one hundred and seventy-four"),
        // Both stacked (GH #1672 after master e3bdee31b): GH #1670's three edges
        // and the heard turn's one -- one hundred and seventy-five,
        // seventy-five of round, the boundary one hundred.
        (75, "seventy-five"),
        (175, "one hundred and seventy-five"),
        // w3 wandtraeger (GH #1659): the curator's transfer doors `in_export`
        // and `in_import` and its three exits `export_done`, `dump` and the
        // refusal as `error` -- with the heard turn's edge one hundred and
        // seventy-seven, the boundary one hundred and three (forty-four doors,
        // fifty-nine leaving), the round unchanged.
        (103, "one hundred and three"),
        (177, "one hundred and seventy-seven"),
        // Both stacked (GH #1673 after master af0dd7750): GH #1670's three
        // edges, wandtraeger's five and the heard turn's one -- one hundred and
        // eighty, seventy-five of round, the boundary one hundred and five
        // (forty-five doors, sixty leaving).
        (180, "one hundred and eighty"),
        (105, "one hundred and five"),
        // w4 schirmrichter (#1719): the screen judge and its model leave with
        // eleven edges -- five of round, two doors (`in_model`, `in_params`)
        // and four leaving (`verdict`, the refused push, two params answers):
        // one hundred and sixty-nine, seventy of round, the boundary
        // ninety-nine (forty-three doors, fifty-six leaving).
        (169, "one hundred and sixty-nine"),
        (99, "ninety-nine"),
        // Stack pruef (w4 #1719 + #1718): with the second judge's ten edges gone
        // too -- five of round, two doors, three leaving -- one hundred and
        // fifty-nine, sixty-five of round, the boundary ninety-four (forty-one
        // doors, fifty-three leaving).
        (159, "one hundred and fifty-nine"),
        (94, "ninety-four"),
        (53, "fifty-three"),
    ]
    .into_iter()
    .collect();
    table
        .get(&n)
        .unwrap_or_else(|| panic!("no word for {n} — extend the table with the prose"))
}

/// The one paragraph of the README that carries `needle`, joined into a single
/// line for the failure text.
///
/// Paragraphs, not lines: the README is hard-wrapped, so a sentence that names
/// three numbers routinely straddles a line break. Matching per line would make
/// the lock depend on where the wrapper happened to break, which is the one
/// property a drift lock must not have.
fn sentence_with(readme: &str, needle: &str) -> String {
    readme
        .split("\n\n")
        .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
        .find(|p| p.contains(needle))
        .unwrap_or_else(|| {
            panic!(
                "no paragraph of templates/talky/README.md carries `{needle}` — \
                 the prose this drift lock reads was reworded or removed. Move \
                 the lock with it (development-rules § 2d): a lock that silently \
                 stops finding its sentence pins nothing."
            )
        })
}

#[test]
fn the_readme_edge_counts_are_the_edges_talky_draws() {
    let Some(root) = shipped_talky() else {
        return;
    };
    let readme = std::fs::read_to_string(root.join("README.md")).expect("the README ships");
    let (total, internal, from_door, to_door) = count_edges(&root);
    let boundary = from_door + to_door;

    for (n, needle, what) in [
        (
            total,
            "edges, each of",
            "the total in the opening paragraph",
        ),
        (internal, "edges of round in this hive", "the rounds inside"),
    ] {
        let line = sentence_with(&readme, needle);
        assert!(
            line.to_lowercase().contains(word(n)),
            "{what}: templates/talky/README.md says something other than \
             `{}` ({n} measured from params.graph):\n  {line}",
            word(n)
        );
    }

    // The boundary sentence carries three numbers at once, and the two halves
    // have to add up to the whole — a split that drifts is the version of this
    // drift the totals alone cannot see.
    let line = sentence_with(&readme, "that ARE the boundary");
    for (n, what) in [
        (boundary, "the boundary total"),
        (from_door, "the door edges leaving `.`"),
        (to_door, "the edges arriving at `.`"),
    ] {
        assert!(
            line.to_lowercase().contains(word(n)),
            "{what}: the boundary sentence must say `{}` ({n} measured):\n  {line}",
            word(n)
        );
    }
    assert_eq!(
        internal + boundary,
        total,
        "the README splits the graph in two and the halves must be the whole"
    );
}

#[test]
fn the_readme_cell_count_is_the_cells_a_grown_talky_registers() {
    let Some(root) = shipped_talky() else {
        return;
    };
    let readme = std::fs::read_to_string(root.join("README.md")).expect("the README ships");
    let (cells, hives) = count_nodes(&root);

    let line = sentence_with(&readme, "hive markers)");
    assert!(
        line.to_lowercase().contains(word(cells)),
        "the boot recipe promises a cell count the tree does not have: {cells} \
         cells measured (a `ref` counts as the sub-units it names, GH #277), so \
         the sentence must say `{}`:\n  {line}",
        word(cells)
    );
    assert!(
        line.to_lowercase().contains(word(hives)),
        "the boot recipe names a hive-marker count the tree does not have \
         ({hives} measured, so `{}`):\n  {line}",
        word(hives)
    );
}
