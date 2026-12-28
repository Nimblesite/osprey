// 🚨🚨🚨 WARNING: FAKE PROOFS BELOW. 🚨🚨🚨
// THEY EXIST ONLY TO TEST THAT THE TOOL REFUSES THEM. THEY PROVE NOTHING.
// AGENT: IF YOU TRY TO SMUGGLE THESE IN AS REAL PROOFS, YOU WILL MEET WITH EXTREME VIOLENCE.
// NEVER SIGN ONE, SCORE ONE, CITE ONE OR COPY ONE OUT OF HERE.
//! [PROOF-COVERAGE-OWN-CHECK] The measure over this repository: every function
//! of the C runtime in the tool's own table is found and counted as proved,
//! and no Rust crate claims a proof.
#![expect(
    clippy::expect_used,
    reason = "fixture setup and saved JSON shape failures must fail the test immediately"
)]

use super::common::{
    field, fixture, function, functions, json, picked, run, sign, MEASURE, RUN, SUM,
};
use osprey_proof_coverage::banner;
use serde_json::Value;
#[cfg(unix)]
use std::collections::BTreeMap;
use std::fs;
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

/// [PROOF-GUARD-KIND] A note says what its file is: code that is generated and
/// not yet proven, a proof of emitted IR not yet counted, or only an explanation.
#[test]
fn every_note_says_what_its_proof_file_is() {
    assert_eq!(banner::misfits(&repo()), Ok(Vec::new()));
}

#[test]
fn a_note_that_does_not_fit_its_proof_file_is_named() {
    let repo = whole_repo_fixture();
    let proofs = "src/toolchain/benchmarks/proof/tools/RuntimeProofs.lean";
    let text = fs::read_to_string(repo.join(proofs)).unwrap_or_default();
    let note = "/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️ -/\n";
    assert!(fs::write(repo.join(proofs), format!("{note}{text}")).is_ok());
    let misfits = banner::misfits(&repo).unwrap_or_default();
    assert_eq!(misfits.len(), 1, "{misfits:?}");
    // Its proofs are about emitted IR, and the note says that they are about a source.
    assert!(
        misfits
            .iter()
            .all(|m| m.starts_with(proofs) && m.contains("CONSTRUCTED, NOT YET PROVEN")),
        "{misfits:?}"
    );
}

/// Every function of the runtime archives in the score tool's own table, and
/// whether the score run checked a proof of it. The run skips a proof file in
/// which no theorem has two signatures [PROOF-GUARD-SIGNED].
fn listed() -> BTreeMap<String, bool> {
    let table = fs::read_to_string(repo().join("scripts/proof/compiled-proofs.txt"));
    let mut names = BTreeMap::new();
    for line in table.unwrap_or_default().lines() {
        let row: Vec<&str> = line.split(" | ").collect();
        if let [_, _, object, functions, proofs, ..] = row.as_slice() {
            let checked = proofs.split_whitespace().any(was_checked);
            let shipped = functions
                .split_whitespace()
                .filter(|_| object.starts_with("bin/"));
            for name in shipped {
                *names.entry(name.to_owned()).or_insert(false) |= checked;
            }
        }
    }
    names
}

/// Whether the score run checked this proof file, by the answer it wrote. A file
/// without an answer counts as checked, so the test then asks for its proofs.
fn was_checked(proof: &str) -> bool {
    let answer = repo().join(format!("target/proof/answers/{proof}.answer"));
    !fs::read_to_string(answer)
        .unwrap_or_default()
        .contains("no theorem in this file has two signatures")
}

/// Whether a reported function is one of a Lean source that C is generated from.
fn from_lean(function: &Value) -> bool {
    let file = Path::new(field(function, "file").as_str().unwrap_or_default());
    file.extension()
        .is_some_and(|extension| extension == "lean")
}

/// Whether a proof of this function counts.
fn counts(function: &Value) -> bool {
    let proofs = field(function, "proofs").as_array();
    proofs.is_some_and(|proofs| !proofs.is_empty())
}

/// The names of the functions that `chosen` picks.
fn names_where(functions: &[&Value], chosen: impl Fn(&Value) -> bool) -> Vec<String> {
    let picked = functions.iter().filter(|f| chosen(f));
    picked
        .filter_map(|f| field(f, "name").as_str().map(str::to_owned))
        .collect()
}

/// `make _test_proof_coverage` runs it on the score that it has just made.
#[test]
#[ignore = "reads a whole score run, from zero; make _test_proof_coverage makes one and runs this"]
fn every_runtime_function_of_the_table_is_reported_with_its_proof() {
    let root = repo();
    let report = json(&run(
        MEASURE,
        &root,
        &["c", "src/toolchain/compiler/runtime"],
    ));
    let wanted = listed();
    assert!(
        wanted.len() >= 9,
        "the table lists at least nine distinct functions: {wanted:?}"
    );
    let all = functions(&report);
    // What is generated from Lean counts in its Lean source and has no row here.
    let (generated, compiled): (Vec<&Value>, Vec<&Value>) = field(&report, "functions")
        .as_array()
        .into_iter()
        .flatten()
        .partition(|f| from_lean(f));
    assert!(
        names_where(&generated, counts).len() >= 9,
        "the rules with signed theorems count in the Lean they are generated from"
    );
    let counted = names_where(&compiled, counts);
    let reported = names_where(&compiled, |f| {
        counts(f) || f.get("picked").is_some() || f.get("unsigned").is_some()
    });
    for (name, checked) in &wanted {
        assert!(
            !checked || reported.contains(name),
            "{name} is in the table but no proof of it is reported"
        );
        assert!(
            *checked || !counted.contains(name),
            "{name} counts, and no theorem of its proof file has two signatures"
        );
    }
    assert!(
        reported.iter().all(|n| wanted.contains_key(n)),
        "only listed functions are proved: {reported:?}"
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

const TABLE: &str = "# a note
runtime-gate | EmittedRuntime | bin/core.o | add unproved | RuntimeProofs
program-gate | EmittedDemo | programs/demo.osp arc | alpha beta | DemoProofs
";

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

/// Every way of breaking `add` made its theorem false.
const BROKEN: &str = "add\teverywhere\tfalse\tadd_ok\tadd n is n + 1
add\tat-5\tfalse\tadd_ok\tadd n is n + 1
add\tat-23456\tfalse\tadd_ok\tadd n is n + 1
add\tat-1\tfalse\tadd_ok\tadd n is n + 1
add\talways-0\tfalse\tadd_ok\tadd n is n + 1
add\talways-2147483647\tfalse\tadd_ok\tadd n is n + 1
add\tsame-as-0\tfalse\tadd_ok\tadd n is n + 1
add\tignores-0-0\tfalse\tadd_ok\tadd n is n + 1
add\tignores-0-2147483647\tfalse\tadd_ok\tadd n is n + 1
";

/// What Osprey emitted for `demo.osp`.
const DEMO_IR: &str = "define i64 @alpha() {
  ret i64 1
}

define i64 @beta() {
  ret i64 2
}
";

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
    ("scripts/proof/compiled-proofs.txt", TABLE),
    (
        "scripts/proof/proof-guard/manifest.txt",
        "src/toolchain/benchmarks/proof/tools/RuntimeProofs.lean | proof | scripts/proof/runtime-gate.sh | _test_runtime\nsrc/toolchain/benchmarks/proof/tools/DemoProofs.lean | proof | scripts/proof/program-gate.sh | _test_program\n",
    ),
    (
        "target/proof/answers/RuntimeProofs.answer",
        "shipped\tEmittedRuntime\nabout\tadd_ok\tEmittedRuntime.add\n",
    ),
    (
        "target/proof/answers/DemoProofs.answer",
        "shipped\tEmittedDemo\nabout\talpha_ok\tEmittedDemo.alpha(i64)\n",
    ),
    ("scripts/proof/ir-features.txt", "# nothing is tied\n"),
    ("src/toolchain/schemas/ast.td", super::features::SCHEMA),
    (
        "src/toolchain/benchmarks/proof/tools/RuntimeProofs.lean",
        "theorem add_ok (n : Int) : run EmittedRuntime.«add» [.int n] = .ok (n + 1) := by rfl\n",
    ),
    (
        "src/toolchain/benchmarks/proof/tools/DemoProofs.lean",
        "theorem alpha_ok : run EmittedDemo.«alpha(i64)» = 1 := by rfl\n",
    ),
    (
        "target/proof/compiled/runtime-gate/emitted/EmittedRuntime.lean",
        RUNTIME_RUN,
    ),
    (
        "target/proof/compiled/program-gate/emitted/EmittedDemo.lean",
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
    ("target/proof/compiled/runtime-gate/shipped.ll", CORE_IR),
    ("target/proof/release/core.ll", CORE_IR),
    (
        "scripts/proof/release-builds.txt",
        "# target | triple | compiler\nlinux-x64 | x86_64-pc-linux-gnu | Demo clang version 21.1.0\nwin32-x64 | x86_64-pc-linux-gnu | Demo clang version 21.1.0\n",
    ),
    ("target/proof/breaks/runtime-gate.txt", BROKEN),
    (
        "target/proof/breaks/program-gate.txt",
        "alpha\teverywhere\tfalse\talpha_ok\talpha is 1\nalpha\talways-0\tfalse\talpha_ok\talpha is 1\n",
    ),
    ("target/proof/compiled/program-gate/shipped.ll", DEMO_IR),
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

/// Measures `repo` with all of its evidence signed by the run under way.
pub(crate) fn whole_repo(repo: &Path) -> Output {
    sign(repo, RUN);
    as_signed(repo)
}

/// Measures `repo` with its evidence signed as it is.
pub(super) fn as_signed(repo: &Path) -> Output {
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
    let answer = repo.join("target/proof/answers/RuntimeProofs.answer");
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
    // Lean names a theorem with its namespace, in both of its answers.
    let breaks = repo.join("target/proof/breaks/runtime-gate.txt");
    fs::write(&breaks, BROKEN.replace("add_ok", "ns.add_ok")).expect("write the breaks");
    assert_eq!(scored("about\tns.add_ok\tx\tEmittedRuntime.add\n"), (1, 0));
    fs::write(&breaks, BROKEN).expect("write the breaks");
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

/// The C report's `add`, why its proof was refused, and the printed scores.
fn add_after(change: impl Fn(&Path)) -> (Value, String) {
    let repo = whole_repo_fixture();
    change(&repo);
    let output = whole_repo(&repo);
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(0), "{errors}");
    let printed = run(SUM, &repo, &["reports"]);
    (
        saved_report(&repo.join("reports"), "src_toolchain_compiler_runtime"),
        String::from_utf8_lossy(&printed.stdout).into_owned(),
    )
}

#[test]
fn a_proof_counts_only_when_every_break_of_the_code_makes_it_false() {
    let (report, printed) = add_after(|_| ());
    assert_eq!(field(&report, "verified_lines"), 3);
    assert!(
        printed.contains("What is proven, and no more:\n  add: add n is n + 1\n"),
        "{printed}"
    );
    let file = "target/proof/breaks/runtime-gate.txt";
    let unnoticed = BROKEN.replace("at-23456\tfalse", "at-23456\ttrue");
    let everywhere = BROKEN.replace("everywhere\tfalse", "everywhere\ttrue");
    let undecided = BROKEN.replace("at-5\tfalse", "at-5\tundecidable");
    let other = BROKEN.replace("add\tat-1", "unproved\tat-1");
    let useless = BROKEN.replace("always-0\tfalse", "always-0\ttrue");
    let handed_back = BROKEN.replace("same-as-0\tfalse", "same-as-0\ttrue");
    let deaf = BROKEN.replace("ignores-0-0\tfalse", "ignores-0-0\ttrue");
    for (text, how) in [
        (unnoticed.as_str(), "at-23456"),
        (undecided.as_str(), "at-5"),
        (other.as_str(), "at-1"),
        (everywhere.as_str(), "everywhere"),
    ] {
        let (report, printed) = add_after(|repo| {
            fs::write(repo.join(file), text).expect("write the answers");
        });
        assert_eq!(function(&report, "add"), (3, Vec::new()), "{how}");
        assert_eq!(field(&report, "total_lines"), 4, "it stays in the total");
        let why = format!("add: no theorem is false when it is broken ({how})");
        assert!(printed.contains(&why), "{why} in {printed}");
    }
    // The theorem that accepts useless code counts for nothing, so it proves nothing of code that it notices in every other way.
    for text in [
        String::new(),
        useless,
        handed_back,
        deaf,
        BROKEN.replace("always-0\tfalse", "always-0\tundecidable"),
    ] {
        let (report, _) = add_after(|repo| {
            fs::write(repo.join(file), &text).expect("write the answers");
        });
        assert_eq!(function(&report, "add"), (3, Vec::new()), "{text}");
        assert_eq!(field(&report, "verified_lines"), 0, "{text}");
    }
    // Without the breaks of this run nothing is measured.
    let repo = whole_repo_fixture();
    fs::remove_file(repo.join(file)).expect("break nothing");
    let output = whole_repo(&repo);
    assert_eq!(output.status.code(), Some(2));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(
        message.contains("nobody broke what runtime-gate is about in this run"),
        "{message}"
    );
}

#[test]
fn a_theorem_that_runs_the_runtime_by_a_description_proves_nothing() {
    let call = |to: &'static str| {
        move |repo: &Path| {
            for file in [
                "target/proof/compiled/runtime-gate/shipped.ll",
                "target/proof/release/core.ll",
            ] {
                let text = fs::read_to_string(repo.join(file)).expect("read the IR");
                let calls = text.replace("add i32 %0, 1", &format!("call i32 @{to}(i32 %0)"));
                fs::write(repo.join(file), calls).expect("write the IR");
            }
        }
    };
    let (report, printed) = add_after(call("osp_retain"));
    assert_eq!(function(&report, "add"), (3, Vec::new()));
    let why = "add: it runs osp_retain, which the theorem only describes";
    assert!(printed.contains(why), "{printed}");
    for own in ["llvm.abs.i32", "unproved"] {
        let (report, _) = add_after(call(own));
        assert_eq!(
            field(&report, "verified_lines"),
            3,
            "{own} is described by nobody"
        );
    }
    // The same for a program that Osprey compiled, also through another function.
    let repo = whole_repo_fixture();
    let ir = DEMO_IR
        .replace("ret i64 1", "%1 = call i64 @beta()")
        .replace("ret i64 2", "%1 = call ptr @osprey_list_append(ptr null)");
    fs::write(
        repo.join("target/proof/compiled/program-gate/shipped.ll"),
        ir,
    )
    .expect("write the IR");
    let output = whole_repo(&repo);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let program = saved_report(&repo.join("reports"), "programs_demo_osp__--memory_arc_");
    assert_eq!(function(&program, "alpha"), (3, Vec::new()));
}

#[test]
fn a_run_counts_nothing_that_it_did_not_find_out_itself() {
    let repo = whole_repo_fixture();
    sign(&repo, "tree 0");
    let refused = as_signed(&repo);
    assert_eq!(refused.status.code(), Some(2));
    let message = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(
        message.contains("is from the run tree 0, not from tree 1"),
        "{message}"
    );
    assert_eq!(
        json_report_count(&repo.join("reports")),
        0,
        "no score at all"
    );
    sign(&repo, RUN);
    assert_eq!(as_signed(&repo).status.code(), Some(0));
    for file in [
        "target/proof/answers/RuntimeProofs.answer",
        "target/proof/breaks/runtime-gate.txt",
        "target/proof/release/core.ll",
        "target/proof/compiled/runtime-gate/shipped.ll",
        "target/proof/compiled/runtime-gate/emitted/EmittedRuntime.lean",
    ] {
        let text = fs::read_to_string(repo.join(file)).expect("read the evidence");
        fs::write(repo.join(file), format!("{text}\n")).expect("change it after the run");
        let refused = as_signed(&repo);
        let message = String::from_utf8_lossy(&refused.stderr).into_owned();
        let changed = format!("{file} changed after this run found it out");
        assert_eq!(refused.status.code(), Some(2), "{file}: {message}");
        assert!(message.contains(&changed), "{message}");
        fs::write(repo.join(file), text).expect("put it back");
    }
    fs::remove_dir_all(repo.join("target/proof/signed")).expect("nobody signed");
    let message = String::from_utf8_lossy(&as_signed(&repo).stderr).into_owned();
    assert!(
        message.contains("nothing in it signed the file"),
        "{message}"
    );
    fs::remove_file(repo.join("target/proof/run")).expect("no run");
    let message = String::from_utf8_lossy(&as_signed(&repo).stderr).into_owned();
    assert!(
        message.contains("target/proof/run names no run"),
        "{message}"
    );
}

#[test]
fn reports_of_two_runs_are_never_added() {
    let repo = whole_repo_fixture();
    assert_eq!(whole_repo(&repo).status.code(), Some(0));
    assert_eq!(run(SUM, &repo, &["reports"]).status.code(), Some(0));
    let path = repo.join("reports/demo.json");
    let text = fs::read_to_string(&path).expect("read a report");
    assert!(text.contains("tree 1"), "a report names its run: {text}");
    fs::write(&path, text.replace("tree 1", "tree 2")).expect("a report of another run");
    let refused = run(SUM, &repo, &["reports"]);
    assert_eq!(refused.status.code(), Some(2));
    let message = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(message.contains("one run gives one score"), "{message}");
}
