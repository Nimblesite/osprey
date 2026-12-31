//! [CI-CODE-RULES] The macros of the tests that no function stands for: one that asks stays as it is written, and what a
//! macro is given that writes tests stays too.

use crate::compare::Moved;
use crate::tests_kept::{own, went};
use crate::{Rows, Tree, Written};
use std::collections::BTreeSet;

/// Why a macro asks less than on the base, or may.
pub(crate) fn lost(before: &Tree, now: &Tree, moved: &Moved) -> Vec<String> {
    let changed = before.macros.iter().flat_map(|(file, all)| {
        let one = move |(name, old): (&String, &Written)| changed(now, moved, (file, name), *old);
        all.iter().filter_map(one)
    });
    let written: BTreeSet<&String> = [before, now].into_iter().flat_map(writers).collect();
    let tests: BTreeSet<&str> = now.tests.keys().map(|(_, name)| own(name)).collect();
    let stays = before.rows.iter();
    let stays = stays.filter(|(file, _)| !went(before, now, moved, file));
    let given = stays.flat_map(|(file, all)| all.iter().map(move |own| (file, own)));
    let given = given.filter(|(_, (name, _))| written.contains(name));
    let gone = given.filter_map(|(file, (name, old))| {
        let rows = |tree: &Tree| tree.rows.values().filter_map(|all| all.get(name)).map(Vec::len).sum::<usize>();
        let missing = missing(now, name, old, &tests)?;
        (rows(now) < rows(before)).then(|| format!("FAIL {file}: {name}!: `{missing}` is gone, which this macro wrote a test from. Never delete a test [CI-CODE-RULES]"))
    });
    changed.chain(gone).collect()
}

/// The macros of a tree that write tests.
fn writers(tree: &Tree) -> impl Iterator<Item = &String> {
    let all = tree.macros.values().flatten();
    all.filter(|(_, own)| own.tests).map(|(name, _)| name)
}

/// The first name of a piece of `old` that no file of `now` gives to the macro `name`, and that no test has.
fn missing<'o>(now: &Tree, name: &str, old: &'o Rows, tests: &BTreeSet<&str>) -> Option<&'o str> {
    let left = now.rows.values().filter_map(|all| all.get(name)).flatten();
    let left: BTreeSet<&str> = left.map(|(_, first)| first.as_str()).collect();
    let known = |first: &str| left.contains(first) || tests.contains(first);
    let mut names = old.iter().map(|(_, first)| first.as_str());
    names.find(|first| !known(first))
}

/// Why nobody can tell whether the macro `name` of `file` still asks what it asked.
fn changed(now: &Tree, moved: &Moved, (file, name): (&str, &str), old: Written) -> Option<String> {
    let place = moved.iter().find(|(_, was)| *was == file);
    let place = place.map_or(file, |(new, _)| new.as_str());
    let same = now.macros.get(place).and_then(|all| all.get(name));
    let mut others = now.macros.values().filter_map(|all| all.get(name));
    let new = same.or_else(|| others.next())?;
    let unread = new.text != old.text && !(new.is_read && old.is_read) && (old.asks || old.tests);
    unread.then(|| format!("FAIL {place}: {name}!: this macro asks for the tests and changed, and nobody can tell from its text what it asks now. Leave it as it was, or give it one arm that neither leaves the test nor asks in a `$(…)` [CI-CODE-RULES]"))
}
