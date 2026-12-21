//! `[TYPE-ERROR-LOCATED]` — every type error names the line that wrote it.
//!
//! An error with no position prints as `path: message`, and the language
//! server pins it to line 1 of the project's entry file: the wrong line and,
//! in a project, the wrong file (#455). A constructor, pattern or match check
//! used to push such an error straight onto the checker. Each one now anchors
//! to the innermost enclosing expression or statement that carries a position.

use crate::testutil::typecheck;
use osprey_syntax::Flavor;

/// A program, the fragment of the error it must report, and that error's line.
type Case = (Flavor, &'static str, &'static str, u32);

const UNION: &str = "type R = Ok { value: int } | No { message: string }\nlet a = 1\n";

const CASES: &[Case] = &[
    (
        Flavor::Default,
        "type R = Ok { value: int } | No { message: string }\nlet a = 1\nlet r = Ok { data: 42 }\n",
        "requires field `value`",
        3,
    ),
    (
        Flavor::Default,
        "type R = Ok { value: int } | No { message: string }\nlet a = 1\nlet r = Ok { data: 42 }\n",
        "has no field `data`",
        3,
    ),
    (
        Flavor::Default,
        "type R = Ok { value: int } | No { message: string }\nlet a = 1\nlet b = 2\nlet r = Ok { value: 1, value: 2 }\n",
        "more than once",
        4,
    ),
    (
        Flavor::Default,
        "type R = Ok { value: int } | No { message: string }\nfn make(n: int) = Ok { data: n }\n",
        "requires field `value`",
        2,
    ),
    (
        Flavor::Default,
        "type R = Ok { value: int } | No { message: string }\nfn make(n: int) = {\n  let m = n\n  Ok { data: m }\n}\n",
        "has no field `data`",
        4,
    ),
    (
        Flavor::Default,
        "type P = { a: int }\nlet p = P { a: 1 }\nlet q = p { a: 2, a: 3 }\n",
        "more than once",
        3,
    ),
    (
        Flavor::Default,
        "type Color = Red | Green | Blue\nlet c = Red\nlet d = match c {\n  Red => 1\n  Maybe => 2\n  _ => 0\n}\n",
        "`Maybe` is not defined in type `Color`",
        3,
    ),
    (
        Flavor::Default,
        "let a = 1\nfn f(b: bool) -> int = match b { true => 1 }\n",
        "This match on `bool` must cover both",
        2,
    ),
    (
        Flavor::Default,
        "let a = 1\nlet b = 2\nfn f(x: int) -> int = match x { 1 => 1 }\n",
        "does not cover every value",
        3,
    ),
    (
        Flavor::Default,
        "let a = 1\nfn f(x: int) -> string = match x { }\n",
        "This match has no arms",
        2,
    ),
    (
        Flavor::Default,
        "type P = { a: int }\nlet a = 1\nfn f(p: P) -> int = match p { }\n",
        "This match has no arms",
        3,
    ),
    (
        Flavor::Default,
        "let a = 1\nfn twice(x: int) = x\nfn twice(x: int) = x + x\n",
        "duplicate definition `twice`",
        3,
    ),
    (
        Flavor::Default,
        "let a = 1\nlet b = 2\nfn print(x: int) = x\n",
        "cannot redefine built-in function `print`",
        3,
    ),
    (
        Flavor::Default,
        "let a = 1\nfn pair<T, T>(x: T) = x\n",
        "duplicate type parameter `T`",
        2,
    ),
    (
        Flavor::Default,
        "let x = 1\nfn f() = x\nlet x = \"a\"\n",
        "file-scope `x` is rebound and also read from a function body",
        3,
    ),
    (
        Flavor::Default,
        "fn f() = x\nlet y = f()\nlet x = 1\n",
        "`x` is read through `f` before its own initializer runs",
        2,
    ),
    (
        Flavor::Default,
        "fn main() = 0\nlet a = 1\nprint(\"x\")\n",
        "a top-level executable statement cannot sit beside `main`",
        3,
    ),
    (
        Flavor::Default,
        "type Point = { x: int, y: int }\nfn setZ(r) = r { z: 1 }\nlet p = Point { x: 1, y: 2 }\nlet extended = setZ(p)\n",
        "The record type `Point` has no field `z`",
        4,
    ),
    // A field read whose receiver only the end-of-program fallback types
    // ([TYPE-FIELD-ACCESS-NON-RECORD]) is checked after every statement: its
    // error names the line of the read (#455).
    (
        Flavor::Default,
        "type P = { k: string, t: string }\nfn find(items, matches) = listGet(filterList(items, matches), 0)\nlet a = 1\nfn held(writes, key) = match find(writes, fn(write) => write.k == key) {\n    Success { value } => value.t\n    Error(_) => \"h\"\n}\nprint(\"${held([], 7)} ${held([P { k: \"b\", t: \"p\" }], \"b\")}\")\n",
        "The types `int` and `string` do not match",
        4,
    ),
    (
        Flavor::Default,
        "type P = { k: string, t: string }\nfn find(items, matches) = listGet(filterList(items, matches), 0)\nlet a = 1\nlet b = 2\nfn held(writes, key) = match find(writes, fn(write) => write.k == key) {\n    Success { value } => value.zzt\n    Error(_) => \"h\"\n}\nprint(\"${held([], \"b\")}\")\n",
        "The record type `P` has no field `zzt`",
        6,
    ),
    (
        Flavor::Ml,
        "type P =\n    k : string\n    t : string\n\nfind (items, matches) = listGet (filterList (items, matches)) 0\n\nheld (writes, key) = match find (writes, \\w => w.k == key)\n    Success v => v.t\n    Error _ => \"h\"\n\nprint \"${held ([], 7)} ${held ([P(k = \"b\", t = \"p\")], \"b\")}\"\n",
        "The types `int` and `string` do not match",
        7,
    ),
    (
        Flavor::Ml,
        "a = 1\nf x = match x\n    1 => 1\n\nr = f 1\n",
        "does not cover every value",
        2,
    ),
    (Flavor::Ml, "a = 1\nb = 2\nf x = match x\n", "This match has no arms", 3),
    (
        Flavor::Ml,
        "a = 1\nr = mapList ([1, 2], \\x => match x)\n",
        "This match has no arms",
        2,
    ),
];

/// What is wrong with how `case` located its error, if anything.
fn fault((flavor, source, fragment, line): &Case) -> Option<String> {
    let errors = typecheck(*flavor, source);
    let Some(error) = errors.iter().find(|e| e.message.contains(fragment)) else {
        return Some(format!("{source:?}: no error has `{fragment}`: {errors:?}"));
    };
    let unlocated: Vec<_> = errors.iter().filter(|e| e.position.is_none()).collect();
    if !unlocated.is_empty() {
        return Some(format!("{source:?}: unlocated errors {unlocated:?}"));
    }
    (error.position.map(|p| p.line) != Some(*line))
        .then(|| format!("{source:?}: `{fragment}` expected at line {line}, got {error:?}"))
}

/// Constructor, record-update, pattern and exhaustiveness errors land on the
/// line of the statement that wrote them, in both flavors, and no error of
/// the same program is left without a position.
#[test]
fn constructor_pattern_and_match_errors_name_their_line() {
    assert!(CASES.iter().all(|(_, source, ..)| !source.is_empty()));
    assert!(UNION.ends_with('\n'));
    let faults: Vec<String> = CASES.iter().filter_map(fault).collect();
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// The same fault written further down the file moves its error with it: the
/// position is the fault's own line, never a fixed fallback such as line 1.
#[test]
fn an_error_follows_its_statement_down_the_file() {
    for padding in [0_usize, 1, 5, 40] {
        let lines = "let pad = 0\n".repeat(padding);
        let source = format!("{UNION}{lines}let r = Ok {{ data: 42 }}\n");
        let errors = typecheck(Flavor::Default, &source);
        let expected = u32::try_from(3 + padding).ok();
        for fragment in ["requires field `value`", "has no field `data`"] {
            let lines: Vec<_> = errors
                .iter()
                .filter(|e| e.message.contains(fragment))
                .map(|e| e.position.map(|p| p.line))
                .collect();
            assert_eq!(
                lines,
                vec![expected],
                "{fragment} in {source:?}: {errors:?}"
            );
        }
        assert!(errors.iter().all(|e| e.position.is_some()), "{errors:?}");
    }
}

/// A constructor's field errors say what is wrong and how to fix it, in the
/// words every other diagnostic uses.
#[test]
fn constructor_field_errors_say_how_to_fix_them() {
    let messages = |source: &str| -> Vec<String> {
        let errors = typecheck(Flavor::Default, source);
        errors.into_iter().map(|e| e.message).collect()
    };
    assert_eq!(
        messages(&format!("{UNION}let r = Ok {{ data: 42 }}\n")),
        [
            "The constructor `Ok` has no field `data`. Remove `data`, or use its field `value`.",
            "The constructor `Ok` requires field `value`. Add `value` to it.",
        ]
    );
    assert_eq!(
        messages(&format!("{UNION}let r = No {{ message: \"a\", message: \"b\" }}\n")),
        ["The constructor `No` assigns field `message` more than once. Keep one assignment of `message`."]
    );
    assert_eq!(
        messages("type P = { a: int, b: int }\nlet p = P { a: 1, b: 2, c: 3 }\n"),
        ["The constructor `P` has no field `c`. Remove `c`, or use one of its fields: `a`, `b`."]
    );
}

/// Two function types of different arity say so in a sentence, with both
/// counts and a remedy.
#[test]
fn a_function_arity_mismatch_says_how_to_fix_it() {
    let source =
        "fn apply(f, x) = f(x)\nfn add(a, b) = satAdd(a, b)\nprint(\"${apply(add, 1)}\")\n";
    let messages: Vec<String> = typecheck(Flavor::Default, source)
        .into_iter()
        .map(|e| e.message)
        .collect();
    assert_eq!(
        messages,
        ["These two functions take different numbers of parameters: 1 and 2. Pass a function that takes the number of parameters expected here."]
    );
}
