//! [CI-RULE-DEBT] What is new or worse than in the base tree.

use super::{Finding, Language, Rule, Tree};
use std::collections::BTreeMap;

/// The name that the base has for each file that moved.
pub(crate) type Moved = BTreeMap<String, String>;

type Key<'f> = (Rule, &'f str, &'f str);

/// The findings of `now` that `before` doesn't have, or has with a smaller size.
#[must_use]
pub(crate) fn grown<'f>(before: &'f Tree, now: &'f Tree, moved: &'f Moved) -> Vec<&'f Finding> {
    let mut known: BTreeMap<Key<'f>, Vec<u64>> = BTreeMap::new();
    for one in &before.findings {
        let sizes = known.entry((one.rule, &one.file, &one.name)).or_default();
        sizes.push(one.size);
    }
    let mut fresh: Vec<&Finding> = now.findings.iter().collect();
    fresh.retain(|one| {
        let file = moved.get(&one.file).unwrap_or(&one.file);
        !paid(known.get_mut(&(one.rule, file, &one.name)), one.size)
    });
    let mut left = without_files(known);
    fresh.retain(|one| !paid(left.get_mut(&(one.rule, one.name.as_str())), one.size));
    fresh
}

/// What the base owes and `now` doesn't at the same place: a function may take its debt along to another file.
fn without_files(known: BTreeMap<Key<'_>, Vec<u64>>) -> BTreeMap<(Rule, &str), Vec<u64>> {
    let mut left: BTreeMap<(Rule, &str), Vec<u64>> = BTreeMap::new();
    for ((rule, _, name), sizes) in known {
        left.entry((rule, name)).or_default().extend(sizes);
    }
    left
}

/// Takes one debt of at least `size` out of `owed`.
fn paid(owed: Option<&mut Vec<u64>>, size: u64) -> bool {
    owed.is_some_and(|sizes| {
        let at = sizes.iter().position(|old| *old >= size);
        at.map(|at| sizes.swap_remove(at)).is_some()
    })
}

/// The languages that lost tests: how many the base has, and how many are left.
#[must_use]
pub(crate) fn lost(before: &Tree, now: &Tree) -> Vec<(Language, usize, usize)> {
    let left = |language| now.tests.get(language).copied().unwrap_or(0);
    let compared = before
        .tests
        .iter()
        .map(|(language, count)| (*language, *count, left(language)));
    compared.filter(|(_, count, left)| left < count).collect()
}

/// How often each rule is broken.
#[must_use]
pub(crate) fn totals(tree: &Tree) -> BTreeMap<Rule, usize> {
    let mut totals = BTreeMap::new();
    for one in &tree.findings {
        *totals.entry(one.rule).or_insert(0) += 1;
    }
    totals
}
