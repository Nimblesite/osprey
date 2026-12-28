//! What running a function does to what it is given
//! ([FLAVOR-DART-COLLECTION-ALIASES]): its summary, with what a call gives it in
//! the place of its parameters.
use super::alias_heap::Heap;
use super::alias_scan::{slot_of, Change, Point, Scan, Summary};
use super::alias_things::{Made, Obj, Objs, Part, Slot, Thing, Things};
use super::alias_told::{given_refusal, By, Cell, Place};
use super::ast::{DartExpr, DartParam};
use osprey_ast::Position;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// How many new things of one call are told apart.
const MOST: usize = 8;

/// What a call gives the code it runs.
#[derive(Debug, Clone, Default)]
pub(super) struct Given {
    /// `this`, or what an extension's method is called on.
    pub(super) of: Objs,
    pub(super) args: Vec<(Option<String>, Objs)>,
}

impl Given {
    pub(super) fn to(of: Objs, args: Vec<Objs>) -> Self {
        Self {
            of,
            args: args.into_iter().map(|objs| (None, objs)).collect(),
        }
    }

    fn slot(&self, slot: &Slot) -> Objs {
        let mut args = self.args.iter();
        let found = match slot {
            Slot::Receiver => return self.of.clone(),
            Slot::At(index) => args.filter(|(label, _)| label.is_none()).nth(*index),
            Slot::Named(name) => args.find(|(label, _)| label.as_ref() == Some(name)),
        };
        found.map_or_default(|(_, objs)| objs.clone())
    }

    /// The same, once `site` has run again.
    fn aged(&self, things: &mut Things, site: usize) -> Self {
        let mut aged = |objs: &Objs| {
            let objs = objs.iter().map(|obj| match things.get(*obj) {
                // The object a constructor is about to fill.
                Thing::Made(made) if made.site == site && made.nth == 0 => *obj,
                _ => things.aged(*obj, site),
            });
            objs.collect()
        };
        let args = self.args.iter();
        Self {
            of: aged(&self.of),
            args: args
                .map(|(label, objs)| (label.clone(), aged(objs)))
                .collect(),
        }
    }

    /// The argument `index`, by position.
    pub(super) fn at(&self, index: usize) -> Objs {
        self.slot(&Slot::At(index))
    }

    /// The argument for the parameter `index` of `params`.
    pub(super) fn param(&self, params: &[DartParam], index: usize) -> Objs {
        let slot = params.get(index).map(|_| slot_of(params, index));
        slot.map_or_else(Objs::new, |slot| self.slot(&slot))
    }

    pub(super) fn all(&self) -> Objs {
        let args = self.args.iter();
        args.flat_map(|(_, objs)| objs.iter().copied()).collect()
    }
}

/// What each thing of a summary is at a call of the function.
type Known = BTreeMap<Obj, Rc<Objs>>;

/// Where a call is made, and what each function it may run finds there: the
/// caller's things are the same for all of them.
pub(super) struct Found<'a> {
    at: &'a Point,
    known: Known,
    /// What the call gives, once what it made before is told from what it makes.
    older: Option<Given>,
    /// What things hold by then, and what is known of them.
    aged: Option<(Point, Known)>,
}

impl<'a> Found<'a> {
    pub(super) fn at(at: &'a Point) -> Self {
        Self {
            at,
            known: Known::new(),
            older: None,
            aged: None,
        }
    }
}

/// How the things of a function's summary are those of a call of it.
pub(super) struct Import<'s> {
    scope: usize,
    /// The sites in a function literal; what others make is the same thing.
    own: Option<&'s BTreeSet<usize>>,
    given: &'s Given,
    /// The new things of which the summary leaves out what they hold.
    opened: &'s Objs,
    /// The call.
    site: usize,
    made: BTreeMap<(usize, usize), usize>,
    known: Known,
}

impl<'s> Import<'s> {
    /// For a call at `site` of the literal at `scope`.
    pub(super) fn of_literal(
        scope: usize,
        own: &'s BTreeSet<usize>,
        opened: &'s Objs,
        given: &'s Given,
        site: usize,
    ) -> Self {
        Self {
            scope,
            own: Some(own),
            given,
            opened,
            site,
            made: BTreeMap::new(),
            known: Known::new(),
        }
    }

    /// For what a function answers any call, made at `site`, of which nothing
    /// says what the things in `opened` hold.
    pub(super) fn of_function(opened: &'s Objs, given: &'s Given, site: usize) -> Self {
        Self {
            scope: 0,
            own: None,
            given,
            opened,
            site,
            made: BTreeMap::new(),
            known: Known::new(),
        }
    }

    /// Whether the call itself makes what `obj` is, or is a part of.
    fn makes(&self, things: &Things, obj: Obj) -> bool {
        let Thing::Made(made) = things.root(obj) else {
            return false;
        };
        self.own.is_none_or(|own| own.contains(&made.site))
    }

    /// What is known of the things the call does not make itself. Those it makes
    /// are numbered anew for each way it ends.
    fn known_of_caller(&mut self, things: &Things) -> Known {
        let mut known = std::mem::take(&mut self.known);
        known.retain(|obj, _| !self.makes(things, *obj));
        known
    }

    /// Whether a call that leaves things as `heap` makes any that last.
    fn makes_any(&self, things: &Things, heap: &Heap) -> bool {
        let cells = heap.cells.iter();
        let mut held = cells.flat_map(|((of, _), held)| held.keys().chain([of]));
        let mut names = heap
            .names
            .values()
            .chain([&heap.escaped, &heap.kept])
            .flatten();
        held.any(|obj| self.makes(things, *obj)) || names.any(|obj| self.makes(things, *obj))
    }
}

impl Scan<'_> {
    fn imported(&mut self, obj: Obj, import: &mut Import<'_>, at: &Point) -> Rc<Objs> {
        if let Some(known) = import.known.get(&obj) {
            return Rc::clone(known);
        }
        let same = || Objs::from([obj]);
        let found = match self.things.get(obj).clone() {
            Thing::This if import.scope == 0 => import.given.of.clone(),
            Thing::Param(scope, slot) if scope == import.scope => import.given.slot(&slot),
            Thing::World | Thing::This | Thing::Param(..) => same(),
            Thing::Part(of, part) => {
                let of = self.imported(of, import, at);
                at.heap.read(&mut self.things, &of, &part)
            }
            Thing::Inside(of) => {
                let of = self.imported(of, import, at);
                at.heap.within(&mut self.things, &of)
            }
            Thing::Made(made) if import.own.is_some_and(|own| !own.contains(&made.site)) => same(),
            Thing::Made(made) => {
                let next = match import.made.len().saturating_add(1) {
                    // One for all other function literals, one for the rest.
                    next if next > MOST => MOST.saturating_add(usize::from(made.function)),
                    next => next,
                };
                let nth = *import.made.entry((made.site, made.nth)).or_insert(next);
                self.made(Thing::Made(Made {
                    site: import.site,
                    nth,
                    open: made.open || import.opened.contains(&obj),
                    ..made
                }))
            }
        };
        let found = Rc::new(found);
        let _new = import.known.insert(obj, Rc::clone(&found));
        found
    }

    /// `objs` as things of the call.
    pub(super) fn all_imported<'o>(
        &mut self,
        objs: impl IntoIterator<Item = &'o Obj>,
        import: &mut Import<'_>,
        at: &Point,
    ) -> Objs {
        let mut all = Objs::new();
        for obj in objs {
            all.extend(self.imported(*obj, import, at).iter());
        }
        all
    }

    /// Does what `summary` says, and answers what the call does and each way on
    /// from it.
    pub(super) fn apply(
        &mut self,
        summary: &Summary,
        mut import: Import<'_>,
        by: By<'_>,
        pos: Position,
        found: &mut Found<'_>,
    ) -> (Objs, Vec<Point>) {
        let at = found.at;
        import.known = std::mem::take(&mut found.known);
        let changes = self.places(summary, &mut import, at);
        self.apart(summary, &mut import, by, pos, at);
        for place in changes {
            self.changes(&place, by, pos, at);
        }
        let mut answered = summary.answers.iter();
        let answers_new = answered.any(|obj| import.makes(&self.things, *obj));
        // What it makes is told from what an earlier call made there.
        let again = !self.applied.insert(import.site);
        let older = &*found
            .older
            .get_or_insert_with(|| import.given.aged(&mut self.things, import.site));
        let mut answers = Objs::new();
        let mut ways = Vec::new();
        found.known = import.known_of_caller(&self.things);
        for heap in &summary.heaps {
            let ages = again && (answers_new || import.makes_any(&self.things, heap));
            let (at, known) = if ages {
                let (at, known) = found.aged.get_or_insert_with(|| {
                    let mut at = at.clone();
                    at.heap.age(&mut self.things, import.site);
                    (at, Known::new())
                });
                (&*at, known)
            } else {
                (at, &mut found.known)
            };
            let mut import = Import {
                made: std::mem::take(&mut import.made),
                known: std::mem::take(known),
                given: if ages { older } else { import.given },
                ..import
            };
            answers.extend(self.all_imported(&summary.answers, &mut import, at));
            ways.push(self.left_with(heap, &mut import, pos, at));
            *known = import.known_of_caller(&self.things);
        }
        (answers, ways)
    }

    /// What things hold after a call that left them as `heap`.
    fn left_with(
        &mut self,
        heap: &Heap,
        import: &mut Import<'_>,
        pos: Position,
        at: &Point,
    ) -> Point {
        let mut after = at.clone();
        let mut stores = Vec::new();
        for ((of, part), held) in &heap.cells {
            let into = self.imported(*of, import, at);
            let mut objs = Objs::new();
            for obj in held.keys() {
                let start =
                    matches!(self.things.get(*obj), Thing::Part(from, Part::Item) if from == of);
                if !start || *part != Part::Item {
                    objs.extend(self.imported(*obj, import, at).iter());
                }
            }
            stores.push((into, part.clone(), objs));
        }
        for (into, part, objs) in stores {
            let field = matches!(part, Part::Field(_)) && into.len() == 1;
            for of in into.iter() {
                let alone = field && self.things.is_single(*of);
                if let Part::Field(name) = &part {
                    let of = self.things.holder(*of, &part);
                    let _known = self.stored.entry((of, name.to_string())).or_insert(pos);
                }
                after
                    .heap
                    .put(&mut self.things, *of, part.clone(), &objs, alone);
            }
        }
        for (name, objs) in &heap.names {
            let objs = self.all_imported(objs, import, at);
            if let Some(held) = after.heap.names.get_mut(name) {
                held.extend(objs);
            }
        }
        let many = self.all_imported(&heap.many, import, at);
        let escaped = self.all_imported(&heap.escaped, import, at);
        after.heap.many.extend(many);
        after.heap.escaped.extend(escaped);
        let kept = self.all_imported(&heap.kept, import, at);
        after.heap.kept.extend(kept);
        after
    }

    /// What the call changes, and through what.
    pub(super) fn places(
        &mut self,
        summary: &Summary,
        import: &mut Import<'_>,
        at: &Point,
    ) -> Vec<Place> {
        let mut places = Vec::new();
        for change in &summary.changes {
            let (objs, cell, inside) = match change {
                Change::Lost(obj) | Change::In(obj, ..) if import.makes(&self.things, *obj) => {
                    continue;
                }
                Change::Lost(obj) => {
                    let objs = self.imported(*obj, import, at);
                    ((*objs).clone(), Cell::Nowhere, false)
                }
                Change::In(obj, of, field) => {
                    let of = self.imported(*of, import, at);
                    let objs = self.imported(*obj, import, at);
                    ((*objs).clone(), self.cell_of(&of, field), false)
                }
                Change::Name(name, inside) => {
                    let held = at.heap.names.get(name).cloned().unwrap_or_default();
                    let objs = if *inside { self.items(&held, at) } else { held };
                    (objs, Cell::Name(name.clone()), *inside)
                }
            };
            places.push(Place { objs, cell, inside });
        }
        places
    }

    /// Refuses a call that gives a function one collection twice, when the
    /// function changes it through one and reads it through the other.
    fn apart(
        &mut self,
        summary: &Summary,
        import: &mut Import<'_>,
        by: By<'_>,
        pos: Position,
        at: &Point,
    ) {
        for (changed, read) in &summary.apart {
            let changed = self.imported(*changed, import, at);
            // Most calls change nothing the caller was given.
            let mut given = changed.iter().filter(|obj| self.things.is_given(**obj));
            if !self.reporting && given.next().is_none() {
                continue;
            }
            let read = self.all_imported(read, import, at);
            if let By::Call { function, .. } = by
                && self.reporting
                && at.heap.may_meet(&self.things, &changed, &read)
            {
                let message = given_refusal(function, "another name it reads");
                self.refuse_call(message, pos);
            }
            let read: Objs = read
                .into_iter()
                .filter(|obj| self.may_be_given(*obj))
                .collect();
            if read.is_empty() {
                continue;
            }
            for one in changed.iter().filter(|obj| self.things.is_given(**obj)) {
                for building in &mut self.building {
                    let known = building.summary.apart.entry(*one).or_default();
                    known.extend(&read);
                }
            }
        }
    }

    /// Whether `obj` may be a collection the caller has.
    pub(super) fn may_be_given(&self, obj: Obj) -> bool {
        self.things.is_given(obj)
            && !matches!(self.things.get(obj), Thing::World | Thing::This)
            && !self.things.is_object(obj)
            && !self.object_params.contains(&obj)
    }

    /// Runs one of `functions` at `node`; which one cannot be told.
    pub(super) fn run_any(
        &mut self,
        functions: &[usize],
        given: &Given,
        node: &DartExpr,
        sure: bool,
        at: &mut Point,
    ) -> Objs {
        let site = self.ran_at(node);
        let mut answers = Objs::new();
        let mut ways = Vec::new();
        let mut found = Found::at(at);
        for id in functions {
            let (objs, left) = self.run(*id, given, site, sure, &mut found);
            answers.extend(objs);
            ways.extend(left);
        }
        at.reached &= functions.is_empty() || !ways.is_empty();
        self.go_on(node, ways, at);
        answers
    }

    pub(super) fn run(
        &mut self,
        id: usize,
        given: &Given,
        site: usize,
        sure: bool,
        found: &mut Found<'_>,
    ) -> (Objs, Vec<Point>) {
        let project = self.project;
        let (Some(function), Some(summary)) = (project.functions.get(id), self.known.get(id))
        else {
            return (Objs::new(), vec![found.at.clone()]);
        };
        let summary = Rc::clone(summary);
        if let Some(callers) = self.callers.get_mut(id) {
            let _new = callers.insert(self.current);
        }
        let import = Import {
            scope: 0,
            own: None,
            given,
            opened: &summary.opened,
            site,
            made: BTreeMap::new(),
            known: Known::new(),
        };
        let by = By::Call {
            function: &function.name,
            sure,
            cache: project.cache(function),
        };
        self.apply(&summary, import, by, self.near, found)
    }
}
