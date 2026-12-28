use super::*;
use crate::invocation::*;
use crate::linking::*;
use crate::native::*;
use crate::pipeline::*;
use crate::profiling::*;
use crate::project::CompilationInput;
use crate::sandbox::Policy;
use std::path::PathBuf;

mod check_once;
mod execution;
mod invocation;
mod lowering;

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_string()).collect()
}

fn cli(path: impl Into<String>, mode: &str, policy: Policy) -> Cli {
    Cli {
        path: path.into(),
        mode: mode.to_string(),
        quiet: true,
        warnings: Warnings::Report,
        policy,
        memory: "gc".to_string(),
        target: target::default(),
        exports: MobileExports::All,
        output: None,
        debug: false,
        arith_trace: ArithTrace::Off,
        debug_options: debug_options::DebugOptions::default(),
        profile: false,
        flavor: None,
        program_args: Vec::new(),
    }
}

/// Assemble one source with the production project resolver for ABI tests.
pub(crate) fn assembled_program(source: &str, root: &str, file: &str) -> osprey_ast::Program {
    osprey_project::assemble(
        &osprey_project::ProjectConfig::for_root(std::path::Path::new(root)),
        &[osprey_project::SourceFile {
            path: PathBuf::from(file),
            flavor: Flavor::Default,
            source: source.to_string(),
            program: osprey_syntax::parse_program(source).program,
            discipline: None,
        }],
    )
    .expect("assemble fixture")
    .program
}
