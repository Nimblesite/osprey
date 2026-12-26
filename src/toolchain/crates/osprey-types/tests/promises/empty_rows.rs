//! A program with an empty effect row leaves nothing unhandled. [EFFECTS-ROW]
//!
//! `boom` performs an effect or raises a fault. Each way hands it to the place
//! that runs it through something else: data, another function, a task, a
//! handler arm or C. Without a handler every one must be refused, and with the
//! right handler around the run most must be accepted, so a checker that
//! refuses all of them does not pass.
use super::{accepted, refused};
use osprey_syntax::Flavor::Default;

/// Where a handler around `run` reaches.
#[derive(PartialEq)]
enum Reach {
    Everything,
    /// A task may ask the handler outside it for a value, but a fault is no
    /// question: it cannot cross out of the task.
    Values,
    Nothing,
}
use Reach::{Everything, Nothing, Values};

/// What `boom` can do: how it is written, how `go` runs it with an answer, and
/// whether that answer is a value the performer waits for.
const DEEDS: &[(&str, &str, &str, bool)] = &[
    (
        "an effect",
        "perform Fail.die(k)",
        "{\n handle Fail { die n => n }\n work()\n}",
        true,
    ),
    (
        "a fault",
        "intDiv(10, k)",
        "match try work() {\n Success { value } => value\n Error { message } => 0\n}",
        false,
    ),
];

const LATER: &str = "extern fn later(f: fn(int) -> int) -> int ![]";

/// A way to run `boom`, and where a handler around it reaches.
const WAYS: &[(&str, &str, &str, Reach)] = &[
    ("by its name", "", "boom(0)", Everything),
    ("under another name", "", "{\n let f = boom\n f(0)\n}", Everything),
    ("in a closure", "", "{\n let f = fn() => boom(0)\n f()\n}", Everything),
    ("in a closure's closure", "", "{\n let f = fn() => fn() => boom(0)\n let g = f()\n g()\n}", Everything),
    ("as an argument", "fn run(f: fn(int) -> int) -> int = f(0)", "run(boom)", Everything),
    ("through two functions", "fn run(f) = f(0)\nfn pass(f) = run(f)", "pass(boom)", Everything),
    ("returned by a function", "fn give() = boom", "{\n let f = give()\n f(0)\n}", Everything),
    ("through a generic function", "fn same<T>(x: T) -> T = x", "{\n let f = same(boom)\n f(0)\n}", Everything),
    ("from a list", "", "match [boom] {\n [f, ..._] => f(0)\n _ => 0\n}", Everything),
    ("from a record", "", "{\n let r = { f: boom }\n r.f(0)\n}", Everything),
    ("from a Result", "", "match Success { value: boom } {\n Success { value } => value(0)\n Error { message } => 0\n}", Everything),
    ("from one of two paths", "fn calm(k: int) -> int = k", "{\n let f = if true { calm } else { boom }\n f(0)\n}", Everything),
    ("in every item of a list", "", "foldList([0, 1], 0, fn(sum, k) => wrapAdd(sum, boom(k)))", Everything),
    ("in a task", "", "await(spawn boom(0))", Values),
    ("in a task's closure", "", "{\n let f = fn() => boom(0)\n await(spawn f())\n}", Values),
    ("in a handler arm", "effect Ask { ask: fn() -> int }", "{\n handle Ask { ask => boom(0) }\n perform Ask.ask()\n}", Everything),
    ("from C", LATER, "later(boom)", Nothing),
    ("from C, in a closure", LATER, "later(fn(k: int) => boom(k))", Nothing),
    ("from C, under C's other name", LATER, "{\n let g = later\n g(boom)\n}", Nothing),
    ("from C, called out of a list", LATER, "match [later] {\n [g, ..._] => g(boom)\n _ => 0\n}", Nothing),
    ("from C, called out of a record", LATER, "{\n let r = { go: later }\n r.go(boom)\n}", Nothing),
    ("from C, called out of a Result", LATER, "match Success { value: later } {\n Success { value } => value(boom)\n Error { message } => 0\n}", Nothing),
    ("from C, called by a function", "extern fn later(f: fn(int) -> int) -> int ![]\nfn give(f: fn(int) -> int) = later(f)", "give(boom)", Nothing),
    ("from C, handed to a function with C's own", "extern fn later(f: fn(int) -> int) -> int ![]\nfn both(g, f) = g(f)", "both(later, boom)", Nothing),
    ("from C, out of a file's record", "extern fn later(f: fn(int) -> int) -> int ![]\nlet held = { go: later }\nfn given(r) = r.go(boom)", "given(held)", Nothing),
    ("from C, out of a file's list", "extern fn later(f: fn(int) -> int) -> int ![]\nlet held = [later]", "match held {\n [g, ..._] => g(boom)\n _ => 0\n}", Nothing),
    ("from C, out of a file's Result", "extern fn later(f: fn(int) -> int) -> int ![]\nlet held = Success { value: later }", "match held {\n Success { value } => value(boom)\n Error { message } => 0\n}", Nothing),
    ("from C, named twice", LATER, "{\n let f = boom\n let g = f\n later(g)\n}", Nothing),
];

/// Everything the checker says of an effect or a fault that nothing answers.
const UNANSWERED: &[&str] = &[
    "Nothing handles",
    "outside its declared row",
    "which its declared effects do not include",
    "no handler crosses into the new fiber",
    "C callback",
    "unhandled",
    "The `spawn` body",
];

/// `go` allows `div`, because `await` may wait forever.
fn program(deed: &str, extra: &str, run: &str, answer: &str) -> String {
    format!(
        "effect Fail {{ die: fn(int) -> int }}\nfn boom(k: int) -> int = {deed}\n{extra}\nfn work() = {run}\nfn go() -> int ![div] = {answer}\nfn main() = print(\"${{go()}}\")\n"
    )
}

#[test]
fn an_empty_row_hides_no_effect_and_no_fault() {
    for (what, deed, _, _) in DEEDS {
        for (way, extra, run, _) in WAYS {
            let source = program(deed, extra, run, "work()");
            refused(&format!("{what} {way}"), Default, &source, UNANSWERED);
        }
    }
}

#[test]
fn an_answer_around_the_run_empties_the_row_where_it_reaches() {
    for (what, deed, answer, is_value) in DEEDS {
        for (way, extra, run, reach) in WAYS {
            let name = format!("{what} {way}, answered");
            let source = program(deed, extra, run, answer);
            if *reach == Everything || *reach == Values && *is_value {
                accepted(&name, Default, &source);
            } else {
                refused(&name, Default, &source, UNANSWERED);
            }
        }
    }
}

/// Where a function can be kept, with `C` for the function.
const PLACES: &[(&str, &str)] = &[
    ("by itself", "C"),
    ("a list", "[C]"),
    ("a list in a list", "[[C]]"),
    ("a record", "{ f: C }"),
    ("a list in a record", "{ f: [C] }"),
    ("a Result", "Success { value: C }"),
    ("a record in a Result", "Success { value: { f: C } }"),
    ("a Result that a lookup gives", "listGet([C], 0)"),
    ("a task", "spawn (C)"),
    ("one of two paths", "if true { C } else { fn() => 1 }"),
    ("another function", "fn() => C"),
    ("a list another function makes", "fn() => [C]"),
];

#[test]
fn a_static_handler_lets_no_unfinished_work_out() {
    for (place, holds) in PLACES {
        let program = |work: &str| {
            format!(
                "static effect Signal {{ read: fn() -> int }}\nfn count() = perform Signal.read()\nfn main() = {{\n let kept = {{\n handle static Signal {{ read => 1 }}\n {}\n }}\n print(\"x\")\n}}\n",
                holds.replace('C', work)
            )
        };
        let escape = &["returns deferred work requiring Signal.read"];
        refused(place, Default, &program("fn() => count()"), escape);
        accepted(place, Default, &program("fn() => 2"));
    }
}

/// `R.f` promises to do nothing. A function that performs is put in one, and
/// the record is kept in a place where nothing calls it.
#[test]
fn a_field_with_an_empty_row_takes_no_function_that_performs() {
    // The places after these make the record only when they are called.
    for (place, holds) in PLACES.iter().take(9) {
        for handled in ["", "handle E { go k => k }\n "] {
            let program = |stored: &str| {
                format!(
                    "effect E {{ go: fn(int) -> int }}\ntype R = {{ f: fn(int) -> int ![] }}\nfn calm(k: int) -> int = k\nfn bad(k: int) -> int = perform E.go(k)\nfn maker(g: fn(int) -> int) = {}\nfn main() = {{\n {handled}let kept = maker({stored})\n print(\"x\")\n}}\n",
                    holds.replace('C', "R { f: g }")
                )
            };
            let row = &["The field `f` of `R` allows only the effects ![]"];
            refused(place, Default, &program("bad"), row);
            accepted(place, Default, &program("calm"));
        }
    }
}

#[test]
fn an_answer_to_one_operation_leaves_the_others() {
    let two = "effect Two { one: fn() -> int\n other: fn() -> int }\nfn go() -> int ![] = {\n handle Two { one => 1 }\n wrapAdd(perform Two.one(), perform Two.other())\n}\n";
    refused("half a handler", Default, two, UNANSWERED);
    let fault = "effect Fail { die: fn(int) -> int }\nfn go(a: int) -> int ![] = match try perform Fail.die(a) {\n Success { value } => value\n Error { message } => 0\n}\n";
    refused("try around an effect", Default, fault, UNANSWERED);
}
