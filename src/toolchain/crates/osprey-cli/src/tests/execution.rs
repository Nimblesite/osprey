use super::*;

/// The link arguments, given this checkout's own runtime archives.
fn linked(ir: &str, source: &str, memory: &str) -> Vec<String> {
    link_args(ir, source, memory).expect("`make _runtime` built this compiler's runtime")
}

#[test]
fn native_float_remainder_links_its_platform_math_runtime() {
    for backend in ["gc", "arc"] {
        let flags = linked("%value = frem double %left, %right", "", backend);
        assert_eq!(
            flags.iter().any(|flag| flag == "-lm"),
            cfg!(unix),
            "{flags:?}"
        );
        let integer = linked("%value = srem i64 %left, %right", "", backend);
        assert!(!integer.iter().any(|flag| flag == "-lm"), "{integer:?}");
    }
}

#[test]
fn link_args_adds_ffi_directives_and_openssl_for_http() {
    let ffi = linked("", "// @link: sqlite3\n// @linkdir: /opt/lib\ncode\n", "gc");
    assert!(ffi.iter().any(|a| a == "-lsqlite3"), "{ffi:?}");
    assert!(ffi.iter().any(|a| a == "-L/opt/lib"), "{ffi:?}");
    let http = linked("call void @http_listen()", "", "arc");
    assert!(http.iter().any(|a| a == "-lssl") && http.iter().any(|a| a == "-lcrypto"));
    // No HTTP markers => no openssl flags.
    let plain = linked("call void @osprey_list_empty()", "", "gc");
    assert!(!plain.iter().any(|a| a == "-lssl"));
    // Windows alone needs its main-thread stack raised to the 8 MiB the others have.
    let stack = |args: &[String]| args.iter().any(|a| a == "-Wl,--stack,8388608");
    assert_eq!(stack(&plain), cfg!(windows), "{plain:?}");
    assert_eq!(stack(&http), cfg!(windows), "{http:?}");
}

#[test]
fn link_args_selects_gc_archive_and_validates_backend() {
    // [MEM-BACKENDS] Each managed backend selects only its own archive;
    // [MEM-OWNERSHIP-STATIC] ownership links its own runtime, never ARC's or GC's.
    let archives = [
        ("gc", "_gc.a"),
        ("arc", "_arc.a"),
        ("ownership", "_ownership.a"),
    ];
    for (backend, own) in archives {
        let args = linked("call void @osprey_list_empty()", "", backend);
        assert!(
            args.iter().any(|a| a.contains(own)),
            "{backend} backend must select a *{own} archive when one is present: {args:?}"
        );
        for (_, other) in archives.into_iter().filter(|&(_, archive)| archive != own) {
            assert!(
                !args.iter().any(|a| a.contains(other)),
                "{backend} backend selected {other}: {args:?}"
            );
        }
    }
    let names =
        ["libfiber_runtime.a", "libhttp_runtime.a"].map(|base| runtime_name(base, "ownership"));
    assert_eq!(
        names,
        [
            "libfiber_runtime_ownership.a",
            "libhttp_runtime_ownership.a"
        ]
    );
    // Unmanaged execution requires the explicit none option.
    assert_eq!(parse_memory("gc").as_deref(), Ok("gc"));
    assert!(parse_memory("none").is_err());
    assert!(parse_memory("default").is_err());
    assert_eq!(parse_memory("arc").as_deref(), Ok("arc"));
    // [MEM-OWNERSHIP-STATIC]
    assert_eq!(parse_memory("ownership").as_deref(), Ok("ownership"));
    assert!(parse_memory("bogus").is_err());
}

#[test]
fn openssl_and_compiler_helpers_are_well_formed() {
    let flags = openssl_flags();
    assert!(flags.iter().any(|f| f == "-lssl") && flags.iter().any(|f| f == "-lcrypto"));
    assert_ne!(c_compiler(), "");
    assert!(find_runtime_lib("definitely_not_a_real_lib_xyz.a").is_none());
}

#[test]
fn runtime_search_walks_above_arbitrarily_nested_cargo_profiles() {
    let root = PathBuf::from("workspace");
    let executable_dir = root.join("target/llvm-cov-target/ci/deps");
    let lib = "libfiber_runtime_gc.a";
    let candidates = runtime_lib_candidates(lib, std::slice::from_ref(&executable_dir));
    let expected = root
        .join("src/toolchain/compiler/bin")
        .join(lib)
        .display()
        .to_string();
    assert!(candidates.contains(&expected), "{candidates:?}");
    let fallbacks = runtime_lib_candidates(lib, &[]);
    assert!(fallbacks.contains(&format!("/usr/local/lib/{lib}")));
    assert!(fallbacks
        .iter()
        .any(|path| path.ends_with("src/toolchain/compiler/lib/libfiber_runtime_gc.a")));
}

#[cfg(unix)]
#[test]
fn child_exit_code_maps_codes_and_signals() {
    use std::os::unix::process::ExitStatusExt;
    assert_eq!(child_exit_code(std::process::ExitStatus::from_raw(0)), 0);
    assert_eq!(
        child_exit_code(std::process::ExitStatus::from_raw(1 << 8)),
        1
    );
    // Killed by SIGKILL (9): no exit code, so 128 + signal.
    assert_eq!(child_exit_code(std::process::ExitStatus::from_raw(9)), 137);
}

#[test]
fn report_type_errors_counts_zero_for_valid_and_more_for_ill_typed() {
    let ok = osprey_syntax::parse_program("let x = 1\nprint(x)\n").program;
    let ok = CompilationInput::script("ok.osp", String::new(), ok);
    assert_eq!(report_type_errors(&ok, Warnings::Report, "gc"), 0);
    let bad = osprey_syntax::parse_program("let y = 1 + \"oops\" - true\n").program;
    let bad = CompilationInput::script("bad.osp", String::new(), bad);
    assert!(report_type_errors(&bad, Warnings::Report, "gc") > 0);
}

fn temp_source(name: &str, body: &str) -> String {
    let p = std::env::temp_dir().join(format!("osprey_cli_{name}.osp"));
    std::fs::write(&p, body).expect("write temp source");
    p.display().to_string()
}

#[test]
fn run_drives_check_symbols_and_llvm_modes_in_process() {
    let path = temp_source("ok", "let greeting = \"hi\"\nprint(greeting)\n");
    for mode in ["--check", "--symbols", "--llvm", "--ast"] {
        // A well-formed program succeeds in every inspection mode.
        assert_eq!(
            run(&cli(path.clone(), mode, Policy::allow_all())),
            ExitCode::SUCCESS,
            "{mode}"
        );
    }
}

#[test]
fn run_reports_missing_file_and_parse_errors() {
    let missing = run(&cli(
        "/no/such/osprey/file.osp",
        "--check",
        Policy::allow_all(),
    ));
    assert_ne!(missing, ExitCode::SUCCESS, "a missing file fails");
    let path = temp_source("broken", "fn = = =\n");
    let broken = run(&cli(path, "--check", Policy::allow_all()));
    assert_ne!(broken, ExitCode::SUCCESS, "a parse error fails");
}

#[test]
fn load_input_reports_project_and_module_assembly_errors() {
    let missing = testkit::scratch_path("cli_missing").join("osprey.toml");
    assert!(load_input(&cli(
        missing.display().to_string(),
        "--check",
        Policy::allow_all()
    ))
    .is_err());
    let source = "module A { export let x = 1 }\nmodule A { export let x = 2 }\n";
    let path = temp_source("duplicate_module", source);
    assert!(load_input(&cli(path, "--check", Policy::allow_all())).is_err());
    // `--flavor` on a directory project is rejected: projects pick a flavor
    // per source file, so a whole-project flavor is meaningless.
    let mut with_flavor = cli(
        std::env::temp_dir().to_string_lossy().into_owned(),
        "--check",
        Policy::allow_all(),
    );
    with_flavor.flavor = Some(Flavor::Ml);
    assert!(load_input(&with_flavor).is_err());
}

#[test]
fn run_rejects_sandbox_violation_before_codegen() {
    let path = temp_source("fs", "let c = readFile(\"x.txt\")\n");
    let refused = run(&cli(path, "--llvm", Policy::sandbox()));
    assert_ne!(
        refused,
        ExitCode::SUCCESS,
        "the sandbox refuses file access"
    );
}

#[test]
fn parse_args_accepts_the_memory_backend_flag() {
    let cli = parse_args(&args(&["f.osp", "--memory=gc"])).expect("ok");
    assert_eq!(cli.memory, "gc");
}

#[test]
fn report_type_errors_prints_positioned_diagnostics() {
    // An undefined identifier yields an error carrying a source position,
    // exercising the `Some(position)` diagnostic arm.
    let bad = osprey_syntax::parse_program("print(missingVariable)\n").program;
    let bad = CompilationInput::script("bad.osp", String::new(), bad);
    assert!(report_type_errors(&bad, Warnings::Report, "gc") > 0);
}

#[test]
fn parse_flavor_accepts_known_names_and_rejects_the_rest() {
    assert_eq!(parse_flavor("default").expect("default"), Flavor::Default);
    assert_eq!(parse_flavor("ml").expect("ml"), Flavor::Ml);
    let err = parse_flavor("klingon").expect_err("unknown flavor rejected");
    assert!(err.contains("usage: osprey"), "{err}");
}

#[test]
fn link_flag_helpers_return_a_nonempty_flag_set() {
    // Both run to completion regardless of host: `openssl_flags` always yields
    // at least the `-lssl -lcrypto` fallback, and the runtime-lib search walks
    // its whole candidate list (returning None here is fine — the body ran).
    assert!(openssl_flags().iter().any(|f| f == "-lssl"));
    drop(find_runtime_lib("libosprey_runtime_definitely_absent.a"));
}

#[test]
fn compile_ir_and_debug_helpers_switch_on_the_build_kind() {
    use osprey_debug::BuildKind;
    let program = osprey_syntax::parse_program("let n = 1\nprint(\"${n}\")\n").program;
    // Debug and Profile both take the debug-info codegen path; the opt
    // flag differs (Profile keeps the release optimizer [PROF-BUILD-MODE]).
    assert!(compile_ir(
        || osprey_codegen::DebugSource::from_path("p.osp"),
        &program,
        BuildKind::Debug,
        true,
    )
    .is_ok());
    assert!(compile_ir(
        || osprey_codegen::DebugSource::from_path("p.osp"),
        &program,
        BuildKind::Profile,
        false,
    )
    .is_ok());
    assert_eq!(opt_flag(BuildKind::Debug), "-O0");
    assert_ne!(opt_flag(BuildKind::Release), "");
    assert_eq!(
        opt_flag(BuildKind::Profile),
        opt_flag(BuildKind::Release),
        "profiling must keep release optimization"
    );
}

/// The optimisation oracle (the targets plan): the emitted module after the same
/// clang driver and `-O2` the compiler uses, so a test can assert what LLVM
/// did with Osprey's IR without timing anything.
fn optimised_ir(src: &str) -> String {
    use std::io::Write;
    let program = osprey_syntax::parse_program(src).program;
    let ir = compile_ir(
        || osprey_codegen::DebugSource::from_path("oracle.osp"),
        &program,
        osprey_debug::BuildKind::Release,
        false,
    )
    .expect("codegen");
    let mut child = std::process::Command::new(c_compiler())
        .args([
            "-x",
            "ir",
            "-",
            "-O2",
            "-S",
            "-emit-llvm",
            "-o",
            "-",
            "-Wno-override-module",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("spawn clang");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(ir.as_bytes())
        .expect("feed IR");
    let out = child.wait_with_output().expect("clang");
    assert!(
        out.status.success(),
        "clang -O2 rejected the emitted module"
    );
    String::from_utf8(out.stdout).expect("utf8 IR")
}

const HELPER_PROGRAM: &str = "fn add(a, b) = a + b\n\
    fn main() = print(\"${try add(2, 3) ?: 0}\")\n";

/// The optimised definition of `@name`, `define` line to closing brace. The
/// optimiser decorates the line (`define noundef i32 @main() local_unnamed_addr`),
/// so match the name, not the spelling.
fn definition<'a>(module: &'a str, name: &str) -> Option<&'a str> {
    let marker = format!("@{name}(");
    module
        .match_indices("define ")
        .filter(|(at, _)| *at == 0 || module.get(..*at).expect("char boundary").ends_with('\n'))
        .map(|(at, _)| module.get(at..).expect("char boundary"))
        .find(|def| {
            def.lines()
                .next()
                .is_some_and(|head| head.contains(&marker))
        })
        .map(|def| {
            let end = def.find("\n}").map_or(def.len(), |end| end + 2);
            def.get(..end).expect("char boundary")
        })
}

#[test]
fn a_small_helper_is_inlined_into_its_caller() {
    let module = optimised_ir(HELPER_PROGRAM);
    let body = definition(&module, "main").expect("main");
    assert!(!body.contains("@add("), "add was not inlined:\n{body}");
}

// [CODEGEN-LINKAGE] An executable exports nothing but `main`, so every other
// function is internal and LLVM drops `@add`'s definition once it is inlined
// everywhere.
#[test]
fn an_executable_drops_a_helper_once_it_is_inlined() {
    let module = optimised_ir(HELPER_PROGRAM);
    assert!(
        definition(&module, "add").is_none(),
        "inlined helper still defined because it is exported:\n{module}"
    );
}

/// The targets plan (generated-code performance): checked arithmetic keeps its
/// slow path cold and out of the fault machinery. Pure sealed-`Arith` functions
/// propagate faults via the `swifterror` register slot on cold `!prof` branches
/// without calling into fault machinery; effectful (`CtxParam`) functions outline
/// fault reporting into cold, `noinline` `@osp.arith.*` entries that hot code calls.
#[test]
fn a_checked_operation_keeps_its_slow_path_out_of_line() {
    assert_swifterror_checked_slow_path(
        "fn add(a, b) = a + b\nfn scale(a, b) = a * b\nfn total(n) = match n {\n 0 => 0\n _ => add(n, scale(total(n - 1), 2))\n}\nfn main() = print(toString(try total(9) ?: 0))\n",
    );
    assert_outlined_checked_slow_path(
        "effect Fail { control abort fail: fn(int) -> never }\nfn total(n) = if n < 0 { perform Fail.fail(1) } else { match n {\n 0 => 0\n _ => n + total(n - 1) * 2\n} }\nfn main() = {\n let r = {\n  handle Fail { fail code => code }\n  try total(9) ?: 0\n }\n print(toString(r))\n}\n",
    );
}

fn assert_swifterror_checked_slow_path(src: &str) {
    let module = optimised_ir(src);
    let body = definition(&module, "total").expect("total");
    assert!(
        body.contains("swifterror")
            && body.contains("!prof")
            && body.contains("inttoptr (i64 1 to ptr)"),
        "pure checked arithmetic did not keep its slow path on a cold swifterror branch:\n{body}"
    );
    assert!(
        !body.contains("@osp.arith.")
            && !body.contains("@__osprey_handler_lookup")
            && !body.contains("@osp_alloc_tagged("),
        "pure checked arithmetic should not call fault machinery:\n{body}"
    );
}

fn assert_outlined_checked_slow_path(src: &str) {
    let module = optimised_ir(src);
    let (faults, hot): (Vec<_>, Vec<_>) = defined_functions(&module)
        .into_iter()
        .partition(|(name, _, _)| name.starts_with("osp.arith."));
    assert!(!faults.is_empty() && !hot.is_empty(), "{module}");
    for (name, attributes, _) in &faults {
        assert!(
            attributes.contains("cold") && attributes.contains("noinline"),
            "fault entry @{name} is not cold and out of line: {attributes}\n{module}"
        );
    }
    let calls: Vec<_> = hot
        .iter()
        .flat_map(|(_, _, body)| fault_entry_calls(body))
        .collect();
    assert!(
        !calls.is_empty(),
        "no hot function calls an outlined fault entry:\n{module}"
    );
    for target in calls {
        assert!(
            faults.iter().any(|(name, _, _)| name == target),
            "@{target} is called but not defined as a cold, out-of-line fault entry:\n{module}"
        );
    }
    for (name, _, body) in &hot {
        assert!(
            !body.contains("@__osprey_handler_lookup") && !body.contains("@osp.arith.die("),
            "hot function @{name} reaches the fault machinery:\n{body}"
        );
    }
}

/// Regression: LLVM's `x86_64` `FastISel` at `-O0` miscompiles `swifterror` loads
/// into `cmpq $0, (%rax)` (NULL-pointer dereference SIGSEGV in `--debug` builds
/// on Linux and Windows `x86_64`). Verify the `-O0` IR driver flags avoid `FastISel`
/// for `.ll` inputs (producing `testq %r12, %r12`, never `cmpq $0, (%rax)`) and
/// omit `-mllvm` when linking `.o` inputs, and run a checked-arithmetic debug build.
#[test]
fn debug_o0_swifterror_avoids_x86_64_fast_isel_null_deref() {
    let src = "fn add(a, b) = a + b\nfn sub(a, b) = a - b\n\
               fn spin(n) = match n { 0 => 0  1 => 1  _ => add(spin(sub(n, 1)), spin(sub(n, 2))) }\n\
               fn main() = print(\"${try spin(6) ?: 0}\")\n";
    let mut options = NativeOptions::new("gc", osprey_debug::BuildKind::Debug);
    options.debug.optimization = debug_options::DebugOptimization::Unoptimized;
    let ll_flags = ir_driver_flags(std::path::Path::new("spin.ll"), options);
    let obj_flags = ir_driver_flags(std::path::Path::new("spin.o"), options);
    assert!(
        !obj_flags.iter().any(|flag| flag == "-mllvm"),
        "linking .o must not pass -mllvm: {obj_flags:?}"
    );
    let asm = x86_64_debug_asm(src, &ll_flags);
    let spin_asm = asm
        .split("\nspin:")
        .nth(1)
        .and_then(|s| s.split(".cfi_endproc").next())
        .expect("spin asm");
    assert!(
        !spin_asm.contains("cmpq\t$0, (%rax)") && !spin_asm.contains("cmpq\t$0, (%r12)"),
        "x86_64 -O0 swifterror dereferenced error register as pointer:\n{spin_asm}"
    );
    assert!(
        spin_asm.contains("testq\t%r12, %r12"),
        "expected register test on %r12:\n{spin_asm}"
    );
}

fn x86_64_debug_asm(src: &str, flags: &[String]) -> String {
    use std::io::Write;
    let program = osprey_syntax::parse_program(src).program;
    let ir = compile_ir(
        || osprey_codegen::DebugSource::from_path("spin.osp"),
        &program,
        osprey_debug::BuildKind::Debug,
        true,
    )
    .expect("debug codegen");
    let mut child = std::process::Command::new(c_compiler())
        .args([
            "-x",
            "ir",
            "-",
            "-target",
            "x86_64-pc-linux-gnu",
            "-S",
            "-o",
            "-",
        ])
        .args(flags)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn clang");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(ir.as_bytes())
        .expect("feed IR");
    let out = child.wait_with_output().expect("clang");
    assert!(
        out.status.success(),
        "clang failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("utf8 asm")
}

/// Every defined function of `module`: its name, the attribute comment LLVM prints above it, and its body.
fn defined_functions(module: &str) -> Vec<(String, String, String)> {
    let chunks = module.split("\ndefine ").collect::<Vec<_>>();
    chunks
        .iter()
        .zip(chunks.iter().skip(1))
        .map(|(before, body)| {
            let attributes = before.lines().last().unwrap_or("").to_owned();
            let name = body
                .split('@')
                .nth(1)
                .and_then(|rest| rest.split('(').next());
            (
                name.unwrap_or("").to_owned(),
                attributes,
                (*body).to_owned(),
            )
        })
        .collect()
}

/// Every outlined fault entry (`@osp.arith.*`) that `body` calls or invokes, not merely mentions.
fn fault_entry_calls(body: &str) -> impl Iterator<Item = &str> {
    body.lines().skip(1).filter_map(|line| {
        let (operation, callee) = line.split_once(" @")?;
        let (name, _) = callee.split_once('(')?;
        (name.starts_with("osp.arith.")
            && operation
                .split_whitespace()
                .any(|token| matches!(token, "call" | "invoke")))
        .then_some(name)
    })
}

// [PROF-CLI-RUN] end-to-end: `--profile` compiles with the profile
// pipeline (two-step + dsymutil), runs under the in-runtime sampler, and
// writes all four exports where `-o` points. POSIX-only by design.
#[cfg(unix)]
#[test]
fn profile_run_writes_exports_where_output_points() {
    let path = temp_source(
        "prof_e2e",
        "fn dec(n: int) -> int = wrapSub(n, 1)\n\
         fn count(n: int) -> int = match n {\n    0 => 0\n    _ => count(dec(n))\n}\n\
         print(\"${count(500)}\")\n",
    );
    let dir = testkit::scratch_dir("prof_exports").expect("create export dir");
    let mut c = cli(path, "--run", Policy::allow_all());
    c.profile = true;
    c.output = Some(dir.join("prof_e2e").display().to_string());
    let (out_dir, stem) = profile_export_target(&c);
    assert_eq!(out_dir, dir);
    assert_eq!(stem, "prof_e2e");
    assert_eq!(run(&c), ExitCode::SUCCESS, "the profiled run succeeds");
    for export in [
        "prof_e2e.speedscope.json",
        "prof_e2e.cpuprofile",
        "prof_e2e.folded",
        "prof_e2e.profile.json",
    ] {
        assert!(
            dir.join(export).exists(),
            "missing export {export} in {}",
            dir.display()
        );
    }
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn profile_export_target_defaults_to_cwd_and_source_stem() {
    let c = cli("examples/demo.osp", "--run", Policy::allow_all());
    let (dir, stem) = profile_export_target(&c);
    assert_eq!(dir, PathBuf::from("."));
    assert_eq!(stem, "demo");
    let mut with_bare_output = cli("a.osp", "--run", Policy::allow_all());
    with_bare_output.output = Some("renamed".to_string());
    let (dir, stem) = profile_export_target(&with_bare_output);
    assert_eq!(dir, PathBuf::from("."));
    assert_eq!(stem, "renamed");
}

// On Windows `--profile` is rejected outright (POSIX-only sampler), so
// the acceptance-path assertions only hold on unix.
#[cfg(unix)]
#[test]
fn parse_args_profile_implies_run_and_rejects_debug_combo() {
    let args = vec!["main.osp".to_string(), "--profile".to_string()];
    let cli = parse_args(&args).expect("parse --profile");
    assert!(cli.profile);
    assert_eq!(cli.mode, "--run");
    assert_eq!(build_kind(&cli), osprey_debug::BuildKind::Profile);
    // An explicit mode is preserved.
    let args = vec![
        "main.osp".to_string(),
        "--compile".to_string(),
        "--profile".to_string(),
    ];
    let cli = parse_args(&args).expect("parse --compile --profile");
    assert_eq!(cli.mode, "--compile");
    // --debug + --profile is a contradiction.
    let args = vec![
        "main.osp".to_string(),
        "--debug".to_string(),
        "--profile".to_string(),
    ];
    assert!(parse_args(&args).is_err());
    // Default build kinds for the other switches.
    let plain = parse_args(&["main.osp".to_string()]).expect("parse plain");
    assert_eq!(build_kind(&plain), osprey_debug::BuildKind::Release);
    let dbg = parse_args(&["main.osp".to_string(), "--debug".to_string()]).expect("parse --debug");
    assert_eq!(build_kind(&dbg), osprey_debug::BuildKind::Debug);
}

#[test]
fn wasm_target_rejects_debug_then_dispatches_to_the_backend() {
    let program = osprey_syntax::parse_program("let n = 1\nprint(\"${n}\")\n").program;
    let input = CompilationInput::script("p.osp", String::new(), program);
    let mut c = cli("p.osp", "--compile", Policy::allow_all());
    c.target = target::row("wasm32");
    // --debug + --target=wasm32 is rejected before any toolchain work.
    c.debug = true;
    assert_ne!(compile_program_to_disk(&c, &input), ExitCode::SUCCESS);
    assert_ne!(run_program(&c, &input), ExitCode::SUCCESS);
    // Without --debug the wasm build/run driver is dispatched (it fails
    // cleanly without the wasm toolchain, but the dispatch lines execute).
    c.debug = false;
    // Success depends on whether this host has the wasm toolchain.
    let _compiled = compile_program_to_disk(&c, &input);
    let _ran = run_program(&c, &input);
}

/// [IOS-TARGET-MACOS] A library target never runs on its own: `--run` names
/// its host, and a run reached with the options already validated still fails.
#[test]
fn library_targets_refuse_to_run_without_their_host() {
    let program = osprey_syntax::parse_program("print(1)\n").program;
    let input = CompilationInput::script("p.osp", String::new(), program);
    for target in [
        "python",
        "android-arm64",
        "android-x64",
        "ios",
        "ios-sim",
        "macos",
    ] {
        for mode in ["--run", "--compile"] {
            let mut c = cli("p.osp", mode, Policy::allow_all());
            c.target = target::row(target);
            assert_eq!(
                run_program(&c, &input),
                ExitCode::FAILURE,
                "{target} {mode}"
            );
        }
    }
}

/// [DEBUGGER-BUILD-OPTIONS] A failed IR write is a build failure, not a lost artifact.
#[test]
fn debug_build_rejects_an_unwritable_artifact_path() -> Result<(), String> {
    let source = "print(42)\n";
    let program = osprey_syntax::parse_program(source).program;
    let input = CompilationInput::script("debug-write.osp", source.into(), program);
    let dir = testkit::scratch_path("debug_write");
    drop(std::fs::remove_dir_all(&dir));
    let output = dir.join("absent/output");
    let cli = parse_args(&args(&[
        "debug-write.osp",
        "--compile",
        "--debug-preserve-ir",
    ]))?;
    assert!(build_input(&input, &output, NativeOptions::from_cli(&cli)).is_err());
    assert!(!output.exists());
    assert!(
        !dir.exists(),
        "a failed write cannot silently select another output"
    );
    Ok(())
}

/// [ARITH-EFFECT-OPS] Debug builds and release `--arith-trace` record the last
/// arithmetic raise site out-of-band without altering `ArithFault` equality.
#[test]
fn arith_trace_and_debug_builds_record_raise_site_at_runtime() -> Result<(), String> {
    let source = "\
extern fn __osprey_arith_last_site() -> string ![]
fn divFail(a: int, b: int) = try intDiv(a, b)
fn divFail2(a: int, b: int) = try intDiv(a, b)
fn addFail(a: int, b: int) = try (a + b)
fn faultOf(r: Result<int, ArithFault>) -> ArithFault = match r {
    Success { value: _ } => ArithFault { kind: Overflow }
    Error { message: error } => error
}
fn main() = {
    let f1 = faultOf(divFail(10, 0))
    let site1 = __osprey_arith_last_site()
    let f2 = faultOf(divFail2(20, 0))
    let site2 = __osprey_arith_last_site()
    let same = structuralEquals(f1, f2)
    let _third = faultOf(addFail(9223372036854775807, 1))
    let site3 = __osprey_arith_last_site()
    print(\"${same}|${site1}|${site2}|${site3}\")
}
";
    let dir = testkit::scratch_path("arith_trace_e2e");
    drop(std::fs::remove_dir_all(&dir));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let src_path = dir.join("trace_case.osp");
    std::fs::write(&src_path, source).map_err(|e| e.to_string())?;
    let program = osprey_syntax::parse_program(source).program;
    let src_str = src_path.to_str().unwrap_or("trace_case.osp");
    let release_ir = compile_ir(
        || osprey_codegen::DebugSource::from_path(src_str),
        &program,
        osprey_debug::BuildKind::Release,
        false,
    )
    .map_err(|e| e.to_string())?;
    assert!(!release_ir.contains("@__osprey_last_arith_site"));
    for (tag, flags) in [
        ("trace", &["--compile", "--arith-trace", "--memory=arc"][..]),
        ("debug", &["--compile", "--debug", "--memory=arc"][..]),
    ] {
        let out = dir.join(format!("bin_{tag}"));
        let input = CompilationInput::script(
            src_path.to_str().unwrap_or("trace_case.osp"),
            source.into(),
            program.clone(),
        );
        let mut argv = vec![src_path.to_str().unwrap_or("trace_case.osp")];
        argv.extend_from_slice(flags);
        let cli = parse_args(&args(&argv))?;
        build_input(&input, &out, NativeOptions::from_cli(&cli))
            .map_err(|code| format!("build failed for {tag}: {code:?}"))?;
        let run = std::process::Command::new(&out)
            .output()
            .map_err(|e| e.to_string())?;
        assert!(run.status.success(), "{tag} failed: {run:?}");
        let stdout = String::from_utf8_lossy(&run.stdout);
        assert!(
            stdout.contains("true|")
                && stdout.contains("trace_case.osp:")
                && stdout.contains("divideByZero")
                && stdout.contains("overflow"),
            "{tag} unexpected stdout: {stdout}"
        );
    }
    drop(std::fs::remove_dir_all(&dir));
    Ok(())
}

/// A stock LLVM clang on Windows defaults to `*-pc-windows-msvc` and fails to link the MinGW
/// runtime; every driver call pins the MinGW-w64 target instead (#168). [WINDOWS-GNU-TARGET]
#[test]
fn every_driver_call_pins_the_mingw_target_on_windows() {
    let command = c_compiler_command();
    let targets: Vec<String> = command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .filter(|arg| arg.starts_with("--target="))
        .collect();
    assert_eq!(command.get_program(), c_compiler().as_str());
    if cfg!(windows) {
        let [target] = targets.as_slice() else {
            panic!("exactly one --target expected: {targets:?}");
        };
        assert!(target.ends_with("-w64-windows-gnu"), "{target}");
        assert!(!target.contains("msvc"), "{target}");
    } else {
        assert!(targets.is_empty(), "{targets:?}");
    }
}
