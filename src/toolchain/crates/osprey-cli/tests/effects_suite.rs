//! Consolidated `effects_suite` integration tests for osprey-cli.

#[cfg(unix)]
#[path = "common/bounded.rs"]
mod bounded;
#[cfg(unix)]
#[path = "common/bounded_program.rs"]
mod bounded_program;
#[path = "common/effect_execution.rs"]
mod effect_execution;
#[path = "common/examples.rs"]
mod examples;
#[path = "common/parse_clean.rs"]
mod parse_clean;
#[path = "common/repo_root.rs"]
mod repo_root;
#[path = "../../testkit.rs"]
mod testkit;

#[cfg(unix)]
#[path = "effects_suite/contended_turn_deadline.rs"]
mod contended_turn_deadline;
#[path = "effects_suite/curried_effects.rs"]
mod curried_effects;
#[path = "effects_suite/effect_installer_defects.rs"]
mod effect_installer_defects;
#[cfg(unix)]
#[path = "effects_suite/gc_effect_baton.rs"]
mod gc_effect_baton;
#[cfg(unix)]
#[path = "effects_suite/gc_fast_span_roots.rs"]
mod gc_fast_span_roots;
#[path = "effects_suite/handler_contract.rs"]
mod handler_contract;
#[path = "effects_suite/handler_returns.rs"]
mod handler_returns;
#[path = "effects_suite/handler_values.rs"]
mod handler_values;
