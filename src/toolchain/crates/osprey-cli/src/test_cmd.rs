//! `osprey test` — discover and run test suites. Implements
//! [TESTING-CLI-RUN], [TESTING-FILE-CONVENTION], [TESTING-FILTER],
//! [TESTING-COVERAGE-CLI], [TESTING-PARALLEL], [TESTING-NATIVE-CACHE]
//! (docs/specs/language/0027-TestingFramework.md).
//!
//! `path` (default `.`) is a single file run as-is, a project directory (one
//! holding `osprey.toml`) run as one suite, or a directory searched
//! recursively for the flavor suites in [TESTING-FILE-CONVENTION], sorted for determinism,
//! skipping hidden, `target`, and `node_modules` directories. Each file
//! compiles and runs like `osprey <file> --run --quiet --no-warnings`: a suite is
//! executed, not reviewed, and the warning pass re-infers the whole program
//! once per annotation site. Suites execute concurrently, then their TAP
//! output is replayed in sorted file order under `# file:` headers. The exit
//! code aggregates suite outcomes.
//! `--coverage` instruments each suite and reports per-file and total line
//! coverage; `--coverage-json <path>` also writes the merged hit counts.
//! `--memory=gc|arc|ownership` selects one backend for every discovered suite;
//! when omitted, each suite uses its package setting or the native GC default.
//! Every child is handed `OSPREY_TEST_COMPILER` (this executable) and
//! `OSPREY_TEST_MEMORY` (the selected backend), overriding any inherited value,
//! so suites can select matching nested compiler builds.
//! Unchanged native suites reuse content-addressed executables across runs.

use crate::{TEST_CACHE_DIR_ENV, TEST_COVERAGE_BUILD_ENV, USAGE};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

const TEST_JOBS_ENV: &str = "OSPREY_TEST_JOBS";
/// What a suite child is told about the compiler that launched it.
const TEST_COMPILER_ENV: &str = "OSPREY_TEST_COMPILER";
const TEST_MEMORY_ENV: &str = "OSPREY_TEST_MEMORY";
/// Native suites default to GC, so a child told nothing about a backend names
/// the backend its own compiler would have picked.
const DEFAULT_TEST_MEMORY: &str = "gc";
const MIN_DEFAULT_JOBS: usize = 2;
const MAX_DEFAULT_JOBS: usize = 4;
const TEST_CACHE_DIR: &str = "osprey-test-cache-v1";

/// How a suite process is started.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    /// `--check`: find its errors and run nothing [TESTING-RED-STOPS].
    Check,
    Run,
}

impl Phase {
    const fn mode(self) -> &'static str {
        match self {
            Self::Check => "--check",
            Self::Run => "--run",
        }
    }
}

struct Opts {
    phase: Phase,
    path: String,
    filter: Option<String>,
    quiet: bool,
    coverage: bool,
    coverage_json: Option<String>,
    memory: Option<String>,
}

use crate::test_coverage::{
    collect_suite_coverage, coverage_dump_path, report_total, write_coverage_json,
};
use crate::test_discovery::{discover, needs_serial_run};
use crate::test_plan::missing_plan;
use crate::test_skips::{declared_test_names, skip_diagnostics, SKIP_ERROR};

pub(crate) fn run(args: &[String]) -> ExitCode {
    let mut opts = match parse(args) {
        Ok(opts) => opts,
        Err(msg) => return crate::usage_error(&msg),
    };
    let files = discover(Path::new(&opts.path));
    if files.is_empty() {
        eprintln!("osprey test: no test files found under {}", opts.path);
        return ExitCode::FAILURE;
    }
    let jobs = match configured_jobs(files.len()) {
        Ok(jobs) => jobs,
        Err(message) => return crate::usage_error(&format!("osprey test: {message}")),
    };
    if files.len() > 1 {
        opts.phase = Phase::Check;
        let checked = run_batch(&files.iter().enumerate().collect::<Vec<_>>(), &opts, jobs);
        if crate::test_compile::refused(&files, checked) {
            return ExitCode::FAILURE;
        }
        opts.phase = Phase::Run;
    }
    run_suites(&files, &opts, jobs)
}

pub(crate) fn configured_jobs(item_count: usize) -> Result<usize, String> {
    let jobs = match std::env::var(TEST_JOBS_ENV) {
        Ok(value) => value
            .parse::<usize>()
            .ok()
            .filter(|jobs| *jobs > 0)
            .ok_or_else(|| format!("{TEST_JOBS_ENV} must be a positive integer"))?,
        Err(std::env::VarError::NotPresent) => std::thread::available_parallelism()
            .map_or(MIN_DEFAULT_JOBS, usize::from)
            .clamp(MIN_DEFAULT_JOBS, MAX_DEFAULT_JOBS),
        Err(std::env::VarError::NotUnicode(_)) => {
            return Err(format!("{TEST_JOBS_ENV} must be valid UTF-8"));
        }
    };
    Ok(jobs.min(item_count))
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let mut opts = Opts {
        phase: Phase::Run,
        path: String::from("."),
        filter: None,
        quiet: false,
        coverage: false,
        coverage_json: None,
        memory: None,
    };
    let mut path = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--quiet" => opts.quiet = true,
            "--coverage" => opts.coverage = true,
            "--filter" => {
                let next = it
                    .next()
                    .ok_or_else(|| format!("--filter requires a test name\n{USAGE}"))?;
                opts.filter = Some(next.clone());
            }
            "--coverage-json" => {
                let next = it
                    .next()
                    .ok_or_else(|| format!("--coverage-json requires a path\n{USAGE}"))?;
                opts.coverage = true;
                opts.coverage_json = Some(next.clone());
            }
            flag if flag.starts_with("--memory=") => {
                opts.memory = Some(crate::parse_memory(
                    flag.strip_prefix("--memory=").unwrap_or_default(),
                )?);
            }
            flag if flag.starts_with("--") => {
                return Err(format!("unknown flag {flag}\n{USAGE}"));
            }
            _ if path.is_none() => path = Some(a.clone()),
            other => return Err(format!("unexpected argument {other}\n{USAGE}")),
        }
    }
    if let Some(p) = path {
        opts.path = p;
    }
    Ok(opts)
}

pub(crate) struct SuiteOutput {
    pub(crate) index: usize,
    pub(crate) passed: bool,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
}

fn run_suites(files: &[PathBuf], opts: &Opts, jobs: usize) -> ExitCode {
    let outputs = execute_suites(files, opts, jobs);
    let mut failed = 0usize;
    let mut coverage_broken = false;
    let mut report = BTreeMap::new();
    for output in outputs {
        let Some(file) = files.get(output.index) else {
            failed += 1;
            continue;
        };
        let refused = replay_suite(file, &output, opts.quiet);
        if !output.passed || refused {
            failed += 1;
        }
        if opts.coverage {
            let dump = coverage_dump_path(file);
            let collected = collect_suite_coverage(file, &dump, &mut report, opts.quiet);
            // Only a suite that PASSED is expected to have left evidence. A
            // failed one may have died before writing — it is reported either
            // way, but it already counted as a failure and must not count twice.
            if !collected && output.passed {
                coverage_broken = true;
            }
        }
    }
    if opts.coverage {
        report_total(&report);
    }
    if let Some(out) = &opts.coverage_json {
        // An explicitly requested artifact that was not produced is a failure:
        // a green exit code otherwise claims a file the caller cannot read.
        if !write_coverage_json(out, &report) {
            coverage_broken = true;
        }
    }
    outln!(
        "# suites: {} passed, {} failed",
        files.len() - failed,
        failed
    );
    // Counted apart from `failed`: a coverage problem is not a suite verdict,
    // so folding it in would misreport the `# suites:` line. It still fails the
    // COMMAND — absent evidence must never exit green ([TESTING-COVERAGE-CLI]).
    if failed > 0 || coverage_broken {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn execute_suites(files: &[PathBuf], opts: &Opts, jobs: usize) -> Vec<SuiteOutput> {
    // [TESTING-PARALLEL] bounded workers capture independently, then sort;
    // socket-binding and process-spawning suites run serially after the rest.
    let indexed: Vec<(usize, &PathBuf)> = files.iter().enumerate().collect();
    let (serialized, concurrent): (Vec<_>, Vec<_>) = indexed
        .into_iter()
        .partition(|(_, file)| needs_serial_run(file));
    let mut outputs = run_batch(&concurrent, opts, jobs);
    outputs.extend(run_batch(&serialized, opts, 1));
    outputs.sort_by_key(|output| output.index);
    outputs
}

fn run_batch(batch: &[(usize, &PathBuf)], opts: &Opts, jobs: usize) -> Vec<SuiteOutput> {
    if batch.is_empty() {
        return Vec::new();
    }
    if jobs <= 1 || batch.len() == 1 {
        return batch
            .iter()
            .map(|(index, file)| execute_suite(file, opts, *index))
            .collect();
    }
    let next = AtomicUsize::new(0);
    let completed = Mutex::new(Vec::with_capacity(batch.len()));
    std::thread::scope(|scope| {
        for _ in 0..jobs.min(batch.len()) {
            drop(scope.spawn(|| suite_worker(batch, opts, &next, &completed)));
        }
    });
    match completed.into_inner() {
        Ok(outputs) => outputs,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn suite_worker(
    batch: &[(usize, &PathBuf)],
    opts: &Opts,
    next: &AtomicUsize,
    completed: &Mutex<Vec<SuiteOutput>>,
) {
    loop {
        let slot = next.fetch_add(1, Ordering::Relaxed);
        let Some(&(index, file)) = batch.get(slot) else {
            return;
        };
        let output = execute_suite(file, opts, index);
        match completed.lock() {
            Ok(mut outputs) => outputs.push(output),
            Err(poisoned) => poisoned.into_inner().push(output),
        }
    }
}

fn execute_suite(file: &Path, opts: &Opts, index: usize) -> SuiteOutput {
    let dump = (opts.coverage && opts.phase == Phase::Run).then(|| coverage_dump_path(file));
    // The dump path is derived from the suite path, so it is stable across
    // runs. Remove any leftover before the process starts: without this an
    // artifact from an interrupted earlier run is read back as if it were this
    // run's evidence ([TESTING-COVERAGE-DUMP]).
    if let Some(stale) = dump.as_deref() {
        drop(std::fs::remove_file(stale));
    }
    let result = run_suite(file, opts, dump.as_deref());
    match result {
        Ok(output) => SuiteOutput {
            index,
            passed: output.status.success(),
            stdout: output.stdout,
            stderr: output.stderr,
        },
        Err(error) => SuiteOutput {
            index,
            passed: false,
            stdout: Vec::new(),
            stderr: format!("osprey test: cannot run {}: {error}\n", file.display()).into_bytes(),
        },
    }
}

/// A project suite runs in its own folder ([TESTING-PROJECT-SUITE]); a file suite in a scratch one.
fn run_suite(
    file: &Path,
    opts: &Opts,
    dump: Option<&Path>,
) -> std::io::Result<std::process::Output> {
    let source = osprey_project::paths::canonical(file)?;
    let project = crate::project::is_project_path(&source.to_string_lossy());
    let scratch = (!project)
        .then(|| crate::toolchain::Scratch::new(&source.to_string_lossy(), "test-suite"))
        .transpose()
        .map_err(|error| {
            std::io::Error::other(format!("cannot create suite working directory: {error:?}"))
        })?;
    let mut command = suite_command(
        &source,
        opts.phase,
        opts.filter.as_deref(),
        dump,
        opts.memory.as_deref(),
    )?;
    let _ = command.current_dir(scratch.as_ref().map_or_else(
        || crate::project::project_root(&source),
        |directory| directory.path.clone(),
    ));
    crate::toolchain::runner_alive()?;
    command.output()
}

fn suite_command(
    file: &Path,
    phase: Phase,
    filter: Option<&str>,
    dump: Option<&Path>,
    memory: Option<&str>,
) -> std::io::Result<Command> {
    let compiler = std::env::current_exe()?;
    let mut command = Command::new(&compiler);
    let cache_dir = std::env::var_os(TEST_CACHE_DIR_ENV)
        .filter(|path| !path.is_empty())
        .map_or_else(|| std::env::temp_dir().join(TEST_CACHE_DIR), PathBuf::from);
    let _ = command
        .arg(file)
        .args([phase.mode(), "--quiet", "--no-warnings"])
        .env(TEST_CACHE_DIR_ENV, std::path::absolute(cache_dir)?);
    crate::toolchain::ends_with_this_process(&mut command);
    let configured = crate::invocation::configured_memory(&file.to_string_lossy())
        .map_err(std::io::Error::other)?;
    let memory = memory.or(configured.as_deref());
    if let Some(memory) = memory {
        let _ = command.arg(format!("--memory={memory}"));
    }
    expose_context(&mut command, &compiler, memory);
    close_stdin(&mut command);
    if let Some(value) = filter {
        let _ = command.env("OSPREY_TEST_FILTER", value);
    }
    match dump {
        Some(path) => {
            let _ = command
                .env(TEST_COVERAGE_BUILD_ENV, "1")
                .env("OSPREY_COVERAGE", path);
        }
        None => {
            let _ = command
                .env_remove(TEST_COVERAGE_BUILD_ENV)
                .env_remove("OSPREY_COVERAGE");
        }
    }
    Ok(command)
}

/// Implements [TESTING-CLI-RUN-CONTEXT]: a case may launch a compiler of its own, so every child is
/// told which compiler runs it and which backend it selected. Setting both as
/// launch values replaces an inherited one: context blessed by some earlier
/// process must not replace the current suite context.
fn expose_context(command: &mut Command, compiler: &Path, memory: Option<&str>) {
    let _ = command
        .env(TEST_COMPILER_ENV, compiler)
        .env(TEST_MEMORY_ENV, memory.unwrap_or(DEFAULT_TEST_MEMORY));
}

fn close_stdin(command: &mut Command) {
    let _ = command.stdin(Stdio::null());
}

/// Replay one suite's captured output, then report whether the output itself
/// fails the suite: a skip without a reason ([TESTING-SKIP-REASON]), or a clean
/// exit with no plan ([TESTING-EXIT]).
fn replay_suite(file: &Path, output: &SuiteOutput, quiet: bool) -> bool {
    let mut stdout = std::io::stdout().lock();
    if !quiet {
        writeln!(stdout, "# file: {}", file.display()).unwrap_or_default();
    }
    drop(stdout.write_all(&output.stdout));
    let mut stderr = std::io::stderr().lock();
    drop(stderr.write_all(&output.stderr));
    let declared = declared_test_names(file);
    let mut reported = skip_diagnostics(&output.stdout, &declared);
    if output.passed {
        reported.extend(missing_plan(&output.stdout, &declared));
    }
    for line in &reported {
        writeln!(stderr, "{line}").unwrap_or_default();
    }
    reported.iter().any(|line| line.starts_with(SKIP_ERROR))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn suite_command_closes_stdin_so_input_cannot_hang_on_a_terminal() {
        let mut command = Command::new("sh");
        let _ = command.args(["-c", "read line"]);
        close_stdin(&mut command);

        let output = command.output().expect("stdin probe");
        assert!(
            !output.status.success(),
            "suite children must receive EOF rather than reading terminal input"
        );
    }

    #[test]
    fn parse_reads_path_filter_and_quiet_and_rejects_junk() {
        let ok = parse(&[
            "suite".to_string(),
            "--filter".to_string(),
            "adds".to_string(),
            "--quiet".to_string(),
        ])
        .expect("valid opts");
        assert_eq!(ok.path, "suite");
        assert_eq!(ok.filter.as_deref(), Some("adds"));
        assert!(ok.quiet);
        assert!(!ok.coverage);
        assert!(ok.memory.is_none());

        assert_eq!(parse(&[]).expect("default").path, ".");
        assert!(parse(&["--filter".to_string()]).is_err());
        assert!(parse(&["--bogus".to_string()]).is_err());
        assert!(parse(&["a".to_string(), "b".to_string()]).is_err());
    }

    #[test]
    fn memory_backend_is_single_mode_and_optional() {
        let default = parse(&[]).expect("compiler default");
        assert!(default.memory.is_none());

        for memory in ["ownership", "gc", "arc"] {
            let opts = parse(&[format!("--memory={memory}")]).expect("valid memory backend");
            assert_eq!(opts.memory.as_deref(), Some(memory));
        }
        assert!(parse(&["--memory=bogus".to_string()]).is_err());

        let default_command =
            suite_command(Path::new("suite.test.osp"), Phase::Run, None, None, None)
                .expect("default suite command");
        assert!(!default_command
            .get_args()
            .any(|arg| arg.to_string_lossy().starts_with("--memory=")));

        let gc_command = suite_command(
            Path::new("suite.test.osp"),
            Phase::Run,
            None,
            None,
            Some("gc"),
        )
        .expect("GC suite command");
        assert!(gc_command
            .get_args()
            .any(|arg| arg == std::ffi::OsStr::new("--memory=gc")));
    }

    // [TESTING-CLI-RUN]: a suite is executed, not reviewed. 169e5496 restored
    // the warning pass under `--quiet`, and on the 22k-line package client that
    // pass costs about 1,850 s against 40 s without, which hung both package
    // manager CI jobs for 66 minutes until their timeout. Warnings go to stderr
    // and never reach a suite's oracle, so every child skips them.
    #[test]
    fn suite_command_skips_the_warning_pass() {
        let command = suite_command(Path::new("suite.test.osp"), Phase::Run, None, None, None)
            .expect("suite command");
        assert!(
            command
                .get_args()
                .any(|arg| arg == std::ffi::OsStr::new("--no-warnings")),
            "{command:?}"
        );
    }

    // [TESTING-COVERAGE-CLI]: --coverage turns instrumentation on;
    // --coverage-json implies it and captures the output path.
    #[test]
    fn parse_reads_coverage_flags() {
        let plain = parse(&["--coverage".to_string()]).expect("coverage");
        assert!(plain.coverage);
        assert!(plain.coverage_json.is_none());

        let json =
            parse(&["--coverage-json".to_string(), "cov.json".to_string()]).expect("coverage json");
        assert!(json.coverage);
        assert_eq!(json.coverage_json.as_deref(), Some("cov.json"));
        assert!(parse(&["--coverage-json".to_string()]).is_err());
    }
}
