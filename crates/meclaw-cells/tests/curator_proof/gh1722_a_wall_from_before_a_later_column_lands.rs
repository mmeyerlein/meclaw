//! GH #1722 -- a wall exported before a ledger column existed still lands.
//!
//! W4 (GH #1717) grew `notes.note_class`; a wall exported by a curator of
//! before carries no such column, and the import refused the whole wall with
//! `import_schema_drift` -- a reborn companion would lose its notes. A column
//! a later template adds is declared with the value a row of before has
//! (`docs/cell-types.md` § store, GH #822): `note_class` "" -- no class.
//!
//! The pin runs the substrate's own import (`db_transfer::dispatch`) against a
//! ledger built from the SHIPPED declaration, the way the store wakes it. One
//! line per column a later template grew on a table that travels.
//!
//! Guarded like every template-reading test (GH #49): a tree that does not
//! carry the library is skipped, never judged.

use meclaw_cells::store::StoreParams;
use meclaw_cells::store::ddl::{apply_declared_schema_ddl, apply_fts_ddl};
use meclaw_colony::db_transfer::{TransferOutcome, dispatch};
use meclaw_core::serde_json::{Map, Value, from_str, json};

/// (store config, table, a column a writer of before does not carry, the key
/// the import identifies a row by, the value a row of before reads as).
const LATER_COLUMNS: &[(&str, &str, &str, &[&str], &str)] = &[
    (
        "templates/curator/ledger/config.json",
        "notes",
        "note_class",
        &["source", "note_id", "audience_set"],
        "",
    ),
    // GH #1724: a memory exported before the ingress marked a filled-in
    // subject; its facts read as written by the model.
    (
        "templates/memory-hive/store/config.json",
        "facts",
        "subject_origin",
        &["id"],
        "",
    ),
];

fn repo(rel: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

/// A store connection exactly as the store wakes one: extensions, the
/// declared schema with its defaults, the full-text index.
fn store(params: &StoreParams) -> rusqlite::Connection {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    meclaw_cells::store::query::install_connection_extensions(&conn).unwrap();
    apply_declared_schema_ddl(&conn, params).unwrap();
    apply_fts_ddl(&conn, &params.fts, &params.canonical).unwrap();
    conn
}

fn value_of(ty: &str) -> Value {
    match ty {
        "int" => json!(1),
        "json" => json!([]),
        _ => json!("x"),
    }
}

#[test]
fn a_wall_from_before_a_later_column_is_imported() {
    for (config, table, later, key, before) in LATER_COLUMNS {
        let path = repo(config);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            eprintln!("skipped: {config} is not in this tree");
            continue;
        };
        let cfg: Value = from_str(&raw).unwrap();
        let params = StoreParams::parse(&cfg["params"]).unwrap();
        let declared = params
            .schema
            .get(*table)
            .unwrap_or_else(|| panic!("{config} declares no table {table}"));
        assert!(
            declared.contains_key(*later),
            "{config}: {table}.{later} is gone"
        );

        // The part a writer of before exports: every column but the later one.
        let mut schema = Map::new();
        let mut row = Map::new();
        for (col, ty) in declared.iter().filter(|(c, _)| c.as_str() != *later) {
            schema.insert(col.clone(), json!(ty));
            row.insert(col.clone(), value_of(ty));
        }
        row.insert("audience_set".into(), json!(r#"["member:alex"]"#));
        let conn = store(&params);
        let part = json!({"operation": "import", "table": table, "key": key,
                          "schema": schema, "rows": [row]});
        match dispatch(&conn, part.as_object().unwrap()).unwrap() {
            TransferOutcome::Done { rows_affected, .. } => assert_eq!(
                rows_affected, 1,
                "{config}: the row of before lands once in {table}"
            ),
            other => panic!("{config}: a {table} part without {later} must land, got {other:?}"),
        }
        let got: String = conn
            .query_row(&format!("SELECT \"{later}\" FROM \"{table}\""), [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(
            got, *before,
            "{config}: {table}.{later} reads as a row of before"
        );
    }
}
