//! Consolidated integration tests for osprey-project (single test binary).

mod support;

#[path = "project_suite/constant_and_rewrite_coverage.rs"]
mod constant_and_rewrite_coverage;
#[path = "project_suite/cross_namespace_patterns.rs"]
mod cross_namespace_patterns;
#[path = "project_suite/cross_namespace_positional.rs"]
mod cross_namespace_positional;
#[path = "project_suite/discipline_purity.rs"]
mod discipline_purity;
#[path = "project_suite/entry_cells.rs"]
mod entry_cells;
#[path = "project_suite/example_rule_levels.rs"]
mod example_rule_levels;
#[path = "project_suite/generic_effect_resolution.rs"]
mod generic_effect_resolution;
#[path = "project_suite/host_cells.rs"]
mod host_cells;
#[path = "project_suite/library_entry.rs"]
mod library_entry;
#[path = "project_suite/math_sources.rs"]
mod math_sources;
#[path = "project_suite/module_defects.rs"]
mod module_defects;
#[path = "project_suite/module_diagnostics.rs"]
mod module_diagnostics;
#[path = "project_suite/modules.rs"]
mod modules;
#[path = "project_suite/opaque_boundary.rs"]
mod opaque_boundary;
#[path = "project_suite/project_advice.rs"]
mod project_advice;
#[path = "project_suite/record_lambda_inference.rs"]
mod record_lambda_inference;
#[path = "project_suite/source_dependencies.rs"]
mod source_dependencies;
#[path = "project_suite/source_order.rs"]
mod source_order;
#[path = "project_suite/state_modules.rs"]
mod state_modules;
#[path = "project_suite/workspace_dependencies.rs"]
mod workspace_dependencies;
