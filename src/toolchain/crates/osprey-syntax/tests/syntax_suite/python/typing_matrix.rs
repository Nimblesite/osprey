//! Typed Python source contracts across the three frontends.
use super::parse;

/// [FLAVOR-PYTHON-TYPING] [FLAVOR-PYTHON-EXPRESSIONS] Unsupported forms stop
/// at the written Python token with the source frontend's diagnostic.
#[test]
fn unsupported_surface_anchors() {
    for (source, rejected, at) in [
        ("x = (1, 2)\n", "(1, 2)", (1, 4)),
        ("xs = [1, 2]\nx = xs[:1]\n", ":1", (2, 7)),
        ("def f(x=1):\n    return x\n", "x=1", (1, 6)),
        ("def f(*xs):\n    return xs\n", "*xs", (1, 6)),
        ("def f(**kw):\n    return kw\n", "**kw", (1, 6)),
        (
            "class C(Other):\n    value: int\n",
            "class C(Other):\n    value: int",
            (1, 0),
        ),
        ("class C:\n    field: int = 1\n", "field: int = 1", (2, 4)),
        (
            "class C:\n    def __len__() -> int: ...\n",
            "__len__",
            (2, 8),
        ),
        ("obj.field = 1\n", "obj.field", (1, 0)),
        ("xs[0] = 2\n", "xs[0]", (1, 0)),
        (
            "try:\n    run()\nexcept ValueError:\n    pass\n",
            "try:\n    run()\nexcept ValueError:\n    pass",
            (1, 0),
        ),
        ("raise ValueError()\n", "raise ValueError()", (1, 0)),
        ("def f():\n    return await job()\n", "await job()", (2, 11)),
        ("def f():\n    yield 1\n", "yield 1", (2, 4)),
        ("def f[*Ts](x):\n    return x\n", "*Ts", (1, 6)),
        ("def f[T: int](x: T):\n    return x\n", "T: int", (1, 6)),
        ("class C[*Ts]:\n    field: int\n", "*Ts", (1, 8)),
    ] {
        one_diagnostic(
            source,
            &format!("Osprey's Python flavor does not support `{rejected}`. Rewrite this code without it."),
            at,
        );
    }
    for (source, message, at) in [
        (
            "x = (i for i in range(3))\n",
            "Osprey does not support generator expressions. Write `toList(map(...))` or a fold.",
            (1, 4),
        ),
        (
            "class C:\n    def __init__(self):\n        pass\n",
            "A declaration signature must have `...` as its whole body. Replace the body with `...`.",
            (3, 8),
        ),
        (
            "def f(x):\n    return x\n    print(x)\n",
            "Every path through this function must end at a `return`, with nothing after it. Move or remove this code.",
            (2, 4),
        ),
        (
            "def f(x):\n    if x:\n        return 1\n",
            "Every path through this function must end at a `return`, with nothing after it. Move or remove this code.",
            (2, 4),
        ),
        (
            "async def f():\n    return 1\n",
            "Osprey does not support `async` functions. Use fibers instead.",
            (1, 0),
        ),
        (
            "from typing import Callable\ndef f(x: Callable[..., int]):\n    return x\n",
            "Callable requires an explicit parameter list",
            (2, 18),
        ),
        (
            "from typing import Final\nx: Final[int, str] = 1\n",
            "Final requires exactly one type argument",
            (2, 8),
        ),
        (
            "from typing import Final\nx: Final[int] = 1\nx = 2\n",
            "`x` is immutable or declared `Final`, so it cannot be reassigned. Bind a new name instead.",
            (3, 0),
        ),
        (
            "from typing import Tuple\n",
            "Osprey does not support the typing form `Tuple`. Use a type Osprey supports.",
            (1, 19),
        ),
    ] {
        one_diagnostic(source, message, at);
    }
}

fn one_diagnostic(source: &str, message: &str, at: (u32, u32)) {
    let errors = parse(source).errors;
    let actual: Vec<_> = errors
        .iter()
        .map(|e| (e.message.as_str(), (e.position.line, e.position.column)))
        .collect();
    assert_eq!(actual, [(message, at)], "{source}");
}

/// [FLAVOR-PYTHON-FAMILY-TEST] Each question is the type arm Default writes, its
/// value is written once, and a form with no answer is refused where it stands.
#[test]
fn family_questions_are_type_arms() {
    use osprey_syntax::{parse_program_with_flavor, Flavor};
    let [held, tested] = ["held", "tested"].map(|role| osprey_ast::generated_name(role, 0));
    for (question, family) in [
        ("isinstance(f(1), list)", "List"),
        ("isinstance(f(1), dict)", "Map"),
        ("callable(f(1))", "Function"),
        ("callable(  # why\n    f(1),\n)", "Function"),
    ] {
        let default = format!(
            "let a = {{\n    let heldName: any = f(1)\n    match heldName {{\n        testedName: {family} => true\n        _ => false\n    }}\n}}\n"
        );
        let expected = parse_program_with_flavor(&default, Flavor::Default);
        assert!(expected.errors.is_empty(), "{:?}", expected.errors);
        let actual = parse(&format!("a = {question}\n"));
        assert!(actual.errors.is_empty(), "{question}: {:?}", actual.errors);
        let expected = osprey_ast::canonical::without_positions(&expected.program)
            .replace("heldName", &held)
            .replace("testedName", &tested);
        let actual = osprey_ast::canonical::without_positions(&actual.program);
        assert_eq!(actual, expected, "{question}");
    }
}

#[test]
fn a_family_question_without_an_answer_is_refused() {
    const FORM: &str = "`isinstance` can only ask about `list` or `dict` here. Pass a value and one of those two names.";
    const ONE: &str = "`callable` needs exactly one argument. Pass one.";
    const TAKEN: &str =
        "`callable` cannot tell functions from this program's own `Function`. Rename `Function`.";
    for (source, message, at) in [
        ("a = isinstance(1, int)\n", FORM, (1, 18)),
        ("a = isinstance(1, (list, dict))\n", FORM, (1, 18)),
        ("a = isinstance(1, list[int])\n", FORM, (1, 18)),
        ("a = isinstance(1, kind=list)\n", FORM, (1, 18)),
        ("a = isinstance(1)\n", FORM, (1, 4)),
        ("a = isinstance(1, list, dict)\n", FORM, (1, 4)),
        (
            "def f(list):\n    return isinstance(1, list)\n",
            FORM,
            (2, 25),
        ),
        ("a = callable()\n", ONE, (1, 4)),
        ("a = callable(1, 2)\n", ONE, (1, 4)),
        (
            "a = callable(1)\n\n\nclass Function:\n    x: int\n",
            TAKEN,
            (1, 4),
        ),
        (
            "class Function:\n    x: int\n\n\na = callable(1)\n",
            TAKEN,
            (5, 4),
        ),
        (
            "def callable(x):\n    return x\n",
            "`callable` is a reserved Osprey intrinsic",
            (1, 4),
        ),
        (
            "def f(isinstance):\n    return 1\n",
            "`isinstance` is a reserved Osprey intrinsic",
            (1, 6),
        ),
    ] {
        one_diagnostic(source, message, at);
    }
    let kept = parse("class Function:\n    x: int\n\n\na = isinstance(1, list)\n");
    assert!(kept.errors.is_empty(), "{:?}", kept.errors);
}

/// PEP 484/526/585/591/695 spellings share the ordinary Osprey contracts.
#[test]
fn typed_declarations_match_default_and_ml_contracts() {
    use osprey_syntax::{parse_program_with_flavor, Flavor};
    for [default, ml, python] in [
        [
            "fn choose<T, U>(first: T, second: U) -> T = first\n",
            "choose<T, U> : (T, U) -> T\nchoose (first, second) = first\n",
            "def choose[T, U](first: T, second: U) -> T:\n    return first\n",
        ],
        [
            "type Batch<T> = { values: Map<string, List<T>> }\n",
            "type Batch T =\n    values : Map string (List T)\n",
            "class Batch[T]:\n    values: dict[str, list[T]]\n",
        ],
        [
            "fn apply(work: fn(int, int) -> int, value: int) -> int = work(value, value)\n",
            "apply : ((int, int) -> int, int) -> int\napply (work, value) = work (value, value)\n",
            "from collections.abc import Callable as Fn\ndef apply(work: Fn[[int, int], int], value: int) -> int:\n    return work(value, value)\n",
        ],
        [
            "let limit: int = 3\n",
            "limit : int\nlimit = 3\n",
            "from typing import Final as Fixed\nlimit: Fixed[int] = 3\n",
        ],
    ] {
        let canonical = |source, flavor| {
            let parsed = parse_program_with_flavor(source, flavor);
            assert!(parsed.errors.is_empty(), "{flavor}: {:?}", parsed.errors);
            osprey_ast::canonical::without_positions(&parsed.program)
        };
        let expected = canonical(default, Flavor::Default);
        assert_eq!(canonical(ml, Flavor::Ml), expected, "{ml}");
        assert_eq!(canonical(python, Flavor::Python), expected, "{python}");
    }
}

/// [FLAVOR-PYTHON-TYPING] Only the negative minimum gets the extra magnitude.
#[test]
fn signed_python_pattern_range_errors_point_to_the_magnitude() {
    for (number, magnitude, column) in [
        ("9223372036854775808", "9223372036854775808", 13),
        ("-9223372036854775809", "9223372036854775809", 14),
    ] {
        one_diagnostic(
            &format!("def f(n):\n    match n:\n        case {number}:\n            return 0\n"),
            &format!("The integer literal `{magnitude}` does not fit in a 64-bit `int`. Use a value in its range."),
            (3, column),
        );
    }
}

fn unread(near: &str) -> String {
    format!("Osprey cannot read the code near `{near}`. Check for a missing or extra bracket, comma, operator or keyword.")
}

fn foreign(text: &str) -> String {
    format!("Osprey's Python flavor does not support `{text}`. Rewrite this code without it.")
}

/// [PATTERN-LITERAL-SIGN] What is no signed number stays an error, and says so once where it stands.
#[test]
fn what_is_no_signed_number_is_refused_whole() {
    for (pattern, message) in [
        ("--1", unread("-")),
        ("+1", unread("+")),
        ("-True", unread("-")),
        ("-\"1\"", unread("-")),
        ("-1 + 2j", foreign("-1 + 2j")),
        ("1 - 2j", foreign("1 - 2j")),
        ("(-1)", foreign("(-1)")),
        ("-1 as k", foreign("-1 as k")),
    ] {
        let source =
            format!("def f(n):\n    match n:\n        case {pattern}:\n            return 0\n");
        let errors = parse(&source).errors;
        let first = errors.first();
        let said = first.map(|e| (e.message.as_str(), (e.position.line, e.position.column)));
        assert_eq!(said, Some((message.as_str(), (3, 13))), "{source}");
    }
}

/// A subject and a pattern of which one has a comma, where that is, and what stands before it.
const COMMAS: [(&str, &str, u32, u32, &str); 8] = [
    ("a, b", "_", 2, 10, "match a"),
    ("a,", "_", 2, 10, "match a"),
    ("(a), b, a", "_", 2, 10, "match (a)"),
    ("a", "1, 2", 3, 13, "case 1"),
    ("a", "1,", 3, 13, "case 1"),
    ("a", "-1, -2", 3, 13, "case -1"),
    ("a", "[1, 2], _", 3, 13, "case [1, 2]"),
    ("a", "1 | 2, 3", 3, 13, "case 1 | 2"),
];

/// [FLAVOR-PYTHON-EXPRESSIONS] A comma makes a tuple. Only its first item was read, so
/// `case 1, 2:` matched `(1, 99)`: the line is refused, and so is a lone trailing comma.
#[test]
fn a_comma_in_a_match_never_drops_what_follows() {
    for (subject, pattern, line, column, named) in COMMAS {
        one_diagnostic(
            &format!("def f(a, b):\n    match {subject}:\n        case {pattern}:\n            return 0\n"),
            &format!("Osprey's Python flavor does not support a comma after `{named}`. Rewrite this code without it."),
            (line, column),
        );
    }
    // Commas inside a bracketed pattern or a call are no tuple.
    for (subject, pattern) in [
        ("g(a, b)", "Pt(1, -2)"),
        ("[a, b]", "[1, -2]"),
        ("a", "Pt(x=1, y=-2)"),
    ] {
        let source = format!("def f(a, b):\n    match {subject}:\n        case {pattern}:\n            return 0\n        case _:\n            return 1\n");
        drop(super::super::parsed(&source));
    }
}
