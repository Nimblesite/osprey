//! A comment may stand between any two tokens and says nothing to the program (#1026).

use osprey_syntax::{parse_program_with_flavor, Flavor};

/// Default programs that together hold every expression, pattern and declaration whose lowering takes a child by
/// its place.
const DEFAULT: [&str; 6] = [
    "fn f(x: int, g) = {
    let a = (x + 1) * -2
    let b = if (x < 2) { [1, (2)] } else { [3] }
    let c = |y| => (y)
    let d = g(a, (b))[0].n
    let e = x > 1 ? (a) : 3
    let i = spawn (x)
    let j = await(i)
    let k = P { x: (1), y: Q { z: 2 } }
    let l = try (a + 1)
    let m = mk<int>((3))
    mut n = 0
    n = (n) + (!x)
    use p <- (g(a))
    a |> g |> f((2))
}
",
    "fn f(v) = match (v) {
    0 => 5
    - 1 | 2 => (2)
    + 1.5 => v
    -3 => 4
    Some(3) => 3
    Ok { value } => value
    P { x: 1, y } => y
    { a, .. } => a
    (1, b) => b
    [-1, c, ...d] => c
    n: Int => n
    _ => 9
}
",
    "type A = int
type U = X { a: int, b: List<int> } | Y | N(U, List<int>)
type R<T> = { v: T, w: (int) -> int }
effect E { get: fn(int) -> int }
extern fn c(a: int) -> int
fn g<T>(a: T, b: List<T>) -> T = (a)
fn h(k) = httpListen(1, k, deadline: 5)
",
    "fn m() = {
    handle E {
        get n => (n)
    }
    perform E.get((1))
}
module M {
    export let z = (1)
    fn q(a: int) -> int = (a)
}
",
    "fn m(ch) = {
    send(ch, (4))
    let s = select { q = recv(ch) => (q) _ => 0 }
    yield (s)
}
",
    "import a::b::{ c, d as e }
import a::b::*
import a::b as f
",
];

const PYTHON: &str = "def f(a: int, b: int) -> int:
    c = (a + b)
    d = [a, (b), c]
    e = lambda x, y: (x)
    g = (e)(a, b)
    match a:
        case 1 | -2:
            return (c)
        case _:
            return f(a, b=(d[0]))
";

/// The program without its positions, or `None` where it is refused.
fn tree(source: &str, flavor: Flavor) -> Option<String> {
    let parsed = parse_program_with_flavor(source, flavor);
    parsed
        .errors
        .is_empty()
        .then(|| osprey_ast::canonical::without_positions(&parsed.program))
}

/// Whether the place between `before` and `after` is inside a name, a keyword or a number.
fn cuts_a_word(before: &str, after: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    before.ends_with(word) && after.starts_with(word)
}

/// Puts `extra` and `blank` in turn between any two tokens of `source`. Wherever the blank leaves a program, the extra
/// has to leave the same one. Returns how many places that was.
fn check(source: &str, flavor: Flavor, blank: &str, extra: &str) -> usize {
    assert!(tree(source, flavor).is_some(), "{source}");
    let mut checked = 0;
    for at in 0..=source.len() {
        let (before, after) = source.split_at(at);
        if cuts_a_word(before, after) {
            continue;
        }
        let Some(expected) = tree(&format!("{before}{blank}{after}"), flavor) else {
            continue;
        };
        let commented = format!("{before}{extra}{after}");
        assert_eq!(tree(&commented, flavor), Some(expected), "{commented}");
        checked += 1;
    }
    checked
}

#[test]
fn a_comment_between_any_two_default_tokens_changes_nothing() {
    for source in DEFAULT {
        let tokens = source.split_whitespace().count();
        for extra in [" // c\n", " // (0) => -1 |\n", " //\n // d\n"] {
            let checked = check(source, Flavor::Default, " \n", extra);
            assert!(checked > tokens, "{checked} places in {source}");
        }
    }
}

#[test]
fn a_comment_or_a_line_join_between_python_tokens_changes_nothing() {
    let tokens = PYTHON.split_whitespace().count();
    let comments = check(PYTHON, Flavor::Python, " \n", " # c\n");
    assert!(comments > tokens / 2, "{comments} places");
    let brackets = PYTHON.replace(", ", ", \\\n        ");
    assert_eq!(
        tree(&brackets, Flavor::Python),
        tree(PYTHON, Flavor::Python)
    );
}

/// A commented program and the same one without its comments.
const PAIRS: [(&str, &str); 12] = [
    ("let z = ( // c\n 4)\n", "let z = 4\n"),
    ("let z = \"${( // c\n 5)}\"\n", "let z = \"${5}\"\n"),
    ("let z = |x| => ( // c\n x)\n", "let z = |x| => x\n"),
    (
        "type T = N { a: List // b\n < // c\n int> } | M(fn // d\n (int) // e\n -> int)\n",
        "type T = N { a: List<int> } | M(fn(int) -> int)\n",
    ),
    (
        "effect E { get: fn // c\n (int) -> // d\n int }\n",
        "effect E { get: fn(int) -> int }\n",
    ),
    (
        "fn f(g) -> int ! // [c]\n e = g()\n",
        "fn f(g) -> int !e = g()\n",
    ),
    (
        "type T = N(int, // right\n string)\n",
        "type T = N(int, string)\n",
    ),
    (
        "fn f(n) = match n { - // c\n 1 => 2 _ => 3 }\n",
        "fn f(n) = match n { -1 => 2 _ => 3 }\n",
    ),
    (
        "let z = -( // c\n 9223372036854775808)\n",
        "let z = -9223372036854775808\n",
    ),
    ("import a::b:: // {\n *\n", "import a::b::*\n"),
    ("import a::b:: // *\n { c }\n", "import a::b::{ c }\n"),
    (
        "type T = R { f: fn (int) -> List< int > }\n",
        "type T = R { f: fn(int) -> List<int> }\n",
    ),
];

/// The comment-free spelling of each is right on its own, so equality with it cannot hide a shared mistake.
#[test]
fn a_commented_value_is_the_value() {
    for (commented, plain) in PAIRS {
        let expected = tree(plain, Flavor::Default);
        assert!(expected.is_some(), "{plain}");
        assert_eq!(tree(commented, Flavor::Default), expected, "{commented}");
    }
}
