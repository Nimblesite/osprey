//! [FLAVOR-DART-COLLECTION-ALIASES] A Dart collection is one object, whatever
//! names it has: `void fill(List<int> xs) { xs.add(1); }` changes the caller's
//! list. Here a collection is a value ([FLAVOR-DART-COLLECTION-WRITES]), so a
//! change made through one name never reaches another. A program that needs it
//! to is refused: a wrong answer nobody is told of is worse.
//!
//! `alias_scan` follows every function of a project and says which names,
//! fields and collections may hold one collection at each point. A change is
//! refused when one of them, read later, would not see it. This module holds
//! what is refused, and why.
use super::alias_order::ranks;
use super::alias_project::Project;
use super::alias_scan::{Scan, Summary};
use super::alias_things::Things;
use super::ast::DartFile;
use super::hierarchy::ProjectIndex;
use osprey_ast::Position;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// How often a function is scanned before its summary may only grow.
const SETTLING: usize = 2;

/// Who else holds what a name holds.
#[derive(Clone, Copy)]
pub(super) enum Shared<'n> {
    /// The caller, for a parameter.
    Caller,
    /// Another variable, field or collection.
    Name,
    /// The same, for what a call answers.
    Answered,
    /// Another collection holds the same items: `[...rows]`, `rows.toList()`.
    Items,
    /// The same collection, in a second place: `[row, row]`.
    Twice,
    /// A lazy collection of this name reads it.
    View(&'n str),
}

impl Shared<'_> {
    /// Why changing what `name` holds is refused.
    pub(super) fn refusal(self, name: &str) -> String {
        match self {
            Self::Caller => format!(
                "changing `{name}` here would not change the caller's collection, as it does in \
                 Dart. Return the new collection, or change a copy, such as `[...{name}]`"
            ),
            Self::Name => format!(
                "changing `{name}` here would not change the other variable, field or collection \
                 that holds it, as it does in Dart. Use one name for it, or change a copy, such \
                 as `[...{name}]`"
            ),
            Self::Answered => format!(
                "changing what `{name}` answers would not change the other variable, field or \
                 collection that holds it, as it does in Dart. Change that one, or keep a copy \
                 in a variable and change the copy"
            ),
            Self::Items => format!(
                "changing an item of `{name}` here would not change the other collection that \
                 holds the item, as it does in Dart. Change a copy of the item"
            ),
            Self::Twice => format!(
                "changing an item of `{name}` here would not change the other place in `{name}` \
                 that holds it, as it does in Dart. Put a copy of the item in each place"
            ),
            Self::View(view) => format!(
                "`{view}` would not show this change to `{name}`, as it does in Dart. Copy it \
                 with `toList()` where it is made, or make it again after the change"
            ),
        }
    }
}

/// Messages by the line and column they are about.
type Notes = BTreeMap<(u32, u32), String>;

/// What a file does that some other name for the same collection would miss.
#[derive(Debug, Default, Clone)]
pub(super) struct Refused {
    /// Changes, each refused if what it changes proves to be a collection.
    pub(super) changes: Notes,
    /// Calls that give a collection to a function that changes it, each refused
    /// if the method is not a collection's own.
    pub(super) calls: Notes,
    /// What is refused whatever the types are.
    pub(super) always: Notes,
    /// Texts, each refused if the program knows a class for the value that may
    /// change what a later one reads.
    pub(super) texts: super::alias_texts::Unsure,
    /// The `for`-`in` loops whose list gets other items while they go over it: they read each as it is by then.
    pub(super) live: BTreeSet<(u32, u32)>,
    /// The locals a `try` writes that something reads once it has thrown.
    pub(super) read_after: super::lost_writes::ReadAfter,
}

impl Refused {
    /// Adds what another function of the file does.
    fn add(&mut self, other: Self) {
        self.changes.extend(other.changes);
        self.calls.extend(other.calls);
        self.always.extend(other.always);
        self.live.extend(other.live);
        for (text, told) in other.texts {
            self.texts.entry(text).or_default().extend(told);
        }
        for (pos, names) in other.read_after {
            self.read_after.entry(pos).or_default().extend(names);
        }
    }
}

pub(super) fn note(notes: &mut Notes, message: String, pos: Position) {
    drop(notes.insert((pos.line, pos.column), message));
}

/// What the scan of a whole project found.
#[derive(Debug, Default, Clone)]
pub(super) struct Aliases {
    /// By the address of each file's syntax tree.
    refused: BTreeMap<usize, Refused>,
    /// The names given another value after their first.
    rebound: BTreeSet<String>,
    /// The fields whose collection is changed in place somewhere.
    grown: BTreeSet<String>,
}

impl Aliases {
    pub(super) fn of(files: &[&DartFile], index: &ProjectIndex) -> Self {
        let project = Project::of(files, index);
        Self::found(files, &project, scanned(files, &project))
    }

    fn found(files: &[&DartFile], project: &Project<'_>, scan: Scan<'_>) -> Self {
        let mut refused = vec![Refused::default(); files.len()];
        for (function, own) in project.functions.iter().zip(scan.refused) {
            if let Some(file) = refused.get_mut(function.file) {
                file.add(own);
            }
        }
        let addresses = files.iter().map(|file| std::ptr::from_ref(*file).addr());
        Self {
            refused: addresses.zip(refused).collect(),
            rebound: scan.rebound,
            grown: scan.grown.into_iter().map(|(_, field, _)| field).collect(),
        }
    }

    /// Whether `name` may come to hold another collection than its first.
    pub(super) fn rebinds(&self, name: &str) -> bool {
        self.rebound.contains(name)
    }

    /// Whether something changes the collection a field `name` holds in place.
    pub(super) fn grows(&self, name: &str) -> bool {
        self.grown.contains(name)
    }

    /// What `file`, one of the project's, does that has to be refused.
    pub(super) fn refused(&self, file: &DartFile) -> Refused {
        let address = std::ptr::from_ref(file).addr();
        self.refused.get(&address).cloned().unwrap_or_default()
    }
}

/// Scans every function of `project` once, and answers how many calls each has.
fn scanned_once<'p>(files: &[&'p DartFile], project: &'p Project<'p>) -> (Scan<'p>, Vec<usize>) {
    let mut first = Scan::new(project);
    first.things = Things::with(project.fields(files, &BTreeSet::new()));
    let sizes = (0..project.functions.len()).map(|id| {
        let _first = first.function(id);
        first.since.applied.len()
    });
    let sizes = sizes.collect();
    (first, sizes)
}

/// Scans every function of `project` until nothing new is found.
pub(super) fn scanned<'p>(files: &[&'p DartFile], project: &'p Project<'p>) -> Scan<'p> {
    // What it changes in place says which fields have to be followed.
    let (first, mut sizes) = scanned_once(files, project);
    let grown = first.grown.iter().map(|(_, field, _)| field.as_str());
    let fields = project.fields(files, &grown.collect());
    let mut scan = Scan::new(project);
    scan.things = Things::with(fields);
    scan.grown = first.grown;
    scan.rebound = first.rebound;
    scan.reporting = true;
    // Each of the two sets also says what the scan of a function finds.
    let mut found = None;
    while found != Some((scan.grown.len(), scan.rebound.len())) {
        found = Some((scan.grown.len(), scan.rebound.len()));
        settle(&mut scan, &ranks(&first.callers), &mut sizes);
    }
    scan
}

/// Scans each function until the summaries of what it calls stay the same.
fn settle(scan: &mut Scan<'_>, ranks: &[usize], sizes: &mut [usize]) {
    let count = scan.project.functions.len();
    // Those that call each other take turns, so that one is not scanned again
    // for each of the others; the ones that do little go first.
    let place = |scans: &[usize], sizes: &[usize], id: usize| {
        let of = |all: &[usize]| all.get(id).copied().unwrap_or(0);
        (of(ranks), of(scans), of(sizes), id)
    };
    let mut scans = vec![0_usize; count];
    let mut waiting: BTreeSet<_> = (0..count).map(|id| place(&scans, sizes, id)).collect();
    while let Some((.., id)) = waiting.pop_first() {
        let times = scans.get_mut(id).map_or(0, |times| {
            *times = times.saturating_add(1);
            *times
        });
        let is_new = scan.learns(id, times);
        if let Some(size) = sizes.get_mut(id) {
            // One that waits keeps the place it waits in.
            *size = (*size).max(scan.since.applied.len());
        }
        if is_new {
            let callers = scan.callers.get(id).into_iter().flatten();
            waiting.extend(callers.map(|caller| place(&scans, sizes, *caller)));
        }
    }
}

impl Scan<'_> {
    /// Scans the function `id`, which makes that many `times`. Answers whether it
    /// does something that was not known.
    fn learns(&mut self, id: usize, times: usize) -> bool {
        let mut summary = self.function(id);
        let Some(known) = self.known.get(id).cloned() else {
            return false;
        };
        if times > SETTLING {
            summary.join(self, &known);
        }
        let is_new = summary != *known;
        if let Some(known) = self.known.get_mut(id).filter(|_| is_new) {
            *known = Rc::new(summary);
        }
        is_new
    }
}

impl Summary {
    /// Adds what an earlier scan found, and takes all ways on as one.
    pub(super) fn join(&mut self, scan: &mut Scan<'_>, known: &Self) {
        self.changes.extend(known.changes.iter().cloned());
        for (changed, read) in &known.apart {
            self.apart.entry(*changed).or_default().extend(read);
        }
        self.answers.extend(&known.answers);
        self.opened.extend(&known.opened);
        let mut heaps = std::mem::take(&mut self.heaps).into_iter();
        let one = heaps.next().map(|mut first| {
            first.join(&mut scan.things, heaps.chain(known.heaps.iter().cloned()));
            first
        });
        self.heaps = one.map_or_else(|| known.heaps.clone(), |one| vec![one]);
    }
}
