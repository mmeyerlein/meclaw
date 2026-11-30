//! GH #1678 (R-W3-4, Fix-Runde 2): the model package key lists come only
//! from a start, which reads `llm-registry/package-schema.json` of the
//! colony's template tree. The core has no built-in copy, so an in-process
//! test that checks package behaviour without running the start installs the
//! repository's file first -- through the start's own init path, never a
//! second parser and never a copy of the lists in test code.

use std::path::{Path, PathBuf};

/// The template tree of this repository (`<repo>/templates`), read at test
/// run time.
pub fn repo_templates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates")
}

/// Copy this repository's package schema file into the template tree
/// `templates` of a test colony (`<templates>/llm-registry/package-schema.json`),
/// so a started colony with an llm cell finds it (review M4, Fix-Runde 4:
/// one helper instead of three hand copies).
///
/// # Panics
/// If the file cannot be copied -- the colony would not start.
pub fn copy_repo_package_schema(templates: &Path) {
    let to = templates.join("llm-registry/package-schema.json");
    let from = repo_templates().join("llm-registry/package-schema.json");
    if let Err(e) = to
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::copy(&from, &to).map(|_| ()))
    {
        panic!("copy {} to {}: {e}", from.display(), to.display());
    }
}

/// Install the package schema of this repository's template tree with
/// `install` -- the start's init path,
/// `meclaw_cells::llm::package_schema::install_from` (passed in: this crate
/// does not depend on `meclaw-cells`). Idempotent: a second call reads the
/// same file and the init path takes the same schema again.
///
/// # Panics
/// If the repository's file is missing or refused -- a test that checks
/// package behaviour against no schema has measured nothing.
pub fn install_repo_package_schema<E: std::fmt::Debug>(
    install: impl FnOnce(&Path) -> Result<(), E>,
) {
    let templates = repo_templates();
    if let Err(e) = install(&templates) {
        panic!("package schema of {}: {e:?}", templates.display());
    }
}
