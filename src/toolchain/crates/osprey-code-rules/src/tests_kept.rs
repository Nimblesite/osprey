//! [CI-CODE-RULES] Every test of the base is still there, by its name, and asks as much as it did.

use crate::compare::Moved;
use crate::flow::{Asked, Count};
use crate::subjects::{Owed, Subjects};
use crate::Tree;
use std::collections::{BTreeMap, BTreeSet};

/// What each test asks, by its file and its name. Tests that share both count as one.
pub(crate) type Tests = BTreeMap<(String, String), Asked>;

/// Why a test is lost: it is gone, or it asks less.
pub(crate) fn lost(before: &Tree, now: &Tree, moved: &Moved) -> Vec<String> {
    let new: BTreeMap<&str, &str> = moved.iter().map(|(new, old)| (&**old, &**new)).collect();
    let mut fresh = fresh(before, now, moved);
    let subjects = Subjects::of(before, now, moved);
    let mut twins = twins(missing(before, now, &new), &mut fresh);
    let mut lost: Vec<String> = cut(before, now, moved, &subjects).collect();
    for ((file, name), asked) in &before.tests {
        let place = new.get(file.as_str()).map_or(file.as_str(), |new| *new);
        if went(before, now, moved, file) {
            continue;
        }
        let same = now.tests.get(&(place.to_owned(), name.clone()));
        let left = same.or_else(|| twins.remove(&(file, name)));
        let owed = subjects.owed(asked, |new, free| replaced(&mut fresh, new, free));
        lost.extend(kept((place, name), asked, owed, left, &mut fresh));
    }
    lost
}

type Name<'t> = (&'t str, &'t str);

/// The tests of the base that don't stand where they stood.
fn missing<'t>(
    before: &'t Tree,
    now: &Tree,
    new: &BTreeMap<&str, &str>,
) -> Vec<(&'t (String, String), &'t Asked)> {
    let stays = |(file, name): &(String, String)| {
        let place = new.get(file.as_str()).map_or(file.as_str(), |new| *new);
        now.tests.contains_key(&(place.to_owned(), name.clone()))
    };
    before.tests.iter().filter(|(key, _)| !stays(key)).collect()
}

/// Whether an old test, by its name and what it asks, is a new one.
type Way = fn(&str, &Asked, &str, &Asked) -> bool;

/// The new test that each lost one has become: of the same name in another place, or else of the same claims.
fn twins<'t>(
    mut gone: Vec<(&'t (String, String), &'t Asked)>,
    fresh: &mut Fresh<'t>,
) -> BTreeMap<(&'t String, &'t String), &'t Asked> {
    let mut found = BTreeMap::new();
    let ways: [Way; 2] = [
        |name, _, new, _| own(new) == own(name),
        |_, old, _, new| new.says(old),
    ];
    for is in ways {
        gone.retain(|((file, name), asked)| {
            let twin = taken(fresh, |_, new, other| is(name, asked, new, other));
            found.extend(twin.map(|twin| ((file, name), twin)));
            twin.is_none()
        });
    }
    found
}

/// Why the test isn't there any more with all that it owes.
fn kept<'t>(
    (file, name): Name<'_>,
    asked: &Asked,
    owed: Owed,
    left: Option<&'t Asked>,
    fresh: &mut Fresh<'t>,
) -> Option<String> {
    let left = match owed {
        Owed::Nothing => return None,
        Owed::Rest(_) => rest(file, owed.of(asked), left, fresh),
        Owed::All => left,
    };
    match left {
        Some(left) => weaker(file, name, owed.of(asked), left),
        None => (!spread(asked, fresh)).then(|| gone(file, name)),
    }
}

/// What is left of a test that some of its functions are gone for: it stays, under another name too, and of the new tests
/// of its file it is the first that asks what it owes.
fn rest<'t>(
    file: &str,
    owed: [Count; 2],
    left: Option<&'t Asked>,
    fresh: &mut Fresh<'t>,
) -> Option<&'t Asked> {
    left.or_else(|| {
        taken(fresh, |place, _, asked| {
            place == file && enough(owed, asked)
        })
    })
    .or_else(|| taken(fresh, |place, _, _| place == file))
    .filter(|left| left.asks()[0].0 > 0)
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
pub(crate) fn own(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

/// The first new test that `is` the old one, by its file and its name. It stands for no other.
fn taken<'t>(fresh: &mut Fresh<'t>, is: impl Fn(&str, &str, &Asked) -> bool) -> Option<&'t Asked> {
    let at = fresh
        .iter()
        .position(|((file, name), asked)| is(file, name, asked))?;
    Some(fresh.swap_remove(at).1)
}

/// Whether a new test asks as much as `free`, about one of the functions `new`.
fn replaced(fresh: &mut Fresh<'_>, new: &BTreeSet<&str>, free: [Count; 2]) -> bool {
    let about = |asked: &Asked| asked.uses().any(|name| new.contains(name));
    taken(fresh, |_, _, asked| about(asked) && enough(free, asked)).is_some()
}

/// Whether new tests say everything that the old one said.
fn spread(asked: &Asked, fresh: &Fresh<'_>) -> bool {
    let said = |claim: u64| {
        fresh
            .iter()
            .any(|(_, new)| new.claims().any(|other| other == claim))
    };
    asked.asks()[0].0 > 0 && asked.claims().count() > 0 && asked.claims().all(said)
}

/// The functions of the tests that ask less than they did, by themselves and with what they call.
fn cut<'t>(
    before: &'t Tree,
    now: &'t Tree,
    moved: &'t Moved,
    subjects: &'t Subjects<'t>,
) -> impl Iterator<Item = String> + 't {
    now.helpers.iter().filter_map(move |((file, name), left)| {
        let old = moved.get(file).unwrap_or(file).clone();
        let asked = before.helpers.get(&(old, name.clone()))?;
        let owed = subjects.rest(asked);
        weaker(file, name, owed.of(asked), left)
    })
}

/// Whether `now` asks as much as `owed`. A question may move into a function that the test calls, or out of it: only one
/// that is lost both by itself and with those functions is lost.
fn enough(owed: [Count; 2], now: &Asked) -> bool {
    let held = |(old, left): (Count, Count)| left.0 >= old.0 && left.1 >= old.1;
    owed.into_iter().zip(now.asks()).any(held)
}

fn weaker(file: &str, name: &str, owed: [Count; 2], now: &Asked) -> Option<String> {
    let [_, old] = owed;
    let [_, left] = now.asks();
    (!enough(owed, now)).then(|| {
        format!("FAIL {file}: {name}: this test asked {} things and pinned {} values down, now {} and {}. Never weaken a test [CI-CODE-RULES]", old.0, old.1, left.0, left.1)
    })
}
