//! [PROOF-COVERAGE-BROKEN] [MATH-CODE-CELLS] An answer that holds memory is broken in its cells too. Memory that a
//! definition only hands on is its caller's, and no answer of its own.

use super::common::{fixture, run, MEASURE};

const RING: &str = "namespace ring
structure Ring where
  size : Int64
  cells : Int64 → Int64
def fresh (size : Int64) (cells : Int64 → Int64) : Ring :=
  { size := size, cells := cells }
def cleared (size : Int64) (cells : Int64 → Int64) : Ring :=
  { size := size, cells := stored cells 0 0 }
def grown (ring : Ring) : Ring :=
  { ring with size := ring.size + 1 }
end ring
";

#[test]
fn a_definition_that_answers_memory_is_broken_in_its_cells() {
    let repo = fixture(&[
        ("ring.lean", RING),
        ("scripts/proof/compiled-proofs.txt", ""),
        (
            "scripts/proof/proof-guard/manifest.txt",
            "ring.lean | source | ring.rs |\n",
        ),
    ]);
    let source = repo.join("ring.lean").to_string_lossy().into_owned();
    let out = repo.join("broken");
    let made = run(MEASURE, &repo, &["breaks", &source, &out.to_string_lossy()]);
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    for (definition, how, line) in [
        (
            "cleared",
            "everywhere-cells",
            "{ whole with cells := fun cell => whole.cells cell + 1 }",
        ),
        (
            "grown",
            "at-5-cells",
            "if ring.size == 5 then { whole with cells := fun cell => whole.cells cell + 1 } else whole",
        ),
        ("fresh", "everywhere-size", "{ whole with size := whole.size + 1 }"),
    ] {
        let file = out.join(definition).join(how).join("ring.lean");
        let text = std::fs::read_to_string(file).unwrap_or_default();
        assert!(
            text.lines().any(|l| l.trim() == line),
            "{definition} {how}: {text}"
        );
    }
    let kept = out.join("fresh/everywhere-cells");
    assert!(!kept.exists(), "the caller's memory is no answer of fresh");
}
