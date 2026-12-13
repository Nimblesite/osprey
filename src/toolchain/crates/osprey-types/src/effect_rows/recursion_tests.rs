//! Which functions lie on a reference cycle.
use super::Callees;
use crate::effect_rows::Index;
use std::collections::BTreeSet;

fn cycles_by_name(source: &str) -> BTreeSet<String> {
    let parsed = osprey_syntax::parse_program(source);
    assert_eq!(parsed.errors, []);
    let index = Index::collect(&parsed.program);
    let recursive = Callees::of(&index).recursive();
    let named = index.functions.iter().enumerate();
    named
        .filter(|(id, _)| recursive.contains(id))
        .map(|(_, function)| function.name.clone())
        .collect()
}

#[test]
fn acyclic_chains_have_no_cycle() {
    let cycles = cycles_by_name("fn a()=b()\nfn b()=c()\nfn c()=7\n");
    assert_eq!(cycles, BTreeSet::new());
}

#[test]
fn self_recursion_is_a_cycle() {
    let cycles =
        cycles_by_name("fn count(n)=if n==0 { 0 } else { count(n-1) }\nfn caller()=count(3)\n");
    assert_eq!(cycles, BTreeSet::from(["count".to_owned()]));
}

#[test]
fn mutual_recursion_marks_the_whole_cycle_but_not_its_callers() {
    let cycles = cycles_by_name(
        "fn even(n)=if n==0 { true } else { odd(n-1) }\n\
         fn odd(n)=if n==0 { false } else { middle(n) }\n\
         fn middle(n)=even(n-1)\nfn entry()=even(4)\nfn leaf()=1\n",
    );
    let expected = ["even", "middle", "odd"].map(str::to_owned);
    assert_eq!(cycles, BTreeSet::from(expected));
}

#[test]
fn dotted_calls_close_cycles_like_direct_ones() {
    let cycles = cycles_by_name(
        "fn spin(n: int) -> int = n.spin()\n\
         fn ping(n: int) -> int = n.pong()\nfn pong(n: int) -> int = ping(n)\n\
         fn once(n: int) -> int = n.leaf()\nfn leaf(n: int) -> int = n\n",
    );
    let expected = ["ping", "pong", "spin"].map(str::to_owned);
    assert_eq!(cycles, BTreeSet::from(expected));
}
