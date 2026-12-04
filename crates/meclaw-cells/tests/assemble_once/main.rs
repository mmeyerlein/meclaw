//! Test harness `assemble_once` of `meclaw-cells`: one binary, one module per old file.
//! Written by scripts/harness_fold.py from tests/HARNESS.toml -- edit the table, not this file.

#[path = "../support/assemble_cell.rs"]
pub mod assemble_cell;
pub mod gh1553_brief_enrol_door;
pub mod gh1553_brief_views;
pub mod gh1714_a_dropped_sentence_reaches_no_window;
pub mod gh1714_one_answer_beside_a_waited_call;
pub mod gh_d54g_oneanswer_once;
