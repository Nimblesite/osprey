//! The ways through the statements of a Dart function
//! ([FLAVOR-DART-COLLECTION-ALIASES]). Each way keeps its own account of what
//! names hold, as long as there are few.
use super::alias_frames::{declared_by, is_copy, Frame};
use super::alias_scan::{Point, Scan};
use super::alias_things::{Obj, Objs, Things};
use super::ast::{DartExpr, DartForIn, DartForParts, DartLoop, DartStmt, DartTry};
use osprey_ast::Position;

/// How many ways through the code are told apart: `if (full) { out.add(row);
/// row = []; }` leaves two, in each of which nothing else holds `row`.
const WAYS: usize = 6;

impl<'p> Scan<'p> {
    /// `run`, where each name of `bound` is another variable.
    pub(super) fn scoped<T>(
        &mut self,
        bound: &[(String, Objs)],
        at: &mut Point,
        run: impl FnOnce(&mut Self, &mut Point) -> T,
    ) -> T {
        let hidden = hide(bound, at);
        let answer =
            self.without_narrowed(bound.iter().map(|(name, _)| name), |this| run(this, at));
        restore(&hidden, at);
        answer
    }

    /// The same, for `run` that leaves several ways on.
    pub(super) fn scoped_ways(
        &mut self,
        bound: &[(String, Objs)],
        mut at: Point,
        run: impl FnOnce(&mut Self, Point) -> Vec<Point>,
    ) -> Vec<Point> {
        let hidden = hide(bound, &mut at);
        let mut ways =
            self.without_narrowed(bound.iter().map(|(name, _)| name), |this| run(this, at));
        for way in &mut ways {
            restore(&hidden, way);
        }
        ways
    }

    /// The different ways of `ways` that code gets to. Beyond a few, the last
    /// stands for all others.
    pub(super) fn ways(&mut self, ways: Vec<Point>) -> Vec<Point> {
        let mut apart: Vec<Point> = Vec::new();
        for way in ways {
            if !way.reached || apart.contains(&way) {
                continue;
            }
            apart.push(way);
        }
        let others = apart.split_off(WAYS.min(apart.len()));
        if let Some(last) = apart.last_mut().filter(|_| !others.is_empty()) {
            let others = others.into_iter().map(|way| way.heap);
            last.heap.join(&mut self.things, others);
        }
        apart
    }

    /// Goes on from `at` the first of `ways`; the others are ways of the
    /// statement when `node` may leave them, and else joined to it.
    pub(super) fn go_on<T>(&mut self, node: &T, ways: Vec<Point>, at: &mut Point) {
        let mut ways = self.ways(ways).into_iter();
        let Some(first) = ways.next() else {
            return;
        };
        *at = first;
        if self.forks.at == Some(std::ptr::from_ref(node).addr()) {
            self.forks.ways.extend(ways);
            return;
        }
        at.heap.join(&mut self.things, ways.map(|way| way.heap));
    }

    pub(super) fn block(&mut self, stmts: &'p [DartStmt], mut at: Point) -> Vec<Point> {
        let hidden = hidden_by(stmts, &mut at);
        let sweep = hidden.iter().all(|(_, held)| held.is_none());
        let mut saved_narrow = Vec::new();
        let mut ways = vec![at];
        for (started, stmt) in (1..).zip(stmts) {
            ways = self.step_block((stmts, started), stmt, ways);
            if sweep {
                self.sweep_after_statement(&mut ways);
            }
            self.narrow_after_guard(stmt, &mut saved_narrow);
        }
        self.restore_narrowed(saved_narrow);
        for way in &mut ways {
            restore(&hidden, way);
        }
        ways
    }

    fn step_block(
        &mut self,
        (stmts, started): (&'p [DartStmt], usize),
        stmt: &'p DartStmt,
        ways: Vec<Point>,
    ) -> Vec<Point> {
        self.frames.push(Frame::Block(stmts, started));
        let next: Vec<_> = ways
            .into_iter()
            .flat_map(|at| self.stmt(stmt, at))
            .collect();
        let _done = self.frames.pop();
        self.ways(next)
    }

    /// Scans `stmt`, and answers each way on from it.
    fn stmt(&mut self, stmt: &'p DartStmt, mut at: Point) -> Vec<Point> {
        if let Some(pos) = position_of(stmt) {
            self.near = pos;
        }
        self.may_throw(&at);
        match stmt {
            DartStmt::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                let branches = [Some(then_branch), else_branch.as_ref()];
                let next = branches.into_iter().flatten().map(Vec::as_slice).collect();
                let _test = self.while_next(next, |this| this.value(cond, &mut at));
                let mut ways =
                    self.with_narrowed(cond, false, |this| this.block(then_branch, at.clone()));
                let rest = else_branch.as_deref().unwrap_or(&[]);
                ways.extend(self.with_narrowed(cond, true, |this| this.block(rest, at)));
                ways
            }
            DartStmt::Switch {
                scrutinee, cases, ..
            } => {
                let next = cases.iter().map(|case| case.body.as_slice()).collect();
                let held = self.while_next(next, |this| this.value(scrutinee, &mut at));
                let mut ways = vec![at.clone()];
                for case in cases {
                    let mut at = at.clone();
                    let bound = self.bound_by(&case.pattern, &held, scrutinee, &mut at);
                    ways.extend(
                        self.scoped_ways(&bound, at, |this, at| this.block(&case.body, at)),
                    );
                }
                ways
            }
            DartStmt::Block(stmts, _) => self.block(stmts, at),
            DartStmt::ForIn(each) => self.for_in(each, at),
            DartStmt::Loop(lp) => self.repeated(lp, at),
            DartStmt::Try(t) => self.tried(t, at),
            DartStmt::Expr(value, _) => {
                let before = self.forks.at.replace(forking(value));
                let forks = std::mem::take(&mut self.forks.ways);
                let _unused = self.value(value, &mut at);
                self.forks.at = before;
                at.reached &= !matches!(value, DartExpr::Throw(_));
                let mut ways = std::mem::replace(&mut self.forks.ways, forks);
                ways.push(at);
                ways
            }
            DartStmt::Return(value, _) => {
                self.returned(value.as_ref(), at);
                Vec::new()
            }
            DartStmt::Break(_) | DartStmt::Continue(_) => {
                self.forget_since_loop(matches!(stmt, DartStmt::Continue(_)), &mut at);
                self.loops.jumps.push(at);
                Vec::new()
            }
            DartStmt::Rethrow(_) => Vec::new(),
            _ => {
                self.leaf(stmt, &mut at);
                vec![at]
            }
        }
    }

    /// `return value;`
    fn returned(&mut self, value: Option<&'p DartExpr>, mut at: Point) {
        let answers = value.map(|value| self.value(value, &mut at));
        let answers = answers.unwrap_or_default();
        self.yields(value, &answers, &mut at);
        self.answered(answers);
        self.answers_loop(value, &mut at);
        self.left(at);
    }

    /// A statement with one way on.
    fn leaf(&mut self, stmt: &'p DartStmt, at: &mut Point) {
        match stmt {
            DartStmt::Vars(vars) => vars.iter().for_each(|var| self.declared(var, at)),
            DartStmt::Assign {
                name, op, value, ..
            } => drop(self.assigned(name, op.as_deref(), value, at)),
            DartStmt::MemberAssign {
                target,
                op,
                value,
                pos,
            } => drop(self.member_given(target, op.as_deref(), value, *pos, at)),
            DartStmt::Assert { condition, .. } => drop(self.value(condition, at)),
            _ => {}
        }
    }

    pub(super) fn join(&mut self, at: &mut Point, other: Point) {
        match (at.reached, other.reached) {
            (_, false) => {}
            (false, true) => *at = other,
            (true, true) => at.heap.join(&mut self.things, [other.heap]),
        }
    }

    /// `run`, after which one of the bodies `next` may run.
    fn while_next<T>(&mut self, next: Vec<&'p [DartStmt]>, run: impl FnOnce(&mut Self) -> T) -> T {
        self.frames.push(Frame::Next(next));
        let answer = run(self);
        let _done = self.frames.pop();
        answer
    }

    fn for_in(&mut self, each: &'p DartForIn, mut at: Point) -> Vec<Point> {
        let next = vec![each.body.as_slice()];
        let held = self.while_next(next, |this| this.value(&each.iterable, &mut at));
        self.walks_each(each, &held, &at);
        self.frames.push(Frame::Each(each));
        let ways = self.around(vec![at], |this, at| {
            let mut bound = vec![(each.variable.name.clone(), this.items(&held, &at))];
            let index = each.index.iter();
            bound.extend(index.map(|index| (index.name.clone(), Objs::new())));
            let mut ways = this.scoped_ways(&bound, at, |this, at| this.block(&each.body, at));
            for at in &mut ways {
                this.goes_on(at);
            }
            ways
        });
        let _done = (self.frames.pop(), self.loops.walks.pop());
        ways
    }

    fn repeated(&mut self, lp: &'p DartLoop, mut at: Point) -> Vec<Point> {
        self.frames.push(Frame::Loop(lp));
        let hidden = self.starts(&lp.init, &mut at);
        let mut ways = self.around(vec![at], |this, mut at| {
            if let Some(test) = &lp.condition {
                let _test = this.value(test, &mut at);
            }
            let mut ways = this.block(&lp.body, at);
            this.steps_on(&lp.updates, &mut ways);
            ways
        });
        for way in &mut ways {
            restore(&hidden, way);
        }
        let _done = self.frames.pop();
        ways
    }

    /// A `for` goes on to its next turn from each of `ways`.
    fn steps_on(&mut self, updates: &'p [DartExpr], ways: &mut [Point]) {
        self.loops.stepping = true;
        for at in ways {
            for update in updates {
                let _unused = self.value(update, at);
            }
        }
        self.loops.stepping = false;
    }

    /// Runs the first part of a loop, and answers what the names it declares
    /// hide.
    pub(super) fn starts(&mut self, init: &'p [DartStmt], at: &mut Point) -> Vec<Hidden> {
        let hidden = hidden_by(init, at);
        for stmt in init {
            self.leaf(stmt, at);
        }
        hidden
    }

    /// A loop's `turn` from each of `ways`, until no turn leaves a new one.
    pub(super) fn around(
        &mut self,
        ways: Vec<Point>,
        mut turn: impl FnMut(&mut Self, Point) -> Vec<Point>,
    ) -> Vec<Point> {
        let outer = std::mem::take(&mut self.loops.jumps);
        let mut met = self.ways(ways);
        let mut next = 0;
        while let Some(at) = met.get(next).cloned() {
            next = next.saturating_add(1);
            let start = at.clone();
            let mut after = turn(self, at);
            for mut jump in std::mem::take(&mut self.loops.jumps) {
                unhidden(&start, &mut jump);
                after.push(jump);
            }
            for way in after {
                if !way.reached || met.contains(&way) {
                    continue;
                }
                if met.len() < WAYS {
                    met.push(way);
                } else if let Some(last) = met.last_mut() {
                    let before = last.clone();
                    last.heap.join(&mut self.things, [way.heap]);
                    if *last != before {
                        next = next.min(met.len().saturating_sub(1));
                    }
                }
            }
        }
        self.loops.jumps = outer;
        met
    }

    /// Drops what the locals of a loop's body hold, where a `break` or a
    /// `continue` leaves it.
    fn forget_since_loop(&mut self, goes_on: bool, at: &mut Point) {
        let looping = |frame: &Frame<'_>| matches!(frame, Frame::Each(_) | Frame::Loop(_));
        let since = self.frames.iter().rposition(looping).unwrap_or(0);
        if goes_on && matches!(self.frames.get(since), Some(Frame::Each(_))) {
            self.goes_on(at);
        }
        at.heap.leave_loops(since);
        self.forget_since(since.saturating_add(1), at);
    }

    /// Drops what the locals of all but the first `outer` frames hold.
    pub(super) fn forget_since(&self, outer: usize, at: &mut Point) {
        let own = self.frames.get(outer..).unwrap_or(&[]);
        at.heap.leave_loops(outer);
        at.heap
            .names
            .retain(|name, _| !own.iter().any(|frame| frame.declares(name).is_some()));
    }

    /// Notes that the `try` around here may be left with things as at `at`.
    pub(super) fn may_throw(&mut self, at: &Point) {
        let Some(outer) = self.thrown.last().map(|(outer, _)| *outer) else {
            return;
        };
        let mut left = at.clone();
        self.forget_since(outer, &mut left);
        if let Some((_, thrown)) = self.thrown.last_mut()
            && *thrown != left
        {
            unhidden(thrown, &mut left);
            thrown.heap.join(&mut self.things, [left.heap]);
        }
    }

    fn tried(&mut self, t: &'p DartTry, at: Point) -> Vec<Point> {
        self.thrown.push((self.frames.len(), at.clone()));
        let clauses = t.catches.iter().map(|clause| clause.body.as_slice());
        let next = clauses.chain(t.finally.as_deref()).collect();
        let mut ways = self.while_next(next, |this| this.block(&t.body, at.clone()));
        for way in &ways {
            self.may_throw(way);
        }
        let thrown = self.thrown.pop().map_or(at, |(_, thrown)| thrown);
        // One that no clause here catches leaves the `try` around this one.
        self.may_throw(&thrown);
        let done = ways.clone();
        for clause in &t.catches {
            let names = clause.exception.iter().chain(&clause.stack);
            let bound: Vec<_> = names.map(|name| (name.clone(), Objs::new())).collect();
            let next = t.finally.as_deref().into_iter().collect();
            ways.extend(self.while_next(next, |this| {
                this.scoped_ways(&bound, thrown.clone(), |this, at| {
                    this.block(&clause.body, at)
                })
            }));
        }
        let caught = ways.len() > done.len();
        let after = ways.first().cloned().unwrap_or_else(|| thrown.clone());
        self.note_read_after(t, caught, &after);
        let Some(cleanup) = &t.finally else {
            return ways;
        };
        let _rethrown = self.block(cleanup, thrown);
        let ways = self.ways(ways).into_iter();
        ways.flat_map(|at| self.block(cleanup, at)).collect()
    }

    pub(super) fn collected_loop(
        &mut self,
        (made, parts, item): (Obj, &'p DartForParts, &'p DartExpr),
        at: &mut Point,
    ) {
        let init: &[_] = parts.init.as_deref().map_or(&[], std::slice::from_ref);
        let hidden = self.before(vec![item], |this| this.starts(init, at));
        let again = parts.updates.iter().chain(parts.condition.as_deref());
        self.frames.push(Frame::Rest(again.chain([item]).collect()));
        let ways = self.without_narrowed(hidden.iter().map(|(name, _)| name), |this| {
            this.around(vec![at.clone()], |this, at| {
                this.collected_step((made, parts, item), at)
            })
        });
        let _done = self.frames.pop();
        self.go_on(item, ways, at);
        restore(&hidden, at);
    }

    fn collected_step(
        &mut self,
        (made, parts, item): (Obj, &'p DartForParts, &'p DartExpr),
        mut at: Point,
    ) -> Vec<Point> {
        if let Some(test) = &parts.condition {
            let _test = self.value(test, &mut at);
        }
        let _item = self.after_turns(made, &Objs::new(), &mut at, |this, at| {
            this.element(made, item, at)
        });
        for update in &parts.updates {
            let _unused = self.value(update, &mut at);
        }
        vec![at]
    }
}

/// A name, and what the variable another one of that name hides holds.
pub(super) type Hidden = (String, Option<Objs>);

fn hide(bound: &[(String, Objs)], at: &mut Point) -> Vec<Hidden> {
    let names = bound.iter();
    let hidden = names.map(|(name, objs)| {
        let before = at.heap.names.insert(name.clone(), objs.clone());
        (name.clone(), before)
    });
    hidden.collect()
}

pub(super) fn restore(hidden: &[Hidden], at: &mut Point) {
    for (name, objs) in hidden.iter().rev() {
        let _inner = match objs {
            Some(objs) => at.heap.names.insert(name.clone(), objs.clone()),
            None => at.heap.names.remove(name),
        };
    }
}

/// Gives back the names of `before` that code since then had others for.
pub(super) fn unhidden(before: &Point, at: &mut Point) {
    for (name, objs) in before.heap.names.iter() {
        if !at.heap.names.contains_key(name) {
            let _none = at.heap.names.insert(name.clone(), objs.clone());
        }
    }
}

/// `ways` as one.
pub(super) fn ways_of(ways: Vec<Point>, things: &mut Things) -> Option<Point> {
    let mut ways = ways.into_iter();
    let mut first = ways.next()?;
    first.heap.join(things, ways.map(|way| way.heap));
    Some(first)
}

/// The node of the statement `value` that may leave more than one way on: the
/// call, or the function `forEach` runs.
fn forking(value: &DartExpr) -> usize {
    let node = match value {
        DartExpr::Call { callee, args, .. } => match (callee.as_ref(), args.as_slice()) {
            (DartExpr::Field { field, .. }, [each]) if field == "forEach" => &each.value,
            _ => value,
        },
        _ => value,
    };
    std::ptr::from_ref(node).addr()
}

/// Where `stmt` stands in the source, for one that says it.
pub(super) fn position_of(stmt: &DartStmt) -> Option<Position> {
    match stmt {
        DartStmt::Assign { pos, .. }
        | DartStmt::MemberAssign { pos, .. }
        | DartStmt::Expr(_, pos)
        | DartStmt::Return(_, pos) => Some(*pos),
        _ => None,
    }
}

/// Takes away what the names that `stmts` declare stood for before, and answers
/// that.
fn hidden_by(stmts: &[DartStmt], at: &mut Point) -> Vec<Hidden> {
    let vars = stmts.iter().flat_map(declared_by);
    let vars = vars.filter(|var| !is_copy(var));
    vars.map(|var| (var.name.clone(), at.heap.names.remove(&var.name)))
        .collect()
}
