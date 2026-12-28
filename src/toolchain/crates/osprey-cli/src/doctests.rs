//! Execute documentation examples independently, each in the flavor its fence
//! names or else its file's. Implements [DOC-DOCTEST-HARNESS] and
//! [DOC-EXAMPLE-FLAVORS].

mod entry;
mod execute;
mod process;
mod shard;
mod synthesize;

use crate::document_entries::{collect, DocEntry};
use crate::document_source::{load, SourceSet};
use crate::project::CompilationInput;
use crate::Cli;
use osprey_ast::DocExample;
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};

pub(crate) fn run(cli: &Cli) -> ExitCode {
    let sources = match load(cli) {
        Ok(sources) => sources,
        Err(error) => return crate::toolchain::fail(&error),
    };
    let input = match sources.input(cli) {
        Ok(input) => input,
        Err(error) => return crate::toolchain::fail(&error),
    };
    if crate::report_type_errors(&input, cli.warnings, &cli.memory) != 0 {
        return ExitCode::FAILURE;
    }
    run_sources(cli, &sources)
}

/// Every declaration's examples, spread over the configured workers: each example
/// builds its own scratch program and runs as its own process, so they share
/// nothing but the read-only sources. [DOC-DOCTEST-HARNESS]
fn run_sources(cli: &Cli, sources: &SourceSet) -> ExitCode {
    let entries = match sharded_entries(sources) {
        Ok(entries) => entries,
        Err(message) => return crate::usage_error(&format!("osprey --doctests: {message}")),
    };
    let workers = match crate::test_cmd::configured_jobs(entries.len()) {
        Ok(workers) => workers,
        Err(message) => return crate::usage_error(&format!("osprey --doctests: {message}")),
    };
    let (next, passed, failed) = (
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    );
    std::thread::scope(|scope| {
        for _ in 0..workers {
            drop(scope.spawn(|| {
                while let Some((index, entry)) = entries.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let (ok, bad) = check_entry(cli, sources, *index, entry);
                    let _ = passed.fetch_add(ok, Ordering::Relaxed);
                    let _ = failed.fetch_add(bad, Ordering::Relaxed);
                }
            }));
        }
    });
    let (passed, failed) = (passed.into_inner(), failed.into_inner());
    outln!("doctests: {passed} passed, {failed} failed");
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Every documented declaration with the index of its source, keeping those
/// in this run's shard.
fn sharded_entries(sources: &SourceSet) -> Result<Vec<(usize, DocEntry)>, String> {
    let shard = shard::configured()?;
    Ok(sources
        .sources
        .iter()
        .enumerate()
        .flat_map(|(index, source)| {
            collect(&source.program)
                .into_iter()
                .map(move |e| (index, e))
        })
        .enumerate()
        .filter(|(position, _)| shard::selects(shard, *position))
        .map(|(_, entry)| entry)
        .collect())
}

/// Run one declaration's examples, and count as a failure everything in its
/// `# Examples` section that would otherwise check nothing: an expectation
/// nobody compares must never read as a pass. Returns `(passed, failed)`.
fn check_entry(
    cli: &Cli,
    sources: &SourceSet,
    source_index: usize,
    entry: &DocEntry,
) -> (usize, usize) {
    let path = sources
        .sources
        .get(source_index)
        .map_or_else(String::new, |source| source.path.display().to_string());
    let mut failed = 0;
    for problem in entry.example_problems() {
        eprintln!("{path}: {}: {problem}", entry.qualified_name);
        failed += 1;
    }
    let mut passed = 0;
    let examples: Vec<_> = entry.examples().collect();
    for (index, example) in examples.iter().enumerate() {
        let name = format!("{path}: {} example {}", entry.qualified_name, index + 1);
        match run_example(cli, sources, source_index, entry, example, &name) {
            Ok(()) => passed += 1,
            Err(error) => {
                eprintln!("{name}: {error}{}", beside(&examples, index));
                failed += 1;
            }
        }
    }
    (passed, failed)
}

/// What a failure of the example at `index` adds when the fences beside it show
/// the same example: which fence it is, and which ones it must agree with.
fn beside(examples: &[&DocExample], index: usize) -> String {
    let twin = |at: &usize| examples.get(*at).is_some_and(|example| example.twin);
    let first = (0..index).rev().take_while(twin).last().unwrap_or(index);
    let last = (index..examples.len())
        .find(|at| !twin(at))
        .unwrap_or(index);
    let label = |at: usize| examples.get(at).map(|example| example.fence_label());
    let others = (first..=last).filter(|at| *at != index).filter_map(label);
    let others: Vec<_> = others.map(|label| format!("`{label}`")).collect();
    if others.is_empty() {
        return String::new();
    }
    format!(
        "\nThe `{}` fence and {} show one example, so they must print the same output.",
        label(index).unwrap_or_default(),
        others.join(", ")
    )
}

fn run_example(
    cli: &Cli,
    sources: &SourceSet,
    source_index: usize,
    entry: &DocEntry,
    example: &DocExample,
    name: &str,
) -> Result<(), String> {
    let source = sources
        .sources
        .get(source_index)
        .ok_or("documentation source is missing")?;
    let flavor = match &example.flavor {
        Some(named) => named.parse()?,
        None => source.flavor,
    };
    let parsed = parse_example(sources, flavor, &example.code)?;
    if crate::report_syntax_errors(name, &parsed.errors) {
        return Err("documentation example contains syntax errors".into());
    }
    let warnings = if cli.warnings == crate::invocation::Warnings::Skip {
        Vec::new()
    } else {
        osprey_types::source_warnings(&parsed.program, &example.code, flavor, &source.path)
    };
    let own = synthesize::declared(&parsed.program);
    let synthesized = synthesize::program(
        &sources.sources,
        sources.config.as_ref(),
        source_index,
        &entry.scope,
        parsed.program,
    )?;
    let context = sources
        .sources
        .iter()
        .map(|source| source.source.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let source = format!("{context}\n{}", example.code);
    // The package was checked whole before any example ran, so each example
    // checks its own declarations and only the package ones it reaches.
    let checked = synthesize::reachable(synthesized.checked, &own);
    let input = CompilationInput::doctest(name, source, checked, warnings);
    execute::check(cli, &input, synthesized.backend, example)
}

/// Parse one doctest snippet in `flavor`. Dart examples lower
/// alongside the project's Dart sources so class constructors and methods in
/// scope resolve through the same `ProjectIndex` (#692).
fn parse_example(
    sources: &SourceSet,
    flavor: osprey_syntax::Flavor,
    code: &str,
) -> Result<osprey_syntax::Parsed, String> {
    if flavor != osprey_syntax::Flavor::Dart {
        return Ok(osprey_syntax::parse_program_with_flavor(code, flavor));
    }
    let mut batch: Vec<_> = sources
        .sources
        .iter()
        .filter(|file| file.flavor == osprey_syntax::Flavor::Dart)
        .map(|file| (file.source.as_str(), None))
        .collect();
    batch.push((code, None));
    let mut files = osprey_syntax::parse_dart_library_batch(&batch, None).files;
    let mut parsed = files
        .pop()
        .ok_or("Dart documentation example produced no syntax output")?;
    // The core is spread over the batch, one part in one file.
    let project = files.into_iter().flat_map(|file| file.program.statements);
    let bundled = project.filter(synthesize::is_dart_core);
    parsed.program.statements.extend(bundled);
    Ok(parsed)
}
