//! A typed arm over a value of a known type is that type or is refused
//! ([TYPE-MATCH-EXHAUSTIVE]). Accepting another type read an `int` as an
//! address (#917).

use crate::testutil::{accepts, rejects_with};
use osprey_syntax::Flavor;

const DECLARATIONS: &str = "type Shape = Circle { r: string } | Square { s: int }\n\
     type Point = { x: int, y: int }\n\
     type Box<T> = { v: T }\n\
     type Tree<T> = Leaf | Node { v: T }\n\
     type Person = PersonData { age: int }\n";

/// Types no two of which are the same.
const TYPES: [&str; 25] = [
    "int",
    "float",
    "string",
    "bool",
    "int8",
    "uint8",
    "int32",
    "uint64",
    "float32",
    "List<int>",
    "List<string>",
    "List<List<int>>",
    "Map<string, int>",
    "Map<string, string>",
    "Result<int, string>",
    "Result<string, string>",
    "Result<int, Shape>",
    "Shape",
    "Point",
    "Box<int>",
    "Box<string>",
    "Tree<int>",
    "Tree<bool>",
    "fn(int) -> int",
    "fn(string) -> int",
];

/// Where a typed arm can stand: the value's type, `$` being the slot's own,
/// and the pattern, `#` being the slot.
const PLACES: [(&str, &str); 9] = [
    ("$", "#"),
    ("List<$>", "[#, ...rest]"),
    ("List<$>", "[_, #]"),
    ("Result<$, int>", "Success(#)"),
    ("Result<int, $>", "Error(#)"),
    ("Result<$, int>", "Success { value: # }"),
    ("Result<List<$>, int>", "Success([#])"),
    ("Tree<$>", "Node(#)"),
    ("Box<$>", "{ v: # }"),
];

/// `f` matching `place` with the arm `n: arm` on a slot of type `value`.
fn program((scrutinee, pattern): (&str, &str), value: &str, arm: &str) -> String {
    let scrutinee = scrutinee.replace('$', value);
    let whole = matches!(pattern, "#" | "{ v: # }");
    let rest = if whole { "" } else { "    _ => 0\n" };
    let pattern = pattern.replace('#', &format!("n: {arm}"));
    format!(
        "{DECLARATIONS}fn f(x: {scrutinee}) -> int = match x {{\n    {pattern} => 1\n{rest}}}\n"
    )
}

#[test]
fn a_typed_arm_takes_the_type_the_value_has_and_no_other() {
    for place in PLACES {
        for value in TYPES {
            for arm in TYPES {
                let source = program(place, value, arm);
                if value == arm {
                    accepts(Flavor::Default, source);
                } else {
                    rejects_with(Flavor::Default, source, "can never match");
                }
            }
        }
    }
}

/// `any` and a generic type without its arguments say less than the value's
/// type, so the name keeps the type the value has.
#[test]
fn a_wider_arm_keeps_the_type_the_value_has() {
    for (value, arm, body) in [
        ("int", "any", "wrapAdd(n, 1)"),
        ("string", "any", "length(n)"),
        ("List<int>", "List", "length(n)"),
        ("Map<string, int>", "Map", "length(n)"),
        ("Tree<int>", "Tree", "0"),
        ("Box<int>", "Box", "n.v"),
        (
            "Person",
            "PersonData",
            "match n { PersonData { age } => age }",
        ),
    ] {
        accepts(
            Flavor::Default,
            format!(
                "{DECLARATIONS}fn f(x: {value}) -> int = match x {{\n    n: {arm} => {body}\n}}\n"
            ),
        );
    }
    for (value, arm) in [
        ("int", "List"),
        ("List<int>", "Map"),
        ("Tree<int>", "Box"),
        ("Shape", "Circle"),
        ("int", "Nope"),
    ] {
        rejects_with(
            Flavor::Default,
            format!("{DECLARATIONS}fn f(x: {value}) -> int = match x {{\n    n: {arm} => 0\n}}\n"),
            "can never match",
        );
    }
}

/// A typed arm decides the type of a parameter that has none, and stands for
/// the type a type parameter has.
#[test]
fn a_typed_arm_decides_an_open_type_and_respects_a_type_parameter() {
    let open = "fn f(x) = match x {\n    n: string => n\n}\n";
    accepts(Flavor::Default, format!("{open}let r = f(\"a\")\n"));
    rejects_with(
        Flavor::Default,
        format!("{open}let r = f(9)\n"),
        "do not match",
    );
    accepts(
        Flavor::Default,
        "fn f<T>(x: T) -> T = match x {\n    n: T => n\n}\nlet r = f(1)\n",
    );
    rejects_with(
        Flavor::Default,
        "fn f(x) = match x {\n    a: int => 0\n    b: string => 1\n    _ => 2\n}\n",
        "can never match",
    );
}

/// A case named in a `Result`'s payload is that case, not a new name that
/// takes every payload (#920). Each program leaves `High` or `Middle` without
/// an arm, and the checker names it.
#[test]
fn a_case_inside_success_or_error_covers_only_itself() {
    let cases = "type E = Low | Middle | High { by: int }\n";
    let program = |scrutinee: &str, arms: &str| {
        format!("{cases}fn f(x: {scrutinee}) -> int = match x {{\n{arms}\n}}\n")
    };
    for (scrutinee, open, other) in [
        ("Result<int, E>", "Error(#)", "Success(v) => v"),
        ("Result<int, E>", "Error { message: # }", "Success(v) => v"),
        ("Result<E, int>", "Success(#)", "Error(v) => v"),
        ("Result<E, int>", "Success { value: # }", "Error(v) => v"),
        (
            "Result<Result<int, E>, int>",
            "Success(Error(#))",
            "Error(v) => v\nSuccess(Success(v)) => v",
        ),
        (
            "List<Result<int, E>>",
            "[Error(#), ...r]",
            "[Success(v), ...r] => v\n[] => 0",
        ),
    ] {
        let arm = |case: &str, value: u8| format!("{} => {value}", open.replace('#', case));
        let all = [
            arm("Low", 1),
            arm("Middle", 2),
            arm("High(_)", 3),
            other.to_owned(),
        ];
        accepts(Flavor::Default, program(scrutinee, &all.join("\n")));
        for (left_out, missing) in ["Low", "Middle", "High { by: _ }"].iter().enumerate() {
            let mut arms = all.to_vec();
            drop(arms.remove(left_out));
            rejects_with(
                Flavor::Default,
                program(scrutinee, &arms.join("\n")),
                missing,
            );
        }
        let mut twice = all.to_vec();
        twice.insert(1, arm("Low", 4));
        rejects_with(
            Flavor::Default,
            program(scrutinee, &twice.join("\n")),
            "can never run",
        );
        let either = [arm("Low | Middle", 1), arm("High(_)", 3), other.to_owned()];
        accepts(Flavor::Default, program(scrutinee, &either.join("\n")));
    }
}
