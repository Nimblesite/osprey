//! Who would not see a change in place, and what the program is told
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_caches::Cache;
use super::alias_elsewhere::Away;
use super::alias_events::{Cause, Event};
use super::alias_frames::Frame;
use super::alias_literals::Literal;
use super::alias_scan::{Point, Scan};
use super::alias_telling::Telling;
use super::alias_things::{Kind, Made, Obj, Objs, Part, Thing};
use super::alias_wording::Missed;
use super::ast::DartType;
use super::collection_aliases::note;
use osprey_ast::fast_hash::FastSet;
use osprey_ast::Position;
use std::cell::OnceCell;
use std::collections::BTreeSet;

/// What a call is given besides a function literal, under a name no program has.
pub(super) const GIVEN: &str = "(given)";

/// Where a change to a collection is written.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Cell {
    /// A local.
    Name(String),
    /// A field of one of these things.
    Field(Objs, String),
    /// Nowhere: only what the expression answered changes.
    Nowhere,
}

impl Cell {
    fn is_field(&self, of: Obj, name: &str) -> bool {
        matches!(self, Self::Field(objs, field) if field == name && objs.contains(of))
    }

    fn is_name(&self, name: &str) -> bool {
        matches!(self, Self::Name(known) if known == name)
    }
}

/// What an in-place write goes through.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Place {
    pub(super) objs: Objs,
    pub(super) cell: Cell,
    /// Whether the write is to an item of what the cell holds.
    pub(super) inside: bool,
}

/// What the receiver of a `?.` chain stands for.
#[derive(Debug, Clone)]
pub(super) struct Stands {
    pub(super) place: Place,
    /// How a message names it.
    pub(super) spelled: String,
    pub(super) ty: Option<DartType>,
}

/// What makes a change.
#[derive(Clone, Copy)]
pub(super) enum By<'c> {
    /// A write to what this names; `sure` when that is a collection.
    Write { base: &'c str, sure: bool },
    /// A call of this function; `sure` when it can run no other code.
    Call {
        function: &'c str,
        sure: bool,
        cache: Option<Cache<'c>>,
    },
    /// A function literal, which other code may run at any time.
    Other,
}

impl By<'_> {
    pub(super) fn is_sure(self) -> bool {
        match self {
            Self::Write { sure, .. } | Self::Call { sure, .. } => sure,
            Self::Other => true,
        }
    }

    /// The function called, where it only keeps its answers in what changes.
    pub(super) fn cache(&self) -> Option<Cache<'_>> {
        match self {
            Self::Call { cache, .. } => *cache,
            _ => None,
        }
    }
}

/// A change, by what makes it and where.
#[derive(Clone, Copy)]
pub(super) struct Act<'c> {
    pub(super) by: By<'c>,
    pub(super) pos: Position,
}

impl Scan<'_> {
    /// Notes that the things of `place` change at `pos`, and refuses that when
    /// something read later would not see it.
    pub(super) fn changes(&mut self, place: &Place, by: By<'_>, pos: Position, at: &Point) {
        for obj in &place.objs {
            let above = at.heap.cells.above(&self.things, &Objs::from([*obj]));
            if self.change(*obj, &above, place, Act { by, pos }, at) {
                return;
            }
        }
    }

    /// The same for all of `places`, at the last call or statement.
    pub(super) fn changes_all(&mut self, places: &[Place], by: By<'_>, at: &Point) {
        let mut told = FastSet::default();
        self.tell_here();
        for place in places {
            if told.insert(place) {
                self.changes(place, by, self.near, at);
            }
        }
        self.telling = None;
    }

    /// The same for `obj`, one of them, which `above` hold. Answers whether that
    /// says enough of the others too.
    fn change(&mut self, obj: Obj, above: &Objs, place: &Place, act: Act<'_>, at: &Point) -> bool {
        let is_local = false;
        self.summarize(obj, above, place, act, is_local, at);
        if self.is_told(obj, act.pos) {
            return false;
        }
        let missed = self.who_missed(obj, above, place, act.by, at);
        missed.is_some_and(|missed| self.refuse_missed(&missed, obj, place, act, at))
    }

    /// Whether nothing is said of a change of `obj` at `pos`: that was done
    /// where it changes elsewhere.
    pub(super) fn is_told(&self, obj: Obj, pos: Position) -> bool {
        let told = self.told.get(&obj);
        !self.reporting || told.is_some_and(|told| *told != (pos.line, pos.column))
    }

    /// Who would not see the change.
    pub(super) fn who_missed(
        &self,
        obj: Obj,
        above: &Objs,
        place: &Place,
        by: By<'_>,
        at: &Point,
    ) -> Option<Missed> {
        if self.is_fixed(obj) {
            return Some(Missed::Constant);
        }
        let missed = self.missed(above, place, by, at);
        missed.or_else(|| self.missed_elsewhere(obj, place, at))
    }

    /// Refuses the change, which something read later would not see. Answers
    /// whether it does: some changes are let through.
    pub(super) fn refuse_missed(
        &mut self,
        missed: &Missed,
        obj: Obj,
        place: &Place,
        act: Act<'_>,
        at: &Point,
    ) -> bool {
        let Act { by, pos } = act;
        if self.is_one_of_many(missed, obj, place, by, at) {
            let _new = self.unsure.insert((pos.line, pos.column));
            return false;
        }
        if by.is_sure() && self.refusals().is_some() {
            let _new = self.told.insert(obj, (pos.line, pos.column));
        }
        let message = self.refusal(missed, obj, place, by, at);
        self.refuse(message, by, pos);
        true
    }

    /// Notes that what is told from now on is told at one point.
    pub(super) fn tell_here(&mut self) {
        self.telling = Some(Telling::default());
    }

    /// Whether the item written may be one that a loop made earlier and nothing
    /// else holds: after `out.add(row); row = [];`, `out[0]` is most likely
    /// not `row`. Such a write is let through, which the specification says,
    /// unless who misses it holds nothing that the loop made.
    fn is_one_of_many(
        &self,
        missed: &Missed,
        obj: Obj,
        place: &Place,
        by: By<'_>,
        at: &Point,
    ) -> bool {
        if !place.inside || !matches!(by, By::Write { .. }) {
            return false;
        }
        let older = place.objs.iter().filter(|obj| self.is_older(**obj));
        let unseen = older.filter(|obj| {
            let above = at.heap.cells.above(&self.things, &Objs::from([**obj]));
            self.missed(&above, place, by, at).is_none()
        });
        let sites: BTreeSet<_> = unseen
            .filter_map(|obj| self.things.made_at_any(*obj))
            .collect();
        let made_there = |obj: Obj| {
            let site = self.things.made_at_any(obj);
            site.is_some_and(|site| sites.contains(&site))
        };
        made_there(obj) || missed.held(at).any(made_there)
    }

    fn is_older(&self, obj: Obj) -> bool {
        matches!(self.things.get(obj), Thing::Made(made) if made.older)
    }

    fn refuse(&mut self, message: String, by: By<'_>, pos: Position) {
        let Some(refused) = self.refusals() else {
            return;
        };
        let notes = match by {
            By::Write { .. } => &mut refused.changes,
            By::Call { sure: false, .. } => &mut refused.calls,
            By::Call { .. } | By::Other => &mut refused.always,
        };
        note(notes, message, pos);
    }

    /// Refuses at `pos` what a call of `function` does, whatever the types are.
    pub(super) fn refuse_call(&mut self, message: String, pos: Position) {
        let by = By::Call {
            function: "",
            sure: true,
            cache: None,
        };
        self.refuse(message, by, pos);
    }

    /// The names read later that hold what a function is given, and that.
    pub(super) fn given_later(&self, at: &Point) -> Vec<(String, Objs)> {
        let names = at.heap.names.iter().filter_map(|(name, held)| {
            let given = held.iter().filter(|obj| self.may_be_given(**obj));
            let given: Objs = given.copied().collect();
            (!given.is_empty() && self.used_later(name, at)).then(|| (name.clone(), given))
        });
        names.collect()
    }

    /// What the functions around here do to what they are given. The change may go
    /// through a local of a function literal that ran elsewhere.
    pub(super) fn summarize(
        &mut self,
        obj: Obj,
        above: &Objs,
        place: &Place,
        act: Act<'_>,
        is_local: bool,
        at: &Point,
    ) {
        let given = self.things.is_given(obj);
        let mut apart = Vec::new();
        if given {
            let own = OnceCell::new();
            let known = self.telling.as_ref().map_or(&own, |telling| &telling.given);
            for (name, held) in known.get_or_init(|| self.given_later(at)) {
                if !place.cell.is_name(name) {
                    apart.extend(held.iter().filter(|other| **other != obj));
                }
            }
        }
        let hides = |frame: &Frame<'_>| matches!(&place.cell, Cell::Name(name) if frame.declares(name).is_some());
        let event = Event::Change {
            obj,
            above: above.clone(),
            place: place.clone(),
            apart,
            declared: if is_local {
                Some(usize::MAX)
            } else {
                self.frames.iter().rposition(hides)
            },
            cause: Cause::of(act.by),
        };
        self.happened(event, Some((act.pos.line, act.pos.column)));
    }

    /// Adds `event`, which is written at `pos`, to the summaries of the functions
    /// around.
    pub(super) fn happened(&mut self, event: Event, pos: Option<(u32, u32)>) {
        let told = self.replays.has_told();
        for building in self.building.iter_mut().skip(told) {
            building.hear(&event, &self.things);
        }
        self.replays.heard(event, pos);
    }

    /// Who holds one of `above` and would not see a change through `place`.
    fn missed(&self, above: &Objs, place: &Place, by: By<'_>, at: &Point) -> Option<Missed> {
        let heap = &at.heap;
        let sees = |cell: &Cell| cell == &place.cell || Some(cell) == self.rebinding.as_ref();
        let names = heap.names.iter();
        let mut names = names.filter(|(name, held)| {
            !held.is_disjoint(above)
                && !sees(&Cell::Name((*name).clone()))
                && !self.is_read_from(name, &place.cell)
                && !self.stands_for.contains_key(*name)
        });
        let used =
            |name: &str| self.read_later_but(name, by.cache()) || self.called_later(name, at);
        if let Some((name, _)) = names.find(|(name, _)| used(name)) {
            return Some(Missed::Name(name.clone()));
        }
        let field_sees = |of: Obj, field: &str| {
            let rebinding = self.rebinding.as_ref();
            place.cell.is_field(of, field) || rebinding.is_some_and(|cell| cell.is_field(of, field))
        };
        let mut homes = heap.homes(&self.things, above).into_iter();
        let is_there = |of: Obj| {
            let root = self.things.root_of(of);
            self.things.is_given(root) || root == of || self.is_alive(root, at)
        };
        if let Some((_, field)) = homes.find(|(of, field)| !field_sees(*of, field) && is_there(*of))
        {
            return Some(Missed::Field(field));
        }
        // The first of them, in the order of the cells.
        let holders = above.iter().flat_map(|obj| heap.cells.holders(*obj));
        let fields: BTreeSet<_> = holders.collect();
        for (of, part) in fields {
            if let Part::Field(field) = part
                && !field_sees(*of, field)
                && self.is_alive(*of, at)
            {
                return Some(Missed::Field(field.to_string()));
            }
        }
        let told = |scope: usize| {
            let mut buildings = self.building.iter();
            buildings.any(|building| building.scope == scope && building.by_name)
        };
        let unsure = matches!(by, By::Write { sure: false, .. });
        let untold = |obj: &Obj| match self.things.get(*obj) {
            Thing::Param(scope, _) => unsure || !told(*scope),
            _ => false,
        };
        if above.iter().any(untold) {
            return Some(Missed::Caller);
        }
        let base = match &place.cell {
            Cell::Name(name) => heap.names.get(name).cloned(),
            Cell::Field(of, field) => {
                let part = Part::field(field);
                let held = of
                    .iter()
                    .filter_map(|of| heap.cells.get(&(*of, part.clone())));
                Some(held.flat_map(|held| held.keys().copied()).collect())
            }
            Cell::Nowhere => None,
        };
        base.is_some_and(|base| heap.repeats(&base, above))
            .then_some(Missed::Twice)
    }

    /// The same for what may hold `obj` by a way that is not followed.
    fn missed_elsewhere(&self, obj: Obj, place: &Place, at: &Point) -> Option<Missed> {
        if !matches!(place.cell, Cell::Field(..)) {
            return None;
        }
        let own = Away::default();
        let away = self.telling.as_ref().map_or(&own, |telling| &telling.away);
        let some = Objs::from([obj]);
        let meeting = at.heap.meeting(&self.things, away, &some);
        let mut names = at.heap.names.iter();
        let name = names.find(|(name, held)| {
            !self.stands_for.contains_key(*name)
                && !held.contains(obj)
                && meeting.is_with(held)
                && self.used_later(name, at)
        });
        name.map(|(name, _)| Missed::Name(name.clone()))
    }

    /// Whether anything that may still run reads what `name` holds.
    pub(super) fn used_later(&self, name: &str, at: &Point) -> bool {
        self.read_later(name) || self.called_later(name, at)
    }

    /// What the literal at `site` made so far.
    pub(super) fn functions_at(&self, site: usize) -> Vec<Obj> {
        let made = [false, true].map(|older| {
            self.things.find(&Thing::Made(Made {
                site,
                nth: 0,
                older,
                open: false,
                kind: Kind::Function,
            }))
        });
        made.into_iter().flatten().collect()
    }

    /// Whether a function literal that reads `name` may still be called.
    fn called_later(&self, name: &str, at: &Point) -> bool {
        let reads = |literal: &Literal<'_>| {
            !literal.params.iter().any(|param| param.name == name)
                && self.uses.in_body(literal.body, name)
        };
        if let Some(telling) = &self.telling {
            let sites = || self.literals.keys().copied();
            let find = || sites().filter(|site| self.is_callable(*site, at)).collect();
            let callable = telling.callable.get_or_init(find).iter();
            let mut callable = callable.filter_map(|site| self.literals.get(site));
            return callable.any(|literal| reads(literal));
        }
        let mut literals = self.literals.iter();
        literals.any(|(site, literal)| reads(literal) && self.is_callable(*site, at))
    }

    /// Whether the literal at `site` may still be called after `at`.
    fn is_callable(&self, site: usize, at: &Point) -> bool {
        let mut made = self.functions_at(site).into_iter();
        made.any(|obj| self.is_held(obj, at, |holder| self.read_later(holder)))
    }

    /// Whether anything that may still run can reach `obj`.
    fn is_alive(&self, obj: Obj, at: &Point) -> bool {
        self.is_held(obj, at, |name| self.used_later(name, at))
    }

    /// Whether `obj` outlives the function, or a name that is `read` holds it.
    fn is_held(&self, obj: Obj, at: &Point, read: impl Fn(&str) -> bool) -> bool {
        at.heap.cells.leads_out(obj, |obj| {
            let mut names = at.heap.names.iter();
            at.heap.outlives(&self.things, obj)
                || names.any(|(name, held)| held.contains(obj) && read(name))
        })
    }
}
