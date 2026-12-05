//! Consolidated integration tests for osprey-syntax (single test binary).

mod common;
mod typescript_common;

#[path = "syntax_suite/closing_runs.rs"]
mod closing_runs;
#[path = "syntax_suite/handler_syntax.rs"]
mod handler_syntax;
#[path = "syntax_suite/ml_coverage.rs"]
mod ml_coverage;
#[path = "syntax_suite/ml_elegance.rs"]
mod ml_elegance;
#[path = "syntax_suite/ml_modules.rs"]
mod ml_modules;
#[path = "syntax_suite/ml_parser_edges.rs"]
mod ml_parser_edges;
#[path = "syntax_suite/module_equiv.rs"]
mod module_equiv;
#[path = "syntax_suite/python.rs"]
mod python;
#[path = "syntax_suite/scope_syntax.rs"]
mod scope_syntax;
#[path = "syntax_suite/typescript.rs"]
mod typescript;
#[path = "syntax_suite/typescript_effects.rs"]
mod typescript_effects;
