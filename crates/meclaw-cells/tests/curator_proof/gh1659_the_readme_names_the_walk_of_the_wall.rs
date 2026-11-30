//! GH #1659 -- the curator README states the walk of the wall the way
//! `./porter` carries it.
//!
//! WHY this file exists: a seed set of a curator's wall can be written by a
//! tool outside the colony (an operator who rebuilds the set out of the ledger
//! of a stopped colony whose curator had no transfer yet). Such a writer reads
//! the README, not the porter's script, so the order of the tables and the key
//! of every table in § "The wall travels" must be exactly `WALK` and `KEYS`
//! of `templates/curator/porter/config.json`. A table added to the walk and
//! not to the README would be missing from every set written outside.

// harness_fold: #[path = "support/curator_hive.rs"]
#[allow(unused_imports)]
use crate::curator_hive; // harness_fold: mod curator_hive;

use curator_hive::*;

/// Every `"name"` between double quotes of a text, in order.
fn quoted(text: &str) -> Vec<String> {
    text.split('"')
        .enumerate()
        .filter(|(i, _)| i % 2 == 1)
        .map(|(_, s)| s.to_string())
        .collect()
}

/// Every `name` in backticks of a text, in order.
fn ticked(text: &str) -> Vec<String> {
    text.split('`')
        .enumerate()
        .filter(|(i, _)| i % 2 == 1)
        .map(|(_, s)| s.to_string())
        .collect()
}

/// `WALK` and `KEYS` of the porter's script, read as the literals they are.
fn porter_walk() -> (Vec<String>, Vec<(String, Vec<String>)>) {
    let text = std::fs::read_to_string(repo("templates/curator/porter/config.json"))
        .expect("the porter's config.json");
    let doc: serde_json::Value = serde_json::from_str(&text).expect("the porter's config is JSON");
    let script = doc["params"]["script_inline"]
        .as_str()
        .expect("the porter carries a script")
        .to_string();
    let walk_at = script.find("\nWALK = [").expect("the porter names WALK");
    let walk_rest = &script[walk_at..];
    let walk = quoted(&walk_rest[..walk_rest.find(']').expect("WALK closes")]);
    let keys_at = script.find("\nKEYS = {").expect("the porter names KEYS");
    let keys_rest = &script[keys_at..];
    let body = &keys_rest[..keys_rest.find('}').expect("KEYS closes")];
    let keys = body
        .split(']')
        .filter_map(|chunk| {
            let names = quoted(chunk);
            let (table, cols) = names.split_first()?;
            Some((table.clone(), cols.to_vec()))
        })
        .collect();
    (walk, keys)
}

/// The rows of the walk table in the README's section on the transfer:
/// `| <n> | \`table\` | \`key\`, ... |`, in the order they stand.
fn readme_walk() -> Vec<(String, Vec<String>)> {
    let text =
        std::fs::read_to_string(repo("templates/curator/README.md")).expect("curator README");
    let at = text
        .find("\n## The wall travels")
        .expect("the curator README has a section `## The wall travels`");
    let rest = &text[at + 1..];
    let end = rest[3..].find("\n## ").map(|e| e + 3).unwrap_or(rest.len());
    rest[..end]
        .lines()
        .filter(|l| {
            l.starts_with("| ")
                && l.split('|')
                    .nth(1)
                    .is_some_and(|c| c.trim().parse::<u32>().is_ok())
        })
        .map(|l| {
            let cells: Vec<&str> = l.split('|').collect();
            let table = ticked(cells[2]).into_iter().next().unwrap_or_default();
            (table, ticked(cells[3]))
        })
        .collect()
}

#[test]
fn the_readme_names_the_walk_and_the_keys_the_porter_carries() {
    let (walk, keys) = porter_walk();
    assert!(!walk.is_empty(), "the porter's WALK is empty");
    let rows = readme_walk();
    let readme_tables: Vec<String> = rows.iter().map(|(t, _)| t.clone()).collect();
    assert_eq!(
        readme_tables, walk,
        "README § The wall travels lists the tables in another order or set than the porter's WALK"
    );
    let mut porter_keys = keys.clone();
    porter_keys.sort();
    let mut readme_keys = rows.clone();
    readme_keys.sort();
    assert_eq!(
        readme_keys, porter_keys,
        "README § The wall travels names other keys than the porter's KEYS"
    );
}
