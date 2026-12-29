//! [CI-CODE-RULES] Every test of the base is still there, by its name, and asks as much as it did.

use crate::compare::Moved;
use crate::flow::Asked;
use crate::Tree;
use std::collections::BTreeMap;

/// What each test asks, by its file and its name. Tests that share both count as one.
pub(crate) type Tests = BTreeMap<(String, String), Asked>;

/// Why a test is lost: it is gone, or it asks less.
pub(crate) fn lost(before: &Tree, now: &Tree, moved: &Moved) -> Vec<String> {
    let old: BTreeMap<&str, &str> = moved.iter().map(|(new, old)| (&**old, &**new)).collect();
    let mut fresh = fresh(before, now, moved);
    let mut lost = Vec::new();
    for ((file, name), asked) in &before.tests {
        let place = old.get(file.as_str()).map_or(file.as_str(), |new| *new);
        let same = now.tests.get(&(place.to_owned(), name.clone()));
        if went(before, now, moved, file) || is_about_nothing(before, now, asked) {
            continue;
        }
        match same.or_else(|| taken(&mut fresh, name)) {
            Some(left) => lost.extend(weaker(place, name, asked, left)),
            None if spread(asked, &fresh) => {}
            None => lost.push(format!("FAIL {place}: {name}: this test is gone. Never delete a test, and keep what it asks when it gets another name [CI-CODE-RULES]")),
        }
    }
    lost
}

/// Whether the file's whole package was taken out, and its tests with the code they were about. A package whose files
/// mostly live on in others has only been renamed, and owes its tests.
fn went(before: &Tree, now: &Tree, moved: &Moved, file: &str) -> bool {
    let Some(package) = before.homes.get(file) else {
        return false;
    };
    let own = before.homes.iter().filter(|(_, home)| *home == package);
    let kept = own
        .clone()
        .filter(|(file, _)| moved.values().any(|old| old == *file));
    !now.homes.values().any(|home| home == package) && kept.count().saturating_mul(2) < own.count()
}

/// Whether the test calls a function that the base ships and this tree doesn't: not by that name, and not with that
/// body under another. A function that is there has its tests.
fn is_about_nothing(before: &Tree, now: &Tree, asked: &Asked) -> bool {
    let lives = |body: &u64| {
        let new = now
            .ships
            .iter()
            .filter(|(name, _)| !before.ships.contains_key(*name));
        new.map(|(_, bodies)| bodies)
            .any(|bodies| bodies.contains(body))
    };
    let gone = |name: &str| {
        let bodies = before
            .ships
            .get(name)
            .filter(|_| !now.ships.contains_key(name));
        bodies.is_some_and(|bodies| !bodies.iter().any(lives))
    };
    asked.uses().any(gone)
}

/// The tests that the base doesn't have, each once.
fn fresh<'t>(before: &Tree, now: &'t Tree, moved: &Moved) -> Vec<(&'t str, &'t Asked)> {
    let known = |file: &String, name: &String| {
        let file = moved.get(file).unwrap_or(file).clone();
        before.tests.contains_key(&(file, name.clone()))
    };
    let all = now.tests.iter();
    all.filter(|((file, name), _)| !known(file, name))
        .map(|((_, name), asked)| (name.as_str(), asked))
        .collect()
}

/// The new test of the same name in another place, which is where the old one went.
fn taken<'t>(fresh: &mut Vec<(&'t str, &'t Asked)>, name: &str) -> Option<&'t Asked> {
    let own = |name: &str| name.rsplit("::").next().map(str::to_owned);
    let at = fresh
        .iter()
        .position(|(other, _)| own(other) == own(name))?;
    Some(fresh.swap_remove(at).1)
}

/// Whether new tests say everything that the old one said.
fn spread(asked: &Asked, fresh: &[(&str, &Asked)]) -> bool {
    let said = |claim: u64| {
        fresh
            .iter()
            .any(|(_, new)| new.claims().any(|other| other == claim))
    };
    asked.count().0 > 0 && asked.claims().count() > 0 && asked.claims().all(said)
}

fn weaker(file: &str, name: &str, before: &Asked, now: &Asked) -> Option<String> {
    let ((all, exact), (left, pinned)) = (before.count(), now.count());
    (left < all || pinned < exact).then(|| {
        format!("FAIL {file}: {name}: this test asked {all} things and pinned {exact} values down, now {left} and {pinned}. Never weaken a test [CI-CODE-RULES]")
    })
}
