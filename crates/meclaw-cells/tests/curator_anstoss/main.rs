//! Test harness `curator_anstoss` of `meclaw-cells`: one binary, one module per old file.
//! Written by scripts/harness_fold.py from tests/HARNESS.toml -- edit the table, not this file.

#[path = "../support/assemble_cell.rs"]
pub mod assemble_cell;
#[path = "../support/curator_hive.rs"]
pub mod curator_hive;
pub mod gh1658_the_collector_asks_no_recall;
pub mod gh1658_the_curator_opens_the_recall;
pub mod gh1658_the_policy_knows_since_when_the_window_holds_the_session;
pub mod gh1702_the_gap_recall_names_since_when_the_window_holds_the_session;
