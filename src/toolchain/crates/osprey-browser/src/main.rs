//! WASI command hosted by the browser worker [WASM-BROWSER-COMPILER].

use osprey_ast::{Position, Program};
use osprey_codegen::{sandbox, wasm_abi};
use osprey_project::{ProjectError, SourceFile};
use osprey_syntax::Flavor;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

mod project;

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
    let (runtime, filename, source) = read_request(input).map_err(|error| error.to_string())?;
    let wasm = match filename.as_str() {
        "main.ospml" => compile(&runtime, Flavor::Ml, source),
        "main.dart" => compile(&runtime, Flavor::Dart, source),
        "project.json" => project::compile(&runtime, &source),
        _ => Err("Select Osprey ML, Dart, or a project bundle.".to_owned()),
    }?;
    output.write_all(&wasm).map_err(|error| error.to_string())
}

/// Input is the runtime size (little-endian u32), the runtime bytes, the
/// source filename on a line of its own, then the UTF-8 source to EOF.
fn read_request(input: &mut impl Read) -> io::Result<(Vec<u8>, String, String)> {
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
    Ok((runtime, name.to_owned(), source.to_owned()))
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn compile(runtime: &[u8], flavor: Flavor, source: String) -> Result<Vec<u8>, String> {
    let path = filename(flavor);
    require_hm(osprey_syntax::discipline_marker(&source))?;
    let parsed = osprey_syntax::parse_program_with_flavor(&source, flavor);
    if !parsed.errors.is_empty() {
        return Err(lines(parsed.errors.into_iter().map(|error| {
            diagnostic(path, Some(error.position), &error.message)
        })));
    }
    if osprey_project::needs_assembly(&parsed.program) {
        let file = SourceFile {
            path: PathBuf::from(path),
            flavor,
            source,
            program: parsed.program,
            discipline: None,
        };
        project_module(file, path, runtime)
    } else {
        program_module(
            &parsed.program,
            &parsed.program,
            runtime,
            |position, message| diagnostic(path, position, message),
        )
    }
}

fn require_hm(discipline: Option<&str>) -> Result<(), String> {
    if discipline.is_none_or(|name| name == "hm") {
        return Ok(());
    }
    Err(
        "This program requires an external type checker. Compile it with the Osprey CLI."
            .to_owned(),
    )
}

fn filename(flavor: Flavor) -> &'static str {
    match flavor {
        Flavor::Dart => "main.dart",
        _ => "main.ospml",
    }
}

fn project_module(file: SourceFile, path: &str, runtime: &[u8]) -> Result<Vec<u8>, String> {
    let project = osprey_project::assemble_one(file)
        .map_err(|errors| lines(errors.iter().map(|error| project_diagnostic(path, error))))?;
    project::compile_assembled(&project, path, runtime)
}

fn program_module(
    source: &Program,
    backend: &Program,
    runtime: &[u8],
    locate: impl Fn(Option<Position>, &str) -> String,
) -> Result<Vec<u8>, String> {
    reject_capabilities(source)?;
    let checked = osprey_types::check_and_publish(source).map_err(|errors| {
        lines(
            errors
                .into_iter()
                .map(|error| locate(error.position, &error.message)),
        )
    })?;
    let reuse = std::ptr::eq(source, backend).then_some(checked);
    osprey_codegen::set_reused_check(reuse);
    let dispatcher = wasm_abi::dispatcher(backend);
    let ir = wasm_abi::validate(backend).and_then(|()| {
        osprey_codegen::compile_direct_wasm(backend, dispatcher.is_some())
            .map_err(|error| error.to_string())
    });
    osprey_codegen::set_reused_check(None);
    let ir = ir?;
    match dispatcher {
        Some(name) => osprey_wasm::compile_web(&ir, runtime, name),
        None => osprey_wasm::compile(&ir, runtime),
    }
}

fn reject_capabilities(program: &Program) -> Result<(), String> {
    let violations = sandbox::browser_violations(program, osprey_wasm::is_ferroui_extern);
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
