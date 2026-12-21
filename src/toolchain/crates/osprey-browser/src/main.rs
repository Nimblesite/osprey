//! WASI command hosted by the browser worker [WASM-BROWSER-COMPILER].

use osprey_ast::{Position, Program};
use osprey_codegen::sandbox::{self, Policy};
use osprey_project::{ProjectError, SourceFile};
use osprey_syntax::Flavor;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let result = run(&mut io::stdin().lock(), &mut io::stdout().lock());
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(input: &mut impl Read, output: &mut impl Write) -> Result<(), String> {
    let (runtime, flavor, source) = read_request(input).map_err(|error| error.to_string())?;
    let wasm = compile(&runtime, flavor, source)?;
    output.write_all(&wasm).map_err(|error| error.to_string())
}

/// Input is the runtime size (little-endian u32), the runtime bytes, the
/// source filename on a line of its own, then the UTF-8 source to EOF.
fn read_request(input: &mut impl Read) -> io::Result<(Vec<u8>, Flavor, String)> {
    let mut size = [0; 4];
    input.read_exact(&mut size)?;
    let size = u32::from_le_bytes(size);
    let mut runtime = Vec::new();
    let received = input.take(u64::from(size)).read_to_end(&mut runtime)?;
    if u32::try_from(received).ok() != Some(size) {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "Incomplete Wasm runtime",
        ));
    }
    let mut request = String::new();
    let _ = input.read_to_string(&mut request)?;
    let (name, source) = request
        .split_once('\n')
        .ok_or_else(|| invalid("Missing source filename"))?;
    let flavor = match name {
        "main.ospml" => Flavor::Ml,
        "main.dart" => Flavor::Dart,
        _ => return Err(invalid("Select Osprey ML or Dart")),
    };
    Ok((runtime, flavor, source.to_owned()))
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn compile(runtime: &[u8], flavor: Flavor, source: String) -> Result<Vec<u8>, String> {
    let path = filename(flavor);
    if osprey_syntax::discipline_marker(&source).is_some_and(|name| name != "hm") {
        return Err(
            "This program requires an external type checker. Compile it with the Osprey CLI."
                .to_owned(),
        );
    }
    let parsed = osprey_syntax::parse_program_with_flavor(&source, flavor);
    if !parsed.errors.is_empty() {
        return Err(lines(parsed.errors.into_iter().map(|error| {
            diagnostic(path, Some(error.position), &error.message)
        })));
    }
    let ir = if osprey_project::needs_assembly(&parsed.program) {
        let file = SourceFile {
            path: PathBuf::from(path),
            flavor,
            source,
            program: parsed.program,
            discipline: None,
        };
        project_ir(file, path)?
    } else {
        program_ir(&parsed.program, &parsed.program, path)?
    };
    osprey_wasm::compile(&ir, runtime)
}

fn filename(flavor: Flavor) -> &'static str {
    match flavor {
        Flavor::Dart => "main.dart",
        _ => "main.ospml",
    }
}

fn project_ir(file: SourceFile, path: &str) -> Result<String, String> {
    let project = osprey_project::assemble_one(file)
        .map_err(|errors| lines(errors.iter().map(|error| project_diagnostic(path, error))))?;
    program_ir(&project.source_program(), project.backend_program(), path)
}

fn program_ir(source: &Program, backend: &Program, path: &str) -> Result<String, String> {
    reject_capabilities(source)?;
    let checked = osprey_types::check_and_publish(source).map_err(|errors| {
        lines(
            errors
                .into_iter()
                .map(|error| diagnostic(path, error.position, &error.message)),
        )
    })?;
    let reuse = std::ptr::eq(source, backend).then_some(checked);
    osprey_codegen::set_reused_check(reuse);
    let ir = osprey_codegen::compile_direct_wasm(backend, false);
    osprey_codegen::set_reused_check(None);
    ir.map_err(|error| error.to_string())
}

fn reject_capabilities(program: &Program) -> Result<(), String> {
    let violations = sandbox::violations(program, Policy::sandbox());
    if violations.is_empty() {
        return Ok(());
    }
    Err(violations.join("\n"))
}

fn diagnostic(path: &str, position: Option<Position>, message: &str) -> String {
    match position {
        Some(position) => format!(
            "{path}:{}:{}: {message}",
            position.line,
            position.column + 1
        ),
        None => format!("{path}: {message}"),
    }
}

fn project_diagnostic(path: &str, error: &ProjectError) -> String {
    match (error.line, error.column) {
        (Some(line), Some(column)) => format!("{path}:{line}:{}: {}", column + 1, error.message),
        (Some(line), None) => format!("{path}:{line}: {}", error.message),
        (None, _) => format!("{path}: {}", error.message),
    }
}

fn lines(messages: impl Iterator<Item = String>) -> String {
    messages.collect::<Vec<_>>().join("\n")
}
