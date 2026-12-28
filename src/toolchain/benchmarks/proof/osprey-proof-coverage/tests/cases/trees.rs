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

/// Trees whose constructors hold each other, one that holds nothing plain, and definitions that answer pairs of them.
const PAIRED: &str = "namespace walk
inductive Row where
  | row (count : Int64) (on : Bool)
inductive Mode where
  | off
  | on
def both (row : Row) (on : Bool) : Row × List String :=
  (row, [])
def maybe (given : Option (Int64 × Bool)) : Option String × Int64 :=
  (none, 0)
def next (mode : Mode) : Mode :=
  mode
def table (map : Map (List Int64) none) : Map (Option Int64) none :=
  .empty
end walk
";

#[test]
fn pairs_and_records_are_broken_on_each_side() {
    let (right, said, out) = broken(PAIRED);
    assert!(right, "{said}");
    let row = "(match whole.1 with | .row f0 f1 => .row (f0 + 1) f1)";
    let rest = "(if whole.2.isEmpty then [\"\"] else whole.2.drop 1)";
    let text = "(match whole.1 with | none => some \"\" | some _ => none)";
    let entry = "(match one with | none => some 0 | some _ => none)";
    for (definition, how, line) in [
        ("both", "everywhere", format!("({row}, whole.2)")),
        ("both", "everywhere-2", format!("(whole.1, {rest})")),
        (
            "both",
            "at-5",
            format!("if (match row with | .row one _ => (one == 5)) then ({row}, whole.2) else whole"),
        ),
        ("maybe", "everywhere", format!("({text}, whole.2)")),
        ("maybe", "everywhere-2", "(whole.1, (whole.2 + 1))".to_owned()),
        (
            "maybe",
            "at-5",
            format!("if (given.any fun one => (one.1 == 5)) then ({text}, whole.2) else whole"),
        ),
        (
            "next",
            "everywhere",
            "(match whole with | .off .. => (Mode.on ) | _ => (Mode.off ))".to_owned(),
        ),
        (
            "table",
            "everywhere",
            format!("(match whole with | .empty => .entry \"\" none trivial .empty | .entry name one behind rest => .entry name {entry} behind rest)"),
        ),
    ] {
        let file = out.join(definition).join(how).join("walk.lean");
        let text = std::fs::read_to_string(file).unwrap_or_default();
        assert!(
            text.lines().any(|l| l.trim() == line),
            "{definition} {how}, wanted {line}: {text}"
        );
    }
    // A flag of two names holds no number, so no single input can be picked for it.
    assert!(!out.join("next/at-5").exists());
}

#[test]
fn a_definition_that_answers_a_function_is_refused_by_name() {
    let function = WALK.replace(
        "def same (shape : Shape) : Shape :=\n  shape",
        "def same (shape : Shape) : (Shape → Shape) :=\n  fun one => one",
    );
    let (right, said, _) = broken(&function);
    assert!(!right);
    assert!(said.contains("cannot break the definition same"), "{said}");
}
