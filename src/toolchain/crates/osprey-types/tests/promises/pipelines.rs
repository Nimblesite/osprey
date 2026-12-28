//! A `map`/`filter` pipeline performs its callbacks' effects where it is run,
//! whatever carried it there and whichever builtin runs it. [BUILTIN-ITER]
use super::{accepted, errors, refused};
use osprey_syntax::Flavor::Default;

/// How a program states and runs `PIPELINE`: declarations, then the body of
/// `main`. The last word is always the number the program prints.
const CARRIERS: &[(&str, &str, &str)] = &[
    ("in place", "", "listLength(toList(PIPELINE))"),
    ("a pipe", "", "listLength(PIPELINE |> toList)"),
    ("a method", "", "let it = PIPELINE\n listLength(it.toList())"),
    ("two names", "", "let a = PIPELINE\n let b = a\n listLength(toList(b))"),
    ("a second map", "", "listLength(toList(map(PIPELINE, fn(x) => 1)))"),
    ("a filter", "", "listLength(toList(filter(PIPELINE, fn(x) => true)))"),
    ("a fold", "", "fold(PIPELINE, 0, fn(n, x) => wrapAdd(n, 1))"),
    ("a loop", "", "forEach(PIPELINE, fn(x) => print(\"x\"))\n 1"),
    ("a field", "", "let r = { it: PIPELINE }\n listLength(toList(r.it))"),
    ("a payload", "", "match Success { value: PIPELINE } {\n Success { value } => listLength(toList(value))\n Error { message } => 0 }"),
    ("an element", "", "match [PIPELINE][0] {\n Success { value } => listLength(toList(value))\n Error { message } => 0 }"),
    ("a branch", "", "let it = if listLength([1]) > 0 { PIPELINE } else { map(range(0, 1), fn(i) => 1) }\n listLength(toList(it))"),
    ("a lambda's answer", "", "let f = fn() => PIPELINE\n listLength(toList(f()))"),
    ("a captured name", "", "let it = PIPELINE\n let f = fn() => listLength(toList(it))\n f()"),
    ("a function's answer", "fn make() = PIPELINE\n", "listLength(toList(make()))"),
    ("a parameter", "fn count(it) = listLength(toList(it))\n", "count(PIPELINE)"),
    ("a parameter by name", "fn count(it) = listLength(toList(it))\n", "count(it: PIPELINE)"),
    ("a folded parameter", "fn count(it) = fold(it, 0, fn(n, x) => wrapAdd(n, 1))\n", "count(PIPELINE)"),
    ("a looped parameter", "fn each(it) = forEach(it, fn(x) => print(\"x\"))\n", "each(PIPELINE)\n 1"),
    ("a parameter mapped again", "fn count(it) = listLength(toList(map(it, fn(x) => 1)))\n", "count(PIPELINE)"),
    ("a parameter handed back", "fn same(it) = it\n", "listLength(toList(same(PIPELINE)))"),
    ("a parameter's field", "fn count(r) = listLength(toList(r.it))\n", "count({ it: PIPELINE })"),
    ("a parameter's element", "fn count(r) = match r[0] {\n Success { value } => listLength(toList(value))\n Error { message } => 0 }\n", "count([PIPELINE])"),
    ("three calls deep", "fn a(it) = listLength(toList(it))\nfn b(it) = a(it)\nfn c(it) = b(it)\n", "c(PIPELINE)"),
    ("a recursion", "fn go(k, it) = match k {\n 0 => listLength(toList(it))\n _ => go(wrapSub(k, 1), it) }\n", "go(3, PIPELINE)"),
    ("a callback", "fn apply(f, x) = f(x)\n", "apply(fn(it) => listLength(toList(it)), PIPELINE)"),
    ("a curried call", "fn later(it) = fn() => listLength(toList(it))\n", "later(PIPELINE)()"),
    ("an operation's answer", "effect Source { source: fn() -> Iterator<int> }\n", "handle Source { source => PIPELINE }\n listLength(toList(perform Source.source()))"),
];

/// Callbacks that perform something, and what the checker must say.
const HOSTILE: &[(&str, &str)] = &[
    (
        "map(range(0, 3), fn(i) => intDiv(10, i))",
        "Nothing handles `Arith.divideByZero`",
    ),
    (
        "map(range(0, 3), fn(i) => i * i)",
        "Nothing handles `Arith.overflow`",
    ),
    (
        "map(range(0, 3), fn(i) => perform Fail.die(i))",
        "Nothing handles `Fail.die`",
    ),
    (
        "filter(range(0, 3), fn(i) => intDiv(10, i) > 1)",
        "Nothing handles `Arith.divideByZero`",
    ),
    (
        "filter(range(0, 3), fn(i) => perform Fail.die(i) > 1)",
        "Nothing handles `Fail.die`",
    ),
    (
        "map(map(range(0, 3), fn(i) => intDiv(10, i)), fn(i) => 1)",
        "Nothing handles `Arith.divideByZero`",
    ),
];

const QUIET: &[&str] = &[
    "range(0, 3)",
    "map(range(0, 3), fn(i) => wrapAdd(i, 1))",
    "filter(range(0, 3), fn(i) => i > 1)",
    "filter(map(range(0, 3), fn(i) => wrapMul(i, i)), fn(i) => i > 1)",
];

fn program(declarations: &str, body: &str, pipeline: &str) -> String {
    let text = format!(
        "effect Fail {{ die: fn(int) -> int }}\n{declarations}fn total() = {{\n {body}\n}}\nfn main() = print(\"${{total()}}\")\n"
    );
    text.replace("PIPELINE", pipeline)
}

#[test]
fn a_pipeline_performs_its_callbacks_wherever_it_is_run() {
    for (carrier, declarations, body) in CARRIERS {
        for (pipeline, reason) in HOSTILE {
            let name = format!("{pipeline} through {carrier}");
            refused(
                &name,
                Default,
                &program(declarations, body, pipeline),
                &[reason],
            );
        }
    }
}

#[test]
fn a_pipeline_that_performs_nothing_needs_no_handler() {
    for (carrier, declarations, body) in CARRIERS {
        for pipeline in QUIET {
            let name = format!("{pipeline} through {carrier}");
            accepted(&name, Default, &program(declarations, body, pipeline));
        }
    }
}

/// A handler around the place that makes a pipeline is gone when it runs.
#[test]
fn a_handler_covers_the_run_and_not_the_making() {
    for (handler, call, missing) in [
        (
            "handle Fail { die n => n }",
            "Fail.die",
            "Nothing handles `Fail.die`",
        ),
        (
            "handle Fail as h { die n => n }",
            "h.die",
            "Nothing handles `Fail@",
        ),
    ] {
        for run in [
            "toList(it)",
            "it |> toList",
            "it |> map(fn(x) => x) |> toList",
        ] {
            let made = format!("range(0, 3) |> map(fn(i) => perform {call}(i))");
            let outside = format!(
                "effect Fail {{ die: fn(int) -> int }}\nfn main() = {{\n let it = {{\n {handler}\n {made}\n }}\n let n = {run}\n print(\"${{listLength(n)}}\")\n}}\n"
            );
            refused(&format!("{call} {run}"), Default, &outside, &[missing]);
            let inside = format!(
                "effect Fail {{ die: fn(int) -> int }}\nfn main() = {{\n let n = {{\n {handler}\n let it = {made}\n {run}\n }}\n print(\"${{listLength(n)}}\")\n}}\n"
            );
            accepted(&format!("{call} {run} inside"), Default, &inside);
        }
    }
}

/// A function that declares no effects cannot run a pipeline that has some.
#[test]
fn a_declared_row_counts_the_pipelines_it_runs() {
    for (body, row) in [
        (
            "listLength(toList(map(range(0, n), fn(i) => intDiv(10, i))))",
            "![]",
        ),
        (
            "fold(map(range(0, n), fn(i) => intDiv(10, i)), 0, wrapAdd)",
            "![]",
        ),
    ] {
        let source = format!("fn tens(n: int) -> int {row} = {body}\nfn main() = print(\"x\")\n");
        refused(body, Default, &source, &["performs `Arith.divideByZero`"]);
    }
    let handed =
        "fn run(it: Iterator<int>) -> int ![] = listLength(toList(it))\nfn main() = print(\"x\")\n";
    refused(
        "a handed pipeline",
        Default,
        handed,
        &["unproven effects outside its declared row"],
    );
}

/// An arm over `any` runs only the value whose type it tested.
#[test]
fn an_arm_over_any_runs_only_an_iterator() {
    let program = |argument: &str| {
        "fn count(x: any) = match x {\n it: Iterator<int> => listLength(toList(it))\n _ => 0\n}\nfn main() = print(\"${count(ARGUMENT)}\")\n"
        .replace("ARGUMENT", argument)
    };
    for argument in ["5", "\"a\"", "true", "[1, 2]", "[]", "range(0, 3)"] {
        accepted(argument, Default, &program(argument));
    }
    let hostile = "map(range(0, 3), fn(i) => intDiv(9, i))";
    refused(
        hostile,
        Default,
        &program(hostile),
        &["Nothing handles `Arith.divideByZero`"],
    );
}

/// A consumer given nothing is told its count is wrong, and nothing else. One
/// given its pipeline by name is still a consumer.
#[test]
fn a_consumer_given_nothing_is_refused_for_its_count_alone() {
    for call in ["forEach()", "fold()", "toList()"] {
        let source = format!("fn main() = {{\n let result = {call}\n print(\"x\")\n}}\n");
        let found = errors(call, Default, &source);
        assert_eq!(found.len(), 1, "{call}: {found:#?}");
        assert!(
            found
                .iter()
                .all(|error| error.contains("This call passes 0 arguments")),
            "{call}: {found:#?}"
        );
    }
    // A pipeline is the same consumer's whether it is given by place or by name
    // [CALL-ARGUMENTS], so the division inside it is found either way.
    for given in ["it", "iterator: it"] {
        let source = format!(
            "fn count(it) = listLength(toList({given}))\nfn main() = \
             print(\"${{count(map(range(0, 3), fn(i) => intDiv(10, i)))}}\")\n"
        );
        assert_eq!(
            errors(given, Default, &source),
            [
                "Nothing handles `Arith.divideByZero` at program entry. Wrap the arithmetic in \
              `try` (or `attempt(() => ...)`) and handle the `Result`."
            ],
            "{source}"
        );
    }
}
