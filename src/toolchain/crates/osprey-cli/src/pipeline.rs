//! Pipeline support for the compiler driver.

use crate::invocation::{Cli, Warnings, TEST_COVERAGE_BUILD_ENV};
use crate::project::CompilationInput;
use crate::{
    doctests, driver, project, report_syntax_errors, sandbox, target_capabilities, toolchain,
    warnings,
};
use std::process::ExitCode;

/// Parse, gate (syntax → sandbox → types), and dispatch the selected mode.
pub(super) fn run(cli: &Cli) -> ExitCode {
    if cli.mode == "--doctests" {
        return doctests::run(cli);
    }
    if cli.mode == "--signature" || cli.mode == "--ast-json" {
        return crate::signature::print(cli);
    }
    let input = match load_input(cli) {
        Ok(input) => input,
        Err(code) => return code,
    };
    let violations = sandbox::violations(input.program(), cli.policy);
    if !violations.is_empty() {
        for violation in &violations {
            eprintln!("{}: {violation}", input.display_path());
        }
        return ExitCode::FAILURE;
    }
    dispatch(cli, &input)
}

pub(crate) fn load_input(cli: &Cli) -> Result<CompilationInput, ExitCode> {
    if project::is_project_path(&cli.path) {
        return load_project(cli);
    }
    let source = std::fs::read_to_string(&cli.path).map_err(|error| {
        crate::usage_error(&format!("error: cannot read {}: {error}", cli.path))
    })?;
    let flavor = osprey_syntax::resolve_flavor(cli.flavor, &cli.path, &source)
        .map_err(|error| crate::usage_error(&error))?;
    if cli.mode == "--list-tests" {
        return load_test_file(&cli.path, source, flavor);
    }
    if let Some(input) = owned_by_project(cli, &source) {
        return input.map_err(|errors| {
            print_project_errors(&errors, &cli.path);
            ExitCode::FAILURE
        });
    }
    if vouched(cli) && cli.mode != "--deps" {
        crate::red_project::refuse(cli)?;
    }
    load_script(&cli.path, source, flavor)
}

/// Discovery reads the file alone, so it lists at the file's own lines even
/// while its imports do not resolve ([TESTING-LIST]).
fn load_test_file(
    path: &str,
    source: String,
    flavor: osprey_syntax::Flavor,
) -> Result<CompilationInput, ExitCode> {
    let parsed = osprey_syntax::parse_program_for_advice(&source, flavor);
    let program = accepted(path, parsed)?;
    Ok(CompilationInput::script(path, source, program).in_flavor(flavor))
}

/// An editor's outline of a file promises nothing about it.
fn vouched(cli: &Cli) -> bool {
    !matches!(cli.mode.as_str(), "--symbols" | "--source-graph" | "--ast")
}

/// The file with the project that its suite or its discipline belongs to.
fn owned_by_project(
    cli: &Cli,
    source: &str,
) -> Option<Result<CompilationInput, Vec<osprey_project::ProjectError>>> {
    CompilationInput::owned_test_suite(&cli.path).or_else(|| {
        vouched(cli)
            .then(|| CompilationInput::disciplined(&cli.path, source))
            .flatten()
    })
}

/// The program of a file without syntax errors, which are printed otherwise.
fn accepted(path: &str, parsed: osprey_syntax::Parsed) -> Result<osprey_ast::Program, ExitCode> {
    if report_syntax_errors(path, &parsed.errors) {
        return Err(ExitCode::FAILURE);
    }
    Ok(parsed.program)
}

fn load_project(cli: &Cli) -> Result<CompilationInput, ExitCode> {
    if cli.flavor.is_some() {
        eprintln!("error: --flavor applies to single files; projects select flavor per source");
        return Err(ExitCode::from(2));
    }
    let load = if cli.mode == "--list-tests" {
        CompilationInput::load_test_list
    } else {
        CompilationInput::load_project
    };
    load(&cli.path).map_err(|errors| {
        print_project_errors(&errors, &cli.path);
        ExitCode::FAILURE
    })
}

fn load_script(
    path: &str,
    source: String,
    flavor: osprey_syntax::Flavor,
) -> Result<CompilationInput, ExitCode> {
    let parsed = osprey_syntax::parse_program_with_flavor(&source, flavor);
    let program = accepted(path, parsed)?;
    // Preserve contracts before static discharge [STAGE-LOWER-ORDER-PHASE].
    if project::needs_assembly(&program) {
        return CompilationInput::one_source(path, flavor, source, program).map_err(|errors| {
            print_project_errors(&errors, path);
            ExitCode::FAILURE
        });
    }
    Ok(CompilationInput::script(path, source, program).in_flavor(flavor))
}

pub(super) fn print_project_errors(errors: &[osprey_project::ProjectError], fallback: &str) {
    for error in errors {
        eprintln!("{}", project::format_project_error(error, fallback));
    }
}

/// Route the type-gated modes: an ill-typed program never reaches codegen.
pub(super) fn dispatch(cli: &Cli, input: &CompilationInput) -> ExitCode {
    match cli.mode.as_str() {
        "--check" => run_check(cli, input),
        "--symbols" => print_metadata(&input.symbols_json()),
        "--source-graph" => match input.dependency_graph_json() {
            Ok(graph) => print_metadata(&graph),
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        },
        "--list-tests" => print_metadata(&list_tests(input)),
        "--llvm" | "--run" | "--compile" => dispatch_codegen(cli, input),
        _ => print_metadata(&format!("{:#?}", input.program())),
    }
}

/// `--list-tests` ([TESTING-LIST]): a project suite's cases name the source
/// that wrote each one, at that file's own line ([TESTING-PROJECT-SUITE]).
fn list_tests(input: &CompilationInput) -> String {
    if input.is_project() {
        osprey_lsp::tests_json_located(input.program(), |position| Some(input.location(position)))
    } else {
        osprey_lsp::tests_json(input.program())
    }
}

fn print_metadata(text: &str) -> ExitCode {
    // Editor metadata remains available for parsable, ill-typed files.
    outln!("{text}");
    ExitCode::SUCCESS
}

fn print_ir(cli: &Cli, input: &CompilationInput) -> ExitCode {
    match target_ir(cli, input) {
        Ok(ir) => {
            out!("{ir}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{}: {error}", input.display_path());
            ExitCode::FAILURE
        }
    }
}

/// Type-check `program`, print every error in `file:line:col: message` form,
/// and return how many there were. The shared gate for every compiling mode.
///
/// Warnings print alongside the errors and are not counted unless the caller
/// opted in with `--warnings-as-errors` ([TYPE-ANNOTATION-REDUNDANT]).
///
/// `--quiet` never reaches here: it silences progress, and a warning is a
/// diagnostic, not progress. `--no-warnings` ([`Warnings::Skip`]) computes none.
/// The redundant-annotation analyser re-infers the whole program once per
/// proof, so it is its own pass: only `--analyse` and `--warnings-as-errors`
/// run it, and a plain build never pays for it.
/// Errors are reported either way.
pub(crate) fn report_type_errors(
    input: &CompilationInput,
    warnings: Warnings,
    memory: &str,
) -> usize {
    match osprey_types::check_and_publish(input.program()) {
        Ok(checked) => report_warnings(input, warnings, memory, Some(&checked)),
        Err(errors) => {
            let count = report_errors(&errors, input);
            count + report_warnings(input, warnings, memory, None)
        }
    }
}

/// Gate a compiling mode exactly like [`report_type_errors`], retaining the
/// lowered program and published types so codegen reuses this solve instead of
/// re-running the whole-program check.
pub(crate) fn gate(
    cli: &Cli,
    input: &CompilationInput,
) -> Result<osprey_types::CheckedProgram, ExitCode> {
    let checked = osprey_types::check_and_publish(input.program()).map_err(|errors| {
        let _ = report_errors(&errors, input);
        ExitCode::FAILURE
    });
    if report_warnings(input, cli.warnings, &cli.memory, checked.as_ref().ok()) > 0 {
        return Err(ExitCode::FAILURE);
    }
    checked
}

fn report_errors(errors: &[osprey_types::TypeError], input: &CompilationInput) -> usize {
    for error in errors {
        eprintln!("{}", input.diagnostic(error.position, &error.message));
    }
    errors.len()
}

/// Print the warnings and return how many of them fail the invocation: every
/// `deny` finding, and every `warn` one under `--warnings-as-errors`.
/// `--no-warnings` still reports the `deny` findings, which are errors
/// ([LINT-LEVELS]).
fn report_warnings(
    input: &CompilationInput,
    warnings: Warnings,
    memory: &str,
    checked: Option<&osprey_types::CheckedProgram>,
) -> usize {
    if warnings != Warnings::Skip {
        warn_unread_contracts(input);
    }
    let diagnostics = findings(input, warnings, memory, checked);
    let reported = warnings::report(input, &diagnostics, warnings == Warnings::Skip);
    reported.denied
        + if warnings == Warnings::Deny {
            reported.warned
        } else {
            0
        }
}

fn findings(
    input: &CompilationInput,
    warnings: Warnings,
    memory: &str,
    checked: Option<&osprey_types::CheckedProgram>,
) -> Vec<osprey_types::TypeWarning> {
    let mut found = warnings::collect(input, warnings.analyses(), checked);
    let retained = osprey_types::memory_safety_warnings(input.program(), memory);
    found.extend(retained);
    found
}

/// Whether [`gate`] lets `input` through, printing nothing.
pub(crate) fn passes(cli: &Cli, input: &CompilationInput) -> bool {
    osprey_types::check_and_publish(input.program()).is_ok_and(|checked| {
        let found = findings(input, cli.warnings, &cli.memory, Some(&checked));
        warnings::count(input, &found).denied == 0
    })
}

/// Said beside the lint report and never counted in it, so no gate fails on a
/// module that has not chosen a checker yet ([TYPES-DISCIPLINE-UNREAD]).
fn warn_unread_contracts(input: &CompilationInput) {
    for mut unread in input.unread_contracts() {
        unread.message.insert_str(0, "warning: ");
        eprintln!(
            "{}",
            project::format_project_error(&unread, input.display_path())
        );
    }
}

/// Route the codegen modes after the shared gate: report type errors, then
/// target capabilities, then hand the gate's retained solve to codegen so the
/// whole-program check runs once per build.
fn dispatch_codegen(cli: &Cli, input: &CompilationInput) -> ExitCode {
    let result = gated(cli, input).map_or_else(|code| code, |()| run_codegen(cli, input));
    osprey_codegen::set_reused_check(None);
    result
}

/// The one whole-program solve of this invocation, retained for every target
/// boundary and codegen after it. [TYPE-EFFECT-PROOF-COUNT]
fn gated(cli: &Cli, input: &CompilationInput) -> Result<(), ExitCode> {
    let checked = gate(cli, input)?;
    let unhandled = unhandled_exports(cli, input, &checked);
    offer_checked(cli, input, checked);
    if target_error(cli, input).is_some() || report_errors(&unhandled, input) > 0 {
        return Err(ExitCode::FAILURE);
    }
    // `--check` alone lowers a library's C ABI and reports a failure as a
    // diagnostic, so no other mode pays for it.
    if cli.target.is_library() && cli.mode == "--check" {
        let lowered = target_ir(cli, input).map(drop);
        return lowered.map_err(|error| toolchain::fail(&error));
    }
    Ok(())
}

/// The effects a library's exports leave to their host, found by the gate's
/// solve so each is reported where it was written. [IOS-HOST-ABI]
fn unhandled_exports(
    cli: &Cli,
    input: &CompilationInput,
    checked: &osprey_types::CheckedProgram,
) -> Vec<osprey_types::TypeError> {
    if !cli.target.is_library() {
        return Vec::new();
    }
    let scope = input.export_scope(cli.exports.entry_only());
    crate::ios_abi::unhandled_exports(input.program(), checked, cli.target, &scope)
}

fn offer_checked(cli: &Cli, input: &CompilationInput, checked: osprey_types::CheckedProgram) {
    osprey_codegen::set_reused_check(reuse_eligible(cli, input).then_some(checked));
}

fn run_codegen(cli: &Cli, input: &CompilationInput) -> ExitCode {
    match cli.mode.as_str() {
        "--llvm" => print_ir(cli, input),
        "--run" => run_program(cli, input),
        _ => compile_program_to_disk(cli, input),
    }
}

/// Whether codegen can consume the gate's solve: the program codegen lowers is
/// exactly the program the gate solved (no opaque-alias expansion), and a
/// native coverage build — which instruments before lowering — is excluded.
fn reuse_eligible(cli: &Cli, input: &CompilationInput) -> bool {
    std::ptr::eq(input.program(), input.backend_program())
        && (!cli.target.is_executable() || build_kind(cli) != osprey_debug::BuildKind::Coverage)
}

pub(super) fn run_check(cli: &Cli, input: &CompilationInput) -> ExitCode {
    let verdict = gated(cli, input).and_then(|()| {
        // Library checks already lower their ABI in `gated`. Native and
        // WASI need lowering here to check the ownership ledger before linking.
        if cli.memory == crate::invocation::OWNERSHIP && !cli.target.is_library() {
            return target_ir(cli, input).map(drop).map_err(|error| {
                eprintln!("{}: {error}", input.display_path());
                ExitCode::FAILURE
            });
        }
        Ok(())
    });
    osprey_codegen::set_reused_check(None);
    if verdict.is_ok() {
        if !cli.quiet {
            outln!(
                "{}: ok ({} statements)",
                input.display_path(),
                input.program().statements.len()
            );
        }
        return ExitCode::SUCCESS;
    }
    ExitCode::FAILURE
}

/// Capability errors are compilation diagnostics, before LLVM or linking.
/// [IOS-TARGET-CAPABILITIES] [WASM-TARGET-CAPABILITIES]
pub(super) fn target_error(cli: &Cli, input: &CompilationInput) -> Option<ExitCode> {
    if let Err(error) = target_capabilities::validate(input.program(), cli.target)
        .and_then(|()| target_capabilities::validate_links(input.source(), cli.target))
    {
        eprintln!("{}: {error}", input.display_path());
        return Some(ExitCode::FAILURE);
    }
    driver::of(cli.target).options(cli).err()
}

/// The text form of the target's emitter [TARGET-MODEL-TEXT].
pub(super) fn target_ir(cli: &Cli, input: &CompilationInput) -> Result<String, String> {
    driver::of(cli.target).text(cli, input)
}

pub(super) fn reject_debug_cross_target(cli: &Cli) -> Option<ExitCode> {
    let (flag, targets) = if cli.debug && !cli.target.debuggable() {
        ("--debug", "`--target=native`, `ios`, `ios-sim` or `macos`")
    } else if cli.profile {
        ("--profile", "`--target=native`")
    } else {
        return None;
    };
    Some(crate::usage_error(&format!(
        "error: `{flag}` does not work with `--target={}`. Use {targets}, or remove `{flag}`.",
        cli.target.name
    )))
}

/// Hosted targets refuse native-only flags and unsupported tracing GC.
/// A target that produces a LIBRARY rather than a runnable
/// image also refuses `--run`, and names the host that calls it in `host_hint`;
/// `None` marks a target with a `--run` form of its own.
/// Implements [IOS-TARGET-OPTIONS] and [ANDROID-TARGET-OPTIONS].
pub(super) fn reject_cross_target_options(
    cli: &Cli,
    platform: &str,
    host_hint: Option<&str>,
) -> Result<(), ExitCode> {
    if let Some(code) = reject_debug_cross_target(cli) {
        return Err(code);
    }
    if cli.memory == "gc" {
        return Err(toolchain::fail(&format!(
            "{platform} has no tracing GC runtime; use --memory=arc (the default)"
        )));
    }
    match host_hint {
        Some(hint) if cli.mode == "--run" => Err(toolchain::fail(&format!(
            "{platform} produces an app-logic library; use --compile and call it from {hint}"
        ))),
        _ => Ok(()),
    }
}

/// The native build kind this invocation asked for (`--debug` and `--profile`
/// are mutually exclusive; `parse_args` enforces that).
pub(super) fn build_kind(cli: &Cli) -> osprey_debug::BuildKind {
    if cli.debug && cli.debug_options.info == crate::debug_options::DebugInfo::None {
        osprey_debug::BuildKind::DebugWithoutInfo
    } else if cli.debug {
        osprey_debug::DebugBuild::ON.kind()
    } else if cli.profile {
        osprey_debug::BuildKind::Profile
    } else if std::env::var_os(TEST_COVERAGE_BUILD_ENV).is_some() {
        osprey_debug::BuildKind::Coverage
    } else {
        osprey_debug::DebugBuild::OFF.kind()
    }
}

/// `--compile`: build the executable, WASM module or iPhone C ABI archive.
pub(super) fn compile_program_to_disk(cli: &Cli, input: &CompilationInput) -> ExitCode {
    let out = input.output_path(cli.output.as_deref(), cli.target);
    match driver::of(cli.target).build(cli, input, &out) {
        Ok(()) => {
            if !cli.quiet {
                outln!("{}", out.display());
            }
            ExitCode::SUCCESS
        }
        Err(code) => code,
    }
}

/// `--run`: build to a temporary artifact and execute it, as the target's driver decides.
pub(super) fn run_program(cli: &Cli, input: &CompilationInput) -> ExitCode {
    driver::of(cli.target).run(cli, input)
}
