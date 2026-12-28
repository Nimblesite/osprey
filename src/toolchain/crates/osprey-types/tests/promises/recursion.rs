//! A recursion that is accepted ends for every argument. [ERR-DEADLINE-RECURSION]
//!
//! `osprey-cli/tests/fiber_suite/accepted_recursion_ends.rs` runs recursions
//! over one shrinking value. These take two lists apart, where each call may
//! pass a different one back, and hide what they pass back in other ways.
use super::{accepted, errors, refused, some};
use osprey_syntax::Flavor::{Default, Ml};
use std::collections::HashSet;

const FOREVER: &[&str] = &["may run forever", "Osprey cannot prove that"];

/// One call's arguments, or `None` when the recursion stops there.
type Next = Option<(i64, i64)>;

/// Whether `next` stops from every start.
fn ends(starts: &[(i64, i64)], next: impl Fn(i64, i64) -> Next) -> bool {
    starts.iter().all(|&start| {
        let mut seen = HashSet::new();
        let mut at = Some(start);
        while let Some((n, m)) = at {
            if !seen.insert((n, m)) {
                return false;
            }
            at = next(n, m);
        }
        true
    })
}

/// The length of an argument, from the lengths of the two lists.
type Length = fn(i64, i64) -> i64;

/// What a call passes for a list, and the length it has. `n` is the length of
/// `xs`, `m` of `ys`; `t` and `u` are their tails, and `None` when the pattern
/// that names one was not taken.
const LISTS: &[(&str, Length)] = &[
    ("xs", |n, _| n),
    ("ys", |_, m| m),
    ("t", |n, _| n - 1),
    ("u", |_, m| m - 1),
    ("[1]", |_, _| 1),
    ("[1, 2]", |_, _| 2),
    ("listPrepend(1, t)", |n, _| n),
    ("[]", |_, _| 0),
];

#[test]
fn a_recursion_over_lists_is_accepted_only_when_it_ends() {
    // No argument here is longer than 2, so lengths up to 3 show every circle.
    let lengths: Vec<(i64, i64)> = (0..=3).flat_map(|n| (0..=3).map(move |m| (n, m))).collect();
    let (mut taken, mut circling, mut wrong) = (0, 0, Vec::new());
    for (first, one) in LISTS {
        for (second, two) in LISTS {
            for (third, three) in LISTS {
                for (fourth, four) in LISTS {
                    if [third, fourth].iter().any(|text| text.contains('t')) {
                        continue;
                    }
                    let source = format!(
                        "fn go(xs: List<int>, ys: List<int>) -> int ![div] = match ys {{\n    [_, ...u] => match xs {{\n        [_, ...t] => go({first}, {second})\n        _ => go({third}, {fourth})\n    }}\n    _ => 0\n}}\nfn run(a: List<int>, b: List<int>) -> int ![] = go(a, b)\n"
                    );
                    let stops = ends(&lengths, |n, m| match (n, m) {
                        (_, 0) => None,
                        (0, _) => Some((three(n, m), four(n, m))),
                        _ => Some((one(n, m), two(n, m))),
                    });
                    let found = errors("a recursion over lists", Default, &source);
                    taken += usize::from(found.is_empty());
                    circling += usize::from(!stops);
                    if found.is_empty() && !stops {
                        wrong.push(source);
                    }
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} endless recursions are accepted, such as\n{}",
        wrong.len(),
        some(&wrong)
    );
    assert!(
        taken > 20 && circling > 300,
        "{taken} accepted and {circling} endless recursions are too few to say anything"
    );
}

/// `...rest` with nothing before it is the whole list. The default flavor has
/// no spelling for it.
const WHOLE_TAILS: &[(&str, &str)] = &[
    ("alone", "go : List<int> -> int\ngo xs = match xs\n    [...rest] => go rest\n\nf = spawn (go [1])\n"),
    ("in one alternative", "go : List<int> -> int\ngo xs = match xs\n    [_, ...rest] | [...rest] => go rest\n\nf = spawn (go [1])\n"),
    ("after the empty list", "go : List<int> -> int\ngo xs = match xs\n    [] => 0\n    [...rest] => go rest\n\nf = spawn (go [1])\n"),
];

/// Endless recursions that hide what they pass back.
const HIDDEN: &[(&str, &str)] = &[
    ("a tail renamed to the whole", "fn go(xs: List<int>) -> int = match xs {\n [_, ...rest] => { let rest = xs\n go(rest) }\n _ => 0\n}\nlet f = spawn go([1])"),
    ("a part or the whole, whichever matched", "type Nat = Zero | Next { n: Nat }\nfn go(x: Nat) -> int = match x {\n Next(m) | m => go(m)\n}\nlet f = spawn go(Zero)"),
    ("a smaller call beside one in an arm", "effect Ask { ask: fn() -> int }\nfn go(xs: List<int>) -> int = match xs {\n [_, ...t] => {\n handle Ask { ask => go(xs) }\n wrapAdd(perform Ask.ask(), go(t))\n }\n _ => 0\n}\nlet f = spawn go([1])"),
    ("inside a handler", "effect Ask { ask: fn() -> int }\nfn go(n: int) -> int = {\n handle Ask { ask => 1 }\n go(n)\n}\nlet f = spawn go(1)"),
    ("from an arm of a handler", "effect Ask { ask: fn() -> int }\nfn go(n: int) -> int = {\n handle Ask { ask => go(n) }\n perform Ask.ask()\n}\nlet f = spawn go(1)"),
    ("the first argument here, the second there", "type Nat = Zero | Next { n: Nat }\nfn go(x: Nat, y: Nat) -> int = match x {\n Zero => match y {\n Zero => 0\n Next { n } => go(Next { n: Zero }, n)\n }\n Next { n } => go(n, Next { n: Zero })\n}\nlet f = spawn go(Zero, Next { n: Zero })"),
    ("the payload of Success, which may be the value itself", "type P = P { n: int }\nfn go(p: P) -> int = match p {\n Success { value } => go(value)\n Error { message } => 0\n}\nlet f = spawn go(P { n: 1 })"),
    ("Success over an erased value", "fn go(x: any) -> int = match x {\n Success { value } => go(value)\n _ => 0\n}\nlet f = spawn go(3)"),
    ("a record taken apart and passed whole", "fn go(x: {n: int}) -> int = match x {\n { n, .. } => go(x)\n}\nlet f = spawn go({n: 3})"),
    ("named arguments in another order", "type Nat = Zero | Next { n: Nat }\nfn go(x: Nat, k: int) -> int = match x {\n Zero => k\n Next { n } => match k > 0 {\n true => go(x: n, k: 1)\n false => go(k: 1, x: x)\n }\n}\nlet f = spawn go(Next { n: Zero }, 0)"),
    ("two functions in turn", "fn a(n: int) -> int = b(n)\nfn b(n: int) -> int = a(n)\nlet f = spawn a(1)"),
    ("two functions through a third", "fn twice(f: fn(int) -> int, n: int) -> int = f(n)\nfn a(n: int) -> int = twice(b, n)\nfn b(n: int) -> int = twice(a, n)\nlet f = spawn a(1)"),
    ("a function handed to itself", "fn w(f, x) = f(f, x)\nlet f = spawn w(w, 1)"),
    ("a step the program renamed", "let wrapAdd = fn(a, _b) => a\nfn go(i: int, n: int) -> int = if i < n { go(wrapAdd(i, 1), n) } else { i }\nlet f = spawn go(0, 9)"),
];

#[test]
fn a_recursion_that_hides_its_circle_is_refused() {
    for (name, source) in HIDDEN {
        refused(name, Default, source, FOREVER);
    }
    for (name, source) in WHOLE_TAILS {
        refused(name, Ml, source, FOREVER);
    }
    accepted("a strict tail", Ml, "go : List<int> -> int\ngo xs = match xs\n    [_, ...rest] => go rest\n    _ => 0\n\nf = spawn (go [1])\n");
    accepted("a tail under another name", Default, "fn go(xs: List<int>) -> int = match xs {\n [_, ...rest] => { let next = rest\n go(xs: next) }\n _ => 0\n}\nlet f = spawn go([1])");
}
