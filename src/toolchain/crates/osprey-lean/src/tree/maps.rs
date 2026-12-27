//! What may build a `List (String × T)`, which is a `BTreeMap<String, T>` in Rust. The map is sorted and holds a name
//! once; Lean's list keeps any order and any repeat, and its `lookup` finds the first. The two say the same only for a
//! list that is sorted and names nothing twice. So such a list is `[]`, one entry, a parameter, or a walk along another
//! one that keeps each name it goes on with, and then it stays so. Every other way to build one is refused.

use super::lists::{nothing, Walk};
use super::types::Cx;
use super::{refused, Def, Op, Pattern, Term};
use crate::refusal::Refusal;

/// Refuse a walk that builds such a list in any other way.
pub(super) fn walk(cx: &Cx<'_>, walk: &Walk<'_>) -> Result<(), Refusal> {
    let sorted = cx.def.params.get(walk.place);
    if sorted.is_none_or(|(_, ty)| ty.named_values().is_none()) {
        return Err(refused(
            cx.def,
            "it builds a list of named values, which is a sorted map in Rust, from a list that is none",
        ));
    }
    let known = Known::default().with(walk.first);
    if nothing(walk.empty) && step(cx, walk, &known, walk.step) {
        return Ok(());
    }
    Err(refused(
        cx.def,
        "a list of named values is a sorted map in Rust, so a walk that builds one goes on with each entry once, under \
         the name it has, or leaves it out",
    ))
}

/// The names that stand for the entry a walk is at, and for that entry's own name.
#[derive(Clone, Default)]
struct Known<'a> {
    entries: Vec<&'a str>,
    names: Vec<&'a str>,
}

impl<'a> Known<'a> {
    /// These names and those that `pattern` gives the same entry.
    fn with(&self, pattern: &'a Pattern) -> Self {
        let mut all = self.clone();
        match pattern {
            Pattern::Name(entry) => all.entries.push(entry),
            Pattern::Pair(name, _) => {
                if let Pattern::Name(name) = name.as_ref() {
                    all.names.push(name);
                }
            }
            _ => {}
        }
        all
    }

    fn is_entry(&self, term: &Term) -> bool {
        matches!(term, Term::Name(name) if self.entries.contains(&name.as_str()))
    }

    /// What is known in the arm behind `pattern`, when `value` is taken apart.
    fn arm(&self, value: &Term, pattern: &'a Pattern) -> Self {
        if self.is_entry(value) {
            self.with(pattern)
        } else {
            self.clone()
        }
    }
}

/// Whether each branch of `term` goes on, with at most the entry before it, or ends the list.
fn step(cx: &Cx<'_>, walk: &Walk<'_>, known: &Known<'_>, term: &Term) -> bool {
    let goes_on = |term: &Term| walk.goes_on(cx.def, term).is_some();
    match term {
        Term::If(_, yes, no) => step(cx, walk, known, yes) && step(cx, walk, known, no),
        Term::Let(_, _, body) => step(cx, walk, known, body),
        Term::Match(value, arms) => arms
            .iter()
            .all(|(pattern, arm)| step(cx, walk, &known.arm(value, pattern), arm)),
        Term::Binary(Op::Cons, entry, rest) => goes_on(rest) && keeps(cx, known, entry, &[]),
        other => goes_on(other) || nothing(other),
    }
}

/// Whether `entry` has the name of the entry that `known` names. `inside` are the definitions it is the answer of.
fn keeps(cx: &Cx<'_>, known: &Known<'_>, entry: &Term, inside: &[&str]) -> bool {
    match entry {
        Term::Name(_) => known.is_entry(entry),
        Term::Pair(name, _) => {
            matches!(name.as_ref(), Term::Name(name) if known.names.contains(&name.as_str()))
        }
        Term::If(_, yes, no) => keeps(cx, known, yes, inside) && keeps(cx, known, no, inside),
        Term::Let(_, _, body) => keeps(cx, known, body, inside),
        Term::Match(value, arms) => arms
            .iter()
            .all(|(pattern, arm)| keeps(cx, &known.arm(value, pattern), arm, inside)),
        Term::Call(name, arguments) if !inside.contains(&name.as_str()) => {
            let given = cx.module.def(name).map(|def| handed(def, known, arguments));
            let inside = [inside, &[name.as_str()]].concat();
            cx.module
                .def(name)
                .zip(given)
                .is_some_and(|(def, known)| keeps(cx, &known, &def.body, &inside))
        }
        _ => false,
    }
}

/// What the parameters of `def` stand for when it is called with `arguments`.
fn handed<'a>(def: &'a Def, known: &Known<'_>, arguments: &[Term]) -> Known<'a> {
    let mut inner = Known::default();
    for ((param, _), argument) in def.params.iter().zip(arguments) {
        if known.is_entry(argument) {
            inner.entries.push(param);
        }
        if matches!(argument, Term::Name(name) if known.names.contains(&name.as_str())) {
            inner.names.push(param);
        }
    }
    inner
}
