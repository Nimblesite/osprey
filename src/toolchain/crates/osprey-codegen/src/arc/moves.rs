//! Moving a named owner at its last use [GC-ARC-PERCEUS] (Perceus TR §2.2,
//! "ownership transfer at the last use"; docs/specs/compiler/0018-MemoryManagement.md).
//!
//! A binding no path of a statement reads twice, and nothing reads after it,
//! gives up its reference to the record, list, closure or binding that takes
//! the value there. Nothing is counted and nothing is released: the reference
//! the binding held becomes the taker's.
use super::reads::Reads;
use super::{ArcLedger, Codegen, Entry, FrameKind, OtherUse};
use osprey_ast::{Expr, Position, Stmt};
use std::collections::{BTreeMap, BTreeSet};

/// The bindings the statement being lowered may move, and where it started.
#[derive(Clone, Default)]
pub(crate) struct Movable {
    names: BTreeSet<String>,
    /// Movable names whose one read runs on only some paths. Their owner stays
    /// in the ledger: the paths that never take the value still release it.
    sometimes: BTreeSet<String>,
    /// Bindings read only through separate fields, and not afterwards: each
    /// field read may take its field, though the binding itself can't move.
    split: BTreeSet<String>,
    scope: Option<usize>,
    depth: usize,
    paths: usize,
    /// Why each binding the statement reads keeps its value, for diagnostics.
    kept: BTreeMap<String, OtherUse>,
}

/// The value expression a statement evaluates, if it is one that can move.
fn statement_value(stmt: &Stmt) -> Option<&Expr> {
    match stmt {
        Stmt::Let { value, .. } | Stmt::Expr { value, .. } => Some(value),
        _ => None,
    }
}

/// The reads `value` makes, with each read of a borrower counted against every
/// binding it borrows from: storing the borrower stores their value.
fn reads_of<'a>(cg: &'a Codegen, value: &Expr) -> Reads<'a> {
    let mut reads = Reads::of(value, Some(cg));
    let borrowed: Vec<(String, u8)> = reads
        .counted()
        .flat_map(|(name, many)| {
            let count = if many { 2 } else { 1 };
            super::borrows::lenders_of(cg, name)
                .into_iter()
                .map(move |lender| (lender, count))
        })
        .collect();
    for (lender, count) in borrowed {
        reads.add(&lender, count);
    }
    reads
}

/// Why each name `reads` mentions keeps its value: some path reads it twice,
/// or it is still read after the statement (`live`).
fn kept(reads: &Reads<'_>, live: &BTreeSet<String>) -> BTreeMap<String, OtherUse> {
    reads
        .counted()
        .filter_map(|(name, many)| {
            let other = if many {
                OtherUse::ReadAgainHere
            } else if live.contains(name) {
                OtherUse::ReadLater(None)
            } else {
                return None;
            };
            Some((name.clone(), other))
        })
        .collect()
}

/// `value` is about to be lowered with `live` still read after it in its block:
/// note the bindings it may move. A binding moves only from the scope that made
/// it ([`take`]), so the rest of that block is all that can read it again.
/// The enclosing statement's state waits on a stack for [`end`] to put back.
pub(crate) fn begin(cg: &mut Codegen, value: &Expr, live: &BTreeSet<String>) {
    super::lends::note_lent_closures(cg, value);
    note_movable(cg, value, live);
}

/// [`begin`] without the closures and list literals `value` only lends.
fn note_movable(cg: &mut Codegen, value: &Expr, live: &BTreeSet<String>) {
    let reads = reads_of(cg, value);
    // What the enclosing statement knows about a binding still holds inside it.
    let mut known = cg.arc.movable.kept.clone();
    if cg.ownership.on {
        known.extend(kept(&reads, live));
    }
    let inner = Movable::of(cg, &reads, live, known);
    let outer = std::mem::replace(&mut cg.arc.movable, inner);
    cg.arc.enclosing.push(outer);
}

/// What else uses `name`, when the statement being lowered could not move it.
pub(super) fn other_use(cg: &Codegen, name: &str) -> Option<OtherUse> {
    cg.arc.movable.kept.get(name).copied()
}

/// [`begin`] for a block statement followed by `rest` and the block's `tail`.
/// A statement with no value to lower moves nothing.
pub(crate) fn begin_statement<S: std::borrow::Borrow<Stmt>>(
    cg: &mut Codegen,
    stmt: &Stmt,
    rest: &[S],
    tail: Option<(&Expr, Option<Position>)>,
) {
    let Some(value) = statement_value(stmt) else {
        let outer = std::mem::take(&mut cg.arc.movable);
        cg.arc.enclosing.push(outer);
        return;
    };
    let live = super::last_use::live_after(cg, rest, tail.map(|(value, _)| value));
    begin(cg, value, &live);
    super::lends::note_bound_list(cg, stmt);
    place_later_reads(cg, rest);
    if let Some((value, at)) = tail {
        let mut read = BTreeSet::new();
        osprey_ast::freevars::free_idents(value, &mut read);
        place_reads(cg, &read, at);
    }
}

/// [`begin_statement`] for a file-scope statement under ownership, followed by
/// `rest` and a declared main's body `entry`. A binding the functions read has
/// its reference in module storage, so no statement may move it. A file-scope
/// list literal owns its elements, never lends them. Reference counting drops a
/// file-scope binding after its last use instead.
pub(crate) fn begin_file_statement(
    cg: &mut Codegen,
    stmt: &Stmt,
    rest: &[&Stmt],
    entry: Option<&Expr>,
) {
    let Some(value) = statement_value(stmt).filter(|_| cg.ownership.on) else {
        let outer = std::mem::take(&mut cg.arc.movable);
        cg.arc.enclosing.push(outer);
        return;
    };
    let live = super::last_use::live_after(cg, rest, entry);
    note_movable(cg, value, &live);
    place_later_reads(cg, rest);
    let (movable, globals) = (&mut cg.arc.movable, &cg.module_globals);
    movable.names.retain(|name| !globals.contains_key(name));
    movable.split.retain(|name| !globals.contains_key(name));
}

/// Give each binding read later the position of the first statement of `rest`
/// that reads it.
fn place_later_reads<S: std::borrow::Borrow<Stmt>>(cg: &mut Codegen, rest: &[S]) {
    for stmt in rest {
        let mut read = BTreeSet::new();
        osprey_ast::freevars::free_idents_of_stmts(std::slice::from_ref(stmt), None, &mut read);
        place_reads(cg, &read, crate::stmt::stmt_position(stmt.borrow()));
    }
}

/// Every binding read later and not yet placed that `read` names is read `at`.
fn place_reads(cg: &mut Codegen, read: &BTreeSet<String>, at: Option<Position>) {
    for (name, other) in &mut cg.arc.movable.kept {
        if *other == OtherUse::ReadLater(None) && read.contains(name) {
            *other = OtherUse::ReadLater(at);
        }
    }
}

/// Lower `body` with no statement of the caller able to give up a binding:
/// an inlined generic body reads its parameters as the caller's values, so
/// the caller's last read, the call itself, is not theirs. A closure built
/// in `evs(response)`'s inlined body took `response` as `evs(response)`'s
/// last use, and the body read its fields after the closure freed it.
pub(crate) fn sealed<T>(cg: &mut Codegen, body: impl FnOnce(&mut Codegen) -> T) -> T {
    let movable = std::mem::take(&mut cg.arc.movable);
    let enclosing = std::mem::take(&mut cg.arc.enclosing);
    let out = body(cg);
    cg.arc.movable = movable;
    cg.arc.enclosing = enclosing;
    out
}

/// The statement is lowered: the enclosing one resumes. What it could move is
/// kept for the function's return, which follows its body's tail.
pub(crate) fn end(cg: &mut Codegen) {
    let outer = cg.arc.enclosing.pop().unwrap_or_default();
    cg.arc.ended = std::mem::replace(&mut cg.arc.movable, outer);
}

/// The names `reads` mentions on no path twice, and which nothing reads after.
fn read_last(reads: &Reads<'_>, live: &BTreeSet<String>) -> BTreeSet<String> {
    let once = reads.counted().filter(|(_, many)| !many);
    once.filter(|(name, _)| !live.contains(*name))
        .map(|(name, _)| name.clone())
        .collect()
}

/// The names `reads` mentions only through separate fields, and which neither
/// this statement's continuation nor an enclosing statement reads again.
fn split_last(cg: &Codegen, reads: &Reads<'_>, live: &BTreeSet<String>) -> BTreeSet<String> {
    let split = reads.split().filter(|name| !live.contains(*name));
    split
        .filter(|name| !cg.arc.movable.kept.contains_key(*name))
        .cloned()
        .collect()
}

impl Movable {
    /// What a statement that starts here and makes `reads` may move, with `live`
    /// read after it; `kept` says why the others stay.
    fn of(
        cg: &Codegen,
        reads: &Reads<'_>,
        live: &BTreeSet<String>,
        kept: BTreeMap<String, OtherUse>,
    ) -> Movable {
        let names = read_last(reads, live);
        let sometimes = names.iter().filter(|name| reads.sometimes(name));
        Movable {
            sometimes: sometimes.cloned().collect(),
            names,
            split: split_last(cg, reads, live),
            scope: cg.scope_id(),
            depth: cg.arc.frames.len(),
            paths: cg.arc.paths.depth(),
            kept,
        }
    }

    /// Whether this statement may move the binding `name`.
    pub(super) fn names_it(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    /// Whether this statement reads `name` only through separate fields, each
    /// of which it may take.
    pub(super) fn splits_it(&self, name: &str) -> bool {
        self.split.contains(name)
    }

    /// Whether the lowering is still where this statement started: in its
    /// scope, at most its own statement frame deep, and inside no conditional
    /// opened since.
    fn on_every_path(&self, cg: &Codegen) -> bool {
        cg.scope_id() == self.scope
            && cg.arc.frames.len() <= self.depth + 1
            && cg.arc.paths.depth() == self.paths
    }

    /// Whether the lowering is still inside this statement, on whatever path:
    /// no loop body or other scope frame has opened above it.
    fn encloses(&self, cg: &Codegen) -> bool {
        let above = cg.arc.kinds.get(self.depth..).unwrap_or(&[]);
        above.iter().all(|kind| *kind == FrameKind::Statement)
    }

    /// Where the ledger holds the binding this statement may move whose value
    /// is `operand`, and its name. A binding's owner is in the innermost scope
    /// frame open when the statement began ([`super::push_parent`]) and moves
    /// only from the scope that made it.
    fn find(&self, cg: &Codegen, operand: &str) -> Option<(Place, String)> {
        let scope = self.scope?;
        let below = cg.arc.kinds.get(..self.depth)?;
        let frame = below.iter().rposition(|kind| *kind == FrameKind::Scope)?;
        let at = cg.arc.frames.get(frame)?.iter().rposition(|e| {
            e.gives(&cg.arc.paths, operand)
                && e.binding_scope == Some(scope)
                && e.name
                    .as_ref()
                    .is_some_and(|name| self.names.contains(name))
        })?;
        let name = cg.arc.frames.get(frame)?.get(at)?.name.clone()?;
        Some(((frame, at), name))
    }

    /// [`Movable::find`] for a path only some runs of this statement take. The
    /// innermost statement gives up there only a binding it reads on such a
    /// path; an enclosing one gives up anything it may move, since everything
    /// nested in it counts as one read of it.
    fn find_on_some_path(&self, cg: &Codegen, operand: &str, innermost: bool) -> Option<Place> {
        let (place, name) = self.find(cg, operand).filter(|_| self.encloses(cg))?;
        (!innermost || self.sometimes.contains(&name)).then_some(place)
    }
}

/// A ledger entry's frame and its index there.
type Place = (usize, usize);

/// Take the ledger entry of the movable binding whose value is `operand`, on
/// a path every run of the statement takes.
pub(super) fn take(cg: &mut Codegen, operand: &str) -> Option<Entry> {
    let movable = &cg.arc.movable;
    let (place, name) = movable.find(cg, operand)?;
    if movable.sometimes.contains(&name) || !movable.on_every_path(cg) {
        return None;
    }
    let _ = cg.arc.movable.names.remove(&name);
    Some(cg.arc.frames.get_mut(place.0)?.remove(place.1))
}

/// Where the binding is whose value is `operand` and which this statement or,
/// innermost first, one around it may give up on the path being lowered.
fn giver(cg: &Codegen, operand: &str) -> Option<Place> {
    let innermost = cg.arc.movable.find_on_some_path(cg, operand, true);
    innermost.or_else(|| {
        let mut around = cg.arc.enclosing.iter().rev();
        around.find_map(|movable| movable.find_on_some_path(cg, operand, false))
    })
}

/// Whether [`give_up`] would succeed for `operand`, changing nothing.
pub(super) fn can_give_up(cg: &Codegen, operand: &str) -> bool {
    let movable = &cg.arc.movable;
    let whole = movable
        .find(cg, operand)
        .is_some_and(|(_, name)| !movable.sometimes.contains(&name) && movable.on_every_path(cg));
    whole || giver(cg, operand).is_some()
}

/// The slot of the movable binding whose value is `operand`, for the caller to
/// clear: the binding gives its reference up here. On a path only some runs
/// take, its owner stays in the ledger: a sibling path, such as another arm of
/// the same `match`, may give it up too, the others still release it, and this
/// one releases the cleared slot, which is nothing [MEM-OWNERSHIP-STATIC-PATHS].
pub(super) fn give_up(cg: &mut Codegen, operand: &str) -> Option<String> {
    if let Some(entry) = take(cg, operand) {
        return Some(entry.slot);
    }
    let (frame, at) = giver(cg, operand)?;
    let ArcLedger { frames, paths, .. } = &mut cg.arc;
    Some(frames.get_mut(frame)?.get_mut(at)?.give(paths, false))
}
