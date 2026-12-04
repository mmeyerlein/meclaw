//! Test harness `curator_proof` of `meclaw-cells`: one binary, one module per old file.
//! Written by scripts/harness_fold.py from tests/HARNESS.toml -- edit the table, not this file.

#[path = "../support/curator_hive.rs"]
pub mod curator_hive;
#[path = "../support/curator_lead.rs"]
pub mod curator_lead;
#[path = "../support/curator_target.rs"]
pub mod curator_target;
pub mod gh1659_a_curator_wall_travels;
pub mod gh1659_each_curator_of_a_member_travels;
pub mod gh1659_the_readme_names_the_walk_of_the_wall;
pub mod gh1722_a_wall_from_before_a_later_column_lands;
pub mod gh_d58_proof_a_fifth_model_cell_needs_no_change_in_the_curator;
