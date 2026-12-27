//! [PROOF-COVERAGE-BROKEN] [MATH-CODE-TREE] A definition over trees, lists and texts is broken everywhere, and for the
//! inputs that hold one certain number near their top. A search that ends for a proven reason still runs when it is broken.

use super::common::{fixture, run, MEASURE};

const SHAPES: &str = "namespace shapes
inductive Shape where
  | dot (id : UInt32)
  | group (name : String) (parts : List Shape)
end shapes
";

const WALK: &str = "import shapes
namespace walk
open shapes
def names (shape : Shape) : List String :=
  match shape with
  | .dot _ => []
  | .group name _ => [name]
def first (shapes : List Shape) (known : Bool) : Option Shape :=
  if known then shapes.head? else none
def same (shape : Shape) : Shape :=
  shape
def whole (map : Map UInt32 none) : Map UInt32 none :=
  map
def each {before : Option String} (map : Map UInt32 before) : Map UInt32 before :=
  map
def far (step : Int64) : Int64 :=
  step
def found (entries : List (String × UInt32)) : Bool :=
  if entries.isEmpty then true else found (entries.drop 1)
termination_by entries.length
decreasing_by
  simp_all [List.length_pos_iff]
end walk
";

fn broken(source: &str) -> (bool, String, std::path::PathBuf) {
    let repo = fixture(&[
        ("shapes.lean", SHAPES),
        ("walk.lean", source),
        ("scripts/proof/compiled-proofs.txt", ""),
        (
            "scripts/proof/proof-guard/manifest.txt",
            "shapes.lean | source | shapes.rs |\nwalk.lean | source | walk.rs |\n",
        ),
    ]);
    let source = repo.join("walk.lean").to_string_lossy().into_owned();
    let out = repo.join("broken");
    let made = run(MEASURE, &repo, &["breaks", &source, &out.to_string_lossy()]);
    let said = String::from_utf8_lossy(&made.stderr).into_owned();
    (made.status.success(), said, out)
}

#[test]
fn a_definition_over_trees_is_broken_everywhere_and_at_single_inputs() {
    let (right, said, out) = broken(WALK);
    assert!(right, "{said}");
    let near = "match shape with | .dot one => (one == 5) | .group one _ => (one == \"5\")";
    let list = "(if whole.isEmpty then [\"\"] else whole.drop 1)";
    let shape = "(match whole with | .dot .. => (Shape.group \"\" []) | _ => (Shape.dot 0))";
    let shapes = "shapes.any fun one => (match one with | .dot one => (one == 23456) \
                  | .group one _ => (one == \"23456\"))";
    let option = "(match whole with | none => some (Shape.dot 0) | some _ => none)";
    let entry = |none: &str| {
        format!("(match whole with | .empty => {none} | .entry name one behind rest => .entry name (one + 1) behind rest)")
    };
    let first = entry(".entry \"\" 0 trivial .empty");
    for (definition, how, line) in [
        ("whole", "everywhere", first.clone()),
        (
            "whole",
            "at-5",
            format!("if (map.entries.any fun one => one.1 == \"5\") then {first} else whole"),
        ),
        ("each", "everywhere", entry(".empty")),
        ("names", "everywhere", list.to_owned()),
        (
            "names",
            "at-5",
            format!("if ({near}) then {list} else whole"),
        ),
        ("same", "everywhere", shape.to_owned()),
        ("first", "everywhere", option.to_owned()),
        (
            "first",
            "at-23456",
            format!("if ({shapes}) then {option} else whole"),
        ),
        ("far", "everywhere", "(whole + 1)".to_owned()),
        (
            "far",
            "at-23456",
            "if (step == 23456) then (whole + 1) else whole".to_owned(),
        ),
        ("found", "everywhere", "(!whole)".to_owned()),
        (
            "found",
            "at-1",
            "if (entries.any fun one => (one.1 == \"1\")) then (!whole) else whole".to_owned(),
        ),
    ] {
        let file = out.join(definition).join(how).join("walk.lean");
        let text = std::fs::read_to_string(file).unwrap_or_default();
        assert!(
            text.lines().any(|l| l.trim() == line),
            "{definition} {how}, wanted {line}: {text}"
        );
        // The proof that the search ends is about the code as it ships.
        assert!(text.contains("partial def found "), "{text}");
        assert!(!text.contains("decreasing_by"), "{text}");
        assert!(!text.contains("simp_all"), "{text}");
        assert!(text.contains("end walk"), "{text}");
    }
}

#[test]
fn a_definition_that_answers_an_unknown_type_is_refused_by_name() {
    let unknown = WALK.replace(
        "(shape : Shape) : Shape :=",
        "(shape : Shape) : Elsewhere :=",
    );
    let (right, said, _) = broken(&unknown);
    assert!(!right);
    assert!(said.contains("cannot break the definition same"), "{said}");
}
