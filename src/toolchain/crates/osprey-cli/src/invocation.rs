//! Invocation support for the compiler driver.

use crate::sandbox::Policy;
use crate::target::Target;
use osprey_syntax::Flavor;

const USAGE_TEMPLATE: &str = "usage: osprey <file-or-project> [--check | --ast | --llvm | --compile | --run | \
--symbols | --signature | --ast-json | --source-graph | --list-tests | --doctests | --deps] [--quiet] [--no-warnings | --analyse | --warnings-as-errors] [--debug] [--arith-trace] [--profile] [--flavor default|ml|python|typescript|dart|clojure] \
[--memory=gc|arc|ownership] {target} [--entry-only] [-o <out>] \
[--sandbox | --no-http | --no-websocket | --no-fs | --no-ffi] [-- <program args>]\n\
       osprey build [project] [--quiet] [--no-warnings | --analyse | --warnings-as-errors] [--debug] [--arith-trace] [--memory=gc|arc|ownership] \
{target} [-o <out>]\n\
       osprey test [path] [--filter <name>] [--quiet] [--coverage] \
[--coverage-json <path>] [--memory=gc|arc|ownership]\n\
       osprey fmt [--check | --stdout] [--flavor default|ml|python|typescript|dart] <path...>\n\
       osprey math <file.lean>\n\
       osprey hunt <file> [--max-time <seconds>] [--max-memory <mb>] [--input-bytes <n>] [--out <dir>] [--json] [--no-replay] [--quiet]\n\
       osprey --hover <name>\n\
       osprey --docs [<file-or-project> | --source <file-or-project>] --docs-dir <dir> \
[--docs-format markdown|html] [--docs-theme osprey|midnight|paper] \
[--docs-page <markdown-file-or-directory>]... [--docs-css <stylesheet>]... [--docs-no-builtins]\n\
       osprey lsp\n\
Debug options: [--debug-info=dwarf|none] [--debug-opt=none] [--debug-memory=off] \
[--debug-out <path>] [--debug-preserve-ir] [--debug-preserve-symbols]";

/// The usage text. Its `--target` choice is the target table's names [TARGET-MODEL-TABLE].
pub(crate) struct Usage;
pub(crate) const USAGE: Usage = Usage;

impl std::fmt::Display for Usage {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&USAGE_TEMPLATE.replace("{target}", &crate::target::usage_flag()))
    }
}

/// Internal child-process switch used by the parallel test runner.
pub(crate) const TEST_COVERAGE_BUILD_ENV: &str = "OSPREY_TEST_COVERAGE_BUILD";
/// Internal content-addressed executable cache used by the test runner.
pub(crate) const TEST_CACHE_DIR_ENV: &str = "OSPREY_TEST_CACHE_DIR";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ArithTrace {
    Off,
    On,
}

impl ArithTrace {
    pub(super) fn enabled(self) -> bool {
        self == Self::On
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MobileExports {
    All,
    EntryOnly,
}

impl MobileExports {
    pub(super) fn entry_only(self) -> bool {
        self == Self::EntryOnly
    }
}

/// Which warnings an invocation computes and whether they fail it.
///
/// A build gives the cheap advice (unused names, undocumented exports) and no
/// more. The redundant-annotation analyser is its own pass because it re-infers
/// the whole program once per proof: `--analyse` runs it, and so does
/// `--warnings-as-errors`, which prints everything and then fails, so the gate
/// on a removable annotation holds. `--no-warnings` computes nothing.
/// `--quiet` never touches any of it: quiet silences progress, and a warning
/// is a diagnostic, not progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Warnings {
    Report,
    Analyse,
    Skip,
    Deny,
}

impl Warnings {
    /// Whether the redundant-annotation analyser runs ([TYPE-ANNOTATION-REDUNDANT]).
    pub(crate) fn analyses(self) -> bool {
        matches!(self, Self::Analyse | Self::Deny)
    }

    /// `--no-warnings`: nothing is computed, unless the analyser was asked for by name.
    fn silenced(self) -> Self {
        if self == Self::Analyse {
            self
        } else {
            Self::Skip
        }
    }

    /// `--analyse`: the analyser runs; a gate that already fails on warnings stays one.
    fn analysed(self) -> Self {
        if self == Self::Deny {
            self
        } else {
            Self::Analyse
        }
    }
}

/// The parsed invocation: source path, mode flag, and behaviour switches.
#[derive(Debug)]
pub(crate) struct Cli {
    pub(super) path: String,
    pub(super) mode: String,
    pub(super) quiet: bool,
    pub(super) warnings: Warnings,
    pub(super) policy: Policy,
    /// Memory backend selected for lowering and linking [MEM-BACKENDS].
    pub(super) memory: String,
    /// Host executable, WebAssembly, or iPhone C ABI archive.
    /// [WASM-TARGET] [IOS-TARGET]
    pub(super) target: &'static Target,
    /// Mobile archive exposes only `osprey_main` to its host.
    pub(super) exports: MobileExports,
    /// Explicit output artifact path (`-o`); defaults to the source stem.
    pub(super) output: Option<String>,
    /// Emit source-level debug metadata and link a debugger-friendly binary.
    pub(super) debug: bool,
    /// Record the last arithmetic fault raise site beside the value in release
    /// builds [ARITH-EFFECT-OPS]. Debug builds enable this automatically.
    pub(super) arith_trace: ArithTrace,
    pub(super) debug_options: crate::debug_options::DebugOptions,
    /// Profile the run [PROF-CLI-RUN]: build with line tables + frame pointers
    /// at full optimization, sample via the in-runtime profiler, then export
    /// and report (docs/specs/tooling/0028-Profiler.md).
    pub(super) profile: bool,
    /// Explicit source flavor from `--flavor`; `None` when unset, so flavor
    /// resolution falls through to the marker/extension precedence
    /// ([FLAVOR-SELECT], docs/specs/language/0023-LanguageFlavors.md).
    pub(super) flavor: Option<Flavor>,
    /// Everything after `--`, forwarded to the program by `--run`
    /// [CLI-RUN-ARGS].
    pub(crate) program_args: Vec<String>,
}

impl Cli {
    /// A check of the same program's project that reports its errors and no warnings.
    pub(crate) fn errors_only(asked: &Self) -> Self {
        Self {
            path: asked.path.clone(),
            warnings: Warnings::Skip,
            memory: asked.memory.clone(),
            target: asked.target,
            ..default_invocation(false)
        }
    }
}

/// Parse the argument list: the first non-flag is the source path; mode flags
/// select the action (last one wins); the rest toggle behaviour.
pub(super) fn parse_args(args: &[String]) -> Result<Cli, String> {
    let (project_build, args) = match args.split_first() {
        Some((first, rest)) if first == "build" => (true, rest),
        _ => (false, args),
    };
    let mut cli = default_invocation(project_build);
    let (path, mode_chosen, memory_given) = parse_options(&mut cli, args, project_build)?;
    cli.path = invocation_path(path, project_build)?;
    cli.exports = mobile_exports(cli.exports.entry_only(), cli.target)?;
    apply_default_memory(&mut cli, memory_given)?;
    apply_profile_rules(&mut cli, mode_chosen)?;
    crate::debug_options::validate(&cli)?;
    if !cli.program_args.is_empty() && cli.mode != "--run" {
        return Err(format!("arguments after -- need --run\n{USAGE}"));
    }
    Ok(cli)
}

/// Hosted targets default to ARC: their runtimes do not provide the native
/// executable's tracing roots. Explicit GC reaches target validation and is
/// rejected. Native programs retain the GC default. [MEM-BACKENDS]
fn apply_default_memory(cli: &mut Cli, memory_given: bool) -> Result<(), String> {
    let configured = configured_memory(&cli.path)?;
    if !memory_given {
        cli.memory = configured.unwrap_or_else(|| cli.target.default_memory().into());
    }
    Ok(())
}

/// The manifest's backend before applying a command's target defaults.
pub(super) fn configured_memory(path: &str) -> Result<Option<String>, String> {
    osprey_project::ProjectConfig::nearest(std::path::Path::new(path))
        .map(|config| config.and_then(|config| config.memory))
        .map_err(|errors| crate::project::format_project_errors(&errors, path))
}

fn parse_options(
    cli: &mut Cli,
    args: &[String],
    project_build: bool,
) -> Result<(Option<String>, bool, bool), String> {
    let mut path = None;
    let mut mode_chosen = project_build;
    let mut memory_given = false;
    let mut arguments = args.iter();
    while let Some(argument) = arguments.next() {
        if argument == "--" {
            cli.program_args = arguments.cloned().collect();
            break;
        }
        if is_mode(argument) {
            select_mode(cli, argument, project_build)?;
            mode_chosen = true;
        } else {
            parse_option(cli, &mut path, argument, &mut arguments, &mut memory_given)?;
        }
    }
    Ok((path, mode_chosen, memory_given))
}

fn default_invocation(project_build: bool) -> Cli {
    let mode = if project_build {
        "--compile"
    } else {
        "--check"
    };
    Cli {
        path: String::new(),
        mode: mode.into(),
        quiet: false,
        warnings: Warnings::Report,
        policy: Policy::allow_all(),
        memory: "gc".into(),
        target: crate::target::default(),
        exports: MobileExports::All,
        output: None,
        debug: false,
        arith_trace: ArithTrace::Off,
        debug_options: crate::debug_options::DebugOptions::default(),
        profile: false,
        flavor: None,
        program_args: Vec::new(),
    }
}

fn invocation_path(path: Option<String>, project_build: bool) -> Result<String, String> {
    match path {
        Some(path) => Ok(path),
        None if project_build => Ok(".".into()),
        None => Err(USAGE.to_string()),
    }
}

fn is_mode(argument: &str) -> bool {
    matches!(
        argument,
        "--ast"
            | "--check"
            | "--llvm"
            | "--compile"
            | "--run"
            | "--symbols"
            | "--signature"
            | "--ast-json"
            | "--source-graph"
            | "--list-tests"
            | "--hover"
            | "--deps"
            | "--doctests"
    )
}

fn select_mode(cli: &mut Cli, argument: &str, project_build: bool) -> Result<(), String> {
    if project_build {
        return Err(format!(
            "`osprey build` does not accept mode flag {argument}\n{USAGE}"
        ));
    }
    cli.mode = argument.into();
    Ok(())
}

fn parse_option(
    cli: &mut Cli,
    path: &mut Option<String>,
    argument: &str,
    rest: &mut std::slice::Iter<'_, String>,
    memory_given: &mut bool,
) -> Result<(), String> {
    if crate::debug_options::parse(cli, argument)? {
        return Ok(());
    }
    match argument {
        "--quiet" => cli.quiet = true,
        "--no-warnings" => cli.warnings = cli.warnings.silenced(),
        "--analyse" => cli.warnings = cli.warnings.analysed(),
        "--warnings-as-errors" => cli.warnings = Warnings::Deny,
        "--debug" => cli.debug = true,
        "--arith-trace" => cli.arith_trace = ArithTrace::On,
        "--profile" => cli.profile = true,
        "--entry-only" => cli.exports = MobileExports::EntryOnly,
        "--sandbox" => cli.policy = Policy::sandbox(),
        "--no-http" => cli.policy.http = false,
        "--no-websocket" => cli.policy.websocket = false,
        "--no-fs" => cli.policy.fs = false,
        "--no-ffi" => cli.policy.ffi = false,
        _ => return parse_value_option(cli, path, argument, rest, memory_given),
    }
    Ok(())
}

fn parse_value_option(
    cli: &mut Cli,
    path: &mut Option<String>,
    argument: &str,
    rest: &mut std::slice::Iter<'_, String>,
    memory_given: &mut bool,
) -> Result<(), String> {
    match argument {
        "-o" | "--debug-out" => crate::debug_options::set_output(
            cli,
            required_value(rest, &format!("{argument} requires a path"))?,
            argument == "--debug-out",
        )?,
        "--flavor" => {
            cli.flavor = Some(parse_flavor(required_value(
                rest,
                "--flavor requires a value (default|ml|python|typescript|dart|clojure)",
            )?)?);
        }
        flag if flag.starts_with("--") => return parse_named_value(cli, flag, memory_given),
        _ if path.is_none() => *path = Some(argument.into()),
        _ => return Err(format!("unexpected argument {argument}\n{USAGE}")),
    }
    Ok(())
}

fn required_value<'a>(
    rest: &mut std::slice::Iter<'a, String>,
    error: &str,
) -> Result<&'a str, String> {
    rest.next()
        .map(String::as_str)
        .ok_or_else(|| format!("{error}\n{USAGE}"))
}

fn parse_named_value(cli: &mut Cli, flag: &str, memory_given: &mut bool) -> Result<(), String> {
    match flag.split_once('=') {
        Some(("--debug-out", value)) => crate::debug_options::set_output(cli, value, true)?,
        Some(("--flavor", value)) => cli.flavor = Some(parse_flavor(value)?),
        Some(("--memory", value)) => {
            cli.memory = parse_memory(value)?;
            *memory_given = true;
        }
        Some(("--target", value)) => cli.target = parse_target(value)?,
        _ => return Err(format!("unknown flag {flag}\n{USAGE}")),
    }
    Ok(())
}

pub(super) fn mobile_exports(entry_only: bool, target: &Target) -> Result<MobileExports, String> {
    if !entry_only {
        return Ok(MobileExports::All);
    }
    if target.is_host_archive() {
        return Ok(MobileExports::EntryOnly);
    }
    Err("--entry-only requires a mobile C ABI target".to_string())
}

/// Enforce the `--profile` interaction rules [PROF-CLI-RUN]: it conflicts with
/// `--debug` (profiling needs optimized code, debugging needs `-O0`), and a
/// bare `--profile` means "run it and profile it" — unless a mode was chosen
/// explicitly (or this is `osprey build`, whose mode is fixed).
pub(super) fn apply_profile_rules(cli: &mut Cli, mode_chosen: bool) -> Result<(), String> {
    if cli.profile && cfg!(windows) {
        // The sampling runtime is POSIX-only; a silent no-op profile would
        // mislead, so refuse up front.
        return Err(format!(
            "--profile is not supported on Windows yet (the sampling profiler \
is POSIX-only)\n{USAGE}"
        ));
    }
    if cli.profile && cli.debug {
        return Err(format!(
            "--profile and --debug are mutually exclusive (profiling needs \
optimized code; debugging needs -O0)\n{USAGE}"
        ));
    }
    if cli.profile && !mode_chosen {
        cli.mode = String::from("--run");
    }
    Ok(())
}

/// The row `--target=<value>` selects [TARGET-MODEL-NAMES].
pub(super) fn parse_target(value: &str) -> Result<&'static Target, String> {
    crate::target::find(value).ok_or_else(|| format!("{}\n{USAGE}", crate::target::unknown(value)))
}

/// Validate the memory backend [MEM-BACKENDS] [MEM-OWNERSHIP-STATIC].
pub(super) fn parse_memory(value: &str) -> Result<String, String> {
    osprey_project::parse_memory(value).map_err(|message| format!("{message}\n{USAGE}"))
}

/// The backend `--memory=ownership` selects.
pub(crate) const OWNERSHIP: &str = "ownership";

/// The environment variable that arms a tracked-heap backend's exit report,
/// and the prefix of the report's totals line: ARC counts references
/// [GC-ARC-PERCEUS]; `ownership` links its own runtime, which frees each value
/// at its one release and counts nothing [MEM-OWNERSHIP-STATIC].
pub(crate) fn exit_audit(memory: &str) -> Option<(&'static str, &'static str)> {
    match memory {
        "arc" => Some(("OSPREY_ARC_DEBUG", "[osp-arc] exit: ")),
        OWNERSHIP => Some(("OSPREY_OWNERSHIP_DEBUG", "[osp-ownership] exit: ")),
        _ => None,
    }
}

/// Validate a `--flavor` / marker value into a [`Flavor`]. [FLAVOR-SELECT]
pub(super) fn parse_flavor(value: &str) -> Result<Flavor, String> {
    value.parse().map_err(|e| format!("{e}\n{USAGE}"))
}
