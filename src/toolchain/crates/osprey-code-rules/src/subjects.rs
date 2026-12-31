//! [CI-CODE-RULES] The shipped functions and the files that a change takes away, and what the tests that called them still owe.

use crate::asked::{Asked, Calls, Count};
use crate::compare::Moved;
use crate::tests_kept::own;
use crate::Tree;
use std::collections::{BTreeMap, BTreeSet};

/// How many functions deep the questions of a test are followed.
const DEPTH: usize = 4;

/// What a test of the base still has to ask.
#[derive(Clone, Copy)]
pub(crate) enum Owed {
    /// All that it asked.
    All,
    /// All but what it asked about functions that are gone.
    Rest([Count; 2]),
    /// Nothing: every function that it calls is gone, or all that it asked about.
    Nothing,
}

impl Owed {
    /// What is left of the questions of `asked`: one at least, if it had any.
    pub(crate) fn of(self, asked: &Asked) -> [Count; 2] {
        let [alone, whole] = asked.asks();
        let less = |asks: Count, free: Count| {
            let left = asks.less(free);
            let all = left.all.max(asks.all.min(1));
            Count { all, ..left }
        };
        match self {
            Self::All => [alone, whole],
            Self::Rest([own, all]) => [less(alone, own), less(whole, all)],
            Self::Nothing => [Count::default(); 2],
        }
    }
}

/// The shipped functions of the base, and the ones that are gone.
pub(crate) struct Subjects<'t> {
    known: BTreeSet<&'t str>,
    /// Each with the new ones that may be the same under another name.
    gone: BTreeMap<&'t str, BTreeSet<&'t str>>,
    /// The files that are gone, and the ones that stay.
    files: [Vec<&'t str>; 2],
    /// What each function of the tests asks in all, and how much of it about something that is gone.
    helpers: BTreeMap<&'t str, Vec<[Count; 2]>>,
    /// The functions of the tests that call one that stays, by themselves or through others.
    keeps: BTreeSet<&'t str>,
}

impl<'t> Subjects<'t> {
    pub(crate) fn of(before: &'t Tree, now: &'t Tree, moved: &Moved) -> Self {
        let known: BTreeSet<&str> = before.ships.keys().map(String::as_str).collect();
        let went =
            |name: &&str| !now.ships.contains_key(*name) && !is_renamed(before, now, moved, name);
        let gone = known.iter().copied().filter(went);
        let gone = gone.map(|name| (name, beside(before, now, moved, name)));
        let mut subjects = Self {
            gone: gone.collect(),
            known,
            files: files(before, now, moved),
            helpers: BTreeMap::new(),
            keeps: BTreeSet::new(),
        };
        for _ in 0..DEPTH {
            subjects.helpers = subjects.shares(before);
            subjects.keeps = subjects.keeping(before);
        }
        subjects
    }

    /// What the functions of the tests ask, and how much of it is free, by what is known of the ones they ask through.
    fn shares(&self, before: &'t Tree) -> BTreeMap<&'t str, Vec<[Count; 2]>> {
        let mut shares: BTreeMap<&str, Vec<[Count; 2]>> = BTreeMap::new();
        for ((_, name), asked) in &before.helpers {
            let share = [asked.asks()[1], self.freed(asked)[1]];
            shares.entry(own(name)).or_default().push(share);
        }
        shares
    }

    fn keeping(&self, before: &'t Tree) -> BTreeSet<&'t str> {
        let keep = before.helpers.iter().filter(|(_, asked)| self.stays(asked));
        keep.map(|((_, name), _)| own(name)).collect()
    }

    /// Whether `asked` calls a shipped function that is still there, itself or through a function of the tests.
    fn stays(&self, asked: &Asked) -> bool {
        let kept = |name: &str| self.known.contains(name) && !self.gone.contains_key(name);
        asked
            .uses()
            .any(|name| kept(name) || self.keeps.contains(name))
    }

    /// What `asked` still has to ask. A function that is gone beside one that is new may only have another name: its
    /// questions go once a new test asks as much `instead`, about the new one.
    pub(crate) fn owed(
        &self,
        asked: &Asked,
        instead: impl FnOnce(&BTreeSet<&str>, [Count; 2]) -> bool,
    ) -> Owed {
        let freed = self.freed(asked);
        let calls_gone = asked.uses().any(|name| self.gone.contains_key(name));
        let all = (calls_gone && !self.stays(asked)) || (freed[0].all > 0 && freed == asked.asks());
        let free = if all { asked.asks() } else { freed };
        let new = self.others(asked);
        match (free[1].all > 0 || all, all) {
            (true, _) if !new.is_empty() && !instead(&new, free) => Owed::All,
            (true, true) => Owed::Nothing,
            (true, false) => Owed::Rest(free),
            (false, _) => Owed::All,
        }
    }

    /// What a function of the tests, which asked `asked`, still has to ask.
    pub(crate) fn rest(&self, asked: &Asked) -> Owed {
        if self.others(asked).is_empty() {
            Owed::Rest(self.freed(asked))
        } else {
            Owed::All
        }
    }

    /// The new names that the functions which `asked` calls may have.
    fn others(&self, asked: &Asked) -> BTreeSet<&'t str> {
        let gone = asked.uses().filter_map(|name| self.gone.get(name));
        gone.flatten().copied().collect()
    }

    /// Whether `name` is the path of a file that is gone, or the end of one, and of none that is still there.
    fn is_lost(&self, name: &str) -> bool {
        let ends = |file: &&str| {
            file.strip_suffix(name)
                .is_some_and(|folder| folder.is_empty() || folder.ends_with('/'))
        };
        let [gone, kept] = &self.files;
        !name.is_empty() && gone.iter().any(ends) && !kept.iter().any(ends)
    }

    /// What `asked` asks about functions and files that are gone, by itself and through others.
    fn freed(&self, asked: &Asked) -> [Count; 2] {
        let gone = |name: &str| self.gone.contains_key(name) || self.is_lost(name);
        asked.about(&gone, &|name, calls| self.share(name, calls))
    }

    /// How much is free of the `calls` of the function `name`, which ask `asks` in all: its questions about what is
    /// gone, each time, and the calls only if it asks nothing else. Of several of its name, the one that keeps most.
    fn share(&self, name: &str, [calls, asks]: Calls) -> [Count; 2] {
        if self.gone.contains_key(name) {
            return [calls, asks];
        }
        let times = |one: Count| Count::default().plus(one, calls.all);
        let known = self.helpers.get(name).into_iter().flatten();
        let once = known.filter(|one| {
            let whole = times(one[0]);
            (whole.all, whole.exact) == (asks.all, asks.exact)
        });
        let free = times(once.map(|[_, free]| *free).min().unwrap_or_default());
        let all = (free.all, free.exact) == (asks.all, asks.exact);
        [if all { calls } else { Count::default() }, free]
    }
}

/// The files of the base that are gone, and the ones there are now. One that git says was moved is not gone.
fn files<'t>(before: &'t Tree, now: &'t Tree, moved: &Moved) -> [Vec<&'t str>; 2] {
    let lives = |file: &String| now.files.contains(file) || moved.values().any(|old| old == file);
    let gone = before.files.iter().filter(|file| !lives(file));
    [
        gone.map(String::as_str).collect(),
        now.files.iter().map(String::as_str).collect(),
    ]
}

/// The new functions that may be `name`: any of the places that shipped it, and of the others the ones like it.
fn beside<'t>(before: &'t Tree, now: &'t Tree, moved: &Moved, name: &str) -> BTreeSet<&'t str> {
    let shipped = before.calls.keys().filter(|(_, other)| other == name);
    let files: Vec<&str> = shipped.map(|(file, _)| file.as_str()).collect();
    let near = |new: &str| {
        let old = moved.get(new).map_or(new, String::as_str);
        files.iter().any(|file| is_near(before, now, file, old))
    };
    let fresh = now.calls.keys();
    let like = |new: &String| {
        let words = |tree: &'t Tree, name: &str| tree.words.get(name).into_iter().flatten();
        words(before, name).any(|old| words(now, new).any(|new| old.is_like(new)))
    };
    let fresh =
        fresh.filter(|(file, new)| !before.ships.contains_key(new) && (near(file) || like(new)));
    fresh.map(|(_, new)| new.as_str()).collect()
}

/// Whether a function that leaves `file` may turn up in `other`: of its package, or where it has none the file itself,
/// and once that is gone too any of its folder.
fn is_near(before: &Tree, now: &Tree, file: &str, other: &str) -> bool {
    let home = |tree: &Tree, file: &str| tree.homes.get(file).cloned();
    let folder = |file: &str| file.rsplit_once('/').map(|(folder, _)| folder.to_owned());
    match home(before, file) {
        Some(package) => home(before, other).or_else(|| home(now, other)) == Some(package),
        None if now.calls.keys().any(|(kept, _)| kept == file) => file == other,
        None => folder(file) == folder(other),
    }
}

/// Whether the function `name` of the base lives on under a new name: with its body, or in a function that called it
/// and calls a new one now.
fn is_renamed(before: &Tree, now: &Tree, moved: &Moved, name: &str) -> bool {
    let is_new = |name: &String| now.ships.contains_key(name) && !before.ships.contains_key(name);
    let bodies = before.ships.get(name);
    let same =
        |(new, own): (&String, _)| is_new(new) && bodies.is_some_and(|old| !old.is_disjoint(own));
    let called = |((file, caller), calls): (&(String, String), &BTreeSet<String>)| {
        let old = moved.get(file).unwrap_or(file).clone();
        let was = before.calls.get(&(old, caller.clone()));
        was.is_some_and(|was| was.contains(name)) && calls.iter().any(is_new)
    };
    now.ships.iter().any(same) || now.calls.iter().any(called)
}
