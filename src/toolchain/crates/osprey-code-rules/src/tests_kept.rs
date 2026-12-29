//! [CI-CODE-RULES] Every test of the base is still there, by its name, and asks as much as it did.

use crate::compare::Moved;
use crate::flow::{Asked, Count};
use crate::Tree;
use std::collections::BTreeMap;

/// What each test asks, by its file and its name. Tests that share both count as one.
pub(crate) type Tests = BTreeMap<(String, String), Asked>;

/// Why a test is lost: it is gone, or it asks less.
pub(crate) fn lost(before: &Tree, now: &Tree, moved: &Moved) -> Vec<String> {
    let new: BTreeMap<&str, &str> = moved.iter().map(|(new, old)| (&**old, &**new)).collect();
    let mut fresh = fresh(before, now, moved);
    let mut lost: Vec<String> = cut(before, now, moved).collect();
    for ((file, name), asked) in &before.tests {
        let place = new.get(file.as_str()).map_or(file.as_str(), |new| *new);
        let subject = subject(before, now, moved, asked);
        if went(before, now, moved, file) || subject == Subject::Gone {
            continue;
        }
        let same = now.tests.get(&(place.to_owned(), name.clone()));
        let left = same.or_else(|| taken(&mut fresh, |_, new| own(new) == own(name)));
        lost.extend(match subject {
            Subject::Shrank => shrunk((place, name), left, &mut fresh),
            _ => kept((place, name), asked, left, &fresh),
        });
    }
    lost
}

type Name<'t> = (&'t str, &'t str);

fn kept(
    (file, name): Name<'_>,
    asked: &Asked,
    left: Option<&Asked>,
    fresh: &Fresh<'_>,
) -> Option<String> {
    match left {
        Some(left) => weaker(file, name, asked, left),
        None if spread(asked, fresh) => None,
        None => Some(gone(file, name)),
    }
}

/// A test that some of its functions are gone for stays, for the others: it may ask less, under another name too.
fn shrunk((file, name): Name<'_>, left: Option<&Asked>, fresh: &mut Fresh<'_>) -> Option<String> {
    let left = left.or_else(|| taken(fresh, |place, _| place == file));
    let asks = left.is_some_and(|left| left.alone().0 > 0);
    (!asks).then(|| gone(file, name))
}

fn gone(file: &str, name: &str) -> String {
    format!("FAIL {file}: {name}: this test is gone. Never delete a test, and keep what it asks when it gets another name [CI-CODE-RULES]")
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

/// How many of the shipped functions that a test of the base calls are gone.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Subject {
    /// None, or it calls none: the test stays as it is.
    Stands,
    /// Some: the test stays, for the others.
    Shrank,
    /// All: the test goes with them.
    Gone,
}

fn subject(before: &Tree, now: &Tree, moved: &Moved, asked: &Asked) -> Subject {
    let known = asked.uses().filter(|name| before.ships.contains_key(*name));
    let gone: Vec<bool> = known
        .map(|name| !now.ships.contains_key(name) && !is_renamed(before, now, moved, name))
        .collect();
    match (gone.contains(&true), gone.contains(&false)) {
        (true, false) => Subject::Gone,
        (true, true) => Subject::Shrank,
        (false, _) => Subject::Stands,
    }
}

/// Whether the function `name` of the base lives on under a new name: with its body, or in a function that called it
/// and calls a new one now.
fn is_renamed(before: &Tree, now: &Tree, moved: &Moved, name: &str) -> bool {
    let is_new = |name: &String| now.ships.contains_key(name) && !before.ships.contains_key(name);
    let bodies = before.ships.get(name);
    let same =
        |(new, own): (&String, _)| is_new(new) && bodies.is_some_and(|old| !old.is_disjoint(own));
    let called =
        |((file, caller), calls): (&(String, String), &std::collections::BTreeSet<String>)| {
            let old = moved.get(file).unwrap_or(file).clone();
            let was = before.calls.get(&(old, caller.clone()));
            was.is_some_and(|was| was.contains(name)) && calls.iter().any(is_new)
        };
    now.ships.iter().any(same) || now.calls.iter().any(called)
}

/// The tests that the base doesn't have, each once.
type Fresh<'t> = Vec<(Name<'t>, &'t Asked)>;

fn fresh<'t>(before: &Tree, now: &'t Tree, moved: &Moved) -> Fresh<'t> {
    let known = |file: &String, name: &String| {
        let file = moved.get(file).unwrap_or(file).clone();
        before.tests.contains_key(&(file, name.clone()))
    };
    let all = now.tests.iter();
    all.filter(|((file, name), _)| !known(file, name))
        .map(|((file, name), asked)| ((file.as_str(), name.as_str()), asked))
        .collect()
}

/// The name of a test without its modules.
fn own(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

/// The first new test that `is` the old one, by its file and its name. It stands for no other.
fn taken<'t>(fresh: &mut Fresh<'t>, is: impl Fn(&str, &str) -> bool) -> Option<&'t Asked> {
    let at = fresh.iter().position(|((file, name), _)| is(file, name))?;
    Some(fresh.swap_remove(at).1)
}

/// Whether new tests say everything that the old one said.
fn spread(asked: &Asked, fresh: &Fresh<'_>) -> bool {
    let said = |claim: u64| {
        fresh
            .iter()
            .any(|(_, new)| new.claims().any(|other| other == claim))
    };
    asked.alone().0 > 0 && asked.claims().count() > 0 && asked.claims().all(said)
}

/// The functions of the tests that ask less than they did, by themselves and with what they call.
fn cut<'t>(before: &'t Tree, now: &'t Tree, moved: &'t Moved) -> impl Iterator<Item = String> + 't {
    now.helpers.iter().filter_map(|((file, name), left)| {
        let old = moved.get(file).unwrap_or(file).clone();
        weaker(file, name, before.helpers.get(&(old, name.clone()))?, left)
    })
}

/// A question may move into a function that the test calls, or out of it: only one that is lost both by itself and
/// with those functions is lost.
fn weaker(file: &str, name: &str, before: &Asked, now: &Asked) -> Option<String> {
    let less = |old: Count, left: Count| left.0 < old.0 || left.1 < old.1;
    let (old, left) = (before.whole(), now.whole());
    (less(before.alone(), now.alone()) && less(old, left)).then(|| {
        format!("FAIL {file}: {name}: this test asked {} things and pinned {} values down, now {} and {}. Never weaken a test [CI-CODE-RULES]", old.0, old.1, left.0, left.1)
    })
}
