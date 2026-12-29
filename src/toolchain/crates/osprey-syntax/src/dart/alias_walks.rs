//! Loops over a collection, and the methods of Dart's library that go over one as
//! a loop does ([FLAVOR-DART-CHANGED-WHILE-LOOPING]).
use super::alias_frames::Frame;
use super::alias_resizes::{changed_by, Touch};
use super::alias_scan::{Point, Scan};
use super::alias_things::{Obj, Objs, Part};
use super::alias_told::By;
use super::alias_types::STEPS;
use super::ast::{DartArg, DartExpr, DartForIn};
use super::collection_ops::Kind as Collection;
use osprey_ast::Position;
use std::rc::Rc;

/// Methods that run the function they are given before they answer. Others keep
/// it, or run it once somebody reads what they answer.
const RUN: [&str; 17] = [
    "any",
    "every",
    "firstWhere",
    "firstWhereOrNull",
    "fold",
    "forEach",
    "indexWhere",
    "lastIndexWhere",
    "lastWhere",
    "putIfAbsent",
    "reduce",
    "removeWhere",
    "retainWhere",
    "singleWhere",
    "sort",
    "update",
    "updateAll",
];

/// Methods that go over the collection as a loop does, each with the answer of
/// its function that ends the loop at once. Those of the second half give their
/// function an item once somebody reads theirs, which is a loop too.
const LOOPS: [(&str, Option<bool>); 22] = [
    ("any", Some(true)),
    ("every", Some(false)),
    ("firstWhere", Some(true)),
    ("firstWhereOrNull", Some(true)),
    ("fold", None),
    ("forEach", None),
    ("indexWhere", Some(true)),
    ("lastWhere", Some(true)),
    ("reduce", None),
    ("removeWhere", None),
    ("retainWhere", None),
    ("singleWhere", None),
    ("sort", None),
    ("updateAll", None),
    ("expand", None),
    ("map", None),
    ("mapIndexed", None),
    ("skipWhile", None),
    ("takeWhile", Some(false)),
    ("where", None),
    ("whereIndexed", None),
    ("whereNot", None),
];

/// Views that show the keys of a map they are made of, each by its own name.
const SOME: [&str; 5] = ["reversed", "skip", "skipWhile", "take", "where"];

/// A loop over a collection.
pub(super) struct Walk {
    /// How many frames are around it.
    pub(super) frame: usize,
    /// What it goes over.
    pub(super) objs: Objs,
    key: Option<Key>,
    /// Whether it goes over the keys of a map, whatever they stand for.
    by_keys: bool,
    /// Where it stands, for a `for`-`in` loop over a local list that never becomes another one. That reads the items as
    /// they are by then.
    live: Option<Position>,
    call: Option<Call>,
}

impl Walk {
    /// Whether the loop sees the items of what it goes over.
    pub(super) const fn reads_items(&self) -> bool {
        !self.by_keys
    }

    fn missed(&self) -> Option<Missed> {
        self.call.as_ref().and_then(|call| call.missed)
    }

    /// Whether the loop may miss a change of the item it is at, which it drops or keeps by the item it had.
    fn picks(&self) -> bool {
        matches!(self.missed(), Some(Missed::Pick | Missed::Sort))
    }
}

/// A method that is a loop.
struct Call {
    /// How many functions are built around it.
    building: usize,
    /// The answer of its function that ends it.
    ends: Option<bool>,
    missed: Option<Missed>,
}

/// A method that Dart lets go on after a change, and that Osprey runs on the
/// list as it was.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Missed {
    /// It reads the list as it is by then.
    Index,
    /// It writes the items in their new order at the end.
    Sort,
    /// It keeps some of the items it had.
    Pick,
}

impl Missed {
    fn by(name: &str) -> Option<Self> {
        match name {
            "indexWhere" => Some(Self::Index),
            "sort" => Some(Self::Sort),
            "removeWhere" | "retainWhere" => Some(Self::Pick),
            _ => None,
        }
    }
}

/// How a loop's body spells a key that the map has, or the index of the item it is at.
enum Key {
    /// `k`, in `for (final k in m.keys)`.
    Name(String),
    /// `e.key`, in `for (final e in m.entries)`.
    Entry(String),
}

impl Key {
    fn of_each(each: &DartForIn) -> Option<Self> {
        if let Some(index) = &each.index {
            return Some(Self::Name(index.name.clone()));
        }
        let name = each.variable.name.clone();
        match shown(&each.iterable)? {
            "keys" => Some(Self::Name(name)),
            "entries" => Some(Self::Entry(name)),
            _ => None,
        }
    }

    /// The first parameter of what `forEach` of a map calls. Those of `reduce` and `sort` are items.
    fn of_callback(name: &str, args: &[DartArg]) -> Option<Self> {
        match args {
            _ if matches!(name, "reduce" | "sort") => None,
            [DartArg {
                value: DartExpr::Lambda { params, .. },
                ..
            }] if params.len() == 2 => params.first().map(|key| Self::Name(key.name.clone())),
            _ => None,
        }
    }

    /// The variable that `index` reads, if that spells this key.
    fn spelled_by<'e>(&self, index: &'e DartExpr) -> Option<&'e str> {
        match (self, index) {
            (Self::Name(name), DartExpr::Ident(own)) => (own == name).then_some(own),
            (Self::Entry(name), DartExpr::Field { target, field }) if field == "key" => {
                match &**target {
                    DartExpr::Ident(own) => (own == name).then_some(own),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// The member of a map that `iterable` shows, all of it or some.
fn shown(iterable: &DartExpr) -> Option<&str> {
    match iterable {
        DartExpr::Field { target, field } if SOME.contains(&field.as_str()) => shown(target),
        DartExpr::Field { field, .. } => Some(field),
        DartExpr::Call { callee, .. } => match &**callee {
            DartExpr::Field { target, field } if SOME.contains(&field.as_str()) => shown(target),
            _ => None,
        },
        _ => None,
    }
}

/// Whether a loop over `iterable` goes over the keys of a map.
fn goes_by_keys(iterable: &DartExpr) -> bool {
    shown(iterable) == Some("keys")
}

/// `held`, and all that the views among it are made of.
fn with_sources(held: &Objs, at: &Point) -> Objs {
    let mut objs = held.clone();
    let mut left: Vec<Obj> = held.iter().copied().collect();
    while let Some(view) = left.pop() {
        let sources = at.heap.cells.get(&(view, Part::Source));
        let sources = sources.into_iter().flat_map(|held| held.keys());
        left.extend(sources.filter(|source| objs.insert(**source)));
    }
    objs
}

/// Whether the method `name` of a collection goes over it as a loop does.
pub(super) fn is_loop(name: &str) -> bool {
    LOOPS.iter().any(|(own, _)| *own == name)
}

impl Scan<'_> {
    /// Notes the loop `each`, which goes over `held`, as the next frame.
    pub(super) fn walks_each(&mut self, each: &DartForIn, held: &Objs, at: &Point) {
        let by_keys = goes_by_keys(&each.iterable);
        self.walks_over(held, (Key::of_each(each), by_keys), None, at);
        let live = self.reads_live(each, at).then_some(each.pos);
        if let Some(walk) = self.loops.walks.last_mut() {
            walk.live = live;
        }
    }

    /// Whether `each` goes over a local list under the one name that its changes are written to.
    fn reads_live(&self, each: &DartForIn, at: &Point) -> bool {
        let DartExpr::Ident(name) = &each.iterable else {
            return false;
        };
        let mut own = each.index.iter().map(|index| &index.name);
        let hidden = each.variable.name == *name || own.any(|index| index == name);
        let kind = self.type_of(&each.iterable, STEPS);
        let is_list = kind.as_ref().and_then(Collection::of) == Some(Collection::List);
        let is_local = at.heap.names.contains_key(name);
        is_list && is_local && !hidden && !self.rebound.contains(name)
    }

    /// `run`, which gives the method `name` of `held` its arguments: one of
    /// [`LOOPS`] is a loop too.
    pub(super) fn walked<T>(
        &mut self,
        called: (&DartExpr, &str, &[DartArg]),
        held: &Objs,
        at: &mut Point,
        run: impl FnOnce(&mut Self, &mut Point) -> T,
    ) -> T {
        let (_, name, _) = called;
        let before = Rc::clone(&at.heap.resizing);
        self.enters(called, held, at);
        let answer = run(self, at);
        if is_loop(name) {
            self.walked_all(at);
        }
        if !RUN.contains(&name) {
            at.heap.resizing = before;
        }
        answer
    }

    /// Notes a call that goes over `held` as the next loop, if it does.
    fn enters(
        &mut self,
        (target, name, args): (&DartExpr, &str, &[DartArg]),
        held: &Objs,
        at: &Point,
    ) {
        let Some((_, ends)) = LOOPS.iter().find(|(own, _)| *own == name) else {
            return;
        };
        let key = (Key::of_callback(name, args), goes_by_keys(target));
        let call = Call {
            building: self.building.len(),
            ends: *ends,
            missed: Missed::by(name),
        };
        self.walks_over(held, key, Some(call), at);
        self.frames.push(Frame::Next(Vec::new()));
    }

    /// `run`, which is given to the last loop by name, such as `orElse`: it runs
    /// once that loop is over.
    pub(super) fn after_walk<T>(
        &mut self,
        at: &mut Point,
        run: impl FnOnce(&mut Self, &mut Point) -> T,
    ) -> T {
        let walk = self.loops.walks.last().filter(|walk| walk.call.is_some());
        let Some(frame) = walk.map(|walk| walk.frame) else {
            return run(self, at);
        };
        let before = Rc::clone(&at.heap.resizing);
        let answer = run(self, at);
        let mut ways = std::mem::take(&mut self.forks.ways);
        for at in ways.iter_mut().chain([at]) {
            at.heap.keep_changes(frame, &before);
        }
        self.forks.ways = ways;
        answer
    }

    /// A function answers `value` at `at`, which may end the loop that calls it.
    pub(super) fn answers_loop(&self, value: Option<&DartExpr>, at: &mut Point) {
        let Some(DartExpr::Bool(value)) = value else {
            return;
        };
        let around = self.building.len().checked_sub(1);
        let is_own = |walk: &&Walk| {
            let call = walk.call.as_ref();
            call.is_some_and(|call| Some(call.building) == around && call.ends == Some(*value))
        };
        if let Some(walk) = self.loops.walks.iter().rev().find(is_own) {
            at.heap.leave_loops(walk.frame);
        }
    }

    /// Leaves the last loop, a call of a method, whose turns end at `at` and at the other ways of the statement.
    fn walked_all(&mut self, at: &mut Point) {
        let mut ways = std::mem::take(&mut self.forks.ways);
        for at in &mut ways {
            self.goes_on(at);
        }
        self.forks.ways = ways;
        self.goes_on(at);
        let _done = (self.frames.pop(), self.loops.walks.pop());
    }

    /// A view reads what it is made of while the loop runs.
    fn walks_over(
        &mut self,
        held: &Objs,
        (key, by_keys): (Option<Key>, bool),
        call: Option<Call>,
        at: &Point,
    ) {
        let objs = with_sources(held, at);
        let frame = self.frames.len();
        self.loops.walks.push(Walk {
            frame,
            objs,
            key,
            by_keys,
            live: None,
            call,
        });
    }

    /// A turn of the last loop ends at `at`: refuses the changes after which
    /// Dart throws when it goes on, or that the loop would miss.
    pub(super) fn goes_on(&mut self, at: &mut Point) {
        let Some(walk) = self.loops.walks.last() else {
            return;
        };
        let (frame, each, missed) = (walk.frame, walk.live, walk.missed());
        let resizing = Rc::clone(&at.heap.resizing);
        let own = resizing.iter().filter(|((of, ..), _)| *of == frame);
        for ((_, line, column, touch), cause) in own.filter(|_| at.reached) {
            let (line, column) = (*line, *column);
            if let Some(each) = each.filter(|_| *touch == Touch::Items) {
                self.lives(each);
            } else {
                let why = looping_refusal(missed, *touch, cause.by());
                self.refuse(why, cause.by(), Position { line, column });
            }
        }
        at.heap.leave_loops(frame);
    }

    /// Notes that the loop at `pos` reads each item as it is by then.
    fn lives(&mut self, pos: Position) {
        if let Some(found) = self.refusals() {
            let _new = found.live.insert((pos.line, pos.column));
        }
    }

    /// Whether `index` is a key that some loop around got from its map.
    pub(super) fn has_key(&self, objs: &Objs, index: &DartExpr) -> bool {
        self.loops
            .walks
            .iter()
            .any(|walk| self.is_at(walk, index) && objs.iter().all(|obj| walk.objs.contains(*obj)))
    }

    /// Whether `index` is the key or the index of the item that `walk` is at.
    fn is_at(&self, walk: &Walk, index: &DartExpr) -> bool {
        let key = walk.key.as_ref().and_then(|key| key.spelled_by(index));
        key.is_some_and(|name| !self.rebound.contains(name))
    }

    /// Whether `walk` doesn't read the item at `index` again.
    pub(super) fn is_past(&self, walk: &Walk, index: &DartExpr) -> bool {
        !walk.picks() && self.is_at(walk, index)
    }
}

/// Why a change is refused while a loop goes on after it.
fn looping_refusal(missed: Option<Missed>, touch: Touch, by: By<'_>) -> String {
    let what = changed_by(by);
    match (missed, touch) {
        (Some(Missed::Sort), _) => format!(
            "{what} may change while `sort` puts it in order, and the change would be lost. \
             Change it before or after the call of `sort`"
        ),
        (_, Touch::Items) => items_refusal(by),
        (None | Some(Missed::Pick), Touch::Length) => format!(
            "{what} may get another length while a loop goes over it, and Dart throws `Concurrent \
             modification` when the loop goes on. Go over a copy, such as `items.toList()`, or \
             `break` after the change"
        ),
        (Some(Missed::Index), Touch::Length) => format!(
            "{what} may get another length while `indexWhere` goes over it. Dart goes on with the \
             changed list, which Osprey can't do yet. Use a `for` loop with an index"
        ),
    }
}

/// Why another item is refused in a collection that a loop still reads.
fn items_refusal(by: By<'_>) -> String {
    let what = match by {
        By::Call { function, .. } => format!("what `{function}` changes"),
        _ => changed_by(by),
    };
    format!(
        "{what} may get another item while a loop goes over it. Dart's loop would read the new \
         item, which Osprey's can't do yet. Use a `for` loop with an index, or go over a copy, \
         such as `items.toList()`, to read the old one"
    )
}
