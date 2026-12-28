//! [PROOF-COVERAGE-KINDS] The C runtime counts what its build writes from Lean, and only what its own C calls.

use super::common::{field, fixture, function, json, noticed, run, sign, MEASURE, RUN};
use std::path::PathBuf;

const RUNTIME: &str = "src/toolchain/compiler/runtime";
const PROOFS: &str = "src/toolchain/benchmarks/proof/tools/RulesProofs.lean";
const LEAN: &str = "namespace runtime.Rules
/-- One more owner. -/
def afterRetain (a : Int64) : Int64 := a + 1
def mayFree (a : Int64) : Bool := a == 0
end runtime.Rules
";
/// `mayFree` is only named in a comment.
const CORE: &str = "#include \"rules.h\"
/* osp_may_free(1) */
long retain(long count) {
  return osp_after_retain(count);
}
";

fn runtime(core: &str) -> PathBuf {
    let (lean, manifest) = (
        format!("{RUNTIME}/rules.lean"),
        format!("{RUNTIME}/rules.lean | source | {RUNTIME}/core.c |\n{PROOFS} | proof | {RUNTIME}/rules.lean | _test_rules\n"),
    );
    let answer = "shipped\trules\nabout\tretained\truntime.Rules.afterRetain\nabout\tfreed\truntime.Rules.mayFree\ngeneral\tretained\ngeneral\tfreed\n";
    let repo = fixture(&[
        ("scripts/proof/compiled-proofs.txt", ""),
        ("scripts/proof/proof-guard/manifest.txt", &manifest),
        (PROOFS, "import rules\n"),
        ("target/proof/answers/RulesProofs.answer", answer),
        (
            "target/proof/breaks/RulesProofs.txt",
            &noticed(&[("afterRetain", "retained"), ("mayFree", "freed")]),
        ),
        (&lean, LEAN),
        (&format!("{RUNTIME}/core.c"), core),
        (
            &format!("{RUNTIME}/rules.h"),
            "// Generated from rules.lean by osprey-lean 1\nint never_read;\n",
        ),
    ]);
    sign(&repo, RUN);
    repo
}

#[test]
fn the_runtime_counts_what_its_build_writes_from_lean_and_its_own_c_calls() {
    let repo = runtime(CORE);
    let report = json(&run(MEASURE, &repo, &["c", RUNTIME]));
    let from = format!("generated from {RUNTIME}/rules.lean, {PROOFS}");
    assert_eq!(
        function(&report, "after_retain").1,
        vec![from],
        "{report:#}"
    );
    assert_eq!(function(&report, "may_free").1, Vec::<String>::new());
    assert_eq!(
        function(&report, "retain"),
        (3, Vec::new()),
        "written by hand"
    );
    let shown = field(&report, "functions").to_string();
    assert!(shown.contains("nothing calls it"), "{shown}");
    assert!(
        !shown.contains("never_read"),
        "the header that the build wrote is not counted twice"
    );
    assert_eq!(
        field(&report, "verified_lines"),
        function(&report, "after_retain").0
    );

    let both = runtime(&CORE.replace(
        "osp_after_retain(count)",
        "osp_after_retain(count) + osp_may_free(count)",
    ));
    let report = json(&run(MEASURE, &both, &["c", RUNTIME]));
    assert_eq!(function(&report, "may_free").1.len(), 1, "now C calls it");
    let neither = runtime("long retain(long count) {\n  return count;\n}\n");
    let report = json(&run(MEASURE, &neither, &["c", RUNTIME]));
    assert_eq!(field(&report, "verified_lines"), 0, "nothing runs it");
}
