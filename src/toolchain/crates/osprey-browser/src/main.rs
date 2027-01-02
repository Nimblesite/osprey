//! WASI command hosted by the browser worker [WASM-BROWSER-COMPILER].

use osprey_ast::{Position, Program};
use osprey_codegen::{sandbox, wasm_abi};
use osprey_project::{ProjectError, SourceFile};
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
        "main.ospml" | "main.dart" | "main.osp" | "main.py" | "main.ts" | "main.clj" => {
            compile(&runtime, &filename, source)
        }
        "project.json" => project::compile(&runtime, &source),
        _ => Err("Choose a supported Osprey source file or project bundle.".to_owned()),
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

fn compile(runtime: &[u8], path: &str, source: String) -> Result<Vec<u8>, String> {
    let flavor = osprey_syntax::resolve_flavor(None, path, &source)?;
    require_hm(osprey_syntax::discipline_marker(&source))?;
    let parsed = osprey_syntax::parse_program_with_flavor(&source, flavor);
    if !parsed.errors.is_empty() {
        return Err(lines(parsed.errors.into_iter().map(|error| {
            diagnostic(path, &source, Some(error.position), &error.message)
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
            |position, message| diagnostic(path, &source, position, message),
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
        osprey_codegen::compile_browser_wasm(backend, dispatcher.is_some())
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

fn diagnostic(path: &str, source: &str, position: Option<Position>, message: &str) -> String {
    let Some(pos) = position else {
        return format!("{path}: {message}");
    };
    // Lowering uses out-of-line columns as unique IDs for generated bindings.
    let line = usize::try_from(pos.line).ok();
    let text = line.and_then(|n| source.split('\n').nth(n.saturating_sub(1)));
    let column = usize::try_from(pos.column)
        .ok()
        .filter(|&col| text.is_some_and(|s| col <= s.len()));
    location(path, line, column, message)
}

fn project_diagnostic(path: &str, error: &ProjectError) -> String {
    location(path, error.line, error.column, &error.message)
}

fn location(path: &str, line: Option<usize>, column: Option<usize>, message: &str) -> String {
    match (line, column.and_then(|col| col.checked_add(1))) {
        (Some(line), Some(column)) => format!("{path}:{line}:{column}: {message}"),
        (Some(line), None) => format!("{path}:{line}: {message}"),
        (None, _) => format!("{path}: {message}"),
    }
}

fn lines(messages: impl Iterator<Item = String>) -> String {
    messages.collect::<Vec<_>>().join("\n")
}
