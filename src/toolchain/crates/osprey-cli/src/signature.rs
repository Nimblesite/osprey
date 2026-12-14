//! `osprey <file> --signature`: the ML export signature of every module of
//! one source file, as an importing checker receives it under `hm`
//! ([TYPES-DISCIPLINE-PROTOCOL]). A reference discipline such as
//! `passthrough` asks the compiler for its module's signature this way
//! instead of carrying a second inference.

use crate::invocation::Cli;
use osprey_project::{ProjectConfig, SourceFile};
use std::path::Path;
use std::process::ExitCode;

/// Print the signature blocks, or the canonical AST, of the file at
/// `cli.path`, or the diagnostic.
pub(crate) fn print(cli: &Cli) -> ExitCode {
    let text = if cli.mode == "--ast-json" {
        ast_json(cli)
    } else {
        signature(cli)
    };
    match text {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// The text and flavor of the one source file `cli` names.
fn single_source(cli: &Cli) -> Result<(String, osprey_syntax::Flavor), String> {
    if crate::project::is_project_path(&cli.path) {
        return Err(format!("{} applies to a single source file", cli.mode));
    }
    let source = std::fs::read_to_string(&cli.path)
        .map_err(|error| format!("error: cannot read {}: {error}", cli.path))?;
    let flavor = osprey_syntax::resolve_flavor(cli.flavor, &cli.path, &source)?;
    Ok((source, flavor))
}

fn located(cli: &Cli, error: &osprey_syntax::SyntaxError) -> String {
    format!(
        "{}:{}:{}: {}",
        cli.path, error.position.line, error.position.column, error.message
    )
}

/// `osprey <file> --ast-json`: the canonical AST and comments of the file as
/// a checker receives them in `module.ast` ([VERIFY-EMBEDDING-AST]).
fn ast_json(cli: &Cli) -> Result<String, String> {
    let (source, flavor) = single_source(cli)?;
    let ast = osprey_project::discipline::protocol::Ast::parse(&source, flavor)
        .map_err(|error| located(cli, &error))?;
    ast.to_line().map(|line| format!("{line}\n"))
}

fn signature(cli: &Cli) -> Result<String, String> {
    let (source, flavor) = single_source(cli)?;
    let path = Path::new(&cli.path);
    let parsed = osprey_syntax::parse_program_with_flavor(&source, flavor);
    if let Some(error) = parsed.errors.first() {
        return Err(located(cli, error));
    }
    let file = SourceFile {
        path: std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()),
        flavor,
        source,
        program: parsed.program,
        discipline: None,
    };
    let root = path.parent().map_or_else(|| Path::new("."), Path::new);
    osprey_project::discipline::export_signature(&ProjectConfig::for_root(root), &file)
        .map_err(|error| error.message)
}
