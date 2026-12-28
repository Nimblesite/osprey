//! In Default, ML and Python a capitalised name in a pattern is a case, whatever
//! is matched, so a misspelled one is refused and never takes every value. A
//! lower-case name binds. [PATTERN-CASE-NAMES]
use super::{accepted, errors};
use osprey_syntax::Flavor::{Default, Ml, Python};

const TYPES: &str = "type Leaf = Dot | Bud { open: bool }\n\
     type Pot = Pot { leaf: Leaf, count: int }\n";

/// Every kind of value a pattern stands against, with a pattern `N` around the
/// name: whole, and inside each form that holds patterns.
const PLACES: &[(&str, &str)] = &[
    ("int", "N"),
    ("float", "N"),
    ("string", "N"),
    ("bool", "N"),
    ("any", "N"),
    ("Leaf", "N"),
    ("Pot", "N"),
    ("List<int>", "N"),
    ("Map<string, int>", "N"),
    ("fn(int) -> int", "N"),
    ("Result<int, string>", "N"),
    ("{ x: int, y: bool }", "N"),
    ("Leaf", "Bud { open: N }"),
    ("Leaf", "Bud(N)"),
    ("Pot", "Pot { leaf: N, count: _ }"),
    ("Pot", "Pot { leaf: _, count: N }"),
    ("Pot", "Pot { leaf: Bud { open: N }, count: _ }"),
    ("List<int>", "[N]"),
    ("List<int>", "[_, N, ...rest]"),
    ("List<Leaf>", "[Dot, N]"),
    ("Result<int, string>", "Success { value: N }"),
    ("Result<int, string>", "Error { message: N }"),
    ("Result<Leaf, string>", "Success { value: N }"),
    ("{ x: int, y: bool }", "{ x: N, y }"),
    ("{ x: int, y: bool }", "{ x: N, .. }"),
];

const NAMES: &[&str] = &["Dott", "True", "Nothing", "INT", "X", "Zz9"];

fn unknown(name: &str) -> String {
    format!("`{name}` is not a known constructor, so this pattern can never match. Check its spelling, or declare a type with the variant `{name}`.")
}

fn program(ty: &str, pattern: &str) -> String {
    format!("{TYPES}fn pick(v: {ty}) -> int = match v {{\n    {pattern} => 1\n    _ => 0\n}}\n")
}

#[test]
fn a_name_no_type_has_is_refused_in_every_place() {
    for (ty, place) in PLACES {
        for name in NAMES {
            let source = program(ty, &place.replace('N', name));
            let found = errors(place, Default, &source);
            let wanted = if *ty == "any" {
                // `any` takes a type test and no case at all.
                "A constructor pattern cannot match an `any` value, because `any` hides its type. Bind it with its type, as in `x: T`, then match `x`.".to_owned()
            } else if (*ty == "Leaf" && *place == "N")
                || place.contains("leaf: N")
                || ty.contains("<Leaf")
            {
                // A match on a union says which union lacks the case.
                format!("unknown variant in match expression: variant `{name}` is not defined in type `Leaf`")
            } else if ty.starts_with("Result") && *place == "N" {
                format!("unknown variant in match expression: variant `{name}` is not defined in type `Result`")
            } else {
                unknown(name)
            };
            assert!(found.contains(&wanted), "{found:?}\n{source}");
        }
    }
}

/// The twin of each program with a lower-case name: it binds, and the arm that
/// holds it is no longer refused for the name.
#[test]
fn a_lower_case_name_binds_in_every_place() {
    for (ty, place) in PLACES {
        for name in ["dott", "none", "x1", "_kept"] {
            let source = program(ty, &place.replace('N', name));
            let found = errors(place, Default, &source);
            assert!(
                found.iter().all(|error| error.contains("can never run")),
                "{found:?}\n{source}"
            );
        }
    }
}

/// A case that a type does have is still read as that case, bare or braced.
#[test]
fn a_declared_case_is_still_matched() {
    for arms in [
        "Dot => 0\n    Bud => 1",
        "Dot => 0\n    Bud { open } => 1",
        "Dot | Bud => 2",
        "Bud => 1\n    other => 3",
    ] {
        accepted(
            arms,
            Default,
            &format!("{TYPES}fn pick(v: Leaf) -> int = match v {{\n    {arms}\n}}\n"),
        );
    }
}

/// Dart's own rule is run by `dart_flavor/fallbacks.rs`.
#[test]
fn the_other_flavors_answer_alike() {
    for name in ["Foo", "Yes", "X"] {
        for ty in ["bool", "int", "string"] {
            let ml = format!("pick : {ty} -> int\npick v = match v\n    {name} => 1\n    _ => 0\n");
            assert_eq!(errors(name, Ml, &ml), [unknown(name)], "{ml}");
            let python = format!(
                "# osprey: flavor=python\ndef pick(v: {}) -> int:\n    match v:\n        case {name}():\n            return 1\n        case _:\n            return 0\n",
                if ty == "string" { "str" } else { ty }
            );
            assert_eq!(errors(name, Python, &python), [unknown(name)], "{python}");
        }
    }
}
