//! How the things of a function's summary are those of a call of it
//! ([FLAVOR-DART-COLLECTION-ALIASES]): what the call gives, in the place of the
//! parameters.
use super::alias_heap::Heap;
use super::alias_scan::{slot_of, Change, Point, Scan, Summary};
use super::alias_seen::Looked;
use super::alias_things::{Made, Obj, Objs, Slot, Thing, Things};
use super::alias_told::{Cell, Place};
use super::ast::DartParam;
use osprey_ast::fast_hash::FastMap;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// How many new things of one call are told apart.
const MOST: usize = 8;

/// What a call gives the code it runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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
        self.found(slot).cloned().unwrap_or_default()
    }

    /// What the call gives `slot`, when it gives it anything.
    pub(super) fn found(&self, slot: &Slot) -> Option<&Objs> {
        let mut args = self.args.iter();
        let found = match slot {
            Slot::Receiver => return Some(&self.of),
            Slot::At(index) => args.filter(|(label, _)| label.is_none()).nth(*index),
            Slot::Named(name) => args.find(|(label, _)| label.as_ref() == Some(name)),
        };
        found.map(|(_, objs)| objs)
    }

    /// The same, once `site` has run again.
    pub(super) fn aged(&self, things: &mut Things, site: usize) -> Self {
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

/// What a thing of a summary is at a call of the function.
#[derive(Clone)]
pub(super) enum Meant {
    /// The same thing there, as most of what is around the two is.
    Same(Obj),
    Others(Rc<Objs>),
}

impl Meant {
    fn of(obj: Obj, objs: Objs) -> Self {
        if objs.len() == 1 && objs.contains(obj) {
            Self::Same(obj)
        } else {
            Self::Others(Rc::new(objs))
        }
    }

    pub(super) fn as_slice(&self) -> &[Obj] {
        match self {
            Self::Same(obj) => std::slice::from_ref(obj),
            Self::Others(objs) => objs.as_slice(),
        }
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &Obj> {
        self.as_slice().iter()
    }

    pub(super) fn objs(&self) -> Objs {
        match self {
            Self::Same(obj) => Objs::from([*obj]),
            Self::Others(objs) => (**objs).clone(),
        }
    }

    pub(super) fn is_one(&self) -> bool {
        match self {
            Self::Same(_) => true,
            Self::Others(objs) => objs.len() == 1,
        }
    }
}

pub(super) type Known = FastMap<Obj, Meant>;

/// How the things of a function's summary are those of a call of it.
pub(super) struct Import<'s> {
    pub(super) scope: usize,
    /// The sites in a function literal; what others make is the same thing.
    pub(super) own: Option<&'s BTreeSet<usize>>,
    pub(super) given: &'s Given,
    /// The new things of which the summary leaves out what they hold.
    pub(super) opened: &'s Objs,
    /// The call.
    pub(super) site: usize,
    pub(super) made: BTreeMap<(usize, usize), usize>,
    pub(super) looked: Looked,
    /// The same for the things the call makes itself, which are numbered anew
    /// for each way it ends.
    pub(super) new: Known,
}

impl<'s> Import<'s> {
    /// The same for another way on from the call.
    pub(super) fn anew(&self) -> Self {
        Self {
            made: BTreeMap::new(),
            looked: Looked::default(),
            new: Known::default(),
            ..*self
        }
    }

    /// The next way on from the call, which makes its own things beside what was `given` so far.
    pub(super) fn within<'t>(&mut self, given: &'t Given) -> Import<'t>
    where
        's: 't,
    {
        Import {
            made: std::mem::take(&mut self.made),
            given,
            ..self.anew()
        }
    }

    /// What `made` is, which is known as `obj`, where the call makes it.
    fn made_here(&mut self, obj: Obj, made: Made) -> Made {
        let next = match self.made.len().saturating_add(1) {
            // One for all other function literals, one for the rest.
            next if next > MOST => MOST.saturating_add(usize::from(made.is_function())),
            next => next,
        };
        let nth = *self.made.entry((made.site, made.nth)).or_insert(next);
        Made {
            site: self.site,
            nth,
            open: made.open || self.opened.contains(obj),
            ..made
        }
    }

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
            looked: Looked::default(),
            new: Known::default(),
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
            looked: Looked::default(),
            new: Known::default(),
        }
    }

    /// Whether the call itself makes what `obj` is, or is a part of.
    pub(super) fn makes(&self, things: &Things, obj: Obj) -> bool {
        let Thing::Made(made) = things.root(obj) else {
            return false;
        };
        self.own.is_none_or(|own| own.contains(&made.site))
    }

    fn known_of(&mut self, things: &Things, obj: Obj) -> &mut Known {
        if self.makes(things, obj) {
            &mut self.new
        } else {
            &mut self.looked.known
        }
    }

    /// Whether `obj`, which is no part of another, is the same thing for the
    /// function and for the call.
    fn is_same(&self, things: &Things, obj: Obj) -> bool {
        match things.get(obj) {
            Thing::World | Thing::State(..) => true,
            Thing::This => self.scope != 0,
            Thing::Param(scope, _) => *scope != self.scope,
            Thing::Made(made) => self.own.is_some_and(|own| !own.contains(&made.site)),
            Thing::Part(..) | Thing::Inside(_) => false,
        }
    }

    /// Whether a call that leaves things as `heap` makes any that last.
    pub(super) fn makes_any(&self, things: &Things, heap: &Heap) -> bool {
        let cells = heap.cells.iter();
        let mut held = cells.flat_map(|((of, _), held)| held.keys().chain([of]));
        let mut names = heap
            .names
            .values()
            .chain([&*heap.escaped, &*heap.kept])
            .flatten();
        held.any(|obj| self.makes(things, *obj)) || names.any(|obj| self.makes(things, *obj))
    }
}

impl Scan<'_> {
    pub(super) fn imported(&mut self, obj: Obj, import: &mut Import<'_>, at: &Point) -> Meant {
        if let Some(known) = import.known_of(&self.things, obj).get(&obj) {
            return known.clone();
        }
        // Most of what is around both the function and the call.
        if import.is_same(&self.things, self.things.root_of(obj))
            && at
                .heap
                .is_as_given(&self.things, obj, &mut import.looked.at)
                .is_some_and(|root| import.is_same(&self.things, root))
        {
            return Meant::Same(obj);
        }
        let found = self.found(obj, import, at);
        let known = import.known_of(&self.things, obj);
        let _new = known.insert(obj, found.clone());
        found
    }

    fn found(&mut self, obj: Obj, import: &mut Import<'_>, at: &Point) -> Meant {
        let found = match self.things.get(obj).clone() {
            Thing::This if import.scope == 0 => import.given.of.clone(),
            Thing::Param(scope, slot) if scope == import.scope => import.given.slot(&slot),
            Thing::Part(of, part) => self.import_part(of, &part, import, at),
            Thing::Inside(of) => self.import_inside(of, import, at),
            Thing::Made(made) => self.made(Thing::Made(import.made_here(obj, made))),
            _ => return Meant::Same(obj),
        };
        Meant::of(obj, found)
    }

    fn import_part(
        &mut self,
        of: Obj,
        part: &super::alias_things::Part,
        import: &mut Import<'_>,
        at: &Point,
    ) -> Objs {
        let holder = self.imported(of, import, at);
        let seen = |o| import.looked.at.extend([o]);
        at.heap
            .look(&mut self.things, holder.as_slice(), part, seen)
    }

    fn import_inside(&mut self, of: Obj, import: &mut Import<'_>, at: &Point) -> Objs {
        let of = self.imported(of, import, at);
        let seen = |o| import.looked.at.extend([o]);
        at.heap.within(&mut self.things, of.as_slice(), seen)
    }

    /// `objs` as things of the call.
    pub(super) fn all_imported<'o>(
        &mut self,
        objs: impl IntoIterator<Item = &'o Obj>,
        import: &mut Import<'_>,
        at: &Point,
    ) -> Objs {
        let mut all = Vec::new();
        for obj in objs {
            all.extend(self.imported(*obj, import, at).iter());
        }
        all.into_iter().collect()
    }

    /// What the call changes, and through what.
    pub(super) fn places(
        &mut self,
        summary: &Summary,
        import: &mut Import<'_>,
        at: &Point,
    ) -> Vec<Place> {
        let changes = summary.changes.iter();
        let places = changes.map(|change| self.changed_place(change, import, at));
        places.flatten().collect()
    }

    /// The place of the call that `change` is about, unless the call makes that itself.
    fn changed_place(
        &mut self,
        change: &Change,
        import: &mut Import<'_>,
        at: &Point,
    ) -> Option<Place> {
        let (obj, of) = match change {
            Change::Touched(..) => return None,
            Change::Name(name, inside) => return Some(self.named_place(name, *inside, at)),
            Change::Lost(obj) => (obj, None),
            Change::In(obj, of, field) => (obj, Some((of, field))),
        };
        (!import.makes(&self.things, *obj)).then(|| Place {
            cell: self.cell_given(of, import, at),
            objs: self.imported(*obj, import, at).objs(),
            inside: false,
        })
    }

    /// The cell of the call that a function knows as the member of a thing.
    fn cell_given(
        &mut self,
        of: Option<(&Obj, &String)>,
        import: &mut Import<'_>,
        at: &Point,
    ) -> Cell {
        of.map_or(Cell::Nowhere, |(of, field)| {
            let of = self.imported(*of, import, at).objs();
            self.cell_of(&of, field)
        })
    }

    /// The place `name`, or the items of what it holds.
    fn named_place(&mut self, name: &str, inside: bool, at: &Point) -> Place {
        let held = at.heap.names.get(name).cloned().unwrap_or_default();
        let objs = if inside { self.items(&held, at) } else { held };
        let cell = Cell::Name(name.to_owned());
        Place { objs, cell, inside }
    }
}
