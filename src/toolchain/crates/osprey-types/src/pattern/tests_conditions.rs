//! [TYPE-ERROR-LOCATED] A condition that is not a `bool` is named where it is
//! written, once, in every flavor (#513).

use crate::testutil::{accepts, typecheck};
use osprey_syntax::Flavor;

/// A program and the whole of its only error: line, column and message.
type Case = (Flavor, &'static str, (u32, u32), &'static str);

const COMPARE_N: &str =
    "The condition `n` has type `int`, but it must be `bool`. Compare it, for example `n != 0`.";
const COMPARE: &str = "This condition has type `int`, but it must be `bool`. Write a comparison that gives `true` or `false`.";
const CALL: &str = "This call passes `int` for `n`, but `sign` uses `n` as a condition on line 2, so it must be `bool`. Pass a `bool`, or compare `n` in that condition.";

const CASES: &[Case] = &[
    (
        Flavor::Default,
        "fn f(n: int) =\n  if wrapAdd(n, 1) * 2 { 1 } else { 0 }\n",
        (2, 19),
        COMPARE,
    ),
    (Flavor::Default, "let a = 1\nfn f(n: int) = if n { 1 } else { 0 }\n", (2, 18), COMPARE_N),
    (Flavor::Default, "fn f(n: int) =\n  if true { 1 } else {\n    if n { 2 } else { 3 }\n  }\n", (3, 7), COMPARE_N),
    (Flavor::Default, "fn f(n: int) = n ? 1 : 0\n", (1, 15), COMPARE_N),
    (Flavor::Default, "fn f(n: int) = if wrapAdd(n, 1) { 1 } else { 0 }\n", (1, 18), COMPARE),
    (
        Flavor::Default,
        "fn f(s: string) = if s { 1 } else { 0 }\n",
        (1, 21),
        "The condition `s` has type `string`, but it must be `bool`. Write a comparison that gives `true` or `false`.",
    ),
    (
        Flavor::Default,
        "fn f(r: Result<bool, string>) = if r { 1 } else { 0 }\n",
        (1, 35),
        "The condition `r` has type `Result<bool, string>`, but it must be `bool`. Decode the `Result` with `match` first.",
    ),
    (Flavor::Ml, "a = 1\nf : int -> int\nf n = if n => 1 else 0\n", (3, 9), COMPARE_N),
    (Flavor::Python, "a = 1\ndef f(n: int) -> int:\n    if n:\n        return 1\n    else:\n        return 0\n", (3, 7), COMPARE_N),
    (Flavor::Python, "def f(n: int) -> int:\n    return 1 if n else 0\n", (2, 16), COMPARE_N),
    (
        Flavor::Python,
        "def f(b: bool, n: int) -> int:\n    if b:\n        return 1\n    elif n:\n        return 2\n    else:\n        return 0\n",
        (4, 9),
        COMPARE_N,
    ),
    (Flavor::Python, "def f(n: int):\n    return [x for x in range(2) for y in range(2)\n        if n]\n", (3, 11), COMPARE_N),
    (Flavor::TypeScript, "const a = 1;\nconst f = (n: int): int => {\n  if (n) { return 1; }\n  return 0;\n};\n", (3, 6), COMPARE_N),
    (Flavor::TypeScript, "const f = (n: int): int =>\n  n ? 1 : 0;\n", (2, 2), COMPARE_N),
    // Nothing annotates `n`, so the condition fixes it and the call is what is wrong.
    (Flavor::Default, "let a = 1\nfn sign(n) = if n { 1 } else { 0 }\n\nlet r = sign(5)\n", (4, 0), CALL),
    (Flavor::Default, "let a = 1\nfn sign(n) = n ? 1 : 0\n\nlet r = 5 |> sign\n", (4, 0), CALL),
    (Flavor::Ml, "a = 1\nsign n = if n => 1 else 0\n\nr = sign 5\n", (4, 0), CALL),
];

/// How `case` differs from its one expected error, if it does.
fn fault((flavor, source, (line, column), message): &Case) -> Option<String> {
    let errors = typecheck(*flavor, source);
    let found: Vec<_> = errors
        .iter()
        .map(|e| (e.position.map(|p| (p.line, p.column)), e.message.as_str()))
        .collect();
    (found != [(Some((*line, *column)), *message)]).then(|| {
        format!("{flavor} {source:?}:\n  wanted {line}:{column} {message}\n  got {found:?}")
    })
}

#[test]
fn a_condition_that_is_not_bool_is_named_once_where_it_is_written() {
    let faults: Vec<String> = CASES.iter().filter_map(fault).collect();
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn a_bad_condition_argument_is_refused_once_per_parameter() {
    let source = "fn both(a, b) = if a { if b { 1 } else { 2 } } else { 3 }\nlet r = both(1, \"x\")\nlet s = both(true, 2)\nlet t = both(true, false)\n";
    let found: Vec<_> = typecheck(Flavor::Default, source)
        .into_iter()
        .map(|e| {
            (
                e.position.map(|p| p.line),
                e.message.chars().take(38).collect::<String>(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (Some(2), "This call passes `int` for `a`, but `b".to_owned()),
            (Some(2), "This call passes `string` for `b`, but".to_owned()),
            (Some(3), "This call passes `int` for `b`, but `b".to_owned()),
        ]
    );
}

/// The whole of each error: line and message.
fn lines_and_messages(source: &str) -> Vec<(Option<u32>, String)> {
    typecheck(Flavor::Default, source)
        .into_iter()
        .map(|e| (e.position.map(|p| p.line), e.message))
        .collect()
}

#[test]
fn a_condition_reached_through_another_function_names_the_path() {
    const SIGN: &str = "fn sign(n) = if n { 1 } else { 0 }\n";
    let through = |parameter: &str, caller: &str, callee: &str| {
        format!("This call passes `int` for `{parameter}`, but `{caller}` passes `{parameter}` to `{callee}`, which uses it as a condition on line 1, so it must be `bool`. Pass a `bool`, or give `{callee}` a comparison of `{parameter}`.")
    };
    let cases = [
        // Passed on twice: still one error for the one argument.
        (
            "fn twice(v) = wrapAdd(sign(v), sign(v))\nlet r = twice(5)\n",
            vec![(Some(3), through("v", "twice", "sign"))],
        ),
        // Two functions deep: each hop names the function it hands the value to.
        (
            "fn twice(v) = wrapAdd(sign(v), sign(v))\nfn outer(w) = twice(w)\nlet r = outer(5)\n",
            vec![(Some(4), through("w", "outer", "twice"))],
        ),
        // The second parameter is the one passed on; the first is free.
        (
            "fn second(a, b) = wrapAdd(sign(b), a)\nlet r = second(1, 2)\nlet s = second(1, true)\n",
            vec![(Some(3), through("b", "second", "sign"))],
        ),
        // A bool reaches the condition through both hops: nothing to report.
        ("fn twice(v) = sign(v)\nfn outer(w) = twice(w)\nlet r = outer(1 > 0)\n", vec![]),
        // An annotated parameter is wrong where it is passed on, not at its callers.
        (
            "fn twice(v: int) = sign(v)\nlet r = twice(5)\n",
            vec![(
                Some(2),
                "This call passes `int` for `n`, but `sign` uses `n` as a condition on line 1, so it must be `bool`. Pass a `bool`, or compare `n` in that condition.".to_owned(),
            )],
        ),
    ];
    for (rest, wanted) in cases {
        let source = format!("{SIGN}{rest}");
        assert_eq!(lines_and_messages(&source), wanted, "{source}");
    }
}

#[test]
fn boolean_conditions_and_written_matches_keep_their_meaning() {
    for source in [
        "fn sign(n) = if n { 1 } else { 0 }\nlet a = sign(true)\nlet b = sign(1 > 0)\n",
        "fn f(n: int) = if n != 0 { 1 } else { 0 }\n",
        "fn pick(c, x, y) = c ? x : y\nlet a = pick(true, 1, 2)\nlet b = pick(false, \"a\", \"b\")\n",
        // The inner `n` is the lambda's own, so it says nothing about `f`'s parameter.
        "fn f(n) = {\n  let g = fn(n: bool) => if n { 1 } else { 0 }\n  wrapAdd(g(true), n)\n}\nlet r = f(5)\n",
        "fn f(n: int) = match n {\n  0 => 1\n  _ => 2\n}\n",
    ] {
        accepts(Flavor::Default, source);
    }
    let written = typecheck(
        Flavor::Default,
        "fn f(n: int) = match n {\n  true => 1\n  false => 0\n}\n",
    );
    assert!(
        written.iter().any(|e| e.message.contains("do not match")),
        "{written:?}"
    );
    assert!(
        written.iter().all(|e| !e.message.contains("condition")),
        "{written:?}"
    );
}
