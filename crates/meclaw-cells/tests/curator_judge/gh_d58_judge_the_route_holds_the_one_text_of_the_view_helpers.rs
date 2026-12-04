//! D58 judge (GH #1480, contract points 1 and 7; close of wave d58-2, review
//! M5 of the judge strand) -- every judge of talky reads a view with ONE text.
//!
//! WHY this file exists: `talky/route` and `talky/screen_judge` both order a
//! view from the curator and read the answer with the same six helpers
//! (`view_target`, `leaf_text`, `leaf_data`, `frame_facts`, `kept_topics`,
//! `view_context`). Each cell is one script of its own, so the helpers stand
//! twice. The topics wire check reads only the route's copy; a change in the
//! screen judge's copy alone would let the two judges read one view two ways,
//! without a word. Each of the six stands byte for byte the same in both
//! scripts, as the curator's `# >>> parts` block does (`gh_d58_judge_parts_are_one_text`).
//!
//! w4 #1719 (contract moved): `talky/screen_judge` is gone, the route is the
//! one judge left that reads a view in a script. Fix round 1 (review B M2;
//! was: `gh_d58_judge_the_two_judges_read_a_view_with_one_text`, a copy in
//! another cell compared with the route's -- hollow with no copy left): the
//! route defines each of the six exactly once and no other `code` cell of
//! talky defines one, so a view is read by one text. A cell that needs them
//! again changes this pin, it does not slip a second copy past it.

use meclaw_core::serde_json::Value;

const TWINS: [&str; 6] = [
    "view_target",
    "leaf_text",
    "leaf_data",
    "frame_facts",
    "kept_topics",
    "view_context",
];

/// The shipped `script_inline` of `talky/<cell>`.
fn talky_script(cell: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../templates/talky/")
        .join(cell)
        .join("config.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let cfg: Value = meclaw_core::serde_json::from_str(&text).expect("config.json is JSON");
    cfg["params"]["script_inline"]
        .as_str()
        .expect("script_inline")
        .to_string()
}

/// Every `code` cell directly under `templates/talky/`, by name, but the route.
fn other_scripts() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/talky/");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("templates/talky") {
        let entry = entry.expect("entry");
        let cell = entry.file_name().to_string_lossy().to_string();
        let cfg = entry.path().join("config.json");
        if cell == "route" || !cfg.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(&cfg).expect("config.json");
        let cfg: Value = meclaw_core::serde_json::from_str(&text).expect("config.json is JSON");
        if let Some(script) = cfg["params"]["script_inline"].as_str() {
            out.push((cell, script.to_string()));
        }
    }
    out.sort();
    out
}

#[test]
fn gh_d58_judge_the_route_holds_the_one_text_of_the_view_helpers() {
    let route = talky_script("route");
    let others = other_scripts();
    assert!(
        !others.is_empty(),
        "check of the setup: talky has other code cells"
    );
    for name in TWINS {
        let def = format!("\ndef {name}(");
        assert_eq!(
            route.matches(&def).count(),
            1,
            "talky/route: `{name}` stands exactly once"
        );
        for (cell, script) in &others {
            assert!(
                !script.contains(&def),
                "talky/{cell} defines `{name}` a second time: the one text is the route's"
            );
        }
    }
}
