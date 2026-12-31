//! Collections that change where Dart throws, or where a loop would miss it
//! ([FLAVOR-DART-FIXED-LENGTH], [FLAVOR-DART-CHANGED-WHILE-LOOPING]): a list
//! made with a fixed length, and a collection that a loop still goes over.
use super::alias_events::Cause;
use super::alias_heap::Heap;
use super::alias_imports::Import;
use super::alias_scan::{Change, Point, Scan, Summary};
use super::alias_things::{Kind, Obj, Objs, Part, Thing};
use super::alias_told::{Act, By, Place};
use super::alias_types::STEPS;
use super::alias_walks::Walk;
use super::ast::{DartArg, DartExpr};
use super::collection_ops::{is_mutator, Kind as Collection};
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

/// What a change does to a collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Touch {
    /// It may add an item, or remove one.
    Length,
    /// It puts other items where some were.
    Items,
    /// The same, through the name that the loop reads its list by.
    Live,
    /// Another value for what lazy code reads, or a change in that.
    State,
    /// It does one of these to this, which the caller may have given for what
    /// the loop goes over.
    Given(Obj),
}

/// What an item is given through: the item, where that is known, and the places
/// that hold its collection.
#[derive(Clone, Copy)]
pub(super) struct Through<'t> {
    pub(super) index: Option<&'t DartExpr>,
    pub(super) places: &'t [Place],
}

/// What a call changes of the collections that its caller holds.
#[derive(Default)]
pub(super) struct Touched {
    length: Objs,
    items: Objs,
    pub(super) states: Objs,
}

impl Touched {
    /// The collections among them.
    pub(super) fn collections(self) -> Objs {
        let mut all = self.length;
        all.extend(self.items);
        all
    }

    pub(super) fn extend(&mut self, other: Self) {
        self.length.extend(other.length);
        self.items.extend(other.items);
        self.states.extend(other.states);
    }
}

/// The changes after which a loop must not go on: how many frames are around
/// that loop, and where each is written.
pub(super) type Resizing = BTreeMap<(usize, u32, u32, Touch), Cause>;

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

impl Summary {
    /// What the function touches in this way.
    fn touched(&self, touch: Touch) -> impl Iterator<Item = Obj> + '_ {
        self.changes.iter().filter_map(move |change| match change {
            Change::Touched(obj, of) if *of == touch => Some(*obj),
            _ => None,
        })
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
    pub(super) fn keep_changes(&mut self, outer: usize, before: &Resizing) {
        let is_new =
            |place: &(usize, u32, u32, Touch)| place.0 == outer && !before.contains_key(place);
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
        self.tell_touched(objs, Touch::Length, act.by);
        let is_fixed = |obj: &Obj| self.is_sized(*obj) && !self.is_told(*obj, act.pos);
        if objs.iter().any(is_fixed) {
            self.refuse(fixed_refusal(act.by), act.by, act.pos);
        }
        let walks = self.loops.walks.iter().filter(|walk| walk.goes_over(objs));
        note(walks.map(|walk| (walk.frame, Touch::Length)), act, at);
        self.changes_given(self.loops.walks.iter(), objs, act, at);
        self.reads_change(objs, act, at);
        self.holders_change(objs, act, at);
    }

    /// Notes for each of `walks` that a caller may have given it one of `objs`.
    pub(super) fn changes_given<'w>(
        &self,
        walks: impl Iterator<Item = &'w Walk>,
        objs: &Objs,
        act: Act<'_>,
        at: &mut Point,
    ) {
        let given = |obj: &&Obj| self.may_be_given(**obj);
        for walk in walks.filter(|walk| walk.held().any(|obj| self.may_be_given(obj))) {
            let others = objs.iter().filter(given);
            let others = others.filter(|obj| walk.held().all(|own| own != **obj));
            note(others.map(|obj| (walk.frame, Touch::Given(*obj))), act, at);
        }
    }

    /// Notes that each of `objs` gets other items `through` what is known of that.
    pub(super) fn reset(
        &mut self,
        objs: &Objs,
        through: Through<'_>,
        act: Act<'_>,
        at: &mut Point,
    ) {
        self.tell_touched(objs, Touch::Items, act.by);
        let walks = self.loops.walks.iter();
        let walks = walks.filter(|walk| self.reads_item(walk, through.index));
        let changed = walks.clone().filter(|walk| walk.goes_over(objs));
        let touch = |walk: &Walk| self.reset_through(walk, through.places);
        note(changed.map(|walk| (walk.frame, touch(walk))), act, at);
        self.changes_given(walks, objs, act, at);
        self.reads_change(objs, act, at);
        self.holders_change(objs, act, at);
    }

    /// Notes that `objs` change, for each loop over what lazy code makes of them.
    pub(super) fn reads_change(&self, objs: &Objs, act: Act<'_>, at: &mut Point) {
        let walks = self.loops.walks.iter();
        let objs = self.with_any(objs);
        let read = walks.clone().filter(|walk| !walk.read.is_disjoint(&objs));
        note(read.map(|walk| (walk.frame, Touch::State)), act, at);
    }

    /// What other items, put in `places`, are to `walk`.
    fn reset_through(&self, walk: &Walk, places: &[Place]) -> Touch {
        if self.is_seen_by(walk, places) {
            Touch::Live
        } else {
            Touch::Items
        }
    }

    /// Whether `walk` still reads the item at `index`, or any where that is not known.
    fn reads_item(&self, walk: &Walk, index: Option<&DartExpr>) -> bool {
        walk.reads_items() && !index.is_some_and(|index| self.is_past(walk, index))
    }

    /// Notes all that a call has `touched`, which it changed in `places`.
    pub(super) fn touch_all(
        &mut self,
        touched: &Touched,
        places: &[Place],
        act: Act<'_>,
        at: &mut Point,
    ) {
        self.resized(&touched.length, act, at);
        let through = Through {
            index: None,
            places,
        };
        self.reset(&touched.items, through, act, at);
        self.states_change(&touched.states, act, at);
    }

    /// Tells the functions around, unless that may be no collection at all.
    pub(super) fn tell_touched(&mut self, objs: &Objs, touch: Touch, by: By<'_>) {
        if matches!(by, By::Write { sure: false, .. }) {
            return;
        }
        for building in &mut self.building {
            let is_seen = |obj: &&Obj| building.scope != 0 || self.things.is_given(**obj);
            let changes = objs
                .iter()
                .filter(is_seen)
                .map(|obj| Change::Touched(*obj, touch));
            building.summary.changes.extend(changes);
        }
    }

    /// What of the caller's a call changes that does `summary`.
    pub(super) fn touched_by(
        &mut self,
        summary: &Summary,
        import: &mut Import<'_>,
        at: &Point,
    ) -> Touched {
        let mut all = [Touch::Length, Touch::Items, Touch::State].map(|touch| {
            let mut own: Vec<_> = summary.touched(touch).collect();
            own.retain(|obj| !import.makes(&self.things, *obj));
            self.all_imported(&own, import, at)
        });
        let [length, items, states] = all.each_mut().map(std::mem::take);
        Touched {
            length,
            items,
            states,
        }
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

/// Notes what the change `act` does to each loop, told by the frames around it.
fn note(loops: impl Iterator<Item = (usize, Touch)>, act: Act<'_>, at: &mut Point) {
    for (frame, touch) in loops {
        let place = (frame, act.pos.line, act.pos.column, touch);
        let resizing = Rc::make_mut(&mut at.heap.resizing);
        let _known = resizing.entry(place).or_insert_with(|| Cause::of(act.by));
    }
}

pub(super) fn changed_by(by: By<'_>) -> String {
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

/// Why another item is refused in a collection that a loop still reads.
pub(super) fn items_refusal(by: By<'_>) -> String {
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
