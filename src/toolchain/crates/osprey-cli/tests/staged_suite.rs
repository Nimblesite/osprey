//! Consolidated `staged_suite` integration tests for osprey-cli.

#[path = "common/effect_execution.rs"]
mod effect_execution;
#[path = "common/examples.rs"]
mod examples;
#[path = "common/parse_clean.rs"]
mod parse_clean;
#[path = "common/residue.rs"]
mod residue;
#[path = "common/staging.rs"]
mod staging;

#[path = "staged_suite/staged_backends.rs"]
mod staged_backends;
#[path = "staged_suite/staged_effects.rs"]
mod staged_effects;
#[path = "staged_suite/staged_hygiene.rs"]
mod staged_hygiene;
#[path = "staged_suite/staged_multiplicity.rs"]
mod staged_multiplicity;
