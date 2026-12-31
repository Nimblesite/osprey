//! Thrown values and `try` / `catch` / `rethrow` propagation for Dart
//! collection alias analysis ([FLAVOR-DART-COLLECTION-ALIASES], #1013).
use super::alias_flow::unhidden;
use super::alias_frames::Frame;
use super::alias_scan::{Point, Scan};
use super::alias_things::{Obj, Objs, Thing};
use super::ast::{DartCatch, DartStmt, DartTry, DartType};

/// What a `try` body (or closure replay sentinel) may throw out of it.
#[derive(Clone)]
pub(super) struct TryThrown {
    /// How many frames are around the `try`.
    pub(super) outer: usize,
    /// What things may hold where a `throw` leaves it.
    pub(super) point: Point,
    /// Objects that `throw` / `rethrow` / throwing calls may pass to `catch`.
    pub(super) values: Objs,
}

impl TryThrown {
    pub(super) fn at(outer: usize, point: Point) -> Self {
        Self {
            outer,
            point,
            values: Objs::new(),
        }
    }
}

impl<'p> Scan<'p> {
    /// Notes that the `try` around here may be left with things as at `at`.
    pub(super) fn may_throw(&mut self, at: &Point) {
        let Some(outer) = self.thrown.last().map(|thrown| thrown.outer) else {
            return;
        };
        let mut left = at.clone();
        self.forget_since(outer, &mut left);
        if let Some(thrown) = self.thrown.last_mut()
            && thrown.point != left
        {
            unhidden(&thrown.point, &mut left);
            thrown.point.heap.join(&mut self.things, [left.heap]);
        }
    }

    /// Records that `values` may be thrown at `at` into the enclosing `try`
    /// belonging to the current building, or escaping the current building.
    pub(super) fn threw(&mut self, values: &Objs, at: &Point) {
        if !at.reached {
            return;
        }
        let own = self.building.last().map_or(0, |b| b.outer);
        if self.thrown.last().is_some_and(|t| t.outer >= own) {
            self.may_throw(at);
            if let Some(thrown) = self.thrown.last_mut() {
                thrown.values.extend(values);
            }
            return;
        }
        self.left_thrown(values, at.clone());
    }

    /// Re-throws the exception currently handled by the innermost `catch`.
    pub(super) fn rethrew(&mut self, at: &Point) -> Vec<Point> {
        if let Some(objs) = self.since.caught.last().cloned() {
            self.threw(&objs, at);
        }
        Vec::new()
    }

    /// Pops a followed local function's building and propagates any uncaught
    /// throws into the caller's enclosing `try` or summary (#1013).
    pub(super) fn finish_followed(&mut self) {
        let (summary, _, thrown_exits) = self.built();
        for thrown in thrown_exits {
            self.threw(&summary.thrown, &thrown);
        }
    }

    /// Notes what things hold where an uncaught `throw` leaves the function.
    fn left_thrown(&mut self, values: &Objs, mut at: Point) {
        let Some(building) = self.building.last().filter(|_| at.reached) else {
            return;
        };
        let (outer, top) = (building.outer, building.scope == 0);
        if top {
            self.keep_captured(&mut at);
        }
        self.forget_since(outer, &mut at);
        let thrown = self.record_thrown(values);
        if self.building.len() == 1 {
            at.heap = self.outliving(at.heap, &thrown);
        }
        self.push_thrown_exit(at);
    }

    fn record_thrown(&mut self, values: &Objs) -> Objs {
        let Some(building) = self.building.last_mut() else {
            return Objs::new();
        };
        building.summary.thrown.extend(values);
        building.summary.thrown.clone()
    }

    fn push_thrown_exit(&mut self, at: Point) {
        let Some(building) = self.building.last_mut() else {
            return;
        };
        let mut exits = std::mem::take(&mut building.thrown_exits);
        exits.push(at);
        let exits = self.ways(exits);
        if let Some(building) = self.building.last_mut() {
            building.thrown_exits = exits;
        }
    }

    pub(super) fn tried(&mut self, t: &'p DartTry, at: Point) -> Vec<Point> {
        self.thrown
            .push(TryThrown::at(self.frames.len(), at.clone()));
        let clauses = t.catches.iter().map(|clause| clause.body.as_slice());
        let next = clauses.chain(t.finally.as_deref()).collect();
        let mut ways = self.while_next(next, |this| this.block(&t.body, at.clone()));
        for way in &ways {
            self.may_throw(way);
        }
        let thrown = self
            .thrown
            .pop()
            .unwrap_or_else(|| TryThrown::at(self.frames.len(), at));
        self.propagate_uncaught(t, &thrown);
        let done = ways.len();
        self.run_catches(t, &thrown, &mut ways);
        self.finish_try(t, done, thrown.point, ways)
    }

    fn propagate_uncaught(&mut self, t: &DartTry, thrown: &TryThrown) {
        self.may_throw(&thrown.point);
        let uncaught = self.uncaught_throws(t, &thrown.values);
        if !uncaught.is_empty() {
            self.threw(&uncaught, &thrown.point);
        }
    }

    fn run_catches(&mut self, t: &'p DartTry, thrown: &TryThrown, ways: &mut Vec<Point>) {
        let finally = t.finally.as_deref();
        for clause in &t.catches {
            ways.extend(self.catch_clause(clause, finally, thrown));
        }
    }

    fn catch_clause(
        &mut self,
        clause: &'p DartCatch,
        finally: Option<&'p [DartStmt]>,
        thrown: &TryThrown,
    ) -> Vec<Point> {
        let bound = catch_bound(clause, &thrown.values);
        let next = finally.into_iter().collect();
        self.frames.push(Frame::Catch(clause));
        self.since.caught.push(thrown.values.clone());
        let ways = self.while_next(next, |this| {
            this.scoped_ways(&bound, thrown.point.clone(), |this, at| {
                this.block(&clause.body, at)
            })
        });
        let _done = (self.since.caught.pop(), self.frames.pop());
        ways
    }

    fn finish_try(
        &mut self,
        t: &'p DartTry,
        done: usize,
        thrown: Point,
        ways: Vec<Point>,
    ) -> Vec<Point> {
        let caught = ways.len() > done;
        let after = ways.first().cloned().unwrap_or_else(|| thrown.clone());
        self.note_read_after(t, caught, &after);
        let Some(cleanup) = &t.finally else {
            return ways;
        };
        let _rethrown = self.block(cleanup, thrown);
        let ways = self.ways(ways).into_iter();
        ways.flat_map(|at| self.block(cleanup, at)).collect()
    }

    fn uncaught_throws(&self, t: &DartTry, values: &Objs) -> Objs {
        if t.catches.iter().any(|clause| clause.on.is_none()) {
            return Objs::new();
        }
        let caught: Vec<&str> = t
            .catches
            .iter()
            .filter_map(|clause| clause.on.as_ref().and_then(type_name))
            .collect();
        values
            .iter()
            .copied()
            .filter(|obj| !self.caught_by(*obj, &caught))
            .collect()
    }

    fn caught_by(&self, obj: Obj, caught: &[&str]) -> bool {
        if caught.contains(&"Object") {
            return true;
        }
        let Thing::Made(made) = self.things.get(obj) else {
            return false;
        };
        self.made_by
            .get(&made.site)
            .is_some_and(|class| caught.contains(&class.as_str()))
    }
}

fn catch_bound(clause: &DartCatch, values: &Objs) -> Vec<(String, Objs)> {
    let mut bound = Vec::new();
    if let Some(name) = &clause.exception {
        bound.push((name.clone(), values.clone()));
    }
    if let Some(name) = &clause.stack {
        bound.push((name.clone(), Objs::new()));
    }
    bound
}

fn type_name(ty: &DartType) -> Option<&str> {
    match ty.non_nullable() {
        DartType::Named { name, .. } => Some(name.as_str()),
        _ => None,
    }
}
