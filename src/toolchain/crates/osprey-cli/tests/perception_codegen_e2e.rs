//! End-to-end codegen and runtime regression suite for Perception's hot-path
//! compiler issues (#507-#512): emitted LLVM IR checks paired with execution
//! across GC, ARC (with leak sentinel), and ownership backends.

#![expect(
    clippy::expect_used,
    reason = "fixture setup and subprocess failures must fail these tests immediately"
)]

#[path = "common/repo_root.rs"]
mod repo_root;
use repo_root::repo_root;
#[path = "common/write_file.rs"]
mod write_file;
use write_file::write;
#[path = "../../testkit.rs"]
mod testkit;

use std::path::Path;
use std::process::{Command, Output};

fn osprey_bin() -> &'static str {
    env!("CARGO_BIN_EXE_osprey")
}

fn run_osprey(args: &[&str], arc_debug: bool) -> Output {
    let mut cmd = Command::new(osprey_bin());
    let _ = cmd.current_dir(repo_root()).args(args);
    if arc_debug {
        let _ = cmd.env("OSPREY_ARC_DEBUG", "1");
    }
    cmd.output().expect("spawn osprey")
}

fn emit_ir(target: &Path, memory: &str) -> String {
    let path = target.to_str().expect("utf8 path");
    let mem_flag = format!("--memory={memory}");
    let out = run_osprey(&[path, "--llvm", &mem_flag], false);
    assert!(
        out.status.success(),
        "osprey --llvm {mem_flag} failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    String::from_utf8(out.stdout).expect("utf8 IR")
}

fn run_gc_and_arc(target: &Path, expected_stdout: &str) {
    let path = target.to_str().expect("utf8 path");
    for (memory, arc_debug) in [("gc", false), ("arc", true)] {
        let mem_flag = format!("--memory={memory}");
        let out = run_osprey(&[path, "--run", &mem_flag], arc_debug);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "--run {mem_flag} failed (status {:?}):\nstdout:\n{stdout}\nstderr:\n{stderr}",
            out.status.code(),
        );
        assert_eq!(
            stdout, expected_stdout,
            "--run {mem_flag} output mismatch\nstderr:\n{stderr}"
        );
        if arc_debug {
            assert!(
                !stderr.contains("LEAK") && !stderr.contains("leaked"),
                "ARC leak detected under OSPREY_ARC_DEBUG=1:\n{stderr}"
            );
        }
    }
}

fn run_all_modes(target: &Path, expected_stdout: &str) {
    run_gc_and_arc(target, expected_stdout);
    let path = target.to_str().expect("utf8 path");
    let out = run_osprey(&[path, "--run", "--memory=ownership"], false);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "--run --memory=ownership failed (status {:?}):\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code(),
    );
    assert_eq!(
        stdout, expected_stdout,
        "--run --memory=ownership output mismatch\nstderr:\n{stderr}"
    );
}

fn fn_body<'a>(ir: &'a str, needle: &str) -> &'a str {
    let header_line = ir
        .lines()
        .find(|line| line.starts_with("define ") && line.contains(needle))
        .unwrap_or_else(|| panic!("missing function definition containing `{needle}` in IR"));
    let start = ir.find(header_line).expect("header slice");
    let slice = &ir[start..];
    let end = slice.find("\n}").unwrap_or(slice.len());
    &slice[..end]
}

// ============================================================================
// #509: Module-scoped constant list/record/map hoisting to @osp.g.* globals
// ============================================================================

#[test]
fn issue_509_module_constant_tables_hoist_to_globals_with_zero_per_call_alloc() {
    let root = testkit::scratch_dir("issue_509_single").expect("scratch");
    let file = root.join("repro.ospml");
    write(
        &file,
        r#"topTable = ["00", "01", "02", "03"]
topLookup i = listGet topTable (bitAnd i 3) ?: "00"

module Tables
    modTable = ["00", "01", "02", "03"]
    export modLookup i = listGet modTable (bitAnd i 3) ?: "00"

main () =
    print "${topLookup 1} ${Tables::modLookup 1}"
    0
"#,
    );

    for memory in ["arc", "gc"] {
        let ir = emit_ir(&file, memory);
        // `modLookup` -> hex-mangled `9x6d6f644c6f6f6b7570`
        let body = fn_body(&ir, "9x6d6f644c6f6f6b7570");
        assert!(
            body.contains("@osp.g."),
            "#509 ({memory}): modLookup must load hoisted global @osp.g.*:\n{body}"
        );
        for forbidden in [
            "@osp_alloc",
            "@osprey_list_builder_new_of",
            "@osprey_list_builder_push",
            "@osprey_list_builder_seal",
        ] {
            assert!(
                !body.contains(forbidden),
                "#509 ({memory}): modLookup must not allocate per call (`{forbidden}`):\n{body}"
            );
        }
    }

    run_gc_and_arc(&file, "01 01\n");
    // Scalar-element table lookup also runs cleanly under static ownership.
    let int_file = root.join("ints.ospml");
    write(
        &int_file,
        r#"module IntTables
    table = [10, 20, 30, 40]
    export lookup i = listGet table (bitAnd i 3) ?: 0

main () =
    print "${toString (IntTables::lookup 2)}"
    0
"#,
    );
    run_all_modes(&int_file, "30\n");
    drop(std::fs::remove_dir_all(&root));
}

#[test]
fn issue_509_multifile_same_line_constants_records_opaque_and_polymorphic_preserved() {
    let root = testkit::scratch_dir("issue_509_project").expect("scratch");
    write(
        &root.join("osprey.toml"),
        "[project]\nname = \"hoist509\"\nsource_roots = [\"src\"]\ndefault_namespace = \"demo\"\nentry = \"src/main.ospml\"\n",
    );
    // Exact same line/column (line 3) for constants across two files!
    write(
        &root.join("src/a.ospml"),
        r#"namespace demo
module Alpha
    table = ["a0", "a1", "a2"]
    export pick i = listGet table i ?: "?"
"#,
    );
    write(
        &root.join("src/b.ospml"),
        r#"namespace demo
module Beta
    table = [10, 20, 30]
    export pick i = listGet table i ?: 0
"#,
    );
    write(
        &root.join("src/extra.ospml"),
        r#"namespace demo
type Config =
    label : string
    scale : int
module Extra
    export opaque type Secret =
        code : int
    export empty = []
    export bad = Error(message = "boom")
    base = Config(label = "ok", scale = 3)
    derived = base(scale = 9)
    nested = [base, derived]
    secret = Secret(code = 42)
    export summary () =
        first = listGet nested 0 ?: derived
        "${first.label}:${toString derived.scale}:${toString secret.code}"
"#,
    );
    write(
        &root.join("src/main.ospml"),
        r#"namespace demo
checkPoly () =
    ints = listAppend Extra::empty 7
    strs = listAppend Extra::empty "z"
    a = match Extra::bad
        Success n => satAdd n 1
        Error _ => 1
    b = match Extra::bad
        Success s => "${s}!"
        Error e => e
    "${toString (listLength ints)}:${toString (listLength strs)}:${toString a}:${b}"

main () =
    print "${Alpha::pick 2} ${toString (Beta::pick 1)} ${Extra::summary ()} ${checkPoly ()}"
    0
"#,
    );

    let ir = emit_ir(&root, "arc");
    let alpha_body = fn_body(&ir, "5x416c706861_4x7069636b");
    assert!(
        alpha_body.contains("@osp.g.") && !alpha_body.contains("@osp_alloc"),
        "#509 Alpha::pick should load global without allocating:\n{alpha_body}"
    );
    let beta_body = fn_body(&ir, "4x42657461_4x7069636b");
    assert!(
        beta_body.contains("@osp.g.") && !beta_body.contains("@osp_alloc"),
        "#509 Beta::pick should load global without allocating:\n{beta_body}"
    );
    let summary_body = fn_body(&ir, "5x4578747261_7x73756d6d617279");
    assert!(
        summary_body.contains("@osp.g.") && !summary_body.contains("@osprey_list_builder_new_of"),
        "#509 Extra::summary should load hoisted globals without rebuilding list:\n{summary_body}"
    );

    run_gc_and_arc(&root, "a2 20 ok:9:42 1:1:1:boom\n");
    drop(std::fs::remove_dir_all(&root));
}

// ============================================================================
// #510: String interpolation bypasses C vsnprintf (osp_format_size/into)
// ============================================================================

#[test]
fn issue_510_string_interpolation_emits_no_vsnprintf_and_handles_all_shapes() {
    let root = testkit::scratch_dir("issue_510_interp").expect("scratch");
    let file = root.join("repro.ospml");
    write(
        &file,
        r#"module Tables
    export interp (a: string, b: string) = "${a}${b}"
    export hex8 (a: string, b: string, c: string, d: string) = "${a}${b}${c}${d}${d}${c}${b}${a}"
    export mixed (s: string, n: int) = "100% ${s} %s=${toString n} café"

main () =
    x = "AA"
    y = "${x}"
    print "${Tables::interp (x, "BB")}|${Tables::hex8 ("0", "1", "2", "3")}|${Tables::mixed (y, 42)}|${x}"
    0
"#,
    );

    for memory in ["arc", "gc"] {
        let ir = emit_ir(&file, memory);
        for (label, needle) in [
            ("interp", "6x696e74657270"),
            ("hex8", "4x68657838"),
            ("mixed", "5x6d69786564"),
        ] {
            let body = fn_body(&ir, needle);
            for forbidden in ["@osp_format_size", "@osp_format_into"] {
                assert!(
                    !body.contains(forbidden),
                    "#510 ({memory}) {label} must not call `{forbidden}`:\n{body}"
                );
            }
        }
    }

    run_all_modes(&file, "AABB|01233210|100% AA %s=42 café|AA\n");
    drop(std::fs::remove_dir_all(&root));
}

// ============================================================================
// #507: General self-tail recursion lowers to an explicit constant-stack loop
// ============================================================================

#[test]
fn issue_507_self_tail_recursion_with_live_locals_lowers_to_constant_stack_loop() {
    let root = testkit::scratch_dir("issue_507_tco").expect("scratch");
    let file = root.join("packet.ospml");
    write(
        &file,
        r#"module Wave
    export encode (left, right, i, frames, parts) = match i >= frames
        true => Success(value = join parts "")
        false =>
            l = listGet left i ?: 0.0
            r = listGet right i ?: 0.0
            tag = match l == r
                true => "00000000"
                false => "ffffffff"
            frame = "${tag}${tag}"
            match l == l && r == r
                false => Error(message = "nonfinite")
                true => encode (left, right, satAdd i 1, frames, listAppend parts frame)

main () =
    frames = 131072
    side = toList (map (range (0, frames), \_ => 0.0))
    match Wave::encode (side, side, 0, frames, [])
        Success text => print "${toString (length text)}"
        Error why => print why
    0
"#,
    );

    for memory in ["arc", "gc"] {
        let ir = emit_ir(&file, memory);
        // `Wave::encode` -> hex-mangled `4x57617665_6x656e636f6465`
        let body = fn_body(&ir, "4x57617665_6x656e636f6465");
        assert!(
            !body.contains("call { i64, i8, i8* }* @") && !body.contains("call i8* @__osp_"),
            "#507 ({memory}): Wave::encode must loop without recursive self-call:\n{body}"
        );
        assert!(
            body.contains("@osprey_list_append_take"),
            "#507 ({memory}): Wave::encode must move `parts` into osprey_list_append_take:\n{body}"
        );
    }

    run_all_modes(&file, "2097152\n");
    drop(std::fs::remove_dir_all(&root));
}

#[test]
fn issue_507_self_tail_recursion_permutations_swapped_aliased_early_error_and_list_pattern() {
    let root = testkit::scratch_dir("issue_507_perms").expect("scratch");
    let file = root.join("perms.ospml");
    write(
        &file,
        r#"swapLoop (a: string, b: string, n: int) = match n <= 0
    true => "${a}:${b}"
    false => swapLoop (b, a, satSub n 1)

aliasLoop (a: string, b: string, n: int) = match n <= 0
    true => "${a}:${b}"
    false => aliasLoop (a, a, satSub n 1)

earlyErr (xs: List<int>, i: int, acc: List<string>) = match i >= listLength xs
    true => Success(value = join acc ",")
    false =>
        v = listGet xs i ?: 0
        item = "n=${toString v}"
        match v < 0
            true => Error(message = "neg:${item}")
            false => earlyErr (xs, satAdd i 1, listAppend acc item)

main () =
    s = swapLoop ("left", "right", 40001)
    a = aliasLoop ("same", "drop", 5000)
    e = match earlyErr ([1, 2, -5, 4], 0, [])
        Success ok => ok
        Error why => why
    print "${s}|${a}|${e}"
    0
"#,
    );

    let ir = emit_ir(&file, "arc");
    for callee in ["@swapLoop(", "@aliasLoop(", "@earlyErr("] {
        let name = callee.trim_end_matches('(');
        let body = fn_body(&ir, name);
        assert!(
            !body.contains(&format!("call i8* {callee}"))
                && !body.contains(&format!("call {{ i64, i8, i8* }}* {callee}")),
            "#507: `{name}` must lower to a loop without self-call:\n{body}"
        );
    }

    run_gc_and_arc(&file, "right:left|same:same|neg:n=-5\n");
    drop(std::fs::remove_dir_all(&root));
}


