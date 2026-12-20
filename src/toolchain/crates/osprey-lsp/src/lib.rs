//! The Osprey language server.
//!
//! A Rust LSP built on the pinned `lspkit` crates: [`lspkit_server`] for the
//! JSON-RPC transport/dispatch, [`lspkit::vfs`] for the open-document store, and
//! [`lspkit`]'s `EngineApi` contract (implemented by [`engine::OspreyEngine`])
//! for analysis. The compiler is driven in-process (`osprey_syntax` /
//! `osprey_types`) — diagnostics, outline, hover and navigation are computed
//! from the real AST, not by shelling out. [LSP-REUSE-LSPKIT]

pub mod analysis;
pub(crate) mod code_actions;
pub(crate) mod complete;
pub(crate) mod context;
pub(crate) mod diagnostics;
pub(crate) mod effects;
pub(crate) mod engine;
pub(crate) mod features;
pub(crate) mod hover;
mod inferred;
#[cfg(test)]
mod inferred_views;
pub(crate) mod keywords;
mod memberships;
pub(crate) mod mlrender;
pub(crate) mod model;
mod module_actions;
mod profiler;
mod project_cache;
mod project_sources;
pub(crate) mod reference_docs;
pub(crate) mod server;
#[cfg(test)]
mod test_support;
pub(crate) mod testing;
#[cfg(test)]
#[path = "../../testkit.rs"]
mod testkit;
pub(crate) mod text;
mod undocumented;
pub(crate) mod warning_actions;
pub(crate) mod wire;
pub(crate) mod workspace;

pub use crate::analysis::{builtin_hover, symbols_json};
pub use crate::mlrender::{fence as source_fence, signature as source_signature};
pub use crate::server::run_stdio;
pub use crate::testing::{test_case_names, tests_json, tests_json_located};
