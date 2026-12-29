//! What may still be read after a point of a function, and what that leads to
//! ([FLAVOR-DART-COLLECTION-ALIASES]). A change matters only to what is read
//! later, so one that nothing read later leads to is not looked at again.
use super::alias_events::Event;
use super::alias_scan::{Point, Scan};
use super::alias_things::{Held, Obj, Objs, Thing};
use super::ast::{DartExpr, DartFnBody};
use super::static_cells::mentions_in;
use osprey_ast::fast_hash::{FastMap, FastSet};
use std::cell::RefCell;

/// A piece of the program, by its address and by what is asked of it there.
pub(super) type Piece = (usize, usize);

/// Which names each piece of the program uses, once that was asked.
#[derive(Default)]
pub(super) struct Uses(RefCell<FastMap<Piece, FastMap<String, bool>>>);

impl Uses {
    /// Whether `piece` uses `name`, which `find` finds out the first time.
    pub(super) fn of(&self, piece: Piece, name: &str, find: impl FnOnce() -> bool) -> bool {
        let known = self
            .0
            .borrow()
            .get(&piece)
            .and_then(|names| names.get(name).copied());
        known.unwrap_or_else(|| {
            let found = find();
            let mut all = self.0.borrow_mut();
            let _none = all.entry(piece).or_default().insert(name.to_owned(), found);
            found
        })
    }

    /// Whether the function `body` uses `name`.
    pub(super) fn in_body(&self, body: &DartFnBody, name: &str) -> bool {
        self.of(of_body(body), name, || mentions_in(body, name))
    }
}

fn of_body(body: &DartFnBody) -> Piece {
    (std::ptr::from_ref(body).addr(), usize::MAX)
}

/// The piece that evaluates `expr`.
pub(super) fn of_expr(expr: &DartExpr) -> Piece {
    (std::ptr::from_ref(expr).addr(), usize::MAX - 1)
}

/// What is read later leads to, by what each thing is a part of.
pub(super) struct Later {
    roots: FastSet<Obj>,
    /// Whether some of it was read from a field that is not followed.
    wild: bool,
}

impl Scan<'_> {
    /// What the names read later than `at` lead to.
    pub(super) fn later(&self, at: &Point) -> Later {
        let things = &self.things;
        let names = at.heap.names.iter();
        let read = names.filter(|(name, held)| !held.is_empty() && self.used_later(name, at));
        let read: Objs = read.flat_map(|(_, held)| held).copied().collect();
        let mut parts: FastMap<Obj, Vec<&Held>> = FastMap::default();
        for ((of, _), held) in at.heap.cells.iter() {
            parts.entry(things.root_of(*of)).or_default().push(held);
        }
        let wild = read.iter().any(|obj| things.is_wild(*obj));
        let roots = all_roots(things, &parts, &read);
        Later { roots, wild }
    }

    /// Whether what is read `later` may miss the change `event`.
    pub(super) fn may_miss(&self, event: &Event, later: &Later) -> bool {
        let Event::Change { obj, above, .. } = event else {
            return false;
        };
        let things = &self.things;
        let is_param = |obj: &Obj| matches!(things.get(*obj), Thing::Param(..));
        later.wild
            || things.is_wild(*obj)
            || later.roots.contains(&things.root_of(*obj))
            || above.iter().any(is_param)
    }
}

/// The roots of `read` and of all that they hold, by what the `parts` of each
/// root hold.
fn all_roots(
    things: &super::alias_things::Things,
    parts: &FastMap<Obj, Vec<&Held>>,
    read: &Objs,
) -> FastSet<Obj> {
    let mut roots = FastSet::default();
    let mut left: Vec<Obj> = read.iter().map(|obj| things.root_of(*obj)).collect();
    while let Some(root) = left.pop() {
        if roots.insert(root) {
            let held = parts.get(&root).into_iter().flatten();
            let held = held.flat_map(|held| held.keys());
            left.extend(held.map(|obj| things.root_of(*obj)));
        }
    }
    roots
}
