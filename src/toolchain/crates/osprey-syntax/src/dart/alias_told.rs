//! Who would not see a change in place, and what the program is told
//! ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_caches::Cache;
use super::alias_operands::is_operands;
use super::alias_scan::{Change, Point, Scan};
use super::alias_things::{Made, Obj, Objs, Part, Thing};
use super::ast::DartType;
use super::collection_aliases::{note, Shared};
use super::static_cells::mentions_in;
use osprey_ast::Position;

/// What a call is given besides a function literal, under a name no program has.
pub(super) const GIVEN: &str = "(given)";

/// Where a change to a collection is written.
#[derive(Debug, Clone, PartialEq, Eq)]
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
        matches!(self, Self::Field(objs, field) if field == name && objs.contains(&of))
    }

    fn is_name(&self, name: &str) -> bool {
        matches!(self, Self::Name(known) if known == name)
    }
}

/// What an in-place write goes through.
#[derive(Debug, Clone)]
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

/// Who would not see a change.
enum Missed {
    Name(String),
    Field(String),
    /// The caller, which cannot be told.
    Caller,
    /// The same collection, in a second place.
    Twice,
}

impl Missed {
    fn spelled(&self) -> String {
        match self {
            Self::Name(name) if name == GIVEN => "what is given along with it".to_owned(),
            Self::Name(name) if is_operands(name) => "what stands to its left".to_owned(),
            Self::Name(name) | Self::Field(name) => format!("`{name}`"),
            Self::Caller => "the caller's collection".to_owned(),
            Self::Twice => "the other place that holds it".to_owned(),
        }
    }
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
    fn is_sure(self) -> bool {
        match self {
            Self::Write { sure, .. } | Self::Call { sure, .. } => sure,
            Self::Other => true,
        }
    }

    /// The function called, where it only keeps its answers in what changes.
    fn cache(&self) -> Option<Cache<'_>> {
        match self {
            Self::Call { cache, .. } => *cache,
            _ => None,
        }
    }
}

impl Scan<'_> {
    /// Notes that the things of `place` change at `pos`, and refuses that when
    /// something read later would not see it.
    pub(super) fn changes(&mut self, place: &Place, by: By<'_>, pos: Position, at: &Point) {
        for obj in &place.objs {
            let above = at.heap.above(&self.things, &Objs::from([*obj]));
            if by.is_sure() || matches!(by, By::Call { .. }) {
                self.summarize(*obj, &above, place, at);
            }
            let told = self.told.get(obj);
            if !self.reporting || told.is_some_and(|told| *told != (pos.line, pos.column)) {
                continue;
            }
            let missed = self.missed(&above, place, by, at);
            if let Some(missed) = missed.or_else(|| self.missed_elsewhere(*obj, place, at)) {
                if self.is_one_of_many(place, by, at) {
                    let _new = self.unsure.insert((pos.line, pos.column));
                    return;
                }
                if by.is_sure() && self.refusals().is_some() {
                    let _new = self.told.insert(*obj, (pos.line, pos.column));
                }
                let message = self.refusal(&missed, *obj, place, by, at);
                self.refuse(message, by, pos);
                return;
            }
        }
    }

    /// Whether the item written may be one that a loop made earlier and nothing
    /// else holds: after `out.add(row); row = [];`, `out[0]` is most likely
    /// not `row`. Such a write is let through, which the specification says.
    fn is_one_of_many(&self, place: &Place, by: By<'_>, at: &Point) -> bool {
        let is_older = |obj: &Obj| matches!(self.things.get(*obj), Thing::Made(made) if made.older);
        let mut older = place.objs.iter().filter(|obj| is_older(obj));
        place.inside
            && matches!(by, By::Write { .. })
            && older.any(|obj| {
                let above = at.heap.above(&self.things, &Objs::from([*obj]));
                self.missed(&above, place, by, at).is_none()
            })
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

    /// What the functions around here do to what they are given.
    fn summarize(&mut self, obj: Obj, above: &Objs, place: &Place, at: &Point) {
        let given = self.things.is_given(obj);
        let mut apart = Vec::new();
        if given {
            for (name, held) in &at.heap.names {
                let other = |other: &&Obj| **other != obj && self.may_be_given(**other);
                let others: Vec<_> = held.iter().filter(other).copied().collect();
                if !others.is_empty() && !place.cell.is_name(name) && self.used_later(name, at) {
                    apart.extend(others);
                }
            }
        }
        let frames = &self.frames;
        let things = &self.things;
        for building in &mut self.building {
            let literal = building.scope != 0;
            let changes = &mut building.summary.changes;
            match &place.cell {
                Cell::Field(holders, field) => {
                    let known = holders.iter();
                    let known = known.filter(|of| literal || things.is_given(**of));
                    changes.extend(known.map(|of| Change::In(obj, *of, field.clone())));
                }
                Cell::Name(name) if literal => {
                    let mut own = frames.iter().skip(building.outer);
                    if !own.any(|frame| frame.declares(name).is_some()) {
                        let _new = changes.insert(Change::Name(name.clone(), place.inside));
                    }
                }
                Cell::Nowhere if literal => {
                    let _new = changes.insert(Change::Lost(obj));
                }
                _ => {}
            }
            let params = above.iter().filter(|obj| {
                matches!(things.get(**obj), Thing::Param(scope, _) if *scope == building.scope)
            });
            if building.by_name {
                changes.extend(params.map(|param| Change::Lost(if given { obj } else { *param })));
            }
            if !apart.is_empty() {
                let known = building.summary.apart.entry(obj).or_default();
                known.extend(&apart);
            }
        }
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
        for ((of, part), held) in &heap.cells {
            if let Part::Field(field) = part
                && held.keys().any(|obj| above.contains(obj))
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
        let changed = Objs::from([obj]);
        let mut names = at.heap.names.iter();
        let name = names.find(|(name, held)| {
            !self.stands_for.contains_key(*name)
                && !held.contains(&obj)
                && at.heap.may_meet(&self.things, &changed, held)
                && self.used_later(name, at)
        });
        name.map(|(name, _)| Missed::Name(name.clone()))
    }

    /// Whether anything that may still run reads what `name` holds.
    pub(super) fn used_later(&self, name: &str, at: &Point) -> bool {
        self.read_later(name) || self.called_later(name, at)
    }

    /// Whether a function literal that reads `name` may still be called.
    fn called_later(&self, name: &str, at: &Point) -> bool {
        self.literals.iter().any(|(site, literal)| {
            let made = [false, true].map(|older| {
                self.things.find(&Thing::Made(Made {
                    site: *site,
                    nth: 0,
                    older,
                    open: false,
                    function: true,
                }))
            });
            let mut made = made.into_iter().flatten();
            made.any(|obj| self.is_held(obj, at, |holder| self.read_later(holder)))
                && !literal.params.iter().any(|param| param.name == name)
                && mentions_in(literal.body, name)
        })
    }

    /// Whether anything that may still run can reach `obj`.
    fn is_alive(&self, obj: Obj, at: &Point) -> bool {
        self.is_held(obj, at, |name| self.used_later(name, at))
    }

    /// Whether `obj` outlives the function, or a name that is `read` holds it.
    fn is_held(&self, obj: Obj, at: &Point, read: impl Fn(&str) -> bool) -> bool {
        let mut seen = Objs::from([obj]);
        let mut left = vec![obj];
        while let Some(obj) = left.pop() {
            if self.things.is_given(obj)
                || at.heap.escaped.contains(&obj)
                || at.heap.kept.contains(&obj)
            {
                return true;
            }
            let mut names = at.heap.names.iter();
            if names.any(|(name, held)| held.contains(&obj) && read(name)) {
                return true;
            }
            for ((of, _), held) in &at.heap.cells {
                if held.contains_key(&obj) && seen.insert(*of) {
                    left.push(*of);
                }
            }
        }
        false
    }

    fn refusal(&self, missed: &Missed, obj: Obj, place: &Place, by: By<'_>, at: &Point) -> String {
        match (by, missed) {
            (By::Write { base, .. }, Missed::Caller) => Shared::Caller.refusal(base),
            (By::Write { base, .. }, Missed::Twice) => Shared::Twice.refusal(base),
            (By::Write { base, .. }, Missed::Name(name) | Missed::Field(name)) => {
                if self.is_view(name, obj, at) {
                    return Shared::View(name).refusal(base);
                }
                match &place.cell {
                    Cell::Nowhere => Shared::Answered.refusal(base),
                    cell if place.inside && !holds_whole(cell, name, at) => {
                        Shared::Items.refusal(base)
                    }
                    _ => Shared::Name.refusal(base),
                }
            }
            (By::Call { function, .. }, missed) => {
                let other = missed.spelled();
                match &place.cell {
                    Cell::Field(holders, field) => {
                        self.field_refusal(function, holders, field, obj, &other)
                    }
                    _ => given_refusal(function, &other),
                }
            }
            (By::Other, missed) => other_refusal(&place.cell, &missed.spelled()),
        }
    }

    /// Why a call that changes what `field` holds is refused.
    fn field_refusal(
        &self,
        function: &str,
        holders: &Objs,
        field: &str,
        obj: Obj,
        other: &str,
    ) -> String {
        let site = |obj: Obj| match self.things.get(obj) {
            Thing::Made(made) => Some(made.site),
            _ => None,
        };
        let own = match self.things.get(obj) {
            Thing::Part(of, _) => holders.contains(of),
            Thing::Made(made) => holders
                .iter()
                .any(|holder| site(*holder) == Some(made.site)),
            _ => false,
        };
        let mut classes = holders
            .iter()
            .filter_map(|holder| match self.things.get(*holder) {
                Thing::Made(made) => self.made_by.get(&made.site),
                _ => None,
            });
        match classes.next().filter(|_| !own) {
            Some(class) => given_refusal(class, other),
            None => format!(
                "`{function}` changes `{field}` in place, and {other} would not see that, as it \
                 does in Dart. Keep a copy, such as `[...{field}]`"
            ),
        }
    }

    /// Whether `name` holds a lazy collection that reads `obj`.
    fn is_view(&self, name: &str, obj: Obj, at: &Point) -> bool {
        let held = at.heap.names.get(name).into_iter().flatten();
        let sources = held.filter_map(|view| at.heap.cells.get(&(*view, Part::Source)));
        let above = at.heap.above(&self.things, &Objs::from([obj]));
        sources
            .into_iter()
            .flatten()
            .any(|(source, _)| above.contains(source))
    }
}

/// Whether `name` holds the very collection `cell` does, not only an item.
fn holds_whole(cell: &Cell, name: &str, at: &Point) -> bool {
    let names = &at.heap.names;
    match cell {
        Cell::Name(base) => match (names.get(base), names.get(name)) {
            (Some(base), Some(held)) => !base.is_disjoint(held),
            _ => true,
        },
        _ => true,
    }
}

/// Why a function literal that changes what `cell` holds is refused once other
/// code has it.
fn other_refusal(cell: &Cell, other: &str) -> String {
    match cell {
        Cell::Name(name) | Cell::Field(_, name) => format!(
            "a function given to other code may change `{name}`, and {other} would not see that, \
             as it does in Dart. Keep a copy, such as `[...{name}]`"
        ),
        Cell::Nowhere => format!(
            "a function given to other code may change a collection, and {other} would not see \
             that, as it does in Dart. Keep a copy"
        ),
    }
}

pub(super) fn given_refusal(function: &str, other: &str) -> String {
    format!(
        "`{function}` changes a collection it is given, and {other} would not see that, as it \
         does in Dart. Give `{function}` a copy, or let it return the new collection"
    )
}
