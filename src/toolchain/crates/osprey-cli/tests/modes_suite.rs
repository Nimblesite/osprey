//! Consolidated `modes_suite` integration tests for osprey-cli.

#[path = "common/answer.rs"]
mod answer;
#[path = "common/effect_execution.rs"]
mod effect_execution;
#[path = "common/repo_root.rs"]
mod repo_root;
#[path = "../../testkit.rs"]
mod testkit;

#[path = "modes_suite/ast_json_mode.rs"]
mod ast_json_mode;
#[path = "modes_suite/discipline_namespace.rs"]
mod discipline_namespace;
#[path = "modes_suite/discipline_projects.rs"]
mod discipline_projects;
// Its C host needs `__int128` and the Unix runtime archives.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[path = "modes_suite/export_answers.rs"]
mod export_answers;
#[path = "modes_suite/export_arithmetic.rs"]
mod export_arithmetic;
#[path = "modes_suite/library_exports.rs"]
mod library_exports;
#[path = "modes_suite/lowering_growth.rs"]
mod lowering_growth;
#[path = "modes_suite/math_command.rs"]
mod math_command;
#[path = "modes_suite/no_needless_main.rs"]
mod no_needless_main;
#[path = "modes_suite/no_osprey_panics.rs"]
mod no_osprey_panics;
#[path = "modes_suite/operation_modes.rs"]
mod operation_modes;
#[path = "modes_suite/ownership_mode.rs"]
mod ownership_mode;
#[path = "modes_suite/profiling_examples.rs"]
mod profiling_examples;
#[path = "modes_suite/python_arc.rs"]
mod python_arc;
#[path = "modes_suite/python_interop.rs"]
mod python_interop;
#[path = "modes_suite/signature_mode.rs"]
mod signature_mode;
#[path = "modes_suite/signed_patterns.rs"]
mod signed_patterns;
#[path = "modes_suite/static_selection.rs"]
mod static_selection;
#[path = "modes_suite/target_capabilities.rs"]
mod target_capabilities;

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
