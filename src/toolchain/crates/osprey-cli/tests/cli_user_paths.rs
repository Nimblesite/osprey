//! What a user sees from the CLI when asking for what it can't do, or for the rarer
//! documentation forms: each answer is the real binary's, exit code and words.
//! Implements [DOC-EXPORT] and [DOC-DOCTEST-HARNESS].

#![expect(
    clippy::expect_used,
    reason = "fixture setup failures must fail the test immediately"
)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[path = "cases/builtin_aliases.rs"]
mod builtin_aliases;
#[path = "cases/builtin_names.rs"]
mod builtin_names;
#[path = "cases/closed_reader.rs"]
mod closed_reader;
#[path = "cases/doctest_shards.rs"]
mod doctest_shards;
#[path = "cases/example_flavors.rs"]
mod example_flavors;
#[cfg(unix)]
#[path = "cases/nesting.rs"]
mod nesting;
#[path = "cases/own_runtime.rs"]
mod own_runtime;
#[path = "cases/repeatable.rs"]
mod repeatable;
#[path = "../../testkit.rs"]
mod testkit;
#[path = "cases/wrong_calls.rs"]
mod wrong_calls;

/// A directory of its own, removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = testkit::scratch_dir(&format!("paths_{name}")).expect("scratch directory");
        Self(dir)
    }

    fn write(&self, file: &str, text: &str) -> PathBuf {
        let path = self.0.join(file);
        assert!(std::fs::write(&path, text).is_ok(), "{}", path.display());
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

#[path = "common/launcher.rs"]
mod launcher;
use launcher::osprey;

#[cfg(unix)]
fn in_repository(mut command: Command) -> Command {
    let _ = command.current_dir(launcher::repo_root());
    command
}

/// `osprey` with a 1 MiB main-thread stack, the Windows default.
#[cfg(unix)]
fn osprey_on_small_stack() -> Command {
    let mut command = Command::new("sh");
    let _ = command.args([
        "-c",
        r#"ulimit -s 1024 && exec "$0" "$@""#,
        env!("CARGO_BIN_EXE_osprey"),
    ]);
    in_repository(command)
}

fn finished(command: &mut Command) -> (Option<i32>, String, String) {
    let output: std::io::Result<Output> = command.output();
    assert!(output.is_ok(), "{output:?}");
    let Ok(output) = output else {
        return (None, String::new(), String::new());
    };
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n"),
    )
}

fn assert_refused(command: &mut Command, code: i32, words: &str) {
    let (got, stdout, stderr) = finished(command);
    assert_eq!(got, Some(code), "stdout: {stdout}\nstderr: {stderr}");
    assert!(stderr.contains(words), "wanted {words:?} in: {stderr}");
}

/// [FAILURE-EXPLICIT]: the depth guard preserves the existing arithmetic corpus.
#[test]
fn existing_deep_arithmetic_programs_remain_valid() {
    for extension in ["osp", "ospml"] {
        let path =
            format!("src/osprey/tests/core/arithmetic/deep_integer_expressions.test.{extension}");
        let (code, stdout, stderr) = finished(osprey().arg("--check").arg(&path));
        assert_eq!(code, Some(0), "{path}: {stdout} {stderr}");
    }
}

/// [FAILURE-EXPLICIT]: hostile source must produce a diagnostic, including #362.
#[test]
fn deep_expressions_report_positioned_errors_without_aborting() {
    let scratch = Scratch::new("expression_depth");
    for (name, prefix) in [("control.osp", "let "), ("control.ospml", "")] {
        let source = format!(
            r#"{prefix}value = {}1{}
{prefix}values = [{}]
{prefix}text = "{}"
"#,
            "(".repeat(20),
            ")".repeat(20),
            vec!["1"; 200].join(", "),
            "(".repeat(500)
        );
        let path = scratch.write(name, &source);
        let (code, stdout, stderr) = finished(osprey().arg("--check").arg(path));
        assert_eq!(code, Some(0), "{name}: {stdout} {stderr}");
    }
    let cases = [
        (
            "defaults.ospml",
            format!("value = {}", vec!["1"; 5_000].join(" ?: ")),
        ),
        (
            "group.ospml",
            format!("value = {}1{}", "(".repeat(50_000), ")".repeat(50_000)),
        ),
        (
            "chain.ospml",
            format!("value = {}", vec!["1"; 50_000].join(" + ")),
        ),
        (
            "list.osp",
            format!("let value = {}1{}", "[".repeat(5_000), "]".repeat(5_000)),
        ),
        (
            "group.osp",
            format!("let value = {}1{}", "(".repeat(50_000), ")".repeat(50_000)),
        ),
        (
            "chain.osp",
            format!("let value = {}", vec!["1"; 50_000].join(" + ")),
        ),
        (
            "list.ospml",
            format!("value = {}1{}", "[".repeat(5_000), "]".repeat(5_000)),
        ),
    ];
    let mut failures = Vec::new();
    for (name, source) in cases {
        let path = scratch.write(name, &format!("// source starts below\n{source}\n"));
        let (code, stdout, stderr) = finished(osprey().arg("--check").arg(&path));
        if code != Some(1) || !stderr.contains(":2:") || !stderr.contains("nested too deeply") {
            failures.push(format!("{name}: {code:?}\n{stdout}\n{stderr}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// [FAILURE-EXPLICIT]: the compiler sizes its own stack, so the deepest source
/// it accepts checks and runs on any main-thread stack, and one level deeper is
/// a diagnostic rather than an abort.
#[cfg(unix)]
#[test]
fn deepest_accepted_nesting_needs_no_large_main_stack() {
    let scratch = Scratch::new("small_main_stack");
    for (shape, boundary) in nesting::DEPTH_BOUNDARIES.iter().enumerate() {
        check_boundary_on_small_stack(&scratch, shape, *boundary);
    }
    let source = nesting::nested_source("value = ", "(", ")", 512) + "print(\"deep ${value}\")\n";
    let path = scratch.write("deepest_run.ospml", &source);
    let (code, stdout, stderr) = finished(osprey_on_small_stack().arg(&path).arg("--run"));
    assert_eq!((code, stdout.as_str()), (Some(0), "deep 1\n"), "{stderr}");
}

/// The deepest accepted nesting checks clean and one level deeper is refused.
#[cfg(unix)]
fn check_boundary_on_small_stack(
    scratch: &Scratch,
    shape: usize,
    (extension, binding, open, close, deepest): (&str, &str, &str, &str, usize),
) {
    for depth in [deepest, deepest + 1] {
        let source = nesting::nested_source(binding, open, close, depth);
        let path = scratch.write(&format!("depth_{shape}_{depth}.{extension}"), &source);
        let (code, stdout, stderr) = finished(osprey_on_small_stack().arg("--check").arg(&path));
        let refused = depth > deepest;
        assert_eq!(
            code,
            Some(i32::from(refused)),
            "{shape}/{depth}: {stdout} {stderr}"
        );
        assert_eq!(
            stderr.contains("nested too deeply"),
            refused,
            "{shape}/{depth}: {stderr}"
        );
    }
}

const CONTRACTS: &str = "/// A cell.
effect Cell<T> {
    /// Reads it.
    read: fn() -> T
}

/// By name.
type Named = Named { value: int }

/// By position.
type Pair = Pair(int, string)

/// A contract.
signature Api {
    let limit: int
    fn fetch<T>(key: string) -> T ![Cell<T>]
    fn open<T>(key: string) -> T ![Cell<T> | r]
    type Hidden
    type Shown = int
}
";

// A signature's page lists each of its forms as written: values, functions under a
// closed and an open row of generic effects, opaque and manifest types.
#[test]
fn api_docs_render_every_form_a_contract_can_take() {
    let scratch = Scratch::new("contracts");
    let source = scratch.write("source.osp", CONTRACTS);
    let out = scratch.0.join("docs");
    let (code, _, stderr) = finished(
        osprey()
            .arg("--docs")
            .arg("--source")
            .arg(&source)
            .arg("--docs-dir")
            .arg(&out),
    );
    assert_eq!(code, Some(0), "{stderr}");
    let page = |name: &str| std::fs::read_to_string(out.join("api").join(name)).unwrap_or_default();
    let contract = page("api.md");
    for line in [
        "- `limit: int`",
        "- `fn fetch<T>(string) -> T ![Cell<T>]`",
        "- `fn open<T>(string) -> T ![Cell<T> | r]`",
        "- `type Hidden`",
        "- `type Shown = int`",
    ] {
        assert!(contract.contains(line), "wanted {line:?} in: {contract}");
    }
    let by_position = page("pair.md");
    assert!(by_position.contains("- `payload 1: int`"), "{by_position}");
    assert!(
        by_position.contains("- `payload 2: string`"),
        "{by_position}"
    );
    assert!(page("named.md").contains("- `value: int`"));
}

const EXAMPLE_WITH_OUTPUT: &str = "/// An example that must run.
/// # Examples
/// ```osprey
/// print(documented(\"x\"))
/// ```
/// ```output
/// x
/// ```
fn documented(n) = n
";

// An example with an expected output has to run, and only some targets can run here.
#[test]
fn doctests_say_which_targets_can_run_an_example() {
    let scratch = Scratch::new("doctargets");
    let source = scratch.write("source.osp", EXAMPLE_WITH_OUTPUT);
    for target in ["ios", "ios-sim", "android-arm64", "macos"] {
        let (code, stdout, stderr) = finished(
            osprey()
                .arg(&source)
                .arg("--doctests")
                .arg(format!("--target={target}")),
        );
        assert_eq!(code, Some(1), "{target}: {stdout}\n{stderr}");
        assert_eq!(
            stdout, "doctests: 0 passed, 1 failed\n",
            "{target}: {stderr}"
        );
        let reason = format!("runnable doctests require native or wasm32, found {target}");
        assert!(stderr.contains(&reason), "{target}: {stderr}");
    }
    let (code, stdout, stderr) = finished(
        osprey()
            .arg(&source)
            .arg("--doctests")
            .env("OSPREY_TEST_JOBS", "1"),
    );
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(stdout, "doctests: 1 passed, 0 failed\n");
}

#[test]
fn the_test_job_count_must_be_a_positive_integer() {
    let scratch = Scratch::new("jobs");
    let suite = scratch.write("a.test.osp", "print(\"ran\")\n");
    let source = scratch.write("source.osp", EXAMPLE_WITH_OUTPUT);
    for jobs in ["0", "-1", "abc", "", "1.5"] {
        assert_refused(
            osprey()
                .arg("test")
                .arg(&suite)
                .env("OSPREY_TEST_JOBS", jobs),
            2,
            "osprey test: OSPREY_TEST_JOBS must be a positive integer",
        );
        assert_refused(
            osprey()
                .arg(&source)
                .arg("--doctests")
                .env("OSPREY_TEST_JOBS", jobs),
            2,
            "osprey --doctests: OSPREY_TEST_JOBS must be a positive integer",
        );
    }
}

#[cfg(unix)]
#[test]
fn the_test_job_count_must_be_text() {
    use std::os::unix::ffi::OsStrExt;
    let scratch = Scratch::new("jobsbytes");
    let suite = scratch.write("a.test.osp", "print(\"ran\")\n");
    assert_refused(
        osprey()
            .arg("test")
            .arg(&suite)
            .env("OSPREY_TEST_JOBS", std::ffi::OsStr::from_bytes(&[0xff])),
        2,
        "osprey test: OSPREY_TEST_JOBS must be valid UTF-8",
    );
}

// Every way of asking for a target that doesn't exist, or a memory backend a target
// doesn't have, is told so rather than building something else.
#[test]
fn a_target_that_cannot_be_built_is_refused_by_name() {
    let scratch = Scratch::new("targets");
    let source = scratch.write("source.osp", "print(\"x\")\n");
    let out = scratch.0.join("out");
    for mode in ["--compile", "--llvm"] {
        assert_refused(
            osprey()
                .arg(&source)
                .arg(mode)
                .arg("--target=nonsense")
                .arg("-o")
                .arg(&out),
            2,
            "unknown target 'nonsense'",
        );
    }
    assert_refused(
        osprey()
            .arg(&source)
            .arg("--compile")
            .arg("--target=wasm32")
            .arg("--memory=gc")
            .arg("-o")
            .arg(&out),
        1,
        "wasm32 has no garbage-collecting runtime",
    );
}

// A program that doesn't compile is the author's problem, and a missing one the
// caller's, whether or not the symbolic engine is installed [SYMEX-CLI].
#[test]
fn hunt_answers_before_it_looks_for_its_engine() {
    let scratch = Scratch::new("hunt");
    let broken = scratch.write("broken.osp", "fn broken(\n");
    assert_refused(
        osprey().arg("hunt").arg(&broken),
        1,
        "Osprey cannot read the code",
    );
    let missing = scratch.0.join("missing.osp");
    assert_refused(osprey().arg("hunt").arg(&missing), 2, "cannot read");
    assert_refused(osprey().arg("hunt"), 2, "a source file is required");
}

// `--run` needs a WASI host: Node's, the one the wasm corpus runs under, is on
// every CI runner, wasmtime is not [WASM-TARGET]. The host is a shell script.
#[cfg(unix)]
fn node_wasi_host(scratch: &Scratch) -> PathBuf {
    let smoke =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../scripts/wasm/wasm-smoke.mjs");
    let host = scratch.write(
        "wasi-host",
        // Arguments after the module are the program's own, behind `--` [BUILTIN-PROCESS-ARGS].
        &format!(
            "#!/bin/sh\nwasm=$1\nshift\nexec node '{}' \"$wasm\" -- \"$@\"\n",
            smoke.display()
        ),
    );
    let executable = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    let made = std::fs::set_permissions(&host, executable);
    assert!(made.is_ok(), "{made:?}");
    host
}

// Every wasm32 build lowers through a scratch `.wasm.ll` and `.wasm.o`, and
// `--run` through a scratch `.wasm`: none of them may outlive the command, or
// each corpus run leaves thousands of files in the temp directory.
#[cfg(unix)]
#[test]
fn wasm32_builds_leave_no_scratch_files_behind() {
    let scratch = Scratch::new("wasm_scratch");
    let temp = scratch.0.join("tmp");
    assert!(std::fs::create_dir_all(&temp).is_ok(), "{}", temp.display());
    let source = scratch.write("hello.osp", "print(\"hi\")\n");
    let out = scratch.0.join("hello.wasm");
    let host = node_wasi_host(&scratch);
    let run = finished(
        osprey()
            .arg(&source)
            .arg("--target=wasm32")
            .arg("--run")
            .env("OSPREY_WASM_RUN", &host)
            .env("TMPDIR", &temp),
    );
    assert_eq!((run.0, run.1.as_str()), (Some(0), "hi\n"), "{}", run.2);
    let compile = finished(
        osprey()
            .arg(&source)
            .arg("--target=wasm32")
            .arg("--compile")
            .arg("-o")
            .arg(&out)
            .env("TMPDIR", &temp),
    );
    assert_eq!(compile.0, Some(0), "{}", compile.2);
    assert!(out.is_file(), "{}", out.display());
    let left: Vec<String> = std::fs::read_dir(&temp).map_or_default(|entries| {
        entries
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    });
    assert_eq!(
        left,
        Vec::<String>::new(),
        "scratch files left in {}",
        temp.display()
    );
}

const ARGS_DEFAULT: &str = "fn shown(name) = match env(name) {\n    Success { value } => value\n    Error { message: message } => message\n}\n\nfn main() = print(\"${length(args())}:[${join(args(), \"|\")}] ${shown(\"OSP_ARGS_PROBE\")}\")\n";
const ARGS_ML: &str = "main () = print (join (args ()) \"|\")\n";
const ARGS_PYTHON: &str =
    "# osprey: flavor=python\n\ndef main():\n    print(join(args(), \"|\"))\n";
const ARGS_TYPESCRIPT: &str = "print(join(args(), \"|\"));\n";

fn run_with(file: &Path, extra: &[&str], probe: Option<&str>) -> (Option<i32>, String, String) {
    let mut command = osprey();
    let _ = command.arg(file).args(["--run", "--quiet"]).args(extra);
    let _ = match probe {
        Some(value) => command.env("OSP_ARGS_PROBE", value),
        None => command.env_remove("OSP_ARGS_PROBE"),
    };
    finished(&mut command)
}

/// Every flavor reads argv and the environment; `--run` forwards what follows
/// `--`, a compiled binary its own argv. Implements [BUILTIN-PROCESS-ARGS],
/// [BUILTIN-PROCESS-ENV] and [CLI-RUN-ARGS].
#[test]
fn programs_read_their_arguments_and_environment() {
    let scratch = Scratch::new("args");
    let default = scratch.write("args.osp", ARGS_DEFAULT);
    let unset = "0:[] env: variable is not set\n";
    let cases: [(&[&str], Option<&str>, &str); 6] = [
        (&[], None, unset),
        (&["--"], Some("hi"), "0:[] hi\n"),
        (&["--", "acme-dev"], Some(""), "1:[acme-dev] \n"),
        (
            &["--", "two words", "--list", "-h"],
            None,
            "3:[two words|--list|-h] env: variable is not set\n",
        ),
        (
            &["--memory=arc", "--", "", "x"],
            Some("a=b c"),
            "2:[|x] a=b c\n",
        ),
        (
            &["--", "--run", "--", "ünï"],
            None,
            "3:[--run|--|ünï] env: variable is not set\n",
        ),
    ];
    for (extra, probe, want) in cases {
        let (code, out, err) = run_with(&default, extra, probe);
        assert_eq!((code, out.as_str()), (Some(0), want), "{extra:?} {err}");
    }
    let ml = scratch.write("args.ospml", ARGS_ML);
    let python = scratch.write("args.py", ARGS_PYTHON);
    let typescript = scratch.write("args.ts", ARGS_TYPESCRIPT);
    for file in [&ml, &python, &typescript] {
        assert_eq!(
            run_with(file, &["--", "check", "v1.2.3"], None).1,
            "check|v1.2.3\n"
        );
        assert_eq!(run_with(file, &[], None).1, "\n");
    }
    let exe = scratch.0.join("args-bin");
    let (code, _, err) = finished(
        osprey()
            .arg(&default)
            .args(["--compile", "--quiet", "-o"])
            .arg(&exe),
    );
    assert_eq!(code, Some(0), "{err}");
    let (code, out, _) = finished(
        Command::new(&exe)
            .args(["p", "q r"])
            .env("OSP_ARGS_PROBE", "bin"),
    );
    assert_eq!((code, out.as_str()), (Some(0), "2:[p|q r] bin\n"));
    #[cfg(unix)]
    wasm_runs_read_their_arguments(&scratch, &default);
    assert_refused(
        osprey().arg(&default).args(["--check", "--", "x"]),
        2,
        "arguments after -- need --run",
    );
    assert_refused(
        osprey().arg(&default).args(["--compile", "--", "x"]),
        2,
        "arguments after -- need --run",
    );
}

// wasm32: `--run` hands the arguments to the WASI host, which grants no environment.
#[cfg(unix)]
fn wasm_runs_read_their_arguments(scratch: &Scratch, default: &Path) {
    let host = node_wasi_host(scratch);
    let wasm = |extra: &[&str]| {
        finished(
            osprey()
                .arg(default)
                .args(["--target=wasm32", "--run", "--quiet"])
                .args(extra)
                .env("OSPREY_WASM_RUN", &host)
                .env("OSP_ARGS_PROBE", "hidden"),
        )
    };
    let (code, out, err) = wasm(&["--", "w1", "two words", "--flag"]);
    assert_eq!(
        (code, out.as_str()),
        (
            Some(0),
            "3:[w1|two words|--flag] env: variable is not set\n"
        ),
        "{err}"
    );
    let (code, out, err) = wasm(&[]);
    assert_eq!(
        (code, out.as_str()),
        (Some(0), "0:[] env: variable is not set\n"),
        "{err}"
    );
}

/// [TYPE-ANNOTATION-REDUNDANT] The redundant-annotation analyser re-infers the whole program once per
/// proof, so a build never pays for it: it is its own pass, run by `--analyse`, and by
/// `--warnings-as-errors` so the gate that fails on a removable annotation still does. The cheap
/// advice (an unused parameter) is given either way, and `--no-warnings` gives none.
#[test]
fn a_build_runs_the_redundant_annotation_analyser_only_when_asked() {
    let scratch = Scratch::new("analyse");
    let program = scratch.write(
        "main.osp",
        "fn greet(unused) -> string = \"hi\"\nprint(greet(1))\n",
    );
    let unused = "The parameter `unused` is never used. Remove it, and the argument from every call. Only if the signature must stay, rename it `_unused`.";
    let redundant = "The return type `string` on `greet` is not needed because Osprey already infers it. Remove it.";
    let no_flags: &[&str] = &[];
    let plain_advice: &[&str] = &[unused, "1 warning (unused-parameter)"];
    for (flags, exit, present, absent) in [
        (no_flags, 0, plain_advice, Some("is not needed")),
        (
            &["--analyse"],
            0,
            &[
                unused,
                redundant,
                "2 warnings (redundant-annotation, unused-parameter)",
            ],
            None,
        ),
        (&["--warnings-as-errors"], 1, &[redundant], None),
        (&["--no-warnings"], 0, &[], Some("warning")),
        (&["--no-warnings", "--analyse"], 0, &[redundant], None),
    ] {
        let (code, _, advice) = finished(osprey().arg(&program).arg("--check").args(flags));
        assert_eq!(code, Some(exit), "{flags:?}: {advice}");
        for &text in present {
            assert!(advice.contains(text), "{flags:?} missing {text}: {advice}");
        }
        if let Some(text) = absent {
            assert!(!advice.contains(text), "{flags:?} emitted {text}: {advice}");
        }
    }
}
