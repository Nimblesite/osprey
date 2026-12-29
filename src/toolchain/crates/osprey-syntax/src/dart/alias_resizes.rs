//! Collections that get another length where Dart throws
//! ([FLAVOR-DART-FIXED-LENGTH], [FLAVOR-DART-CHANGED-WHILE-LOOPING]): a list
//! made with a fixed length, and a collection that a loop still goes over.
use super::alias_events::Cause;
use super::alias_frames::Frame;
use super::alias_heap::Heap;
use super::alias_imports::Import;
use super::alias_scan::{Change, Point, Scan, Summary};
use super::alias_things::{Kind, Obj, Objs, Part, Thing};
use super::alias_told::{Act, By};
use super::alias_types::STEPS;
use super::ast::{DartArg, DartExpr, DartForIn};
use super::collection_ops::{is_mutator, Kind as Collection};
use osprey_ast::Position;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Methods that change the items of a collection and never how many there are.
const KEEP: [&str; 9] = [
    "fillRange",
    "first=",
    "last=",
    "setAll",
    "setRange",
    "shuffle",
    "sort",
    "updateAll",
    "[]=",
];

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

/// The changes after which a loop must not go on: how many frames are around
/// that loop, and where each is written.
pub(super) type Resizing = BTreeMap<(usize, u32, u32), Cause>;

/// A loop over a collection.
pub(super) struct Walk {
    /// How many frames are around it.
    frame: usize,
    /// What it goes over.
    objs: Objs,
    key: Option<Key>,
    call: Option<Call>,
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
}

impl Missed {
    fn by(name: &str) -> Option<Self> {
        match name {
            "indexWhere" => Some(Self::Index),
            "sort" => Some(Self::Sort),
            _ => None,
        }
    }
}

/// How a loop's body spells a key that the map has.
enum Key {
    /// `k`, in `for (final k in m.keys)`.
    Name(String),
    /// `e.key`, in `for (final e in m.entries)`.
    Entry(String),
}

impl Key {
    fn of_each(each: &DartForIn) -> Option<Self> {
        let name = each.variable.name.clone();
        match shown(&each.iterable)? {
            "keys" => Some(Self::Name(name)),
            "entries" => Some(Self::Entry(name)),
            _ => None,
        }
    }

    /// The first parameter of what `forEach` of a map calls.
    fn of_callback(args: &[DartArg]) -> Option<Self> {
        match args {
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

/// Whether the method `name` of a collection goes over it as a loop does.
pub(super) fn is_loop(name: &str) -> bool {
    LOOPS.iter().any(|(own, _)| *own == name)
}

/// Whether `method`, called with `args`, may change how many items there are.
pub(super) fn resizes(method: &str, args: &[DartArg]) -> bool {
    let adds = method != "update" || args.iter().any(|arg| arg.name.is_some());
    is_mutator(method) && adds && !KEEP.contains(&method)
}

/// What `kind.name(…)` makes: a list with a fixed length, unless `growable`
/// says otherwise.
pub(super) fn made_as(kind: &str, name: &str, args: &[DartArg]) -> Kind {
    let mut named = args.iter();
    let growable = named.find(|arg| arg.name.as_deref() == Some("growable"));
    let is_fixed = match growable.map(|arg| &arg.value) {
        Some(DartExpr::Bool(growable)) => !growable,
        Some(_) => true,
        None => name == "filled",
    };
    match name {
        "unmodifiable" => Kind::Fixed,
        _ if kind == "List" && is_fixed => Kind::Sized,
        _ => Kind::Other,
    }
}

impl Heap {
    /// Forgets the changes in the loops with `outer` frames around them or more.
    pub(super) fn leave_loops(&mut self, outer: usize) {
        if self.resizing.keys().any(|(frame, ..)| *frame >= outer) {
            Rc::make_mut(&mut self.resizing).retain(|(frame, ..), _| *frame < outer);
        }
    }

    /// Forgets the changes in the loop with `outer` frames around it, except those `before`.
    fn keep_changes(&mut self, outer: usize, before: &Resizing) {
        let is_new = |place: &(usize, u32, u32)| place.0 == outer && !before.contains_key(place);
        if self.resizing.keys().any(is_new) {
            Rc::make_mut(&mut self.resizing).retain(|place, _| !is_new(place));
        }
    }

    pub(super) fn join_resizing(&mut self, other: &Rc<Resizing>) {
        if !Rc::ptr_eq(&self.resizing, other) && !other.is_empty() {
            let more = other.iter().map(|(at, cause)| (*at, cause.clone()));
            Rc::make_mut(&mut self.resizing).extend(more);
        }
    }
}

impl Scan<'_> {
    /// Notes the loop `each`, which goes over `held`, as the next frame.
    pub(super) fn walks_each(&mut self, each: &DartForIn, held: &Objs, at: &Point) {
        self.walks_over(held, Key::of_each(each), None, at);
    }

    /// `run`, which gives the method `name` of `held` its arguments: one of
    /// [`LOOPS`] is a loop too.
    pub(super) fn walked<T>(
        &mut self,
        (name, args): (&str, &[DartArg]),
        held: &Objs,
        at: &mut Point,
        run: impl FnOnce(&mut Self, &mut Point) -> T,
    ) -> T {
        let resizing = (!RUN.contains(&name)).then(|| Rc::clone(&at.heap.resizing));
        let call = LOOPS.iter().find(|(own, _)| *own == name);
        if let Some(call) = call {
            self.enters(held, Key::of_callback(args), *call, at);
        }
        let answer = run(self, at);
        if call.is_some() {
            self.walked_all(at);
        }
        at.heap.resizing = resizing.unwrap_or_else(|| Rc::clone(&at.heap.resizing));
        answer
    }

    /// Notes a call that goes over `held` as the next loop.
    fn enters(
        &mut self,
        held: &Objs,
        key: Option<Key>,
        (name, ends): (&str, Option<bool>),
        at: &Point,
    ) {
        let call = Call {
            building: self.building.len(),
            ends,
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
    fn walks_over(&mut self, held: &Objs, key: Option<Key>, call: Option<Call>, at: &Point) {
        let mut objs = held.clone();
        let mut left: Vec<Obj> = held.iter().copied().collect();
        while let Some(view) = left.pop() {
            let sources = at.heap.cells.get(&(view, Part::Source));
            let sources = sources.into_iter().flat_map(|held| held.keys());
            left.extend(sources.filter(|source| objs.insert(**source)));
        }
        let frame = self.frames.len();
        self.loops.walks.push(Walk {
            frame,
            objs,
            key,
            call,
        });
    }

    /// A turn of the last loop ends at `at`: refuses the changes after which
    /// Dart throws when it goes on.
    pub(super) fn goes_on(&mut self, at: &mut Point) {
        let Some(walk) = self.loops.walks.last() else {
            return;
        };
        let frame = walk.frame;
        let missed = walk.call.as_ref().and_then(|call| call.missed);
        let resizing = Rc::clone(&at.heap.resizing);
        let own = resizing.iter().filter(|((of, ..), _)| *of == frame);
        for ((_, line, column), cause) in own.filter(|_| at.reached) {
            let pos = Position {
                line: *line,
                column: *column,
            };
            self.refuse(looping_refusal(missed, cause.by()), cause.by(), pos);
        }
        at.heap.leave_loops(frame);
    }

    /// Whether `index` is a key that some loop around got from its map.
    fn has_key(&self, objs: &Objs, index: &DartExpr) -> bool {
        self.loops.walks.iter().any(|walk| {
            let key = walk.key.as_ref().and_then(|key| key.spelled_by(index));
            key.is_some_and(|name| !self.rebound.contains(name))
                && objs.iter().all(|obj| walk.objs.contains(*obj))
        })
    }

    /// Whether a list among `objs` is being sorted, which drops what is written to it.
    pub(super) fn is_sorting(&self, objs: &Objs) -> bool {
        let sorts = |walk: &&Walk| {
            let missed = walk.call.as_ref().and_then(|call| call.missed);
            missed == Some(Missed::Sort)
        };
        let mut sorted = self.loops.walks.iter().filter(sorts);
        sorted.any(|walk| objs.iter().any(|obj| walk.objs.contains(*obj)))
    }

    /// Whether `target[index] = …` may add a key: only a map takes a new one.
    pub(super) fn may_add(&self, target: &DartExpr, objs: &Objs, index: &DartExpr) -> bool {
        let kind = self
            .type_of(target, STEPS)
            .as_ref()
            .and_then(Collection::of);
        kind == Some(Collection::Map) && !self.has_key(objs, index)
    }

    /// Notes that each of `objs` may get another length, and refuses that for
    /// one whose length is fixed.
    pub(super) fn resized(&mut self, objs: &Objs, act: Act<'_>, at: &mut Point) {
        self.tell_resized(objs, act.by);
        let is_fixed = |obj: &Obj| self.is_sized(*obj) && !self.is_told(*obj, act.pos);
        if objs.iter().any(is_fixed) {
            self.refuse(fixed_refusal(act.by), act.by, act.pos);
        }
        let changed = |walk: &&Walk| objs.iter().any(|obj| walk.objs.contains(*obj));
        for walk in self.loops.walks.iter().filter(changed) {
            let place = (walk.frame, act.pos.line, act.pos.column);
            let resizing = Rc::make_mut(&mut at.heap.resizing);
            let _known = resizing.entry(place).or_insert_with(|| Cause::of(act.by));
        }
    }

    /// Tells the functions around, unless that may be no collection at all.
    fn tell_resized(&mut self, objs: &Objs, by: By<'_>) {
        if matches!(by, By::Write { sure: false, .. }) {
            return;
        }
        for building in &mut self.building {
            let is_seen = |obj: &&Obj| building.scope != 0 || self.things.is_given(**obj);
            let changes = objs.iter().filter(is_seen).map(|obj| Change::Resized(*obj));
            building.summary.changes.extend(changes);
        }
    }

    /// What of the caller's gets another length in a call that does `summary`.
    pub(super) fn resized_by(
        &mut self,
        summary: &Summary,
        import: &mut Import<'_>,
        at: &Point,
    ) -> Objs {
        let resized = summary.changes.iter().filter_map(|change| match change {
            Change::Resized(obj) if !import.makes(&self.things, *obj) => Some(*obj),
            _ => None,
        });
        let resized: Vec<_> = resized.collect();
        self.all_imported(&resized, import, at)
    }

    /// Goes on after the function literal `node`. When it was given to code
    /// `elsewhere`, that may well run it once the loops around are done.
    pub(super) fn go_on_past(
        &mut self,
        node: &DartExpr,
        ways: Vec<Point>,
        elsewhere: bool,
        at: &mut Point,
    ) {
        let resizing = Rc::clone(&at.heap.resizing);
        self.go_on(node, ways, at);
        if elsewhere {
            at.heap.resizing = resizing;
        }
    }

    /// Whether `obj` is a list with a fixed length.
    fn is_sized(&self, obj: Obj) -> bool {
        match self.things.get(obj) {
            Thing::Made(made) => made.kind == Kind::Sized,
            Thing::Part(of, Part::Field(name)) if *self.things.get(*of) == Thing::World => {
                self.starts_sized(name)
            }
            _ => false,
        }
    }
}

fn changed_by(by: By<'_>) -> String {
    match by {
        By::Write { base, .. } => format!("`{base}`"),
        By::Call { function, .. } => format!("what `{function}` adds to or removes from"),
        By::Other => "what a function given to other code changes".to_owned(),
    }
}

/// Why adding to a list with a fixed length, or removing from it, is refused.
fn fixed_refusal(by: By<'_>) -> String {
    let what = changed_by(by);
    format!(
        "{what} may be a list with a fixed length, and Dart throws `Unsupported operation` when \
         an item is added or removed. Make the list with `growable: true`, or start from a copy, \
         such as `[...items]`"
    )
}

/// Why a change is refused while a loop goes on after it.
fn looping_refusal(missed: Option<Missed>, by: By<'_>) -> String {
    let what = changed_by(by);
    match missed {
        None => format!(
            "{what} may get another length while a loop goes over it, and Dart throws `Concurrent \
             modification` when the loop goes on. Go over a copy, such as `items.toList()`, or \
             `break` after the change"
        ),
        Some(Missed::Index) => format!(
            "{what} may get another length while `indexWhere` goes over it. Dart goes on with the \
             changed list, which Osprey can't do yet. Use a `for` loop with an index"
        ),
        Some(Missed::Sort) => format!(
            "{what} may change while `sort` puts it in order, and the change would be lost. \
             Change it before or after the call of `sort`"
        ),
    }
}
