//! [ERR-DEADLINE] Patterns the parsers refuse today, checked on the AST: only a
//! name bound strictly inside every alternative counts as a part.
use super::strict_parts;
use osprey_ast::Pattern;

fn rest_only(rest: &str) -> Pattern {
    Pattern::List {
        elements: Vec::new(),
        rest: Some(rest.to_owned()),
    }
}

fn with_prefix(rest: &str) -> Pattern {
    Pattern::List {
        elements: vec![Pattern::Wildcard],
        rest: Some(rest.to_owned()),
    }
}

#[test]
fn only_names_strict_in_every_alternative_are_parts() {
    assert!(
        strict_parts(&rest_only("tail")).is_empty(),
        "`[...tail]` is the whole list"
    );
    assert!(
        strict_parts(&with_prefix("tail")).contains("tail"),
        "`[_, ...tail]` is a part"
    );
    let mixed = Pattern::Or(vec![with_prefix("tail"), rest_only("tail")]);
    assert!(
        strict_parts(&mixed).is_empty(),
        "`[_, ...t] | [...t]` must not descend"
    );
    let both = Pattern::Or(vec![with_prefix("tail"), with_prefix("tail")]);
    assert!(
        strict_parts(&both).contains("tail"),
        "both alternatives take `tail` apart"
    );
    assert!(strict_parts(&Pattern::Binding("whole".to_owned())).is_empty());
}

#[test]
fn top_level_let_and_extern_shadowing_step_builtins_retain_div() {
    use crate::testutil::{bad_with, ok};
    bad_with(
        "let wrapAdd = fn(a, _b) => a\n\
         fn fakeWalk(i: int, n: int) -> int = if i < n { fakeWalk(wrapAdd(i, 1), n) } else { i }\n\
         let f = spawn fakeWalk(0, 10)\n",
        "may run forever",
    );
    bad_with(
        "let satSub = fn(a, _b) => a\n\
         fn fakeDown(i: int) -> int = if i > 0 { fakeDown(satSub(i, 1)) } else { i }\n\
         let f = spawn fakeDown(10)\n",
        "may run forever",
    );
    bad_with(
        "extern fn wrapAdd(a: int, b: int) -> int ![]\n\
         fn fakeExtern(i: int, n: int) -> int = if i < n { fakeExtern(wrapAdd(i, 1), n) } else { i }\n\
         let f = spawn fakeExtern(0, 10)\n",
        "may run forever",
    );
    ok(
        "fn realWalk(i: int, n: int) -> int = if i < n { realWalk(wrapAdd(i, 1), n) } else { i }\n\
        fn realDown(i: int) -> int = if i > 0 { realDown(satSub(i, 1)) } else { i }\n\
        let a = spawn realWalk(0, 10)\n\
        let b = spawn realDown(10)\n",
    );
}

#[test]
fn structural_recursion_tracks_aliases_named_args_assignments_and_local_handlers() {
    use crate::testutil::{bad_with, ok};
    ok("fn count(xs: List<int>) -> int = match xs {\n\
            [_, ...tail] => { type Tag = Marked\n let next = tail\n wrapAdd(1, count(xs: next)) }\n\
            _ => 0\n}\nlet f = spawn count([1, 2, 3])\n");
    bad_with(
        "fn stall(xs: List<int>) -> int = {\n\
            mut cur = xs\n\
            match xs {\n[_, ...tail] => { cur = tail\n stall(cur) }\n_ => 0\n}\n}\n\
         let f = spawn stall([1, 2])\n",
        "may run forever",
    );
}

/// A bounded recursion is proved finite in every flavor: ML once hid the
/// comparison in an anchor block, so `spawn` refused what Default accepted.
#[test]
fn a_bounded_walk_spawns_in_every_flavor() {
    use crate::testutil::{accepts, typecheck};
    use osprey_syntax::Flavor;
    accepts(
        Flavor::Ml,
        "realWalk : (int, int) -> int\n\
         realWalk (i, n) = if i < n => realWalk (wrapAdd (i, 1), n) else i\n\
         realDown : int -> int\n\
         realDown i = if i > 0 => realDown (satSub (i, 1)) else i\n\
         a = spawn (realWalk (0, 10))\n\
         b = spawn (realDown 10)\n",
    );
    let unbounded = typecheck(
        Flavor::Ml,
        "walk : (int, int) -> int\n\
         walk (i, n) = if i < n => walk (i, n) else i\n\
         a = spawn (walk (0, 10))\n",
    );
    assert!(
        unbounded
            .iter()
            .any(|e| e.message.contains("may run forever")),
        "{unbounded:?}"
    );
}
