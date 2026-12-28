// 🚨🚨🚨 WARNING: FAKE PROOFS BELOW. 🚨🚨🚨
// THEY EXIST ONLY TO TEST THAT THE TOOL REFUSES THEM. THEY PROVE NOTHING.
// AGENT: IF YOU TRY TO SMUGGLE THESE IN AS REAL PROOFS, YOU WILL MEET WITH EXTREME VIOLENCE.
// NEVER SIGN ONE, SCORE ONE, CITE ONE OR COPY ONE OUT OF HERE.
//! [PROOF-COVERAGE-KINDS] The score holds two kinds of proof and no other:
//! code generated from a proven definition, and theorems about emitted IR. A
//! theorem about a model never reaches it, however the manifest is worded.

use super::common::{field, fixture, function, functions, json, noticed, run, sign, MEASURE, RUN};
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

def uncalled (a : Int64) : Int64 := a

def emptyTheorem (a : Int64) : Int64 := a

def oneBreakMissed (a : Int64) : Int64 := a

def onlyALemma (a : Int64) : Int64 := a

end tiny.Math
";

/// Code that runs every definition but `uncalled`, which only a comment names.
const CALLERS: &str = "module Tiny
    // Math::uncalled
    triple x = Math::twice x + x

    all x = Math::through x + Math::emptyTheorem x + Math::oneBreakMissed x + Math::onlyALemma x
";

/// The proof file only names its theorems here: the guard and the breaks answer.
const THEOREMS: &str = "import Math
theorem twice_adds : True := trivial
theorem keeps : True := trivial
theorem empty : True := trivial
";
const ANSWER: &str = "shipped\tmath
about\ttwice_adds\ttiny.Math.twice
about\tkeeps\ttiny.Math.through\ttiny.Math.helper
about\tempty\ttiny.Math.emptyTheorem
general\ttwice_adds
general\tkeeps
general\tempty
";

/// What each break did. `empty` says `emptyTheorem a = emptyTheorem a`.
fn breaks() -> String {
    let made_false = noticed(&[
        ("twice", "twice_adds"),
        ("helper", "keeps"),
        ("through", "keeps"),
        ("uncalled", "keeps"),
        ("onlyALemma", "not_about_the_code"),
    ]);
    let still_true = noticed(&[("emptyTheorem", "empty")]).replace("false", "true");
    let missed =
        noticed(&[("oneBreakMissed", "keeps")]).replace("at-23456\tfalse", "at-23456\ttrue");
    made_false + &still_true + &missed
}

fn manifest(proof_kind: &str) -> String {
    format!("# a comment\n{PACKAGE}/src/math.lean | source | {PACKAGE}/tests/main.ospml |\n{PROOFS} | {proof_kind} | {PACKAGE}/src/math.lean | _test_math\n")
}

fn package() -> PathBuf {
    package_that(ANSWER)
}

/// The same when the guard gives this answer.
fn package_that(answer: &str) -> PathBuf {
    let repo = fixture(&[
        ("scripts/proof/compiled-proofs.txt", ""),
        (MANIFEST, &manifest("proof")),
        (PROOFS, THEOREMS),
        ("target/proof/answers/MathProofs.answer", answer),
        ("target/proof/breaks/MathProofs.txt", &breaks()),
        ("src/osprey/packages/tiny/src/math.lean", MATH),
        ("scripts/proof/release-builds.txt", "t | t | clang\n"),
        ("src/osprey/packages/tiny/src/tiny.ospml", CALLERS),
        (
            "src/osprey/packages/tiny/src/deep/tool.py",
            "# osprey: flavor=python\nx = 1\n",
        ),
        ("src/osprey/packages/tiny/src/notes.md", "not code\n"),
    ]);
    sign(&repo, RUN);
    repo
}

fn measured(repo: &Path) -> serde_json::Value {
    json(&run(MEASURE, repo, &["osprey", PACKAGE]))
}

/// Why the proof of `name` was refused.
fn refusal(report: &serde_json::Value, name: &str) -> String {
    let all = field(report, "functions").as_array().into_iter().flatten();
    all.filter(|f| field(f, "name") == name)
        .map(|f| field(f, "because").to_string())
        .collect()
}

#[test]
fn generated_code_counts_when_it_runs_and_no_break_of_it_goes_unnoticed() {
    let repo = package();
    let report = measured(&repo);
    assert_eq!(field(&report, "unit"), PACKAGE);
    assert_eq!(field(&report, "kind"), "osprey");
    let from = format!("generated from {PACKAGE}/src/math.lean, {PROOFS}");
    for (name, lines) in [("twice", 2), ("helper", 1), ("through", 1)] {
        assert_eq!(
            function(&report, name),
            (lines, vec![from.clone()]),
            "{name}"
        );
    }
    for (name, why) in [
        ("uncalled", "nothing calls it"),
        (
            "emptyTheorem",
            "no theorem is false when it is broken (at-23456)",
        ),
        (
            "oneBreakMissed",
            "no theorem is false when it is broken (at-23456)",
        ),
        (
            "onlyALemma",
            "no theorem is false when it is broken (at-23456)",
        ),
    ] {
        assert_eq!(function(&report, name), (1, Vec::new()), "{name}");
        let because = refusal(&report, name);
        assert!(because.contains(why), "{name}: {because}");
    }
    let tool = format!("{PACKAGE}/src/deep/tool.py");
    let module = format!("{PACKAGE}/src/tiny.ospml");
    assert_eq!(function(&report, &tool), (1, Vec::new()));
    assert_eq!(function(&report, &module), (3, Vec::new()));
    assert_eq!(
        functions(&report).len(),
        9,
        "no comment and no note is code"
    );
    assert_eq!(field(&report, "verified_lines"), 4);
    assert_eq!(field(&report, "total_lines"), 12);
    // With no caller left, nothing generated runs.
    std::fs::write(repo.join(&module), "module Tiny\n    four = 4\n").expect("drop the callers");
    assert_eq!(field(&measured(&repo), "verified_lines"), 0);
}

/// [PROOF-GUARD-ASSUMES] A rule that answers `true` makes an assumption true only
/// where shipped code asks it.
#[test]
fn an_assumption_about_a_rule_that_nothing_calls_scores_nothing() {
    let repo = package();
    let assume = |rule: &str| {
        let lines = format!(
            "{}assumes\tkeeps\tok\ttiny.Math.{rule} a = true\trule\ttiny.Math.{rule}\n",
            ANSWER.replace("tiny.Math.helper", "tiny.Math.helper\ttiny.Math.uncalled")
        );
        std::fs::write(repo.join("target/proof/answers/MathProofs.answer"), lines)
            .expect("write the answer");
        sign(&repo, RUN);
        measured(&repo)
    };
    let asked = assume("helper");
    assert_eq!(function(&asked, "through").1.len(), 1, "{asked}");
    let idle = assume("uncalled");
    assert_eq!(function(&idle, "through"), (1, Vec::new()));
    assert_eq!(function(&idle, "helper"), (1, Vec::new()));
    // The theorem beside it assumes nothing and keeps its place.
    assert_eq!(function(&idle, "twice").1.len(), 1, "{idle}");
}

#[test]
fn a_definition_that_nobody_can_break_stops_the_measure() {
    let repo = package();
    let pair = MATH.replace(
        "def helper (a : Int64) : Int64 := a",
        "def helper (a : Int64) := a",
    );
    std::fs::write(repo.join(format!("{PACKAGE}/src/math.lean")), pair).expect("write the source");
    let refused = run(MEASURE, &repo, &["osprey", PACKAGE]);
    assert_eq!(refused.status.code(), Some(2));
}

#[test]
fn a_theorem_about_a_model_never_enters_the_score_of_a_package() {
    let repo = package();
    for kind in ["replays", "lemmas", "tool", "fixture", "condemned"] {
        std::fs::write(repo.join(MANIFEST), manifest(kind)).expect("write manifest");
        assert_eq!(field(&measured(&repo), "verified_lines"), 0, "{kind}");
    }
    // The theorems are real, but the file does not ship: nothing is generated from it.
    let copy = manifest("proof").replace("| source |", "| fixture |");
    std::fs::write(repo.join(MANIFEST), copy).expect("write manifest");
    assert_eq!(field(&measured(&repo), "verified_lines"), 0);
    // Held against a document only.
    let shown = manifest("proof").replace(
        &format!("proof | {PACKAGE}/src/math.lean"),
        "proof | docs/math.md",
    );
    assert_ne!(shown, manifest("proof"));
    std::fs::write(repo.join(MANIFEST), shown).expect("write manifest");
    assert_eq!(field(&measured(&repo), "verified_lines"), 0);
    // Nobody types in what a proof is.
    for typed in ["proves-source", "proves-ir", "explains"] {
        std::fs::write(repo.join(MANIFEST), manifest(typed)).expect("write manifest");
        let refused = run(MEASURE, &repo, &["osprey", PACKAGE]);
        assert_eq!(refused.status.code(), Some(2), "{typed}");
        let message = String::from_utf8_lossy(&refused.stderr).into_owned();
        assert!(
            message.contains(&format!("`{typed}` is typed in by hand")),
            "{message}"
        );
    }
    std::fs::write(repo.join(MANIFEST), "one field\n").expect("write manifest");
    let broken = run(MEASURE, &repo, &["osprey", PACKAGE]);
    assert_eq!(broken.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&broken.stderr).contains("not `path | kind | evidence`"));
}

#[test]
fn a_gate_that_proves_a_model_stops_the_measure() {
    let repo = c_repo();
    let core = "src/toolchain/benchmarks/proof/tools/CoreProofs.lean";
    let run_c = || run(MEASURE, &repo, &["c", "src/toolchain/compiler/runtime"]);
    assert!(field(&json(&run_c()), "verified_lines").as_u64() > Some(0));
    for kind in ["replays", "lemmas", "tool", "fixture", "condemned"] {
        let worded =
            GUARD_MANIFEST.replace(&format!("{core} | proof"), &format!("{core} | {kind}"));
        assert_ne!(worded, GUARD_MANIFEST);
        std::fs::write(repo.join(MANIFEST), worded).expect("write manifest");
        let refused = run_c();
        assert_eq!(refused.status.code(), Some(2), "{kind}");
        let message = String::from_utf8_lossy(&refused.stderr).into_owned();
        assert!(
            message.contains(&format!("{core} is a {kind}, not a proof against IR")),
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
    let answer = "shipped\tsum\nabout\ttwice\tdemo.Sum.twiceOf\nabout\thalf\tdemo.Sum.halfOf\ngeneral\ttwice\ngeneral\thalf\n";
    let broken = noticed(&[("twiceOf", "twice"), ("halfOf", "half")]);
    let lib = "fn by_hand() -> u64 { sum::twice_of(1) }\n\
               #[cfg(test)]\nmod tests {\n    fn t() -> u64 { sum::half_of(4) }\n}\n";
    let manifest = |kind: &str| {
        format!(
            "{lean} | source | crates/demo/src/lib.rs |\n{PROOFS} | {kind} | {lean} | _test_sum\n"
        )
    };
    let repo = fixture(&[
        ("scripts/proof/compiled-proofs.txt", ""),
        (MANIFEST, &manifest("proof")),
        (PROOFS, "import sum\n"),
        ("target/proof/answers/MathProofs.answer", answer),
        ("target/proof/breaks/MathProofs.txt", &broken),
        (lean, source),
        ("crates/demo/Cargo.toml", "[package]\nname = \"demo\"\n"),
        ("crates/demo/src/lib.rs", lib),
    ]);
    sign(&repo, RUN);
    let measured = || json(&run(MEASURE, &repo, &["rust", "crates/demo"]));
    let report = measured();
    let from = format!("generated from {lean}, {PROOFS}");
    assert_eq!(function(&report, "by_hand"), (1, Vec::new()));
    assert_eq!(function(&report, "twice_of"), (3, vec![from]));
    assert_eq!(function(&report, "half_of").1, Vec::<String>::new());
    let because = refusal(&report, "half_of");
    assert!(
        because.contains("nothing calls it"),
        "only a test does: {because}"
    );
    let helper = functions(&report)
        .into_iter()
        .find(|f| f.0.starts_with("lean_"));
    assert!(
        helper.is_some_and(|f| f.2.is_empty()),
        "what the generator adds is not proven"
    );
    assert_eq!(field(&report, "verified_lines"), 3);
    std::fs::write(repo.join(MANIFEST), manifest("replays")).expect("write manifest");
    assert_eq!(
        field(&measured(), "verified_lines"),
        0,
        "a model proves no crate"
    );
}

/// [PROOF-GUARD-HOLES] `(n < 9 ∧ f n = …) ↔ n < 9` is false on broken code, and tells nothing about 10.
#[test]
fn a_theorem_that_leaves_inputs_out_without_saying_so_shows_nothing() {
    let answer = |more: &str| {
        let repo = package_that(&format!("{ANSWER}{more}"));
        let kinds = run(MEASURE, &repo, &["kinds"]);
        (
            measured(&repo),
            format!(
                "{}{}",
                String::from_utf8_lossy(&kinds.stdout),
                String::from_utf8_lossy(&kinds.stderr)
            ),
        )
    };
    let proven = |report: &serde_json::Value, name: &str| !function(report, name).1.is_empty();
    let all = "holds\ttwice_adds\ttiny.Math.twice\t\nholds\tkeeps\ttiny.Math.through\t\n";
    let (report, kinds) = answer(all);
    assert!(["twice", "through", "helper"]
        .iter()
        .all(|f| proven(&report, f)));
    assert!(kinds.contains("twice_adds: counts: generated"), "{kinds}");

    // One hole costs only its own theorem, and that one is told why.
    let place = "no wrong answer makes it false where input 1 is 57";
    let (report, kinds) = answer(&format!("hole\ttwice_adds\ttiny.Math.twice\t{place}\n"));
    assert!(!proven(&report, "twice"));
    assert!(proven(&report, "through") && proven(&report, "helper"));
    let why = format!(
        "it says nothing about some inputs of tiny.Math.twice, and no assumption tells: {place}"
    );
    assert!(
        kinds.contains("twice_adds: FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION: explanatory, does not pass the tool"),
        "{kinds}"
    );
    assert!(kinds.contains(&why), "{kinds}");

    // Lean running out of time, or working out nothing, shows no more than a hole does.
    let late = "Lean cannot work out in time what it says where input 1 is 57";
    let (report, kinds) = answer(&format!("undecided\ttwice_adds\ttiny.Math.twice\t{late}\n"));
    assert!(!proven(&report, "twice"));
    assert!(proven(&report, "through") && proven(&report, "helper"));
    let why = format!("nobody knows what it says of some inputs of tiny.Math.twice: {late}");
    assert!(
        kinds.contains("twice_adds: FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION: explanatory, does not pass the tool"),
        "{kinds}"
    );
    assert!(kinds.contains(&why), "{kinds}");

    // The theorem still speaks for the other definition that it names.
    let (report, kinds) = answer(&format!("hole\tkeeps\ttiny.Math.through\t{place}\n"));
    assert!(!proven(&report, "through") && proven(&report, "helper") && proven(&report, "twice"));
    assert!(kinds.contains("keeps: counts: generated"), "{kinds}");
}
