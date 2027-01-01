//! [CI-CODE-RULES] The shipped functions that a test runs, by itself or through the functions of the tests. One that a
//! test ran and that still ships is run by it still, and no copy of it is.

use crate::asked::Asked;
use crate::compare::Moved;
use crate::flow::declared;
use crate::shown;
use crate::Tree;
use std::collections::{BTreeMap, BTreeSet};

type Name<'t> = (&'t str, &'t str);

/// Functions of the tests, each with its file.
type Known<'t> = Vec<(&'t str, &'t Asked)>;

/// What a name means where it is called.
pub(crate) enum Meaning<'t> {
    /// A function that both trees ship.
    Shipped(&'t str),
    /// Functions of the tests.
    Tests(Known<'t>),
}

/// The shipped functions that a test runs, and the ones of these that its questions are about.
#[derive(Default)]
struct Runs<'t> {
    all: BTreeSet<&'t str>,
    asked: BTreeSet<&'t str>,
}

/// A function that a test of a file runs, by its file and the name that it calls it, and whether a question is about
/// its answer.
type Called = (String, String, bool);

/// A tree, as far as it says what a name means.
pub(crate) struct Names<'t> {
    tree: &'t Tree,
    /// The functions that both trees ship, each with its files.
    ships: BTreeMap<&'t str, Vec<&'t str>>,
    /// The functions of the tests, by their names. None of them ships.
    helpers: BTreeMap<&'t str, Known<'t>>,
}

/// Whether `other` ships the function `name` of `file` too: in the same package, or where `tree` has none, because it moved
/// there. A function of that name that another package had all along is not the same one.
fn ships_still(
    tree: &Tree,
    other: &Tree,
    places: &BTreeMap<&str, Vec<&str>>,
    (file, name): (&str, &str),
) -> bool {
    let moved = |place: &str| {
        let key = (place.to_owned(), name.to_owned());
        !tree.calls.contains_key(&key)
    };
    let beside = |place: &str| {
        family(file) == family(place) && is_near(home(tree, file), home(other, place))
    };
    let places = places.get(name).into_iter().flatten();
    places.copied().any(|place| moved(place) || beside(place))
}

impl<'t> Names<'t> {
    fn of(tree: &'t Tree, other: &Tree) -> Self {
        let other_ships = by_name(other.calls.keys().map(|(f, n)| (n.as_str(), f.as_str())));
        let ships = tree
            .calls
            .keys()
            .filter(|(file, name)| ships_still(tree, other, &other_ships, (file, name)))
            .map(|(file, name)| (name.as_str(), file.as_str()));
        let own = tree
            .helpers
            .iter()
            .filter(|(key, _)| !tree.calls.contains_key(*key))
            .map(|((file, name), asked)| (name.as_str(), (file.as_str(), asked)));
        Self {
            tree,
            ships: by_name(ships),
            helpers: by_name(own),
        }
    }

    /// What `called` means in `file`: the function of the tests in the module it is called through, or in the file
    /// itself, before one that the package around ships.
    pub(crate) fn meaning(&self, file: &str, called: &str) -> Meaning<'t> {
        let name = declared(called);
        let module = called.rsplit_once("::").map(|(module, _)| module);
        let known = self.helpers.get(name).map_or(&[][..], Vec::as_slice);
        let of = |is: &dyn Fn(&str) -> bool| {
            let own = known.iter().filter(|(place, _)| is(place));
            own.copied().collect::<Vec<_>>()
        };
        let own = of(&|place| self.is_near(file, place, called));
        let beside = |other: &str| self.is_beside(file, other);
        let ships = |place: &&str| beside(place) || module.is_some_and(|m| self.is_of(place, m));
        match self.ships.get_key_value(name) {
            _ if !own.is_empty() => Meaning::Tests(own),
            Some((shipped, files)) if files.iter().any(ships) => Meaning::Shipped(shipped),
            _ => Meaning::Tests(of(&beside)),
        }
    }

    /// Whether `file` means a function of `place` by `called`: one of its own, or of a module that it takes in whole or
    /// calls it through.
    fn is_near(&self, file: &str, place: &str, called: &str) -> bool {
        let scopes = |file: &str| self.tree.scopes.get(file);
        if let Some((module, _)) = called.rsplit_once("::") {
            let holds = scopes(place).is_some_and(|own| own.inner.contains(called));
            holds || is_module(place, module)
        } else {
            let mut whole = scopes(file).into_iter().flat_map(|own| &own.whole);
            place == file || whole.any(|module| is_module(place, module))
        }
    }

    /// Whether two files are of one language, and the package of one holds the other.
    fn is_beside(&self, file: &str, other: &str) -> bool {
        let homes = || is_near(home(self.tree, file), home(self.tree, other));
        family(file) == family(other) && homes()
    }

    /// Whether `file` is the module `name`, or of the package of that name.
    fn is_of(&self, file: &str, name: &str) -> bool {
        let package = home(self.tree, file).rsplit('/').next().unwrap_or_default();
        is_module(file, name) || package.replace('-', "_") == name
    }

    /// The shipped functions that the test `asked` of `file` runs, by itself or through the functions of the tests.
    fn run(&self, file: &str, asked: &Asked) -> Runs<'t> {
        let mut runs = Runs::default();
        let mut known: BTreeSet<Called> = BTreeSet::new();
        let mut next = calls(file, asked);
        while let Some(call) = next.pop() {
            if !known.contains(&call) {
                next.extend(self.behind(&call, &mut runs));
                let _new = known.insert(call);
            }
        }
        runs
    }

    /// Notes the shipped function that is called, or tells what the called helper of the tests calls.
    fn behind(&self, (file, called, is_asked): &Called, runs: &mut Runs<'t>) -> Vec<Called> {
        let (own, found): (fn(&str, &Asked) -> Vec<Called>, _) = if *is_asked {
            (answers, &mut runs.asked)
        } else {
            (calls, &mut runs.all)
        };
        match self.meaning(file, called) {
            Meaning::Shipped(name) => {
                let _new = found.insert(name);
                Vec::new()
            }
            Meaning::Tests(all) => all.iter().flat_map(|(at, asked)| own(at, asked)).collect(),
        }
    }
}

fn by_name<'t, T>(all: impl Iterator<Item = (&'t str, T)>) -> BTreeMap<&'t str, Vec<T>> {
    let mut found: BTreeMap<&str, Vec<T>> = BTreeMap::new();
    for (name, one) in all {
        found.entry(name).or_default().push(one);
    }
    found
}

/// What a function of `file` calls, and what it asks about.
fn calls(file: &str, asked: &Asked) -> Vec<Called> {
    let one = |is_asked| move |name: &String| (file.to_owned(), name.clone(), is_asked);
    let runs = asked.runs.iter().map(one(false));
    runs.chain(asked.about.iter().map(one(true))).collect()
}

/// What the answer of a function of `file` is made of.
fn answers(file: &str, asked: &Asked) -> Vec<Called> {
    let one = |name: &String| (file.to_owned(), name.clone(), true);
    asked.answers.iter().map(one).collect()
}

/// The language of a file, by its name. Osprey's flavors are one.
fn family(file: &str) -> &str {
    let ending = file.rsplit('.').next().unwrap_or_default();
    match ending {
        "rs" | "c" | "h" => ending,
        _ if file.starts_with("src/osprey/") => "osprey",
        "js" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" | "jsx" => "script",
        _ => "osprey",
    }
}

/// The folder of a file's package, or without one the folder that holds its `src` or its tests.
fn home<'f>(tree: &'f Tree, file: &'f str) -> &'f str {
    let folder = |file: &'f str| file.rsplit_once('/').map_or("", |(folder, _)| folder);
    let inner = ["/src/", "/test/", "/tests/"].iter();
    let around = inner.filter_map(|part| file.rfind(part)).max();
    tree.homes.get(file).map_or_else(
        || around.map_or_else(|| folder(file), |at| file.get(..at).unwrap_or(file)),
        String::as_str,
    )
}

/// Whether one of two folders holds the other.
fn is_near(a: &str, b: &str) -> bool {
    let holds = |outer: &str, inner: &str| {
        inner
            .strip_prefix(outer)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    holds(a, b) || holds(b, a)
}

/// Whether `file` is the module `name`: `name.rs`, `name.ts`, or `mod.rs` in a folder of that name.
pub(crate) fn is_module(file: &str, name: &str) -> bool {
    let path = file.rsplit_once('.').map_or(file, |(path, _)| path);
    path.trim_end_matches("/mod").rsplit('/').next() == Some(name)
}

pub(crate) struct Reach<'t> {
    before: Names<'t>,
    now: Names<'t>,
    moved: &'t Moved,
}

impl<'t> Reach<'t> {
    pub(crate) fn of(before: &'t Tree, now: &'t Tree, moved: &'t Moved) -> Self {
        Self {
            before: Names::of(before, now),
            now: Names::of(now, before),
            moved,
        }
    }

    /// Why the test `now` of `file` doesn't run all the shipped functions that it ran as `old`, or asks nothing about
    /// one that it asked about.
    pub(crate) fn lost(&self, (file, name): Name<'_>, old: &Asked, now: &Asked) -> Option<String> {
        let was = self.moved.get(file).map_or(file, String::as_str);
        let [ran, runs] = [self.before.run(was, old), self.now.run(file, now)];
        let gone = without(&ran.all, &runs.all).map(|gone| format!("ran the shipped {gone}, and doesn't now. A test asks the shipped code, no copy of it"));
        let why = gone.or_else(|| {
            let shown = without(&ran.asked, &runs.asked)?;
            Some(format!(
                "asked about the shipped {shown}, and only calls it now. Ask about its answer"
            ))
        });
        let why = why.or_else(|| shown::less((&self.before, was, old), (&self.now, file, now)))?;
        Some(format!(
            "FAIL {file}: {name}: this test {why} [CI-CODE-RULES]"
        ))
    }
}

/// The names that `now` lacks, or nothing where it has all.
fn without(before: &BTreeSet<&str>, now: &BTreeSet<&str>) -> Option<String> {
    let gone: Vec<&str> = before.difference(now).copied().collect();
    (!gone.is_empty()).then(|| gone.join(", "))
}
