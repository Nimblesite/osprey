//! `--target=wasm32-direct` through the public CLI: the tour, the corpus, the module shape
//! and the refusals [WASM-TARGET-DIRECT].

// `--target=wasm32-direct` writes WebAssembly with no LLVM tool, no `wasm-ld` and no WASI
// sysroot [WASM-TARGET-DIRECT]. These tests run `osprey` with a `PATH` that holds only a WASI
// host, so a build that reached for clang or `wasm-ld` fails.

#[cfg(unix)]
/// A directory whose only program is the WASI host `--run` executes the module under.
fn host_only_path() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("osprey_direct_path_{}", std::process::id()));
    drop(std::fs::create_dir_all(&dir));
    let path = std::env::var_os("PATH").unwrap_or_default();
    let host = std::env::split_paths(&path)
        .map(|entry| entry.join("wasmtime"))
        .find(|host| host.exists());
    if let Some(host) = host {
        drop(std::os::unix::fs::symlink(host, dir.join("wasmtime")));
    }
    dir
}

#[cfg(unix)]
fn direct(args: &[&str]) -> super::Out {
    let mut command = super::osprey();
    let _ = command
        .args(args)
        .env("PATH", host_only_path())
        .env_remove("WASI_SYSROOT")
        .env_remove("OSPREY_WASI_SYSROOT")
        .env_remove("WASI_SDK_PATH")
        .env_remove("OSPREY_WASM_RUN");
    super::finish(&mut command)
}

#[cfg(unix)]
fn hello() -> (String, String) {
    let root = super::repo_root().join("src/osprey/examples/wasm");
    let source = root.join("hello.osp").display().to_string();
    let expected = std::fs::read_to_string(root.join("hello.expectedoutput")).unwrap_or_default();
    (source, expected)
}

#[cfg(unix)]
/// The language tour runs byte for byte as its golden says, under ARC and under ownership,
/// with nothing but `osprey` and a WASI host on the `PATH`.
#[test]
fn the_tour_runs_with_no_llvm_tool_under_both_backends() {
    let (source, expected) = hello();
    assert!(!expected.is_empty(), "the golden is missing");
    for memory in ["--memory=arc", "--memory=ownership"] {
        let ran = direct(&[
            &source,
            "--target=wasm32-direct",
            memory,
            "--run",
            "--quiet",
            "--no-warnings",
        ]);
        assert_eq!(ran.code, Some(0), "{memory}: stderr={}", ran.stderr);
        assert_eq!(ran.stdout, expected, "{memory}");
        assert!(!ran.stderr.contains("clang"), "{memory}: {}", ran.stderr);
    }
}

#[cfg(unix)]
#[test]
fn wasm_targets_preserve_nested_cleanup_and_forwarded_aborts() {
    let root = super::repo_root().join("src/osprey/tests/effects/scope");
    let source = root.join("try_finally.test.osp").display().to_string();
    let golden = std::fs::read_to_string(root.join("try_finally.test.osp.expectedoutput"))
        .unwrap_or_default();
    assert!(!golden.is_empty(), "the golden is missing");

    let llvm = super::finish(super::osprey().args([&source, "--target=wasm32", "--llvm"]));
    assert_eq!(llvm.code, Some(0), "{}", llvm.stderr);
    for instruction in [
        "@__osprey_abort_target = internal addrspace(1) global i64 0",
        "load i64, i64 addrspace(1)* @__osprey_abort_target",
        "store i64 %act, i64 addrspace(1)* @__osprey_abort_target",
    ] {
        assert!(
            llvm.stdout.contains(instruction),
            "{instruction}\n{}",
            llvm.stdout
        );
    }

    let llvm_run =
        super::finish(super::osprey().args([&source, "--target=wasm32", "--run", "--quiet"]));
    let direct_run = direct(&[&source, "--target=wasm32-direct", "--run", "--quiet"]);
    for (target, output) in [("wasm32", llvm_run), ("wasm32-direct", direct_run)] {
        assert_eq!(output.code, Some(0), "{target}: {}", output.stderr);
        assert_eq!(output.stdout, golden, "{target}");
    }
}

#[cfg(unix)]
fn llvm_wasm(path: &std::path::Path, action: &str) -> String {
    let result = super::finish(super::osprey().arg(path).args(["--target=wasm32", action]));
    assert_eq!(
        result.code,
        Some(0),
        "{}: {}",
        path.display(),
        result.stderr
    );
    result.stdout
}

#[cfg(unix)]
fn wasm_abort_guards(llvm: &str, symbol: &str) -> Option<usize> {
    let body = wasm_body(llvm, symbol)?;
    let global_guards = body
        .matches("load i64, i64 addrspace(1)* @__osprey_abort_target")
        .count();
    let tag_guards = body
        .lines()
        .filter(|line| {
            line.contains("extractvalue { ") && !line.contains(", i1 } ") && line.ends_with(", 1")
        })
        .count();
    Some(global_guards + tag_guards)
}

#[cfg(unix)]
fn wasm_body<'a>(llvm: &'a str, symbol: &str) -> Option<&'a str> {
    let needle = format!("@{symbol}(");
    llvm.split("\ndefine ")
        .find(|chunk| {
            chunk
                .lines()
                .next()
                .is_some_and(|hdr| hdr.contains(&needle))
        })
        .and_then(|chunk| chunk.split_once(&needle).map(|(_, rest)| rest))
        .and_then(|rest| rest.split_once("\n}").map(|(body, _)| body))
}

/// `body` calls the generated remainder ([ARITH-CHECKED-MATH]), whose definition runs `srem`.
#[cfg(unix)]
fn assert_checked_remainder(llvm: &str, body: &str) {
    let symbol = "osp.CheckedMath.remSigned.i64";
    assert!(body.contains(&format!("@{symbol}(")), "{body}");
    let definition = wasm_body(llvm, symbol).unwrap_or_default();
    assert!(definition.contains("srem i64 "), "{definition}");
}

#[cfg(unix)]
#[test]
fn llvm_wasm_remainder_loop_guards_the_first_taken_iteration() {
    let project = super::repo_root().join("src/toolchain/benchmarks/cases/gcdsum");
    let llvm = llvm_wasm(&project, "--llvm");
    let symbol = "__osp_6x67636473756d_3x676364";
    let body = wasm_body(&llvm, symbol).unwrap_or_default();
    let modp = wasm_body(&llvm, "__osp_5x62656e6368_5x42656e6368_4x6d6f6470").unwrap_or_default();
    assert_eq!(wasm_abort_guards(&llvm, symbol), Some(1));
    assert!(!body.contains("@__osprey_abort_target"), "{body}");
    assert_checked_remainder(&llvm, modp);
    let expected = std::fs::read_to_string(project.join("expected.txt")).expect("gcdsum golden");
    assert_eq!(llvm_wasm(&project, "--run").trim(), expected.trim());
}

#[cfg(unix)]
const WASM_REMAINDER_BOUNDARIES: &str = r"
fn remainder(a, b) = a % b
fn reduce(a, b) = match b {
    0 => a
    _ => reduce(b, remainder(a, b))
}
fn report(work) = match try work() {
    Success { value } => print(value)
    Error { message: error } => print(error.kind)
}
report(|| => reduce(128, 0))
report(|| => reduce(54, 24))
report(|| => reduce(-45, 15))
report(|| => reduce(-9223372036854775807 - 1, -1))
";

#[cfg(unix)]
#[test]
fn llvm_wasm_remainder_preserves_zero_trips_and_signed_minimum() {
    let directory = super::temp_dir("wasm_remainder_boundaries");
    let source = directory.join("remainder.osp");
    std::fs::write(&source, WASM_REMAINDER_BOUNDARIES).expect("remainder fixture");
    let llvm = llvm_wasm(&source, "--llvm");
    let rem_body = wasm_body(&llvm, "remainder").unwrap_or_default();
    assert_checked_remainder(&llvm, rem_body);
    assert_eq!(wasm_abort_guards(&llvm, "reduce"), Some(1));
    assert_eq!(llvm_wasm(&source, "--run"), "128\n6\n15\n-1\n");
    drop(std::fs::remove_dir_all(directory));
}

#[cfg(unix)]
#[test]
fn llvm_wasm_keeps_only_the_required_arithmetic_abort_guards() {
    let cases = super::repo_root().join("src/toolchain/benchmarks/cases");
    for (name, symbol) in [
        ("pascal", "__osp_6x70617363616c_5x62696e6f6d"),
        ("coins", "__osp_5x636f696e73_4x77617973"),
    ] {
        let project = cases.join(name);
        assert_eq!(
            wasm_abort_guards(&llvm_wasm(&project, "--llvm"), symbol),
            Some(3),
            "{name}"
        );
        let expected =
            std::fs::read_to_string(project.join("expected.txt")).expect("benchmark golden");
        assert_eq!(
            llvm_wasm(&project, "--run").trim(),
            expected.trim(),
            "{name}"
        );
    }
}

#[cfg(unix)]
#[test]
fn inlined_wasm_arithmetic_preserves_overflow_and_recovery() {
    let directory = super::temp_dir("wasm_guarded_primitive");
    let source = directory.join("guarded.osp");
    std::fs::write(
        &source,
        r"
fn sub(a, b) = a - b
fn warm(x) = x + 1
fn guarded(x, y) = {
    let first = warm(5)
    let next = sub(x, y)
    first + next
}
fn report(x, y) = match try guarded(x, y) {
    Success { value } => print(value)
    Error { message: error } => print(error.kind)
}
report(10, 4)
report(9223372036854775807, -1)
report(-9223372036854775807, 2)
report(-2, -2)
",
    )
    .expect("guarded primitive fixture");
    assert_eq!(
        wasm_abort_guards(&llvm_wasm(&source, "--llvm"), "guarded"),
        Some(1)
    );
    assert_eq!(llvm_wasm(&source, "--run"), "12\nOverflow\nOverflow\n6\n");
    drop(std::fs::remove_dir_all(directory));
}

#[cfg(unix)]
#[test]
fn wasm_ackermann_fits_the_default_host_stack() {
    let project = super::repo_root().join("src/toolchain/benchmarks/cases/ackermann");
    let expected = std::fs::read_to_string(project.join("expected.txt")).unwrap_or_default();
    assert!(!expected.is_empty(), "the golden is missing");
    let directory = super::temp_dir("wasm_ackermann_stack");
    let module = directory.join("ackermann.wasm");
    let built = super::finish(
        super::osprey()
            .arg(project)
            .args(["--target=wasm32", "--compile", "-o"])
            .arg(&module),
    );
    assert_eq!(built.code, Some(0), "{}", built.stderr);
    let ran = super::finish(
        std::process::Command::new("wasmtime")
            .arg("run")
            .arg(module),
    );
    drop(std::fs::remove_dir_all(directory));
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    assert_eq!(ran.stdout.trim(), expected.trim());
}

#[cfg(unix)]
/// `--compile` writes one validated WASI command module that exports only `memory` and
/// `_start` and imports nothing from the browser bridge [WASM-TARGET-DIRECT-JOIN].
#[test]
fn compile_writes_one_command_module_without_the_browser_bridge() {
    let (source, _) = hello();
    let out = std::env::temp_dir().join(format!("osprey_direct_{}.wasm", std::process::id()));
    let out_arg = out.display().to_string();
    let built = direct(&[
        &source,
        "--target=wasm32-direct",
        "--compile",
        "--quiet",
        "--no-warnings",
        "-o",
        &out_arg,
    ]);
    let module = std::fs::read(&out).unwrap_or_default();
    drop(std::fs::remove_file(&out));
    assert_eq!(built.code, Some(0), "stderr={}", built.stderr);
    assert_eq!(
        module.get(..8),
        Some(&b"\0asm\x01\0\0\0"[..]),
        "not a wasm 1.0 module"
    );
    let names = |name: &str| {
        module
            .windows(name.len())
            .any(|bytes| bytes == name.as_bytes())
    };
    assert!(names("_start") && names("memory"), "missing an export");
    assert!(
        !names("osprey_web"),
        "the module imports the browser bridge"
    );
    assert!(!names("__main_void\0"), "the module exports the C entry");
}

#[cfg(unix)]
/// `--memory=gc` has no runtime module, and `--llvm` has no text form on this target.
#[test]
fn gc_and_llvm_text_are_refused_by_name() {
    let (source, _) = hello();
    let gc = direct(&[&source, "--target=wasm32-direct", "--memory=gc", "--run"]);
    gc.expect_stderr(1, &["wasm32-direct", "--memory=arc"], &[]);
    let text = direct(&[&source, "--target=wasm32-direct", "--llvm"]);
    text.expect_stderr(1, &["wasm32-direct", "LLVM"], &[]);
}

#[cfg(unix)]
/// Golden programs that need a preopened directory, which the WASI host here grants none of:
/// they compile, then report the refused file access instead of their golden.
const NEEDS_A_DIRECTORY: [&str; 3] = [
    "core/gpu/transformer.test.osp",
    "effects/injection/storage_injection.test.osp",
    "regressions/basics/files/file_io_json_workflow.test.osp",
];

#[cfg(unix)]
/// How many golden programs the direct target runs byte for byte; it only goes up.
const DIRECT_CORPUS_FLOOR: usize = 116;

#[cfg(unix)]
/// Every golden program under `src/osprey/tests`, relative to it.
fn golden_programs() -> Vec<String> {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "expectedoutput") {
                // A golden beside a project directory or another flavour's file names no program here.
                let program = path.with_extension("");
                if program.is_file() {
                    out.push(program);
                }
            }
        }
    }
    let root = super::repo_root().join("src/osprey/tests");
    let mut found = Vec::new();
    walk(&root, &mut found);
    let mut names: Vec<String> = found
        .iter()
        .filter_map(|path| path.strip_prefix(&root).ok())
        .map(|path| path.display().to_string())
        .collect();
    names.sort();
    names
}

#[cfg(unix)]
/// One corpus program: `Ok(true)` when it ran as its golden says, `Ok(false)` when the target
/// refused it by name, `Err` for anything else: a silent refusal or a wrong answer.
fn direct_verdict(name: &str) -> Result<bool, String> {
    let root = super::repo_root().join("src/osprey/tests");
    let source = root.join(name).display().to_string();
    let golden = std::fs::read_to_string(root.join(format!("{name}.expectedoutput")))
        .map_err(|error| format!("{name}: {error}"))?;
    let ran = direct(&[
        &source,
        "--target=wasm32-direct",
        "--run",
        "--quiet",
        "--no-warnings",
    ]);
    match (ran.code, NEEDS_A_DIRECTORY.contains(&name)) {
        (Some(0), false) if ran.stdout == golden => Ok(true),
        (_, true) => Ok(false),
        (Some(1), _) if !ran.stderr.trim().is_empty() => Ok(false),
        (code, _) => Err(format!(
            "{name}: exit {code:?}, stdout differs from its golden: {}\nstderr: {}",
            ran.stdout != golden,
            ran.stderr
        )),
    }
}

#[cfg(unix)]
/// Every golden program either runs on the direct target byte for byte as its golden says or
/// is refused with a named error: never a wrong answer, never a silent failure. The emitter's
/// arithmetic, calls, tail calls, joins and data layout are all driven by real programs here.
#[test]
fn every_golden_program_runs_as_its_golden_or_is_refused_by_name() {
    let names = golden_programs();
    assert!(names.len() > 150, "found {} golden programs", names.len());
    let verdicts: Vec<Result<bool, String>> = std::thread::scope(|scope| {
        let workers: Vec<_> = names
            .chunks(names.len().div_ceil(8))
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|name| direct_verdict(name))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|_| vec![Err("a worker panicked".to_owned())])
            })
            .collect()
    });
    let failures: Vec<&String> = verdicts
        .iter()
        .filter_map(|verdict| verdict.as_ref().err())
        .collect();
    assert!(failures.is_empty(), "{failures:#?}");
    let matched = verdicts
        .iter()
        .filter(|verdict| matches!(verdict, Ok(true)))
        .count();
    assert!(
        matched >= DIRECT_CORPUS_FLOOR,
        "{matched} programs ran as their golden, below {DIRECT_CORPUS_FLOOR}"
    );
}
