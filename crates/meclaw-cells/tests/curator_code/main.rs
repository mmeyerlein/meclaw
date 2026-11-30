//! Test harness `curator_code` of `meclaw-cells`: one binary, one module per old file.
//! Written by scripts/harness_fold.py from tests/HARNESS.toml -- edit the table, not this file.

#[path = "../support/curator_hive.rs"]
pub mod curator_hive;
#[path = "../support/curator_profiles.rs"]
pub mod curator_profiles;
pub mod gh1673_a_session_is_rebuilt_from_the_wall;
pub mod gh1673_inner_rows_stand_on_the_wall;
pub mod gh1673_the_rebuild_takes_the_live_way;
pub mod gh1674_a_session_is_its_curators;
pub mod gh1674_the_leaf_of_variables;
