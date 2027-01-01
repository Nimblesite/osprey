//! `osprey math` — print the Osprey module generated from a Lean math source
//! ([MATH-CODE-COMMANDS], `docs/specs/tooling/MathToCode.md`).
//!
//! The command writes nothing: a project build generates and stores the same
//! module itself. It exists so the generated code of one formula can be read.

use crate::invocation::Cli;
use osprey_syntax::Flavor;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: osprey math <file.lean>";

/// The Osprey text to compile for the one file `cli` names, with its flavor: a
/// math source is compiled as the module generated from it, as in a project
/// ([MATH-CODE-SOURCES]).
pub(crate) fn readable(cli: &Cli, source: String) -> Result<(String, Flavor), ExitCode> {
    let Some(module) = osprey_project::math_module(Path::new(&cli.path), &source) else {
        return osprey_syntax::resolve_flavor(cli.flavor, &cli.path, &source)
            .map(|flavor| (source, flavor))
            .map_err(|error| crate::usage_error(&error));
    };
    module.map(|text| (text, Flavor::Ml)).map_err(|refusal| {
        crate::pipeline::print_project_errors(&[refusal], &cli.path);
        ExitCode::FAILURE
    })
}

/// Entry point for `osprey math`; `args` excludes the `math` subcommand word.
pub(crate) fn run(args: &[String]) -> ExitCode {
    let [file] = args else {
        return crate::usage_error(USAGE);
    };
    let source = match std::fs::read_to_string(file) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("{file}: {error}");
            return ExitCode::FAILURE;
        }
    };
    match osprey_math::generate(file, &source) {
        Ok(module) => {
            out!("{module}");
            ExitCode::SUCCESS
        }
        Err(refusal) => {
            eprintln!("{file}:{refusal}");
            ExitCode::FAILURE
        }
    }
}
