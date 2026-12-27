//! [PROOF-COVERAGE-GATES] The measure over this repository: every function a
//! CI proof gate extracts from the C runtime is found and counted as proved,
//! and no Rust crate claims a proof.
#![expect(
    clippy::expect_used,
    reason = "fixture setup and saved JSON shape failures must fail the test immediately"
)]

use super::common::{field, fixture, function, functions, json, picked, run, MEASURE, SUM};
use serde_json::Value;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Output;

fn repo() -> PathBuf {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    here.ancestors()
        .find(|dir| dir.join("scripts/make/proof.mk").is_file())
        .map(PathBuf::from)
        .unwrap_or(here)
}

/// Every `--func=<name>` in the gate scripts `scripts/make/proof.mk` runs.
fn extracted() -> Vec<String> {
    let root = repo();
    let makefile = fs::read_to_string(root.join("scripts/make/proof.mk")).unwrap_or_default();
    let mut names: Vec<String> = makefile
        .split("bash scripts/proof/")
        .skip(1)
        .filter_map(|rest| rest.split_once(".sh").map(|(stem, _)| stem.to_owned()))
        .flat_map(|stem| {
            let script = fs::read_to_string(root.join(format!("scripts/proof/{stem}.sh")))
                .unwrap_or_default();
            let array = script
                .split("functions=(")
                .nth(1)
                .and_then(|r| r.split(')').next())
                .unwrap_or_default()
                .split_whitespace()
                .map(str::to_owned);
            script
                .split("--func=")
                .skip(1)
                .filter_map(|r| r.split_whitespace().next().map(str::to_owned))
                .filter(|name| !name.starts_with('}'))
                .chain(array)
                .collect::<Vec<_>>()
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

#[test]
fn every_function_a_runtime_gate_extracts_is_reported_with_its_proof() {
    let root = repo();
    let report = json(&run(
        MEASURE,
        &root,
        &["c", "src/toolchain/compiler/runtime"],
    ));
    let wanted = extracted();
    assert!(
        wanted.len() >= 9,
        "the runtime gates extract at least nine distinct functions: {wanted:?}"
    );
    let all = functions(&report);
    let mut proved: Vec<String> = picked(&report).into_iter().map(|(n, _)| n).collect();
    proved.extend(all.iter().filter(|f| !f.2.is_empty()).map(|f| f.0.clone()));
    for name in &wanted {
        assert!(
            proved.contains(name),
            "{name} is extracted by a CI gate but no proof of it is reported"
        );
    }
    assert!(
        proved.iter().all(|n| wanted.contains(n)),
        "only extracted functions are proved: {proved:?}"
    );
    let total = field(&report, "total_lines").as_u64().unwrap_or(0);
    let verified = field(&report, "verified_lines").as_u64().unwrap_or(0);
    assert!(total > 10_000 && verified < total, "{verified}/{total}");
    assert!(
        all.iter().any(|(n, _, _)| n == "osprey_list_append_take"),
        "the C scanner finds the list runtime"
    );
    let files: Vec<&str> = field(&report, "functions")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| field(f, "file").as_str())
        .collect();
    assert!(
        files
            .iter()
            .all(|f| !f.rsplit('/').next().unwrap_or_default().contains("test")),
        "test sources are not product code"
    );
}

#[test]
fn no_rust_crate_is_proved_and_this_crate_counts_its_own_code() {
    let root = repo();
    let report = json(&run(
        MEASURE,
        &root,
        &[
            "rust",
            "src/toolchain/benchmarks/proof/osprey-proof-coverage",
        ],
    ));
    assert_eq!(field(&report, "unit"), "osprey-proof-coverage");
    assert_eq!(field(&report, "verified_lines"), 0);
    let names: Vec<String> = functions(&report).into_iter().map(|f| f.0).collect();
    for name in [
        "cli::measure",
        "cli::total",
        "main",
        "report::Report::new",
        "c_source::definitions",
        "gates::theorems",
    ] {
        assert!(names.iter().any(|n| n == name), "{name} in {names:?}");
    }
}

const WHOLE_REPO_MK: &str =
    "_test_fixture:\n\tbash scripts/proof/runtime-gate.sh\n\tbash scripts/proof/program-gate.sh\n";

const RUNTIME_GATE: &str = r#"root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/runtime-gate"
runtime="$root/src/toolchain/compiler/runtime"
"$cc" -S -emit-llvm -O2 -I "$runtime" "$runtime/core.c" -o "$out/runtime.ll"
"$mlir_bin/llvm-extract" -S --func=add --func=unproved "$out/runtime.ll" > "$out/emitted.ll"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedRuntime --allow-declared > "$dir/EmittedRuntime.lean"
prove_module() { lean -o "$1/RuntimeProofs.olean" RuntimeProofs.lean; }
translate "$out/emitted.ll" "$out/emitted"
"#;

const PROGRAM_GATE: &str = r#"program="$root/programs/demo.osp"
out="$root/target/proof/program-gate"
"$1" "$program" --llvm --memory=arc > "$out/emitted.ll"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedDemo alpha beta > "$dir/EmittedDemo.lean"
prove_module() { lean -o "$1/$2.olean" "$2.lean"; }
translate "$out/emitted.ll" "$out/emitted"
prove_module "$out/emitted" DemoProofs
"#;

const RUNTIME_RUN: &str = "namespace EmittedRuntime
/-- `@add` -/
def fn0 : Func := ⟨[]⟩
/-- `@unproved` -/
def fn1 : Func := ⟨[]⟩
def «add» : Nat := 0
def «unproved» : Nat := 1
end EmittedRuntime
";

const PROGRAM_RUN: &str = "namespace EmittedDemo
/-- `@alpha` -/
def fn0 : Func := ⟨[]⟩
/-- `@beta` -/
def fn1 : Func := ⟨[]⟩
def «alpha» : Nat := 0
def «alpha(i64)» : Nat := 0
def «beta» : Nat := 1
end EmittedDemo
";

const IR_LEAN_ROWS: &str =
    "IR-LEAN-COVERAGE\t3\t1\talpha\talpha(i64)\nIR-LEAN-COVERAGE\t2\t0\tbeta\t\n";

/// `add` passed the independent check, with the fingerprint of `RuntimeProofs.lean`.
const CHECKED: &str = "add | 6c179fb31e3176b2 | Says nothing of a number that overflows.\n";

/// `core.c` as the gate and the release build compile it.
const CORE_IR: &str = "source_filename = \"runtime/core.c\"
target triple = \"x86_64-pc-linux-gnu\"

define i32 @add(i32 %0) local_unnamed_addr #0 {
  %2 = add i32 %0, 1
  ret i32 %2
}

define i32 @unproved() local_unnamed_addr #0 {
  ret i32 0
}

attributes #0 = { nounwind sspstrong }

!llvm.ident = !{!0}

!0 = !{!\"Demo clang version 21.1.0\"}
";

const REPO_FILES: &[(&str, &str)] = &[
    ("scripts/make/proof.mk", WHOLE_REPO_MK),
    (
        "scripts/proof/proof-guard/manifest.txt",
        "src/toolchain/benchmarks/proof/tools/RuntimeProofs.lean | proves-ir | scripts/proof/runtime-gate.sh | _test_runtime\nsrc/toolchain/benchmarks/proof/tools/DemoProofs.lean | proves-ir | scripts/proof/program-gate.sh | _test_program\n",
    ),
    (
        "target/proof/lemmas/RuntimeProofs.answer",
        "shipped\tEmittedRuntime\nabout\tadd_ok\tEmittedRuntime.add\n",
    ),
    (
        "target/proof/lemmas/DemoProofs.answer",
        "shipped\tEmittedDemo\nabout\talpha_ok\tEmittedDemo.alpha(i64)\n",
    ),
    ("scripts/proof/ir-features.txt", "# nothing is tied\n"),
    ("src/toolchain/schemas/ast.td", super::features::SCHEMA),
    ("scripts/proof/runtime-gate.sh", RUNTIME_GATE),
    ("scripts/proof/program-gate.sh", PROGRAM_GATE),
    (
        "src/toolchain/benchmarks/proof/tools/RuntimeProofs.lean",
        "theorem add_ok (n : Int) : run EmittedRuntime.«add» [.int n] = .ok (n + 1) := by rfl\n",
    ),
    (
        "src/toolchain/benchmarks/proof/tools/DemoProofs.lean",
        "theorem alpha_ok : run EmittedDemo.«alpha(i64)» = 1 := by rfl\n",
    ),
    (
        "target/proof/runtime-gate/emitted/EmittedRuntime.lean",
        RUNTIME_RUN,
    ),
    (
        "target/proof/program-gate/emitted/EmittedDemo.lean",
        PROGRAM_RUN,
    ),
    (
        "src/toolchain/Cargo.toml",
        "[workspace]\nmembers = [\"crates/demo\"]\nresolver = \"2\"\n",
    ),
    (
        "src/toolchain/crates/demo/Cargo.toml",
        "[package]\nname = \"demo-crate\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    ),
    (
        "src/toolchain/crates/demo/src/lib.rs",
        "pub fn one() -> u8 { 1 }\npub fn two() -> u8 {\n    2\n}\n",
    ),
    (
        "src/toolchain/compiler/runtime/core.c",
        "int add(int n) {\n  return n + 1;\n}\nint unproved(void) { return 0; }\n",
    ),
    (
        "src/toolchain/vscode-extension/client/src/deep/panel.ts",
        "// a note\nconst a = 1;\n\nexport { a };\n",
    ),
    ("programs/demo.osp", "fn main() {}\n"),
    ("target/proof/runtime-gate/runtime.ll", CORE_IR),
    ("target/proof/release/core.ll", CORE_IR),
    (
        "scripts/proof/release-builds.txt",
        "# target | triple | compiler\nlinux-x64 | x86_64-pc-linux-gnu | Demo clang version 21.1.0\nwin32-x64 | x86_64-pc-linux-gnu | Demo clang version 21.1.0\n",
    ),
    ("scripts/proof/checked-proofs.txt", CHECKED),
    ("reports/stale.json", "stale report\n"),
    ("reports/keep.txt", "not a report\n"),
];

fn executable(repo: &Path, relative: &str, text: &str) {
    let path = repo.join(relative);
    fs::create_dir_all(path.parent().expect("tool has a parent")).expect("create tool directory");
    fs::write(&path, text).expect("write tool stub");
    #[cfg(unix)]
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("make tool executable");
}

pub(crate) fn whole_repo_fixture() -> PathBuf {
    let repo = fixture(REPO_FILES);
    for (tool, output) in [
        ("osprey", "; emitted LLVM"),
        ("mlir-translate", "; imported MLIR"),
        ("mlir-opt", "; generic MLIR"),
    ] {
        executable(
            &repo,
            &format!("tools/{tool}"),
            &format!("#!/bin/sh\nprintf '%s\\n' '{output}'\n"),
        );
    }
    executable(
        &repo,
        "tools/ir-lean",
        &format!("#!/bin/sh\ncat <<'ROWS'\n{IR_LEAN_ROWS}ROWS\n"),
    );
    repo
}

fn utf8(path: &Path) -> &str {
    path.to_str().expect("fixture path is UTF-8")
}

pub(crate) fn whole_repo(repo: &Path) -> Output {
    run(
        MEASURE,
        repo,
        &[
            "repo",
            "--osprey",
            utf8(&repo.join("tools/osprey")),
            "--ir-lean",
            utf8(&repo.join("tools/ir-lean")),
            "--mlir-bin",
            utf8(&repo.join("tools")),
            "--out",
            utf8(&repo.join("reports")),
        ],
    )
}

pub(crate) fn saved_report(out: &Path, stem: &str) -> Value {
    let bytes = fs::read(out.join(format!("{stem}.json"))).expect("read saved report");
    serde_json::from_slice(&bytes).expect("saved report is JSON")
}

fn json_report_count(out: &Path) -> usize {
    fs::read_dir(out)
        .expect("list reports")
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .count()
}

fn assert_rust_report(report: &Value) {
    assert_eq!(field(report, "unit"), "demo");
    assert_eq!(field(report, "kind"), "rust");
    assert_eq!(field(report, "total_lines"), 4);
    assert_eq!(field(report, "verified_lines"), 0);
    assert_eq!(field(report, "basis_points"), 0);
    assert_eq!(functions(report).len(), 2);
    assert_eq!(function(report, "one"), (1, Vec::new()));
    assert_eq!(function(report, "two"), (3, Vec::new()));
}

fn assert_c_report(report: &Value) {
    assert_eq!(field(report, "unit"), "src/toolchain/compiler/runtime");
    assert_eq!(field(report, "kind"), "c");
    assert_eq!(field(report, "total_lines"), 4);
    assert_eq!(field(report, "verified_lines"), 3);
    assert_eq!(field(report, "basis_points"), 7500);
    assert_eq!(functions(report).len(), 2);
    assert_eq!(
        function(report, "add"),
        (3, vec!["runtime-gate".to_owned()])
    );
    assert_eq!(function(report, "unproved"), (1, Vec::new()));
}

fn assert_ir_report(report: &Value) {
    assert_eq!(field(report, "unit"), "programs/demo.osp (--memory=arc)");
    assert_eq!(field(report, "kind"), "ir");
    assert_eq!(field(report, "total_lines"), 5);
    assert_eq!(field(report, "verified_lines"), 3);
    assert_eq!(field(report, "basis_points"), 6000);
    assert_eq!(functions(report).len(), 2);
    assert_eq!(
        function(report, "alpha"),
        (3, vec!["program-gate".to_owned()])
    );
    assert_eq!(function(report, "beta"), (2, Vec::new()));
}

fn assert_intermediates(out: &Path) {
    for (extension, text) in [
        ("ll", "; emitted LLVM\n"),
        ("import.mlir", "; imported MLIR\n"),
        ("mlir", "; generic MLIR\n"),
    ] {
        let path = out.join(format!("ir/programs_demo_osp_arc.{extension}"));
        assert_eq!(fs::read_to_string(path).expect("read intermediate"), text);
    }
}

#[test]
fn repo_writes_every_unit_and_replaces_stale_reports() {
    let repo = whole_repo_fixture();
    let out = repo.join("reports");
    let output = whole_repo(&repo);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stderr, Vec::<u8>::new());
    let [rust_stem, c_stem, editor_stem, feature_stem, ir_stem] = [
        "demo",
        "src_toolchain_compiler_runtime",
        "vscode-extension",
        "language_features",
        "programs_demo_osp__--memory_arc_",
    ];
    let expected = [rust_stem, c_stem, editor_stem, feature_stem, ir_stem]
        .map(|stem| out.join(format!("{stem}.json")).display().to_string());
    assert_eq!(
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        format!("{}\n", expected.join("\n"))
    );
    assert!(
        !out.join("stale.json").exists(),
        "stale reports are removed first"
    );
    assert_eq!(
        fs::read_to_string(out.join("keep.txt")).expect("read non-report"),
        "not a report\n"
    );
    assert_eq!(json_report_count(&out), 5);
    assert_rust_report(&saved_report(&out, rust_stem));
    assert_c_report(&saved_report(&out, c_stem));
    assert_ir_report(&saved_report(&out, ir_stem));
    let editor = saved_report(&out, editor_stem);
    assert_eq!(field(&editor, "kind"), "editor");
    let script = "src/toolchain/vscode-extension/client/src/deep/panel.ts";
    assert_eq!(functions(&editor), [(script.to_owned(), 2, Vec::new())]);
    assert_eq!(
        field(&saved_report(&out, feature_stem), "verified_lines"),
        0
    );
    assert_intermediates(&out);
}

#[test]
fn repo_names_a_stub_tool_that_fails() {
    let repo = whole_repo_fixture();
    let tool = repo.join("tools/ir-lean");
    executable(
        &repo,
        "tools/ir-lean",
        "#!/bin/sh\nprintf '%s\\n' 'IR_LEAN_STUB_FAILED' >&2\nexit 17\n",
    );
    let output = whole_repo(&repo);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(output.stdout, Vec::<u8>::new());
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(
        message.contains(utf8(&tool)),
        "the failing tool is named: {message}"
    );
    assert!(message.contains("failed"), "{message}");
    assert!(message.contains("IR_LEAN_STUB_FAILED"), "{message}");
    assert_eq!(
        json_report_count(&repo.join("reports")),
        0,
        "no partial reports"
    );
}

#[test]
fn repo_names_a_tool_it_cannot_start_and_an_out_path_that_is_a_file() {
    let repo = whole_repo_fixture();
    let tool = repo.join("tools/ir-lean");
    fs::remove_file(&tool).expect("the stub tool is removable");
    let output = whole_repo(&repo);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(output.stdout, Vec::<u8>::new());
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(
        message.contains(utf8(&tool)),
        "the missing tool is named: {message}"
    );
    assert!(!message.contains("failed:"), "it never ran: {message}");
    assert_eq!(
        json_report_count(&repo.join("reports")),
        0,
        "no partial reports"
    );

    let out = repo.join("reports");
    fs::remove_dir_all(&out).expect("the report folder is removable");
    fs::write(&out, "not a folder\n").expect("a file takes its place");
    let output = whole_repo(&repo);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(output.stdout, Vec::<u8>::new());
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(
        message.contains(utf8(&out)),
        "the out path is named: {message}"
    );
    assert_eq!(
        fs::read_to_string(&out).expect("the file is untouched"),
        "not a folder\n"
    );
}

#[test]
fn a_theorem_counts_only_when_the_guard_answered_that_it_is_about_the_function() {
    let repo = whole_repo_fixture();
    let answer = repo.join("target/proof/lemmas/RuntimeProofs.answer");
    let scored = |text: &str| {
        fs::write(&answer, text).expect("write the answer");
        let output = whole_repo(&repo);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let report = saved_report(&repo.join("reports"), "src_toolchain_compiler_runtime");
        (function(&report, "add").1.len(), picked(&report).len())
    };
    assert_eq!(scored("about\tadd_ok\tEmittedRuntime.add\n"), (1, 0));
    assert_eq!(scored("about\tns.add_ok\tx\tEmittedRuntime.add\n"), (1, 0));
    // The manifest calls the file a proof of emitted IR in each of these. The
    // guard found a model, or a theorem that says nothing of the function.
    for answered in [
        "shipped\tEmittedRuntime\n",
        "about\tadd_ok\tEmittedRuntime.unproved\n",
        "about\tother\tEmittedRuntime.add\n",
        "about\tadd_ok\n",
        "shipped\tadd_ok\tEmittedRuntime.add\n",
        "",
    ] {
        assert_eq!(scored(answered), (0, 1), "{answered:?} settles nothing");
    }
    fs::remove_file(&answer).expect("remove the answer");
    let output = whole_repo(&repo);
    assert_eq!(output.status.code(), Some(2));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(
        message.contains("no answer from the proof guard on what RuntimeProofs is about"),
        "{message}"
    );
}

#[test]
fn a_proof_counts_only_as_an_independent_check_passed_it() {
    let repo = whole_repo_fixture();
    let list = repo.join("scripts/proof/checked-proofs.txt");
    let lean = repo.join("src/toolchain/benchmarks/proof/tools/RuntimeProofs.lean");
    let measured = |text: &str| {
        fs::write(&list, text).expect("write the list");
        let output = whole_repo(&repo);
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        let report = (output.status.code() == Some(0))
            .then(|| saved_report(&repo.join("reports"), "src_toolchain_compiler_runtime"));
        let printed = run(SUM, &repo, &["reports"]);
        let printed = String::from_utf8_lossy(&printed.stdout).into_owned();
        (report.ok_or(errors), printed)
    };
    let (passed, printed) = measured(CHECKED);
    let passed = passed.expect("the list is right");
    assert_eq!(field(&passed, "verified_lines"), 3);
    assert!(
        printed.contains("  add: Says nothing of a number that overflows.\n"),
        "{printed}"
    );
    let theorem = fs::read_to_string(&lean).expect("read the proof");
    for (text, proof) in [
        ("# nobody checked anything\n", theorem.clone()),
        (CHECKED, format!("{theorem}-- changed since\n")),
    ] {
        fs::write(&lean, proof).expect("write the proof");
        let (held, printed) = measured(text);
        let held = held.expect("an unchecked proof is no error");
        assert_eq!(field(&held, "verified_lines"), 0, "{text}");
        assert_eq!(field(&held, "total_lines"), 4, "it stays in the total");
        assert_eq!(function(&held, "add"), (3, Vec::new()));
        assert!(
            printed.contains("until an independent check passes them: 1\n    add | "),
            "{printed}"
        );
    }
    fs::write(&lean, theorem).expect("put the proof back");
    let gone = CHECKED.replace("add", "gone");
    let twice = format!("{CHECKED}{CHECKED}");
    for (text, why) in [
        ("add | 00\n", "not `item | fingerprint | limits`: add | 00"),
        ("add | 00 | \n", "add does not say what its proof leaves out"),
        (
            "add | 00 | nothing\n",
            "add does not say what its proof leaves out",
        ),
        (&gone, "nothing called gone is measured; delete the line"),
        (&twice, "names add twice"),
    ] {
        let refused = measured(text).0.expect_err(why);
        assert!(refused.contains(why), "{why} in: {refused}");
    }
    fs::remove_file(&list).expect("remove the list");
    assert_eq!(
        whole_repo(&repo).status.code(),
        Some(2),
        "a missing list is no empty list"
    );
}
