//! Phase-8 `llm`-Cell module — OpenAI Translate, atomic-emit, with cell.db.
//!
//! Grown incrementally over the phase-8 task series T2..T26; the shipped
//! surface is documented in `docs/cell-types.md` § `llm`.

pub mod auth;
pub mod calibration;
pub mod cell;
pub(crate) mod continuation;
pub mod factory;
pub(crate) mod latency;
pub(crate) mod output;
pub(crate) mod package;
/// GH #1678 (R-W3-4): the key lists of the model package, read from the
/// registry's schema file at start.
pub mod package_schema;
pub mod params;
pub(crate) mod partial;
pub(crate) mod sanitize;
pub(crate) mod seed;
pub(crate) mod state;
pub(crate) mod system_gate;
pub mod token_broker;
pub(crate) mod tool_scope;
pub(crate) mod translate;
pub(crate) mod translate_anthropic;
pub(crate) mod translate_decisions;
pub(crate) mod translate_responses;
pub(crate) mod window;
pub mod wire;

pub use cell::LlmCell;
pub use factory::LlmCellFactory;
/// GH #890: the hop keys the cell writes, read by the template sweep
/// `gh890_every_llm_cell_declares_what_output_writes`.
pub use output::HOP_KEYS;
/// GH #1449: the package line -- its route, its hop keys and the keys of its
/// body slot, read by the template sweep
/// `gh1449_an_llm_cell_tells_the_curator_its_package`.
pub use package::{PACKAGE_HOP_KEYS, PACKAGE_LINE_KEYS, PACKAGE_ROUTE};
pub use params::{AuthMode, LlmParams, WireDialect};
/// GH #1410: the hop keys of a partial, read by the template sweep
/// `gh1410_a_partial_llm_cell_declares_the_partial_lane`.
pub use partial::PARTIAL_HOP_KEYS;
