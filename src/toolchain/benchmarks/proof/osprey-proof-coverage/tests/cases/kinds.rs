//! [PROOF-COVERAGE-KINDS] The score holds two kinds of proof and no other:
//! code generated from a proven definition, and theorems about emitted IR. A
//! theorem about a model never reaches it, however the manifest is worded.

use super::common::{field, fixture, function, functions, json, run, MEASURE};
use super::measure::{c_repo, GUARD_MANIFEST};
use std::path::{Path, PathBuf};

const MANIFEST: &str = "scripts/proof/proof-guard/manifest.txt";
const PROOFS: &str = "src/toolchain/benchmarks/proof/tools/MathProofs.lean";
const PACKAGE: &str = "src/osprey/packages/tiny";

const MATH: &str = "/-! A header that names
def notCode (a : Int64) := a
-/
namespace tiny.Math

/-- Doubles. -/
def twice (a : Int64) : Int64 :=
  -- a comment
  a + a

def helper (a : Int64) : Int64 := a

def through (a : Int64) : Int64 := helper a

def viaDefinition (a : Int64) : Int64 := a

def onlyInSteps (a : Int64) : Int64 := a

def onlyInComment (a : Int64) : Int64 := a

end tiny.Math
";

const THEOREMS: &str = "import Math
/-- Says nothing of `onlyInComment`. -/
def Even (n : Int64) : Prop := viaDefinition n = n
theorem twice_adds (a : Int64) : twice a = a + a := rfl
theorem through_keeps (a : Int64) : through a = a := by
  unfold through
  exact onlyInSteps a
theorem even_all (a : Int64) : Even a := rfl
";

fn manifest(proof_kind: &str) -> String {
    format!("# a comment\n{PACKAGE}/src/math.lean | source | {PACKAGE}/tests/main.ospml |\n{PROOFS} | {proof_kind} | {PACKAGE}/src/math.lean | _test_math\n")
}

fn package() -> PathBuf {
    fixture(&[
        ("scripts/make/proof.mk", ""),
        (MANIFEST, &manifest("proves-source")),
        (PROOFS, THEOREMS),
        ("src/osprey/packages/tiny/src/math.lean", MATH),
        (
            "src/osprey/packages/tiny/src/tiny.ospml",
            "// twice\ntriple x = x * 3\n\nfour = 4\n",
        ),
        (
            "src/osprey/packages/tiny/src/deep/tool.py",
            "# osprey: flavor=python\nx = 1\n",
        ),
        ("src/osprey/packages/tiny/src/notes.md", "not code\n"),
    ])
}

fn measured(repo: &Path) -> serde_json::Value {
    json(&run(MEASURE, repo, &["osprey", PACKAGE]))
}

#[test]
fn generated_code_counts_when_a_theorem_states_something_about_it() {
    let report = measured(&package());
    assert_eq!(field(&report, "unit"), PACKAGE);
    assert_eq!(field(&report, "kind"), "osprey");
    let from = format!("generated from {PACKAGE}/src/math.lean, {PROOFS}");
    for (name, lines) in [
        ("twice", 2),
        ("helper", 1),
        ("through", 1),
        ("viaDefinition", 1),
    ] {
        assert_eq!(
            function(&report, name),
            (lines, vec![from.clone()]),
            "{name}"
        );
    }
    for name in ["onlyInSteps", "onlyInComment"] {
        assert_eq!(function(&report, name), (1, Vec::new()), "{name}");
    }
    let tool = format!("{PACKAGE}/src/deep/tool.py");
    let module = format!("{PACKAGE}/src/tiny.ospml");
    assert_eq!(function(&report, &tool), (1, Vec::new()));
    assert_eq!(function(&report, &module), (2, Vec::new()));
    assert_eq!(
        functions(&report).len(),
        8,
        "no comment and no note is code"
    );
    assert_eq!(field(&report, "verified_lines"), 5);
    assert_eq!(field(&report, "total_lines"), 10);
    assert_eq!(field(&report, "basis_points"), 5_000);
}

#[test]
fn a_theorem_about_a_model_never_enters_the_score_of_a_package() {
    let repo = package();
    for kind in [
        "explains",
        "replays",
        "lemmas",
        "tool",
        "fixture",
        "condemned",
        "proves-ir",
    ] {
        std::fs::write(repo.join(MANIFEST), manifest(kind)).expect("write manifest");
        assert_eq!(field(&measured(&repo), "verified_lines"), 0, "{kind}");
    }
    // The theorems are real, but the file does not ship: nothing is generated from it.
    let copy = manifest("proves-source").replace("| source |", "| explains |");
    std::fs::write(repo.join(MANIFEST), copy).expect("write manifest");
    assert_eq!(field(&measured(&repo), "verified_lines"), 0);
    std::fs::write(repo.join(MANIFEST), "one field\n").expect("write manifest");
    let broken = run(MEASURE, &repo, &["osprey", PACKAGE]);
    assert_eq!(broken.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&broken.stderr).contains("not `path | kind | evidence`"));
}

#[test]
fn a_gate_that_proves_a_model_stops_the_measure() {
    let repo = c_repo();
    let core = "src/toolchain/benchmarks/proof/tools/CoreProofs.lean";
    let run_c = || run(MEASURE, &repo, &["c", "lib/rt"]);
    assert!(field(&json(&run_c()), "verified_lines").as_u64() > Some(0));
    for kind in [
        "explains",
        "replays",
        "lemmas",
        "tool",
        "fixture",
        "condemned",
        "proves-source",
    ] {
        let worded =
            GUARD_MANIFEST.replace(&format!("{core} | proves-ir"), &format!("{core} | {kind}"));
        assert_ne!(worded, GUARD_MANIFEST);
        std::fs::write(repo.join(MANIFEST), worded).expect("write manifest");
        let refused = run_c();
        assert_eq!(refused.status.code(), Some(2), "{kind}");
        let message = String::from_utf8_lossy(&refused.stderr).into_owned();
        assert!(
            message.contains(&format!("{core} is `{kind}`, not `proves-ir`")),
            "{message}"
        );
    }
    std::fs::write(repo.join(MANIFEST), "").expect("write manifest");
    let message = String::from_utf8_lossy(&run_c().stderr).into_owned();
    assert!(message.contains("has no line in"), "{message}");
}

#[test]
fn a_crate_counts_what_its_build_generates_as_the_rust_that_runs() {
    let lean = "crates/demo/src/sum.lean";
    let source =
        "namespace demo.Sum\n/-- Doubles. -/\ndef twiceOf (a : UInt64) : UInt64 := a + a\n\
                  def halfOf (a : UInt64) : UInt64 := a / 2\nend demo.Sum\n";
    let theorem = "theorem twice (a : UInt64) : twiceOf a = a + a := rfl\n";
    let manifest = |kind: &str| {
        format!(
            "{lean} | source | crates/demo/src/lib.rs |\n{PROOFS} | {kind} | {lean} | _test_sum\n"
        )
    };
    let repo = fixture(&[
        ("scripts/make/proof.mk", ""),
        (MANIFEST, &manifest("proves-source")),
        (PROOFS, theorem),
        (lean, source),
        ("crates/demo/Cargo.toml", "[package]\nname = \"demo\"\n"),
        ("crates/demo/src/lib.rs", "fn by_hand() -> u8 { 1 }\n"),
    ]);
    let measured = || json(&run(MEASURE, &repo, &["rust", "crates/demo"]));
    let report = measured();
    let from = format!("generated from {lean}, {PROOFS}");
    assert_eq!(function(&report, "by_hand"), (1, Vec::new()));
    assert_eq!(function(&report, "twice_of"), (3, vec![from]));
    assert_eq!(function(&report, "half_of").1, Vec::<String>::new());
    let helper = functions(&report)
        .into_iter()
        .find(|f| f.0.starts_with("lean_"));
    assert!(
        helper.is_some_and(|f| f.2.is_empty()),
        "what the generator adds is not proven"
    );
    assert_eq!(field(&report, "verified_lines"), 3);
    std::fs::write(repo.join(MANIFEST), manifest("explains")).expect("write manifest");
    assert_eq!(
        field(&measured(), "verified_lines"),
        0,
        "a model proves no crate"
    );
}
