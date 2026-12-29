//! [CI-CODE-RULES] The shipped functions that a test runs, by itself or through the functions of the tests. One that a
//! test ran and that still ships is run by it still, and no copy of it is.

use crate::asked::Asked;
use crate::compare::Moved;
use crate::flow::declared;
use crate::Tree;
use std::collections::{BTreeMap, BTreeSet};

type Name<'t> = (&'t str, &'t str);

/// What a name means where it is called.
enum Meaning<'t> {
    /// A function that both trees ship.
    Shipped(&'t str),
    /// Functions of the tests, each with its file.
    Tests(Vec<(&'t str, &'t Asked)>),
}

/// A tree, as far as it says what a name means.
struct Names<'t> {
    tree: &'t Tree,
    /// The functions that both trees ship, each with its files.
    ships: BTreeMap<&'t str, Vec<&'t str>>,
    /// The functions of the tests, by their names, each with its file. None of them ships.
    helpers: BTreeMap<&'t str, Vec<(&'t str, &'t Asked)>>,
}

impl<'t> Names<'t> {
    fn of(tree: &'t Tree, other: &Tree) -> Self {
        let mut ships: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        let both = |name: &str| other.ships.contains_key(name);
        for (file, name) in tree.calls.keys().filter(|(_, name)| both(name)) {
            ships.entry(name).or_default().push(file);
        }
        let mut helpers: BTreeMap<&str, Vec<(&str, &Asked)>> = BTreeMap::new();
        let own = tree
            .helpers
            .iter()
            .filter(|(key, _)| !tree.calls.contains_key(*key));
        for ((file, name), asked) in own {
            helpers.entry(name).or_default().push((file, asked));
        }
        Self {
            tree,
            ships,
            helpers,
        }
    }

    /// What `called` means in `file`: the function of the tests in the module it is called through, or in the file
    /// itself, before one that the package around ships.
    fn meaning(&self, file: &str, called: &str) -> Meaning<'t> {
        let name = declared(called);
        let module = called.rsplit_once("::").map(|(module, _)| module);
        let known = self.helpers.get(name).map_or(&[][..], Vec::as_slice);
        let near = |place: &str| module.map_or(place == file, |own| is_module(place, own));
        let own: Vec<_> = known
            .iter()
            .filter(|(place, _)| near(place))
            .copied()
            .collect();
        let beside = |other: &str| self.is_beside(file, other);
        let of_module = |other: &str| module.is_some_and(|own| self.is_of(other, own));
        match self.ships.get_key_value(name) {
            _ if !own.is_empty() => Meaning::Tests(own),
            Some((shipped, files)) if files.iter().any(|own| beside(own) || of_module(own)) => {
                Meaning::Shipped(shipped)
            }
            _ => Meaning::Tests(
                known
                    .iter()
                    .filter(|(place, _)| beside(place))
                    .copied()
                    .collect(),
            ),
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

    /// The shipped functions that the test `asked` of `file` runs.
    fn run(&self, file: &str, asked: &Asked) -> BTreeSet<&'t str> {
        let mut shipped = BTreeSet::new();
        let mut known: BTreeSet<(String, String)> = BTreeSet::new();
        let calls = |file: &str, asked: &Asked| -> Vec<(String, String)> {
            asked
                .runs()
                .map(|name| (file.to_owned(), name.to_owned()))
                .collect()
        };
        let mut next = calls(file, asked);
        while let Some((file, called)) = next.pop() {
            if !known.insert((file.clone(), called.clone())) {
                continue;
            }
            match self.meaning(&file, &called) {
                Meaning::Shipped(name) => drop(shipped.insert(name).then_some(name)),
                Meaning::Tests(all) => {
                    next.extend(all.iter().flat_map(|(file, asked)| calls(file, asked)));
                }
            }
        }
        shipped
    }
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

    /// Why the test `now` of `file` doesn't run all the shipped functions that it ran as `old`.
    pub(crate) fn lost(&self, (file, name): Name<'_>, old: &Asked, now: &Asked) -> Option<String> {
        let was = self.moved.get(file).map_or(file, String::as_str);
        let runs = self.now.run(file, now);
        let ran = self.before.run(was, old);
        let gone: Vec<&str> = ran
            .into_iter()
            .filter(|name| !runs.contains(name))
            .collect();
        (!gone.is_empty()).then(|| {
            let gone = gone.join(", ");
            format!("FAIL {file}: {name}: this test ran the shipped {gone}, and doesn't now. A test asks the shipped code, no copy of it [CI-CODE-RULES]")
        })
    }
}
