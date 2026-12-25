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
    flavored(Flavor::Default, source)
}

/// The whole of each error of a program in `flavor`: line and message.
fn flavored(flavor: Flavor, source: &str) -> Vec<(Option<u32>, String)> {
    typecheck(flavor, source)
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
    let far = |parameter: &str, caller: &str, holder: &str, first: &str| {
        format!("This call passes `int` for `{parameter}`, but `{caller}` passes `{parameter}` on to `{holder}` (through `{first}`), which uses it as a condition on line 1, so it must be `bool`. Pass a `bool`, or give `{first}` a comparison of `{parameter}`.")
    };
    let cases = [
        // Passed on twice: still one error for the one argument.
        (
            "fn twice(v) = wrapAdd(sign(v), sign(v))\nlet r = twice(5)\n",
            vec![(Some(3), through("v", "twice", "sign"))],
        ),
        // Two functions deep: the function that holds the condition is named,
        // and the one the value is handed to first.
        (
            "fn twice(v) = wrapAdd(sign(v), sign(v))\nfn outer(w) = twice(w)\nlet r = outer(5)\n",
            vec![(Some(4), far("w", "outer", "sign", "twice"))],
        ),
        // Three deep: still the holder and the first hop, never a function between.
        (
            "fn twice(v) = sign(v)\nfn outer(w) = twice(w)\nfn outermost(x) = outer(x)\nlet r = outermost(5)\nlet s = outer(5)\nlet t = twice(5)\n",
            vec![
                (Some(5), far("x", "outermost", "sign", "outer")),
                (Some(6), far("w", "outer", "sign", "twice")),
                (Some(7), through("v", "twice", "sign")),
            ],
        ),
        // Two parameters share one type before either is handed on: the one
        // passed is the one named, whichever comes first.
        (
            "fn pair(a, b) = {\n  let same = [a, b]\n  sign(b)\n}\nlet r = pair(true, 2)\n",
            vec![(Some(6), through("b", "pair", "sign"))],
        ),
        (
            "fn pair(a, b) = {\n  let same = [a, b]\n  sign(a)\n}\nlet r = pair(2, true)\n",
            vec![(Some(6), through("a", "pair", "sign"))],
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

/// The error a call gets for passing `passed` where `function` matches its
/// parameter against `true` or `false` in the code that starts on `line`.
fn matched(passed: &str, parameter: &str, function: &str, line: u32) -> String {
    format!("This call passes `{passed}` for `{parameter}`, but `{function}` matches `{parameter}` against `true` or `false` at or after line {line}, so it must be `bool`. Pass a `bool`, or compare `{parameter}` in that `match`.")
}

#[test]
fn a_written_match_on_true_or_false_names_the_parameter_at_the_call() {
    const PICK: &str = "fn pick(flag) = match flag {\n  true => 1\n  false => 0\n}\n";
    let cases = [
        // The issue's shape: three parameters, the first one matched.
        (
            "fn choose(flag, a, b) = match flag {\n  true => a\n  false => b\n}\nlet r = choose(3, 1, 2)\n".to_owned(),
            vec![(Some(5), matched("int", "flag", "choose", 1))],
        ),
        (format!("{PICK}let r = pick(\"x\")\n"), vec![(Some(5), matched("string", "flag", "pick", 1))]),
        // Each call is refused on its own line; a bool between them is not.
        (
            format!("{PICK}let r = pick(3)\nlet s = pick(true)\nlet t = pick(2.5)\n"),
            vec![(Some(5), matched("int", "flag", "pick", 1)), (Some(7), matched("float", "flag", "pick", 1))],
        ),
        // `false` first, and one literal beside a wildcard, fix the parameter the same way.
        (
            "fn pick(flag) = match flag {\n  false => 0\n  true => 1\n}\nlet r = pick(3)\n".to_owned(),
            vec![(Some(5), matched("int", "flag", "pick", 1))],
        ),
        (
            "fn pick(flag) = match flag {\n  true => 1\n  _ => 0\n}\nlet r = pick(3)\n".to_owned(),
            vec![(Some(5), matched("int", "flag", "pick", 1))],
        ),
        // The match is a `let` inside the body: its statement's line is named.
        (
            "fn pick(first, flag) = {\n  let k = match flag {\n    true => 1\n    false => 0\n  }\n  wrapAdd(k, first)\n}\nlet r = pick(1, 3)\n".to_owned(),
            vec![(Some(8), matched("int", "flag", "pick", 2))],
        ),
        // The match closes the body: its own line is named.
        (
            "fn pick(first, flag) = {\n  let k = 1\n  match flag {\n    true => wrapAdd(k, first)\n    false => 0\n  }\n}\nlet r = pick(1, 3)\n".to_owned(),
            vec![(Some(8), matched("int", "flag", "pick", 3))],
        ),
        // A match has no position of its own: one that starts a line below
        // its declaration is named by the declaration's line, hence "at or after".
        (
            "fn pick(flag) =\n  match flag {\n    true => 1\n    false => 0\n  }\nlet r = pick(3)\n".to_owned(),
            vec![(Some(6), matched("int", "flag", "pick", 1))],
        ),
        // Inside a lambda the parameter is still the function's.
        (
            "fn pick(flag) = {\n  let g = fn(x) => match flag {\n    true => x\n    false => 0\n  }\n  g(1)\n}\nlet r = pick(3)\n".to_owned(),
            vec![(Some(8), matched("int", "flag", "pick", 2))],
        ),
        // A function that matches and hands on reports its own match, once.
        (
            format!("{PICK}fn again(flag) = match flag {{\n  true => pick(flag)\n  false => 0\n}}\nlet r = again(5)\n"),
            vec![(Some(9), matched("int", "flag", "again", 5))],
        ),
        // Handed on: the caller's caller hears the path to the match.
        (
            format!("{PICK}fn outer(w) = pick(w)\nlet r = outer(5)\n"),
            vec![(
                Some(6),
                "This call passes `int` for `w`, but `outer` passes `w` to `pick`, which matches it against `true` or `false` at or after line 1, so it must be `bool`. Pass a `bool`, or give `pick` a comparison of `w`.".to_owned(),
            )],
        ),
        // A bool, a comparison and a match on numbers are all fine.
        (format!("{PICK}let r = pick(true)\nlet s = pick(1 > 0)\n"), vec![]),
        ("fn f(n) = match n {\n  0 => 1\n  _ => 2\n}\nlet r = f(5)\n".to_owned(), vec![]),
    ];
    for (source, wanted) in cases {
        assert_eq!(lines_and_messages(&source), wanted, "{source}");
    }
}

#[test]
fn a_written_match_names_the_parameter_in_every_flavor_that_has_one() {
    let cases = [
        (
            Flavor::Ml,
            "pick flag = match flag\n    true => 1\n    false => 0\n\nr = pick 3\n",
            vec![(Some(5), matched("int", "flag", "pick", 1))],
        ),
        (
            Flavor::Ml,
            "a = 1\npick flag =\n    match flag\n        true => 1\n        false => 0\n\nr = pick 3\n",
            vec![(Some(7), matched("int", "flag", "pick", 3))],
        ),
        (Flavor::Ml, "pick flag = match flag\n    true => 1\n    false => 0\n\nr = pick (1 > 0)\n", vec![]),
        (
            Flavor::Python,
            "def pick(flag):\n    match flag:\n        case True:\n            return 1\n        case False:\n            return 0\n\nr = pick(3)\n",
            vec![(Some(8), matched("int", "flag", "pick", 2))],
        ),
        (
            Flavor::Python,
            "def pick(flag):\n    match flag:\n        case True:\n            return 1\n        case False:\n            return 0\n\nr = pick(True)\n",
            vec![],
        ),
    ];
    for (flavor, source, wanted) in cases {
        assert_eq!(flavored(flavor, source), wanted, "{flavor} {source}");
    }
}

#[test]
fn a_named_argument_reaches_the_condition_message_too() {
    const SIGN: &str = "fn sign(n) = if n { 1 } else { 0 }\n";
    const BOTH: &str = "fn both(a, b) = if a { if b { 1 } else { 2 } } else { 3 }\n";
    let direct = |passed: &str, parameter: &str, function: &str| {
        format!("This call passes `{passed}` for `{parameter}`, but `{function}` uses `{parameter}` as a condition on line 1, so it must be `bool`. Pass a `bool`, or compare `{parameter}` in that condition.")
    };
    let through = "This call passes `int` for `v`, but `twice` passes `v` to `sign`, which uses it as a condition on line 1, so it must be `bool`. Pass a `bool`, or give `sign` a comparison of `v`.".to_owned();
    let cases = [
        (format!("{SIGN}let r = sign(n: 5)\n"), vec![(Some(2), direct("int", "n", "sign"))]),
        // A literal reads as the type it would have: `int`, `float`, `string`.
        (
            format!("{SIGN}let r = sign(n: 2.5)\nlet s = sign(2.5)\nlet t = sign(n: \"x\")\n"),
            vec![
                (Some(2), direct("float", "n", "sign")),
                (Some(3), direct("float", "n", "sign")),
                (Some(4), direct("string", "n", "sign")),
            ],
        ),
        (format!("{SIGN}let r = sign(n: true)\nlet s = sign(n: 1 > 0)\n"), vec![]),
        // Named out of order: each argument is held to its own parameter.
        (
            format!("{BOTH}let r = both(b: \"x\", a: true)\nlet s = both(b: false, a: 1)\nlet t = both(b: true, a: false)\n"),
            vec![(Some(2), direct("string", "b", "both")), (Some(3), direct("int", "a", "both"))],
        ),
        // Handed on by name, then called by position and by name.
        (format!("{SIGN}fn twice(v) = sign(n: v)\nlet r = twice(5)\n"), vec![(Some(3), through.clone())]),
        (format!("{SIGN}fn twice(v) = sign(n: v)\nlet r = twice(v: 5)\n"), vec![(Some(3), through)]),
        (format!("{SIGN}fn twice(v) = sign(n: v)\nlet r = twice(v: true)\n"), vec![]),
        // The second of two, handed on by name: the first stays free.
        (
            format!("{BOTH}fn second(x, y) = both(b: y, a: true)\nlet r = second(1, 2)\nlet s = second(\"x\", false)\n"),
            vec![(
                Some(3),
                "This call passes `int` for `y`, but `second` passes `y` to `both`, which uses it as a condition on line 1, so it must be `bool`. Pass a `bool`, or give `both` a comparison of `y`.".to_owned(),
            )],
        ),
        // A written match reached by name.
        (
            "fn pick(flag) = match flag {\n  true => 1\n  false => 0\n}\nfn outer(w) = pick(flag: w)\nlet r = outer(w: 5)\nlet s = pick(flag: 5)\n".to_owned(),
            vec![
                (
                    Some(6),
                    "This call passes `int` for `w`, but `outer` passes `w` to `pick`, which matches it against `true` or `false` at or after line 1, so it must be `bool`. Pass a `bool`, or give `pick` a comparison of `w`.".to_owned(),
                ),
                (Some(7), matched("int", "flag", "pick", 1)),
            ],
        ),
    ];
    for (source, wanted) in cases {
        assert_eq!(lines_and_messages(&source), wanted, "{source}");
    }
}

#[test]
fn a_condition_reached_through_another_function_names_the_path_in_every_flavor() {
    let through = |line: u32| {
        format!("This call passes `int` for `v`, but `twice` passes `v` to `sign`, which uses it as a condition on line {line}, so it must be `bool`. Pass a `bool`, or give `sign` a comparison of `v`.")
    };
    let far = |line: u32| {
        format!("This call passes `int` for `w`, but `outer` passes `w` on to `sign` (through `twice`), which uses it as a condition on line {line}, so it must be `bool`. Pass a `bool`, or give `twice` a comparison of `w`.")
    };
    let cases = [
        (
            Flavor::Ml,
            "sign n = if n => 1 else 0\ntwice v = sign v\nouter w = twice w\n\nr = twice 5\ns = outer 5\nt = outer (1 > 0)\n",
            vec![(Some(5), through(1)), (Some(6), far(1))],
        ),
        (
            Flavor::Python,
            "def sign(n):\n    return 1 if n else 0\n\ndef twice(v):\n    return sign(v)\n\ndef outer(w):\n    return twice(w)\n\nr = twice(5)\ns = outer(5)\nt = outer(True)\n",
            vec![(Some(10), through(2)), (Some(11), far(2))],
        ),
        (
            Flavor::TypeScript,
            "function sign(n) {\n  return n ? 1 : 0;\n}\nfunction twice(v) {\n  return sign(v);\n}\nfunction outer(w) {\n  return twice(w);\n}\nconst r = twice(5);\nconst s = outer(5);\nconst t = outer(true);\n",
            vec![(Some(10), through(2)), (Some(11), far(2))],
        ),
    ];
    for (flavor, source, wanted) in cases {
        assert_eq!(flavored(flavor, source), wanted, "{flavor} {source}");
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
