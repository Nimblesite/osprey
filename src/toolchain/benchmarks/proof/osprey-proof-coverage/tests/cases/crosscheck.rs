//! [PROOF-COVERAGE-CROSSCHECK] The measure must agree, function for function,
//! with what each proof gate's own run translated and its theorems name.

use super::common::{json, run, sign, MEASURE, RUN};
use super::measure::{c_repo, DEMO_ROWS};
use std::path::Path;

/// What `rt-gate`'s run translated: four extracted functions, all with bodies.
const CORE_RUN: &str = "import LlvmSubset
namespace EmittedCore
/-- `@add_one` -/
def fn0 : Func := ⟨[]⟩
/-- `@via_helper` -/
def fn1 : Func := ⟨[]⟩
/-- `@in_header` -/
def fn2 : Func := ⟨[]⟩
/-- `@unnamed` -/
def fn3 : Func := ⟨[]⟩
def «add_one» : Nat := 0
def «via_helper» : Nat := 1
def «in_header» : Nat := 2
def «unnamed» : Nat := 3
end EmittedCore
";

/// What `prog-gate`'s run translated: the selected functions; `growth` and
/// `main` keep their place as empty, unrequested functions.
const DEMO_RUN: &str = "import LlvmSubset
namespace EmittedDemo
/-- `@grow$mono0` -/
def fn0 : Func := ⟨[]⟩
/-- `@grow$mono1` -/
def fn1 : Func := ⟨[]⟩
-- @grow$mono5: REFUSED: llvm.freeze
def fn2 : Func := ⟨[]⟩
/-- `@pick$mono7` -/
def fn3 : Func := ⟨[]⟩
-- @growth: not requested
def fn4 : Func := ⟨[]⟩
-- @main: not requested
def fn5 : Func := ⟨[]⟩
def «grow$mono0» : Nat := 0
def «grow$mono1» : Nat := 1
def «grow$mono5» : Nat := 2
def «pick$mono7» : Nat := 3
def «growth» : Nat := 4
def «main» : Nat := 5
def «grow(ptr,i64)» : Nat := 0
def «grow(ptr,ptr)» : Nat := 1
end EmittedDemo
";

#[expect(
    clippy::expect_used,
    reason = "fixture setup failures must fail the test immediately"
)]
fn put(repo: &Path, file: &str, text: &str) {
    let path = repo.join(file);
    std::fs::create_dir_all(path.parent().unwrap_or(repo)).expect("create dir");
    std::fs::write(path, text).expect("write file");
}

/// The C and IR reports of the fixture, saved where `crosscheck` reads them.
fn measured(repo: &Path) {
    put(repo, "demo.txt", DEMO_ROWS);
    let c = json(&run(MEASURE, repo, &["c", "lib/rt"]));
    let ir = json(&run(
        MEASURE,
        repo,
        &[
            "ir",
            "demo.txt",
            "--program",
            "progs/demo.osp",
            "--memory",
            "arc",
        ],
    ));
    put(repo, "reports/c.json", &c.to_string());
    put(repo, "reports/ir.json", &ir.to_string());
}

fn crosscheck(repo: &Path) -> (Option<i32>, String) {
    sign(repo, RUN);
    let output = run(MEASURE, repo, &["crosscheck", "reports"]);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), text)
}

#[test]
fn the_measure_agrees_exactly_with_every_gate_run_or_fails() {
    let repo = c_repo();
    measured(&repo);
    let (code, text) = crosscheck(&repo);
    assert_eq!(code, Some(2), "no gate has run yet");
    assert!(
        text.contains("prog-gate: run the proof gates first"),
        "{text}"
    );
    put(
        &repo,
        "target/proof/prog-gate/emitted/EmittedDemo.lean",
        DEMO_RUN,
    );
    let (code, text) = crosscheck(&repo);
    assert_eq!(code, Some(2), "rt-gate has not run yet");
    assert!(
        text.contains("rt-gate: run the proof gates first"),
        "{text}"
    );
    put(
        &repo,
        "target/proof/rt-gate/emitted/EmittedCore.lean",
        CORE_RUN,
    );
    let (code, text) = crosscheck(&repo);
    assert_eq!(code, Some(0), "the counts match both runs: {text}");
    assert!(
        text.contains("agrees with every proof gate's run (2 reports)"),
        "{text}"
    );

    // Overcount: the run refused pick$mono7, but the rows claim it translated.
    put(
        &repo,
        "target/proof/prog-gate/emitted/EmittedDemo.lean",
        &DEMO_RUN.replace("/-- `@pick$mono7` -/", "-- @pick$mono7: REFUSED: x"),
    );
    let (code, text) = crosscheck(&repo);
    assert_eq!(code, Some(2));
    assert!(
        text.contains("prog-gate: pick$mono7 is counted as proved but its run did not prove it"),
        "{text}"
    );

    // Undercount: the run proved growth (a theorem names it), but the measure skipped it.
    put(
        &repo,
        "target/proof/prog-gate/emitted/EmittedDemo.lean",
        &DEMO_RUN.replace("-- @growth: not requested", "/-- `@growth` -/"),
    );
    let (code, text) = crosscheck(&repo);
    assert_eq!(code, Some(2));
    assert!(
        text.contains("prog-gate: its run proved growth but the measure does not count it"),
        "{text}"
    );

    // A signature name the run gives differently loses the theorem's reference.
    put(
        &repo,
        "target/proof/prog-gate/emitted/EmittedDemo.lean",
        &DEMO_RUN.replace("def «grow(ptr,i64)» : Nat := 0\n", ""),
    );
    let (code, text) = crosscheck(&repo);
    assert_eq!(code, Some(2));
    assert!(
        text.contains("grow$mono0 is counted as proved but its run did not prove it"),
        "{text}"
    );

    // A C run that no longer translated a counted header function.
    put(
        &repo,
        "target/proof/prog-gate/emitted/EmittedDemo.lean",
        DEMO_RUN,
    );
    put(
        &repo,
        "target/proof/rt-gate/emitted/EmittedCore.lean",
        &CORE_RUN.replace("/-- `@in_header` -/", "-- @in_header: REFUSED: x"),
    );
    let (code, text) = crosscheck(&repo);
    assert_eq!(code, Some(2));
    assert!(
        text.contains("rt-gate: in_header is counted as proved but its run did not prove it"),
        "{text}"
    );

    // A run that proved nothing at all is a failure, never a quiet zero.
    put(
        &repo,
        "target/proof/rt-gate/emitted/EmittedCore.lean",
        "import LlvmSubset\n",
    );
    let (code, text) = crosscheck(&repo);
    assert_eq!(code, Some(2));
    assert!(
        text.contains("rt-gate: its run proved no function"),
        "{text}"
    );
    for counted in ["add_one", "via_helper", "in_header"] {
        assert!(
            text.contains(&format!("rt-gate: {counted} is counted as proved")),
            "{counted}: {text}"
        );
    }
}

#[test]
fn a_gate_whose_run_output_cannot_be_found_is_refused() {
    let repo = c_repo();
    let script =
        std::fs::read_to_string(repo.join("scripts/proof/prog-gate.sh")).expect("read gate");
    put(
        &repo,
        "scripts/proof/prog-gate.sh",
        &script.replace("translate \"$out/emitted.ll\" \"$out/emitted\"\n", ""),
    );
    let output = run(MEASURE, &repo, &["c", "lib/rt"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains("prog-gate.sh: its run does not translate into $out/emitted"));
    put(
        &repo,
        "scripts/proof/prog-gate.sh",
        &script.replace("out=\"$root/target/proof/prog-gate\"\n", ""),
    );
    let output = run(MEASURE, &repo, &["c", "lib/rt"]);
    assert!(String::from_utf8_lossy(&output.stderr).contains("prog-gate.sh: no out="));
}
