//! GH #1720 -- an import decides a key over ALL its rows, not by the first one.
//!
//! WHY: a caller-supplied `key` names a row's identity, but a target table that
//! keeps its history under that key (a `store` table without a unique
//! `params.indexes` entry over it) holds several rows per key: a history row and the
//! current one. The import used to write only the FIRST row of a key it did not
//! hold yet, so a history row exported before the current one left the current
//! row out. Where the target keeps history, every row of a new key arrives
//! (No-Delete); only a byte-identical repeat is left out, counted as
//! `duplicate_row`. Where the target's key is unique, one row can land and every
//! further row of the key is counted as `duplicate_key`. The receipt names the
//! reasons in `dropped_reasons`, and a normal import names none. Where a unique
//! key dropped a row, the receipt also names the row that won:
//! `"kept_on_duplicate_key": "first_in_document"`.

use meclaw_colony::db_transfer::{TransferOutcome, dispatch};
use meclaw_core::serde_json::{Value, json};

fn done(conn: &rusqlite::Connection, v: Value) -> Value {
    match dispatch(conn, v.as_object().unwrap()).unwrap() {
        TransferOutcome::Done { payload, .. } => payload,
        other => panic!("expected Done, got {other:?}"),
    }
}

fn cell_db(td: &tempfile::TempDir, ddl: &str) -> rusqlite::Connection {
    let conn = meclaw_colony::persist::open_or_create_cell_db(&td.path().join("cell.db")).unwrap();
    conn.execute_batch(ddl).unwrap();
    conn
}

fn row(id: &str, name: &str, status: &str) -> Value {
    json!({"entity_id": id, "name": name, "status": status})
}

fn part(table: &str, rows: Value) -> Value {
    json!({"operation": "import", "table": table, "key": ["entity_id"],
           "schema": {"entity_id": "text", "name": "text", "status": "text"},
           "rows": rows})
}

fn all_rows(conn: &rusqlite::Connection, table: &str) -> Vec<(String, String, String)> {
    let mut st = conn
        .prepare(&format!(
            "SELECT entity_id, name, status FROM {table} ORDER BY entity_id, name"
        ))
        .unwrap();
    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn owned(p: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
    p.iter()
        .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
        .collect()
}

#[test]
fn gh1720_a_key_with_history_brings_every_row() {
    let td = tempfile::TempDir::new().unwrap();
    let conn = cell_db(
        &td,
        "CREATE TABLE entities (entity_id TEXT, name TEXT, status TEXT);",
    );
    let rows = json!([
        row("entity:rowan", "Ro", "superseded"),
        row("entity:rowan", "Rowan Pike", "active"),
        row("entity:wren", "Wren Hale", "active"),
        row("entity:wren", "Wr", "superseded"),
        row("entity:wren", "Wren Hale", "active"),
    ]);
    let r = done(&conn, part("entities", rows.clone()));
    assert_eq!(r["rows_in_part"], 5, "{r}");
    assert_eq!(r["rows_written"], 4, "every distinct row of a new key: {r}");
    assert_eq!(r["rows_skipped"], 1, "{r}");
    assert_eq!(
        r["dropped_reasons"],
        json!({"duplicate_row": 1}),
        "only the byte-identical repeat stayed behind: {r}"
    );
    assert_eq!(
        all_rows(&conn, "entities"),
        owned(&[
            ("entity:rowan", "Ro", "superseded"),
            ("entity:rowan", "Rowan Pike", "active"),
            ("entity:wren", "Wr", "superseded"),
            ("entity:wren", "Wren Hale", "active"),
        ]),
        "the current row and its history arrived, in both orders"
    );

    // Applying the same document again changes nothing and drops nothing: the
    // target holds every key, and the target wins.
    let again = done(&conn, part("entities", rows));
    assert_eq!(again["rows_written"], 0, "{again}");
    assert_eq!(again["rows_skipped"], 5, "{again}");
    assert_eq!(again["dropped_reasons"], json!({}), "{again}");
}

#[test]
fn gh1720_a_unique_key_keeps_one_row_and_counts_the_rest() {
    let td = tempfile::TempDir::new().unwrap();
    let conn = cell_db(
        &td,
        "CREATE TABLE pinned (entity_id TEXT PRIMARY KEY, name TEXT, status TEXT);
         CREATE TABLE indexed (entity_id TEXT, name TEXT, status TEXT);
         CREATE UNIQUE INDEX indexed_key ON indexed (entity_id);",
    );
    for table in ["pinned", "indexed"] {
        let r = done(
            &conn,
            part(
                table,
                json!([
                    row("entity:rowan", "Rowan Pike", "active"),
                    row("entity:rowan", "Rowan P.", "active"),
                    row("entity:wren", "Wren Hale", "active"),
                ]),
            ),
        );
        assert_eq!(r["rows_written"], 2, "{table}: {r}");
        assert_eq!(r["rows_skipped"], 1, "{table}: {r}");
        assert_eq!(
            r["dropped_reasons"],
            json!({"duplicate_key": 1}),
            "{table}: the second row of a unique key is named: {r}"
        );
        assert_eq!(
            all_rows(&conn, table),
            owned(&[
                ("entity:rowan", "Rowan Pike", "active"),
                ("entity:wren", "Wren Hale", "active"),
            ]),
            "{table}"
        );
    }
}

#[test]
fn gh1720_the_receipt_names_the_row_a_unique_key_kept() {
    let td = tempfile::TempDir::new().unwrap();
    let conn = cell_db(
        &td,
        "CREATE TABLE pinned (entity_id TEXT PRIMARY KEY, name TEXT, status TEXT);",
    );
    let r = done(
        &conn,
        part(
            "pinned",
            json!([
                row("entity:rowan", "Rowan P.", "superseded"),
                row("entity:rowan", "Rowan Pike", "active"),
            ]),
        ),
    );
    assert_eq!(r["dropped_reasons"], json!({"duplicate_key": 1}), "{r}");
    assert_eq!(
        r["kept_on_duplicate_key"], "first_in_document",
        "the receipt names which row of the key won: {r}"
    );
    assert_eq!(
        all_rows(&conn, "pinned"),
        owned(&[("entity:rowan", "Rowan P.", "superseded")]),
        "the first row of the key in document order is the one that landed"
    );

    // Without a dropped duplicate key there is no winner to name.
    let other = done(
        &conn,
        part("pinned", json!([row("entity:wren", "Wren Hale", "active")])),
    );
    assert_eq!(other["dropped_reasons"], json!({}), "{other}");
    assert!(other.get("kept_on_duplicate_key").is_none(), "{other}");
}
