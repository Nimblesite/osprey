// 🚨🚨🚨 WARNING: FAKE PROOFS BELOW. 🚨🚨🚨
// THEY EXIST ONLY TO TEST THAT THE TOOL REFUSES THEM. THEY PROVE NOTHING.
// AGENT: IF YOU TRY TO SMUGGLE THESE IN AS REAL PROOFS, YOU WILL MEET WITH EXTREME VIOLENCE.
// NEVER SIGN ONE, SCORE ONE, CITE ONE OR COPY ONE OUT OF HERE.
//! [PROOF-COVERAGE-TABLE] [PROOF-COVERAGE-MEASURED] A gap in a run is never shown as 0%, constructed
//! code is never shown as proven, and each theorem that does not count says why.

use super::common::{
    fixture, found_out, noticed, run, sign, APPLIED, MEASURE, RUN, SIGNATURES, SUM,
};
use super::repo::as_signed;
use super::signatures::{commit, signed_fixture};
use std::path::{Path, PathBuf};

const PACKAGE: &str = "src/osprey/packages/tiny";
const PROOFS: &str = "src/toolchain/benchmarks/proof/tools/MathProofs.lean";
const WAITING: &str = "src/toolchain/benchmarks/proof/waiting/Later.lean";
const STEPS: &str = "target/proof/steps.txt";
/// Every step that the scores of generated code rest on.
const DONE: &str = "build\tok\ngenerated proofs\tok\nsignatures\tok\nmeasure\tok\nsame code\tok\n";
const MATH: &str = "namespace tiny.Math
def twice (a : Int64) : Int64 := a + a
def other (a : Int64) : Int64 := a
def uncalled (a : Int64) : Int64 := a
end tiny.Math
";
const THEOREMS: &str = "import Math
namespace tiny
theorem twice_adds : True := trivial
theorem mirror : True := trivial
theorem asleep : True := trivial
theorem about_nothing : True := trivial
end tiny
";
const ANSWER: &str = "about\ttiny.twice_adds\ttiny.Math.twice
about\ttiny.mirror\ttiny.Math.other
about\ttiny.asleep\ttiny.Math.other
general\ttiny.twice_adds
general\ttiny.mirror
general\ttiny.asleep
";

/// A package whose `twice` is proven, and whose `other` has a mirror and a theorem that no break makes false.
fn measured() -> PathBuf {
    let manifest = format!(
        "{PACKAGE}/src/math.lean | source | x |\n{PROOFS} | proof | {PACKAGE}/src/math.lean | t\n"
    );
    let breaks = noticed(&[("twice", "tiny.twice_adds"), ("other", "tiny.mirror")])
        + &noticed(&[("other", "tiny.asleep")]).replace("false", "true");
    let repo = fixture(&[
        ("scripts/proof/compiled-proofs.txt", ""),
        ("scripts/proof/ir-features.txt", ""),
        ("scripts/proof/release-builds.txt", "t | t | clang\n"),
        ("scripts/proof/proof-guard/manifest.txt", &manifest),
        (PROOFS, THEOREMS),
        ("target/proof/answers/MathProofs.answer", ANSWER),
        ("target/proof/breaks/MathProofs.txt", &breaks),
        (&format!("{PACKAGE}/src/math.lean"), MATH),
        (
            &format!("{PACKAGE}/src/tiny.ospml"),
            "module Tiny\n    all x = Math::twice x + Math::other x\n",
        ),
        ("target/proof/coverage/keep.txt", ""),
        (WAITING, THEOREMS),
    ]);
    sign(&repo, RUN);
    let list = repo.join(SIGNATURES);
    let signed = std::fs::read_to_string(&list).unwrap_or_default();
    let refused = "# refused: tiny: mirror: its definition again\n";
    assert!(std::fs::write(&list, format!("{refused}{signed}")).is_ok());
    report(&repo);
    repo
}

/// Writes what this run measures of the package.
fn report(repo: &Path) {
    let report = run(MEASURE, repo, &["osprey", PACKAGE]);
    let text = String::from_utf8_lossy(&report.stdout)
        .trim_end()
        .trim_end_matches('}')
        .trim_end()
        .to_owned();
    let of_run = format!("{text},\n\"run\": \"{RUN}\"}}");
    assert!(std::fs::write(repo.join("target/proof/coverage/tiny.json"), of_run).is_ok());
}

/// The table after these steps, and whether the command says that all is measured.
fn table(repo: &Path, steps: &str) -> (String, bool) {
    assert!(std::fs::write(repo.join(STEPS), steps).is_ok());
    let output = run(SUM, repo, &["--table", "."]);
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    (text, output.status.success())
}

fn holds(text: &str, line: &str) {
    assert!(text.lines().any(|l| l.trim() == line), "{line} in:\n{text}");
}

#[test]
fn a_run_that_stopped_shows_no_figure_and_says_where() {
    let repo = measured();
    let failed = DONE.replace("signatures\tok", "signatures\tfailed\tLean was stopped");
    let cut = DONE.replace("signatures\tok", "signatures\tstarted");
    let never = DONE.replace("signatures\tok\n", "");
    for (steps, why) in [
        (
            failed.as_str(),
            "the step `signatures` failed: Lean was stopped",
        ),
        (&cut, "the step `signatures` was cut short"),
        (&never, "the step `signatures` didn't run"),
        ("", "the step `build` didn't run"),
    ] {
        let (text, whole) = table(&repo, steps);
        assert!(!whole, "a gap is no success");
        assert!(!text.contains('%'), "a figure without a run:\n{text}");
        assert_eq!(text.matches("NOT MEASURED").count(), 5, "{text}");
        holds(
            &text,
            &format!("Compiler, generated from Lean: NOT MEASURED: {why}"),
        );
    }
}

#[test]
fn what_was_measured_is_a_figure_and_the_rest_is_not() {
    let repo = measured();
    let steps = format!("{DONE}compiled proofs\tfailed\tno mlir-opt\n");
    let (text, whole) = table(&repo, &steps);
    assert!(!whole, "the emitted IR is not measured");
    holds(
        &text,
        "C runtime, emitted IR: NOT MEASURED: the step `compiled proofs` failed: no mlir-opt",
    );
    holds(
        &text,
        "Compiler, generated from Lean: NOT MEASURED: the run wrote no report of it",
    );
    // Two of the three definitions are called, and one of them is proven. The callers are two lines more.
    holds(&text, "CONSTRUCTED 2 of 5 lines, 40.00%");
    holds(&text, "PROVEN      1 of 5 lines, 20.00%");
}

#[test]
fn every_theorem_that_does_not_count_says_why() {
    let repo = measured();
    let (text, _) = table(&repo, DONE);
    holds(&text, "theorems that count: 1 of 4");
    holds(
        &text,
        "theorems that don't: 1 a break got through; 1 about no code; 1 mirror, or enforces nothing",
    );
    // One signer's break names too few values for the function.
    let applied = std::fs::read_to_string(repo.join(APPLIED)).unwrap_or_default();
    let why = "f takes 3 values, and the signature names 2";
    let bad = applied.replacen("false\tcode broken by session_a", why, 1);
    assert!(std::fs::write(repo.join(APPLIED), bad).is_ok());
    found_out(&repo, RUN);
    report(&repo);
    let (text, _) = table(&repo, DONE);
    holds(&text, "theorems that count: 0 of 4");
    holds(&text, &format!("tiny.twice_adds: session_a: {why}"));
    holds(&text, "PROVEN      0 of 5 lines, 0.00%");
}

#[test]
fn what_waits_to_generate_code_is_in_no_score_and_no_list() {
    let repo = measured();
    let (text, _) = table(&repo, DONE);
    holds(&text, "In no score: waiting to generate code: 1 files");
    holds(&text, "theorems that count: 1 of 4");
    let list = repo.join("scripts/proof/proof-guard/manifest.txt");
    let lines = std::fs::read_to_string(&list).unwrap_or_default();
    let listed = format!("{lines}{WAITING} | proof | {PACKAGE}/src/math.lean | t\n");
    assert!(std::fs::write(&list, listed).is_ok());
    let (text, whole) = table(&repo, DONE);
    assert!(!whole && !text.contains('%'), "a listed one: {text}");
    assert!(
        text.contains("Later.lean waits to generate code, so it is in no list"),
        "{text}"
    );
}

/// Everything measured, the compiled proofs too, once `change` has happened to the signatures.
fn compiled(change: impl Fn(&str) -> String) -> String {
    let repo = signed_fixture();
    commit(&repo, "session_a", |all| change(all) + "# read again\n");
    found_out(&repo, RUN);
    assert!(as_signed(&repo).status.success());
    let to = repo.join("target/proof/coverage");
    assert!(std::fs::rename(repo.join("reports"), to).is_ok());
    table(
        &repo,
        &format!("{DONE}compiled proofs\tok\ncompiled breaks\tok\nmeasure compiled\tok\n"),
    )
    .0
}

#[test]
fn a_proof_of_compiled_code_stands_under_the_score_that_it_is_about() {
    let text = compiled(str::to_owned);
    let after = text
        .split("C runtime, emitted IR:\n")
        .nth(1)
        .unwrap_or(&text);
    // `add` is proven and `unproved` is not. The demo program's theorem is no feature's, so it is in no score.
    holds(after, "PROVEN      1 of 2 functions, 50.00%");
    holds(after, "theorems that count: 1 of 1");
    holds(after, "theorems that count: 0 of 0");
    assert!(!text.contains("alpha_ok"), "{text}");
    let once = |all: &str| -> String {
        let kept = all
            .lines()
            .filter(|l| !(l.contains("#add_ok") && l.contains("session_b")));
        kept.flat_map(|l| [l, "\n"]).collect()
    };
    let text = compiled(once);
    let after = text
        .split("C runtime, emitted IR:\n")
        .nth(1)
        .unwrap_or(&text);
    holds(after, "PROVEN      0 of 2 functions, 0.00%");
    holds(after, "theorems that don't: 1 one signature");
    holds(
        after,
        "functions with a proof that doesn't count: 1 only for picked inputs, or not signed",
    );
}
