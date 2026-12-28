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
#[path = "common/runtime_output.rs"]
mod runtime_output;
#[path = "common/write_file.rs"]
mod write_file;
use write_file::write;
#[path = "../../testkit.rs"]
mod testkit;

use std::path::Path;
use std::process::Command;

fn osprey_bin() -> &'static str {
    env!("CARGO_BIN_EXE_osprey")
}

fn emit_ir(target: &Path, memory: &str) -> String {
    let path = target.to_str().expect("utf8 path");
    let mem_flag = format!("--memory={memory}");
    let out = Command::new(osprey_bin())
        .current_dir(repo_root())
        .args([path, "--llvm", &mem_flag])
        .output()
        .expect("emit LLVM IR");
    assert!(
        out.status.success(),
        "osprey --llvm {mem_flag} failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    String::from_utf8(out.stdout).expect("utf8 IR")
}

fn run_modes(target: &Path, expected_stdout: &str, modes: &[&str]) {
    for &memory in modes {
        let mut command = Command::new(osprey_bin());
        let _ = command
            .current_dir(repo_root())
            .arg(target)
            .args(["--run", &format!("--memory={memory}")]);
        runtime_output::runtime_environment(&mut command, memory);
        let output = command.output().expect("run fixture");
        runtime_output::assert_run(
            &output,
            expected_stdout,
            &target.display().to_string(),
            memory,
        );
    }
}

fn run_gc_and_arc(target: &Path, expected_stdout: &str) {
    run_modes(target, expected_stdout, &["gc", "arc"]);
}

fn run_all_modes(target: &Path, expected_stdout: &str) {
    run_modes(target, expected_stdout, &["gc", "arc", "ownership"]);
}

fn with_fixture(tag: &str, filename: &str, source: &str, check: impl FnOnce(&Path, &Path)) {
    let root = testkit::scratch_dir(tag).expect("scratch");
    let file = root.join(filename);
    write(&file, source);
    check(&root, &file);
    drop(std::fs::remove_dir_all(&root));
}

fn assert_ir_for(file: &Path, modes: &[&str], check: impl Fn(&str, &str)) {
    for &memory in modes {
        let ir = emit_ir(file, memory);
        check(memory, &ir);
    }
}

fn fn_body<'a>(ir: &'a str, needle: &str) -> &'a str {
    let header_line = ir
        .lines()
        .find(|line| line.starts_with("define ") && line.contains(needle))
        .expect("missing function definition in emitted IR");
    let (_, body) = ir.split_once(header_line).expect("function header in IR");
    body.split_once("\n}")
        .expect("function closing brace in IR")
        .0
}

// ============================================================================
// #509: Module-scoped constant list/record/map hoisting to @osp.g.* globals
// ============================================================================

#[test]
fn issue_509_module_constant_tables_hoist_to_globals_with_zero_per_call_alloc() {
    let src = r#"topTable = ["00", "01", "02", "03"]
topLookup i = listGet topTable (bitAnd i 3) ?: "00"

module Tables
    modTable = ["00", "01", "02", "03"]
    export modLookup i = listGet modTable (bitAnd i 3) ?: "00"

main () =
    print "${topLookup 1} ${Tables::modLookup 1}"
    0
"#;
    with_fixture("issue_509_single", "repro.ospml", src, |root, file| {
        assert_ir_for(file, &["arc", "gc"], |memory, ir| {
            // `modLookup` -> hex-mangled `9x6d6f644c6f6f6b7570`
            let body = fn_body(ir, "9x6d6f644c6f6f6b7570");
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
        });
        run_gc_and_arc(file, "01 01\n");
        // Scalar-element table lookup also runs cleanly under static ownership.
        let int_file = root.join("ints.ospml");
        write(
            &int_file,
            "module IntTables\n    table = [10, 20, 30, 40]\n    export lookup i = listGet table (bitAnd i 3) ?: 0\n\nmain () =\n    print \"${toString (IntTables::lookup 2)}\"\n    0\n",
        );
        run_all_modes(&int_file, "30\n");
        // A short table is built when the program starts and given back when it
        // ends; one of 32 words or more is part of the program.
        for count in [1_usize, 31, 32, 33] {
            let words: Vec<String> = (0..count).map(|word| (word * 3).to_string()).collect();
            write(
                &int_file,
                &format!(
                    "table = [{}]\nlookup i = listGet table i ?: -1\nprint \"${{toString (lookup {})}} ${{toString (lookup {count})}}\"\n",
                    words.join(", "),
                    count - 1
                ),
            );
            run_all_modes(&int_file, &format!("{} -1\n", (count - 1) * 3));
        }
    });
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
        r"namespace demo
module Beta
    table = [10, 20, 30]
    export pick i = listGet table i ?: 0
",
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
        beta_body.contains("@osp.t.") && !beta_body.contains("call "),
        "#509 Beta::pick reads its integers out of the program, with no call at all:\n{beta_body}"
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
    let src = r#"module Tables
    export interp (a: string, b: string) = "${a}${b}"
    export hex8 (a: string, b: string, c: string, d: string) = "${a}${b}${c}${d}${d}${c}${b}${a}"
    export mixed (s: string, n: int) = "100% ${s} %s=${toString n} café"

main () =
    x = "AA"
    y = "${x}"
    print "${Tables::interp (x, "BB")}|${Tables::hex8 ("0", "1", "2", "3")}|${Tables::mixed (y, 42)}|${x}"
    0
"#;
    with_fixture("issue_510_interp", "repro.ospml", src, |_, file| {
        assert_ir_for(file, &["arc", "gc"], |memory, ir| {
            for (label, needle) in [
                ("interp", "6x696e74657270"),
                ("hex8", "4x68657838"),
                ("mixed", "5x6d69786564"),
            ] {
                let body = fn_body(ir, needle);
                for forbidden in ["@osp_format_size", "@osp_format_into"] {
                    assert!(
                        !body.contains(forbidden),
                        "#510 ({memory}) {label} must not call `{forbidden}`:\n{body}"
                    );
                }
            }
        });
        run_all_modes(file, "AABB|01233210|100% AA %s=42 café|AA\n");
    });
}

// ============================================================================
// #507: General self-tail recursion lowers to an explicit constant-stack loop
// ============================================================================

#[test]
fn issue_507_self_tail_recursion_with_live_locals_lowers_to_constant_stack_loop() {
    let src = r#"module Wave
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
"#;
    with_fixture("issue_507_tco", "packet.ospml", src, |_, file| {
        assert_ir_for(file, &["arc", "gc"], |memory, ir| {
            // `Wave::encode` -> hex-mangled `4x57617665_6x656e636f6465`
            let body = fn_body(ir, "4x57617665_6x656e636f6465");
            assert!(
                !body.contains("call { i64, i8, i8* }* @") && !body.contains("call i8* @__osp_"),
                "#507 ({memory}): Wave::encode must loop without recursive self-call:\n{body}"
            );
            assert!(
                body.contains("@osprey_list_append_take"),
                "#507 ({memory}): Wave::encode must move `parts` into osprey_list_append_take:\n{body}"
            );
        });
        run_all_modes(file, "2097152\n");
    });
}

#[test]
fn issue_507_self_tail_recursion_permutations_swapped_aliased_early_error_and_list_pattern() {
    let src = r#"swapLoop (a: string, b: string, n: int) = match n <= 0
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
"#;
    with_fixture("issue_507_perms", "perms.ospml", src, |_, file| {
        assert_ir_for(file, &["arc"], |_, ir| {
            for callee in ["@swapLoop(", "@aliasLoop(", "@earlyErr("] {
                let name = callee.trim_end_matches('(');
                let body = fn_body(ir, name);
                assert!(
                    !body.contains(&format!("call i8* {callee}"))
                        && !body.contains(&format!("call {{ i64, i8, i8* }}* {callee}")),
                    "#507: `{name}` must lower to a loop without self-call:\n{body}"
                );
            }
        });
        run_gc_and_arc(file, "right:left|same:same|neg:n=-5\n");
    });
}

#[test]
fn issue_507_polymorphic_self_tail_loop_with_parameter_capturing_closure() {
    let src = r#"go (xs, n, acc) = match n == 0
    true => acc
    false =>
        f = \k => satAdd (listLength xs) k
        g = \d => satAdd n d
        go (xs, satSub n 1, listAppend acc (satAdd (f n) (g 1)))

main () =
    big = toList (map (range (0, 256), \i => i))
    out = go (big, 50000, [])
    print "${listLength out}:${listGet out 0 ?: -1}:${listGet out 49999 ?: -1}"
    0
"#;
    with_fixture("issue_507_closure", "closure_loop.ospml", src, |_, file| {
        assert_ir_for(file, &["arc"], |_, ir| {
            let body = fn_body(ir, "@go$mono0(");
            assert!(
                !body.contains("call i8* @go$mono0("),
                "#507: polymorphic @go$mono0 with parameter-capturing closure must loop:\n{body}"
            );
        });
        run_gc_and_arc(file, "50000:100257:259\n");
    });
}

// ============================================================================
// #512: Inline lambda beta-reduction in generic helpers + TCO composition
// ============================================================================

#[test]
fn issue_512_carried_lambda_beta_reduces_without_closure_and_loops_via_tco() {
    let src = r#"carried (outcome, step) = match outcome
    Error why => Error(message = why)
    Success value => step value

checked value = match value == value && abs value <= 1000000.0
    false => Error(message = "bad")
    true => Success(value = value)

viaClosure (xs, i, n) = match i >= n
    true => Success(value = n)
    false => carried (checked (listGet xs i ?: 0.0), \_ => viaClosure (xs, satAdd i 1, n))

keep f = f

shadowCheck (v: int) =
    carried (Success(value = 5), \value => Success(value = satAdd v value))

count outcome = match outcome
    Success n => n
    Error _ => 0

main () =
    xs = mapList (toList (range (0, 65536)), \i => toFloat i * 0.001)
    okCount = count (viaClosure (xs, 0, 65536))
    badCount = count (viaClosure ([1.0, 2000000.0, 3.0], 0, 3))
    offset = 7
    escaped = keep (\x => satAdd x offset)
    shadowed = count (shadowCheck 100)
    forwarded = carried (checked 3.5, \x => Success(value = x + 0.5))
    failed = carried (checked 2000000.0, \x => Success(value = x))
    reason = match failed
        Error why => why
        Success _ => "unexpected"
    print "${toString okCount}|${toString badCount}|${toString (escaped 35)}|${toString shadowed}|${toString (forwarded ?: 0.0)}|${reason}"
    0
"#;
    with_fixture("issue_512_clo", "clo.ospml", src, |_, file| {
        assert_ir_for(file, &["arc", "gc"], |memory, ir| {
            let body = fn_body(ir, "@viaClosure(");
            assert!(
                !body.contains("@checked("),
                "#512 ({memory}) transient validation Result escaped:\n{body}"
            );
            assert!(
                !body.contains("__closure_fn_"),
                "#512 ({memory}): viaClosure must beta-reduce lambda with zero closure:\n{body}"
            );
            assert!(
                !body.contains("i64 2049)"),
                "#512 ({memory}): viaClosure must not allocate a closure cell:\n{body}"
            );
            assert!(
                !body.contains("call { i64, i8, i8* }* @viaClosure("),
                "#512 ({memory}): viaClosure must loop via TCO without recursive call:\n{body}"
            );
        });
        run_gc_and_arc(file, "65536|0|42|105|4.0|bad\n");
    });
}
