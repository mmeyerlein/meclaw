//! GH #1552 (affinity 4.0.0, w4 akte, contract 1) -- the porter mirrors both entry
//! tables.
//!
//! WHY: a member reborn from its export must come back knowing what it knew.
//! `entries`, `protected_entries` and the `classes` vocabulary travel: each is
//! in the porter's SCHEMA mirror column for column as the store declares it,
//! in its WALK, and keyed (`id` for the two entry tables, `name` for the
//! classes) so the same document applied twice leaves the same state. The
//! audience of an entry is provenance: a part that lost it is refused.

// harness_fold: #[path = "support/affinity_hive.rs"]
#[allow(unused_imports)]
use crate::affinity_hive; // harness_fold: mod affinity_hive;

use affinity_hive::*;
use meclaw_core::serde_json::{Value, json};

fn literal(script: &str, name: &str) -> Value {
    let start = script
        .find(&format!("\n{name} = "))
        .unwrap_or_else(|| panic!("porter carries {name}"));
    let rest = &script[start + name.len() + 4..];
    let mut depth = 0i32;
    for (i, c) in rest.char_indices() {
        match c {
            '{' | '[' => depth += 1,
            '}' | ']' => {
                depth -= 1;
                if depth == 0 {
                    return meclaw_core::serde_json::from_str(&rest[..=i])
                        .unwrap_or_else(|e| panic!("{name}: {e}"));
                }
            }
            _ => {}
        }
    }
    panic!("{name} never closes");
}

#[test]
fn gh1552_the_porter_carries_both_tables() {
    let Some(root) = shipped_affinity() else {
        return;
    };
    let store = read_json(&root.join("store/config.json"));
    let porter = script_of("porter");
    let schema = literal(&porter, "SCHEMA");
    let walk = literal(&porter, "WALK");
    let keys = literal(&porter, "KEYS");
    let provenance = literal(&porter, "PROVENANCE");
    for (table, key) in [
        ("entries", "id"),
        ("protected_entries", "id"),
        ("classes", "name"),
    ] {
        let declared = store["params"]["schema"][table]
            .as_object()
            .unwrap_or_else(|| panic!("the store declares {table}"));
        let mirrored = schema[table]
            .as_object()
            .unwrap_or_else(|| panic!("the porter mirrors {table}"));
        let want: Vec<(&String, String)> = declared
            .iter()
            .map(|(k, v)| {
                (
                    k,
                    v.as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| v["type"].as_str().unwrap_or_default().to_string()),
                )
            })
            .collect();
        let got: Vec<(&String, String)> = mirrored
            .iter()
            .map(|(k, v)| (k, v.as_str().unwrap_or_default().to_string()))
            .collect();
        assert_eq!(got, want, "{table}: mirror == store");
        assert!(
            walk.as_array().unwrap().iter().any(|t| t == table),
            "{table} is walked: {walk}"
        );
        assert_eq!(keys[table], json!([key]), "{table} keyed by {key}");
    }
    assert_eq!(
        store["params"]["schema"]["entries"], store["params"]["schema"]["protected_entries"],
        "the two entry tables share one schema"
    );
    for table in ["entries", "protected_entries"] {
        let p = provenance[table].as_array().cloned().unwrap_or_default();
        assert!(
            p.iter().any(|c| c == "audience_set") && p.iter().any(|c| c == "release"),
            "{table}: audience_set and release are provenance: {provenance}"
        );
    }
    let w = walk.as_array().unwrap();
    let at = |t: &str| w.iter().position(|x| x == t).unwrap();
    assert!(
        at("classes") < at("entries"),
        "the vocabulary travels before its entries"
    );
}
