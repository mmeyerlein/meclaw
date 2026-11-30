//! GH #1678 (R-W3-4): the key lists of the model package come from a schema
//! file of the template tree, not from Rust constants.
//!
//! `llm-registry/package-schema.json` under the colony's template root
//! (`--templates`, default `<root>/templates`) names the keys of a model
//! package (`model_package_keys`, what the registry pushes and a turn may not
//! touch) and the keys of the package line (`package_line_keys`, what an llm
//! cell with `package_line` on tells its curator). The start reads the file
//! once from that tree ([`install_from`]), so a new key is a line in the file
//! and needs no new build (K ruling B on R-W3-4, OR-w3.schema.4). The boundary
//! stays as strict as before: the parse takes only keys an llm cell knows as a
//! param and a params-only message may set (never an immutable key, never an
//! unknown one).
//!
//! A broken file stops the start (`llm_package_schema_invalid`, naming the
//! file). A missing file stops it only when the colony has an llm cell: the
//! start records the absence, and every llm param parse after it refuses with
//! `llm_package_schema_missing` ([`require`]) -- at boot, in `--validate`,
//! and for an llm cell a mutation grows later. A colony without an llm cell
//! starts without the file.
//!
//! The core carries no built-in copy of the file: a process that never ran
//! the start has empty lists. An in-process test that checks package
//! behaviour installs the repository's file through [`install_from`] first
//! (`meclaw_testing::install_repo_package_schema`).

use crate::llm::params::{IMMUTABLE_PARAM_KEYS, KNOWN_PARAM_KEYS};
use meclaw_core::serde_json::{self, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The path of the schema file, from the template root.
pub const SCHEMA_FILE: &str = "llm-registry/package-schema.json";

/// The `schema` value the file states.
pub const SCHEMA_VERSION: &str = "llm-package-keys/1";

/// The start error of a schema file the core does not take.
pub const ERROR_INVALID: &str = "llm_package_schema_invalid";

/// The refusal of an llm cell whose start found no schema file.
pub const ERROR_MISSING: &str = "llm_package_schema_missing";

/// The floor of `model_package_keys` (review I3): the keys the core itself
/// reads as package keys, so a file can never hand a turn the model, the
/// provider, the credential or the tool form (R-W3-4 "as strict as before";
/// pins gh853, gh1665).
pub const REQUIRED_MODEL_PACKAGE_KEYS: &[&str] =
    &["model", "provider", "credential_ref", "tool_form"];

/// The floor of `package_line_keys` (review I3): the line always names
/// model, provider (R-34-3, GH #1665 strand merkmal2) and tool form (GH #1665
/// strand merkmal).
pub const REQUIRED_PACKAGE_LINE_KEYS: &[&str] = &["model", "provider", "tool_form"];

/// Why a schema file was refused. Every message names the file. (No
/// `thiserror` in this crate: Display by hand, like `voice::contract`.)
#[derive(Debug, Clone, PartialEq)]
pub enum PackageSchemaError {
    /// The file at the named path could not be read or was refused at start.
    File {
        /// The file.
        file: PathBuf,
        /// Why (a read error, or a refusal of its text).
        why: String,
    },
    /// A second start in one process read another schema than the first.
    Conflict {
        /// The file of the second start.
        file: PathBuf,
    },
    /// The file is no JSON object of the expected shape.
    Shape(String),
    /// A list names a key the llm cell does not know as a param.
    UnknownParam {
        /// The list.
        list: &'static str,
        /// The key.
        key: String,
    },
    /// A list names an immutable param (a credential, a gate).
    ImmutableParam {
        /// The list.
        list: &'static str,
        /// The key.
        key: String,
    },
    /// A list lacks a key the core itself reads (review I3).
    MissingKey {
        /// The list.
        list: &'static str,
        /// The key.
        key: &'static str,
    },
}

impl std::fmt::Display for PackageSchemaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::File { file, why } => {
                return write!(
                    f,
                    "{ERROR_INVALID}: llm package schema {}: {why}",
                    file.display()
                );
            }
            Self::Conflict { file } => {
                return write!(
                    f,
                    "{ERROR_INVALID}: llm package schema {}: another start of this process \
                     already read a different schema",
                    file.display()
                );
            }
            _ => {}
        }
        write!(f, "llm package schema {SCHEMA_FILE}: {}", self.reason())
    }
}

impl PackageSchemaError {
    /// Why a text was refused, without the file prefix (review M1: the
    /// `File` error names its path once and carries only this).
    fn reason(&self) -> String {
        match self {
            Self::File { why, .. } => why.clone(),
            Self::Conflict { .. } => {
                "another start of this process already read a different schema".into()
            }
            Self::Shape(why) => why.clone(),
            Self::UnknownParam { list, key } => {
                format!("{list} names '{key}', which is no llm param")
            }
            Self::ImmutableParam { list, key } => {
                format!("{list} names '{key}', an immutable param")
            }
            Self::MissingKey { list, key } => format!("{list} lacks '{key}', a key the core reads"),
        }
    }
}

impl std::error::Error for PackageSchemaError {}

/// The two key lists of a parsed schema file.
#[derive(Debug, Clone, PartialEq)]
pub struct PackageSchema {
    /// The keys of a model package, in the file's order.
    pub model_package_keys: Vec<&'static str>,
    /// The keys of the package line, in the file's order.
    pub package_line_keys: Vec<&'static str>,
}

impl PackageSchema {
    /// Parse and check a schema text. Each key is returned as the llm cell's
    /// own spelling of the param (`KNOWN_PARAM_KEYS`), so the lists borrow
    /// nothing from the text.
    pub fn parse(text: &str) -> Result<Self, PackageSchemaError> {
        let shape = |why: &str| PackageSchemaError::Shape(why.to_string());
        let value: Value =
            serde_json::from_str(text).map_err(|e| PackageSchemaError::Shape(e.to_string()))?;
        let obj = value
            .as_object()
            .ok_or_else(|| shape("must be a JSON object"))?;
        const TOP: &[&str] = &["schema", "model_package_keys", "package_line_keys"];
        if let Some(k) = obj.keys().find(|k| !TOP.contains(&k.as_str())) {
            return Err(shape(&format!("names an unknown key '{k}'")));
        }
        if obj.get("schema").and_then(Value::as_str) != Some(SCHEMA_VERSION) {
            return Err(shape(&format!("schema must be '{SCHEMA_VERSION}'")));
        }
        let schema = Self {
            model_package_keys: keys(obj.get("model_package_keys"), "model_package_keys")?,
            package_line_keys: keys(obj.get("package_line_keys"), "package_line_keys")?,
        };
        for (list, have, need) in [
            (
                "model_package_keys",
                &schema.model_package_keys,
                REQUIRED_MODEL_PACKAGE_KEYS,
            ),
            (
                "package_line_keys",
                &schema.package_line_keys,
                REQUIRED_PACKAGE_LINE_KEYS,
            ),
        ] {
            if let Some(key) = need.iter().copied().find(|k| !have.contains(k)) {
                return Err(PackageSchemaError::MissingKey { list, key });
            }
        }
        Ok(schema)
    }
}

/// One list: a non-empty array of distinct strings, each a param a
/// params-only message may set.
fn keys(
    value: Option<&Value>,
    list: &'static str,
) -> Result<Vec<&'static str>, PackageSchemaError> {
    let shape = |why: String| PackageSchemaError::Shape(format!("{list} {why}"));
    let items = value
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or_else(|| shape("must be a non-empty list of key names".into()))?;
    let mut out: Vec<&'static str> = Vec::with_capacity(items.len());
    for item in items {
        let key = item
            .as_str()
            .ok_or_else(|| shape("must hold strings only".into()))?;
        if IMMUTABLE_PARAM_KEYS.contains(&key) {
            return Err(PackageSchemaError::ImmutableParam {
                list,
                key: key.into(),
            });
        }
        let Some(known) = KNOWN_PARAM_KEYS.iter().copied().find(|k| *k == key) else {
            return Err(PackageSchemaError::UnknownParam {
                list,
                key: key.into(),
            });
        };
        if out.contains(&known) {
            return Err(shape(format!("names '{key}' twice")));
        }
        out.push(known);
    }
    Ok(out)
}

/// What the start found in the template tree.
#[derive(Debug, PartialEq)]
enum Installed {
    /// The file, read and taken.
    Read(PackageSchema),
    /// No file at this path.
    Missing(PathBuf),
}

static INSTALLED: OnceLock<Installed> = OnceLock::new();

/// The schema file under a template root.
pub fn schema_path(library: &Path) -> PathBuf {
    library.join(SCHEMA_FILE)
}

/// Read the schema file of a template root. `Ok(None)`: there is none.
/// Sync file I/O: the start calls it on a blocking thread.
pub fn load_package_schema(library: &Path) -> Result<Option<PackageSchema>, PackageSchemaError> {
    let file = schema_path(library);
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(PackageSchemaError::File {
                file,
                why: e.to_string(),
            });
        }
    };
    PackageSchema::parse(&text)
        .map(Some)
        .map_err(|e| PackageSchemaError::File {
            file,
            why: e.reason(),
        })
}

/// The start: read the schema file of the colony's template tree once and
/// make its lists the process's. A broken file is the start error; a missing
/// one is recorded, and an llm cell is refused from then on ([`require`]).
/// Sync file I/O: the start calls it on a blocking thread.
pub fn install_from(library: &Path) -> Result<(), PackageSchemaError> {
    let found = match load_package_schema(library)? {
        Some(schema) => Installed::Read(schema),
        None => Installed::Missing(schema_path(library)),
    };
    let same = match (INSTALLED.get(), &found) {
        (None, _) => {
            // A race of two starts in one process ends in the comparison below.
            let _ = INSTALLED.set(found);
            return Ok(());
        }
        (Some(Installed::Read(a)), Installed::Read(b)) => a == b,
        (Some(Installed::Missing(_)), Installed::Missing(_)) => true,
        _ => false,
    };
    if same {
        Ok(())
    } else {
        Err(PackageSchemaError::Conflict {
            file: schema_path(library),
        })
    }
}

/// May an llm cell be built? Refused when the start found no schema file in
/// the template tree (`llm_package_schema_missing`, naming the path).
pub fn require() -> Result<(), String> {
    match INSTALLED.get() {
        Some(Installed::Missing(file)) => Err(format!(
            "{ERROR_MISSING}: the colony has an llm cell, but its template tree has no \
             llm package schema ({}); start the colony with the --templates tree that \
             carries it",
            file.display()
        )),
        _ => Ok(()),
    }
}

/// The schema the lists read: the start's; `None` before a start and after a
/// start without the file.
fn current_package_schema() -> Option<&'static PackageSchema> {
    match INSTALLED.get() {
        Some(Installed::Read(schema)) => Some(schema),
        Some(Installed::Missing(_)) | None => None,
    }
}

/// One list of the schema, read like the slice it replaces
/// (`MODEL_PACKAGE_KEYS.contains(..)`, `.iter()`). Empty before a start and
/// after a start without the file, where [`require`] refuses every llm cell.
pub struct SchemaKeys(fn(&PackageSchema) -> &[&'static str]);

impl SchemaKeys {
    /// The list `pick` selects.
    pub const fn new(pick: fn(&PackageSchema) -> &[&'static str]) -> Self {
        Self(pick)
    }
}

impl std::ops::Deref for SchemaKeys {
    type Target = [&'static str];
    fn deref(&self) -> &Self::Target {
        match current_package_schema() {
            Some(schema) => (self.0)(schema),
            None => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_templates() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates")
    }

    #[test]
    fn the_shipped_schema_file_is_read_at_start() {
        let schema = load_package_schema(&repo_templates())
            .expect("the shipped schema parses")
            .expect("the shipped tree carries the schema");
        install_from(&repo_templates()).expect("the start takes the shipped tree");
        assert_eq!(current_package_schema(), Some(&schema));
        assert!(schema.model_package_keys.contains(&"model"));
        assert!(schema.package_line_keys.contains(&"provider"));
    }

    /// Fix-Runde 2 (Option A, gate_plan rule "include target stays in
    /// reach"): the core carries no built-in copy of the file. A process
    /// that never ran the start has empty lists; the test helper installs the
    /// repository's file through the start's init path, twice without harm.
    #[test]
    fn a_process_without_a_start_has_no_lists_until_the_tree_is_installed() {
        let keys = &crate::llm::params::MODEL_PACKAGE_KEYS;
        let line = &crate::llm::package::PACKAGE_LINE_KEYS;
        assert!(keys.is_empty(), "no start, no list: {:?}", keys.to_vec());
        assert!(line.is_empty(), "no start, no list: {:?}", line.to_vec());
        meclaw_testing::install_repo_package_schema(install_from);
        meclaw_testing::install_repo_package_schema(install_from);
        let schema = load_package_schema(&repo_templates()).unwrap().unwrap();
        assert_eq!(&keys[..], &schema.model_package_keys[..]);
        assert_eq!(&line[..], &schema.package_line_keys[..]);
    }

    /// Pin (c): a broken file is a named error, never an empty list.
    #[test]
    fn a_broken_schema_file_is_a_named_error() {
        for text in [
            "{",
            "[]",
            r#"{"schema":"llm-package-keys/1","model_package_keys":[],"package_line_keys":["model"]}"#,
            r#"{"schema":"llm-package-keys/2","model_package_keys":["model"],"package_line_keys":["model"]}"#,
            r#"{"schema":"llm-package-keys/1","model_package_keys":["model"],"package_line_keys":["model"],"x":1}"#,
            r#"{"schema":"llm-package-keys/1","model_package_keys":["model","model"],"package_line_keys":["model"]}"#,
        ] {
            let err = PackageSchema::parse(text).expect_err(text);
            assert!(err.to_string().contains(SCHEMA_FILE), "{err}");
        }
        let unknown = r#"{"schema":"llm-package-keys/1","model_package_keys":["modell"],"package_line_keys":["model"]}"#;
        assert!(matches!(
            PackageSchema::parse(unknown),
            Err(PackageSchemaError::UnknownParam { ref key, .. }) if key == "modell"
        ));
        let secret = r#"{"schema":"llm-package-keys/1","model_package_keys":["model"],"package_line_keys":["api_key"]}"#;
        assert!(matches!(
            PackageSchema::parse(secret),
            Err(PackageSchemaError::ImmutableParam { ref key, .. }) if key == "api_key"
        ));
    }

    /// Pin (c), file half: a broken file read from a template root is the
    /// start error, naming the file and the code; a missing one is no error.
    #[test]
    fn a_broken_file_under_the_template_root_names_itself() {
        let td = tempfile::TempDir::new().unwrap();
        assert_eq!(load_package_schema(td.path()), Ok(None));
        std::fs::create_dir_all(td.path().join("llm-registry")).unwrap();
        std::fs::write(schema_path(td.path()), "{").unwrap();
        let err = load_package_schema(td.path()).unwrap_err().to_string();
        assert!(err.starts_with(ERROR_INVALID), "{err}");
        assert!(
            err.contains(&schema_path(td.path()).display().to_string()),
            "{err}"
        );
        // Review M1 (Fix-Runde 4): the file is named once, not twice.
        assert_eq!(err.matches("llm package schema").count(), 1, "{err}");
    }

    /// Review I3 (Fix-Runde 4): a file must carry at least the keys the core
    /// itself reads -- a turn may never move the model, the provider, the
    /// credential or the tool form, and the line always names model,
    /// provider and tool form (GH #1665). A missing one is a named error.
    #[test]
    fn a_schema_without_a_core_key_is_refused() {
        let shipped: Value =
            serde_json::from_str(&std::fs::read_to_string(schema_path(&repo_templates())).unwrap())
                .unwrap();
        for (list, key) in [
            ("model_package_keys", "model"),
            ("model_package_keys", "provider"),
            ("model_package_keys", "credential_ref"),
            ("model_package_keys", "tool_form"),
            ("package_line_keys", "model"),
            ("package_line_keys", "provider"),
            ("package_line_keys", "tool_form"),
        ] {
            let mut v = shipped.clone();
            v[list]
                .as_array_mut()
                .unwrap()
                .retain(|k| k.as_str() != Some(key));
            let err = PackageSchema::parse(&v.to_string()).expect_err(key);
            assert!(
                matches!(err, PackageSchemaError::MissingKey { list: l, key: k } if l == list && k == key),
                "{list}/{key}: {err}"
            );
            let td = tempfile::TempDir::new().unwrap();
            std::fs::create_dir_all(td.path().join("llm-registry")).unwrap();
            std::fs::write(schema_path(td.path()), v.to_string()).unwrap();
            let err = load_package_schema(td.path()).unwrap_err().to_string();
            assert!(err.starts_with(ERROR_INVALID), "{err}");
            assert!(
                err.contains(&schema_path(td.path()).display().to_string()),
                "{err}"
            );
            assert!(err.contains(&format!("'{key}'")), "{err}");
        }
    }

    /// Review M3 (Fix-Runde 4): after a start that found no file, an llm
    /// cell a mutation grows later is refused on the same parse path
    /// (`LlmParams::parse`), naming the code and the path.
    #[test]
    fn a_start_without_the_file_refuses_a_later_llm_cell() {
        let td = tempfile::TempDir::new().unwrap();
        install_from(td.path()).expect("a missing file is no start error");
        let err = crate::llm::LlmParams::parse(&meclaw_core::serde_json::json!({
            "provider": "openai", "model": "m", "api_key": "k"
        }))
        .unwrap_err();
        assert!(err.starts_with(ERROR_MISSING), "{err}");
        assert!(
            err.contains(&schema_path(td.path()).display().to_string()),
            "{err}"
        );
    }

    /// Pin (a): a key the schema file does not know and no param is, is
    /// still refused by the update -- with the message it always had.
    #[test]
    fn an_unknown_key_is_still_refused_with_the_same_message() {
        let base = crate::llm::LlmParams::parse(&meclaw_core::serde_json::json!({
            "provider": "openai", "model": "m", "api_key": "k"
        }))
        .unwrap();
        let schema = load_package_schema(&repo_templates()).unwrap().unwrap();
        assert!(!schema.model_package_keys.contains(&"modell"));
        let update = meclaw_core::serde_json::json!({"modell": "x"});
        let err = base.apply_update(update.as_object().unwrap()).unwrap_err();
        assert_eq!(
            err.detail(),
            "params update rejected: unknown param 'modell'"
        );
    }
}
