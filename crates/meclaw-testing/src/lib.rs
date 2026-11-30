//! `meclaw-testing`: fixtures and helpers for unit, integration, and phase-demo tests.
//!
//! Internal crate — the public contract is the HTTP API and the template DSL;
//! no SemVer guarantee on Rust items. See README.md § Stability.

pub mod bootstrap_apply;
pub mod code_wire;
mod colony_handle;
pub mod deadline;
pub mod emissions;
pub mod factories;
pub mod log_recorder;
mod message_builder;
pub mod mock_cartesia;
pub mod mock_deepgram;
pub mod mock_elevenlabs;
pub mod mock_gpt_live;
pub mod mock_http;
pub mod mock_openai_realtime;
pub mod mock_openai_tts;
pub mod mock_slack;
pub mod mock_sse;
pub mod mocks;
pub mod package_schema;
pub mod page_scripts;
pub mod ports;
pub mod shipped_params;
pub mod surface_listener;
mod test_root;
pub mod topologies;
pub mod voice_client;
pub mod wait;

pub use code_wire::{
    code_stdin, code_stdin_bytes, emit_all, emit_one, resolve_script_vars, run_shipped_script,
    shipped_script,
};
pub use colony_handle::{
    API_READ_DEFAULT, AUDIT_PAGE, ColonyHandle, DEAD_LETTERS_PAGE, HARNESS_DRAIN_BUDGET_MS,
    LogMark, MESSAGES_PAGE, OnePage, spawn_colony_task_at,
};
pub use emissions::EmissionsExt;
pub use factories::EmitOnceMockCellFactory;
pub use factories::{SPAWN_REFUSAL, SpawnRefusesCellFactory};
pub use message_builder::MessageBuilder;
pub use mocks::EmitOnceMockCell;
pub use package_schema::install_repo_package_schema;
pub use ports::free_port;
pub use shipped_params::{NEVER_CRON, override_params_on_disk, quiet_keeper_night};
pub use surface_listener::{surface_listener, wait_for_mount};
pub use test_root::TestRoot;
