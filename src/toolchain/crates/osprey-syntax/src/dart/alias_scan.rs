//! Follows each Dart function body in order, noting which names share their
//! collection at each point, and what the program does that another name for the
//! same collection would miss ([FLAVOR-DART-COLLECTION-ALIASES]).
use super::alias_frames::Frame;
use super::alias_writers::{Owner, Writers};
use super::ast::{
    DartArg, DartClass, DartExpr, DartFnBody, DartForIn, DartLoop, DartParam, DartStmt, DartTry,
    DartVar,
};
use super::collection_aliases::{
    base_of, bound_by, holds_its_parts, kept, merge, shares, Bound, Names, Point, Refused, Shared,
    KEEPS,
};
use super::collection_ops::is_mutator;
use super::collection_writes::{named, writes_receiver, MEMBERS};
use super::hierarchy::ProjectIndex;
use super::local_slots::direct_children;
use osprey_ast::Position;
use std::collections::BTreeMap;

pub(super) struct Scan<'p> {
    pub(super) project: &'p ProjectIndex,
    pub(super) writers: Writers,
    pub(super) refused: Refused,
    /// The class whose member the scan is in.
    pub(super) class: Option<&'p DartClass>,
    /// The functions with a name the scan is in, the innermost last.
    pub(super) owners: Vec<Owner<'p>>,
    /// What runs after this point, the innermost last.
    pub(super) frames: Vec<Frame<'p>>,
    /// The name each `name?.` reads its member from.
    binders: BTreeMap<String, String>,
    /// What the names held where a `break` or `continue` left a loop.
    jumps: Names,
    /// The last call or statement the scan came to.
    pub(super) near: Position,
}

impl<'p> Scan<'p> {
    pub(super) fn new(project: &'p ProjectIndex, writers: Writers) -> Self {
        Self {
            project,
            writers,
            refused: Refused::default(),
            class: None,
            owners: Vec::new(),
            frames: Vec::new(),
            binders: BTreeMap::new(),
            jumps: Names::new(),
            near: Position::default(),
        }
    }

    /// A function's body, whose `own` parameters nobody else holds.
    pub(super) fn body(
        &mut self,
        params: &'p [DartParam],
        own: &[usize],
        body: &'p DartFnBody,
        at: &mut Point,
    ) {
        let bound = params.iter().enumerate().map(|(i, param)| {
            let how = (!own.contains(&i)).then_some(Shared::Caller);
            (param.name.clone(), how)
        });
        let jumps = std::mem::take(&mut self.jumps);
        self.frames.push(Frame::Function(params));
        self.scoped(&bound.collect::<Vec<_>>(), at, |this, at| match body {
            DartFnBody::Expr(value) => this.expr(value, at),
            DartFnBody::Block(stmts, _) => this.block(stmts, at),
        });
        let _done = self.frames.pop();
        self.jumps = jumps;
    }

    /// `run`, where each name of `bound` is another variable.
    fn scoped(&mut self, bound: &[Bound], at: &mut Point, run: impl FnOnce(&mut Self, &mut Point)) {
        let hidden: Vec<_> = bound
            .iter()
            .map(|(name, _)| (name.clone(), at.names.get(name).copied()))
            .collect();
        for (name, how) in bound {
            at.set(name, *how);
        }
        run(self, at);
        for (name, how) in hidden.iter().rev() {
            at.set(name, *how);
        }
    }

    fn block(&mut self, stmts: &'p [DartStmt], at: &mut Point) {
        let declared = stmts.iter().flat_map(declared_by);
        let hidden: Vec<_> = declared
            .map(|var| (var.name.clone(), at.names.get(&var.name).copied()))
            .collect();
        for (started, stmt) in (1..).zip(stmts) {
            self.frames.push(Frame::Block(stmts, started));
            self.stmt(stmt, at);
            let _done = self.frames.pop();
        }
        for (name, how) in hidden.iter().rev() {
            at.set(name, *how);
        }
    }

    fn stmt(&mut self, stmt: &'p DartStmt, at: &mut Point) {
        if let Some(pos) = position_of(stmt) {
            self.near = pos;
        }
        match stmt {
            DartStmt::Vars(vars) => vars.iter().for_each(|var| self.declared(var, at)),
            DartStmt::Assign {
                name, op, value, ..
            } => {
                self.expr(value, at);
                if self.declaration(name).is_none() {
                    self.stored_in(name, value, at);
                }
                self.writers.rebind(name);
                at.given(name, op.as_deref(), value);
            }
            DartStmt::MemberAssign {
                target, value, pos, ..
            } => self.member_given(target, value, *pos, at),
            DartStmt::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                self.expr(cond, at);
                let mut otherwise = at.clone();
                self.block(then_branch, at);
                self.block(else_branch.as_deref().unwrap_or(&[]), &mut otherwise);
                at.join(otherwise);
            }
            DartStmt::Switch {
                scrutinee, cases, ..
            } => {
                self.expr(scrutinee, at);
                let before = at.clone();
                for case in cases {
                    let mut inside = before.clone();
                    let bound = bound_by(&case.pattern);
                    self.scoped(&bound, &mut inside, |this, at| this.block(&case.body, at));
                    at.join(inside);
                }
            }
            DartStmt::Block(stmts, _) => self.block(stmts, at),
            DartStmt::ForIn(each) => self.for_in(each, at),
            DartStmt::Loop(lp) => self.repeated(lp, at),
            DartStmt::Try(t) => self.tried(t, at),
            _ => self.leaf(stmt, at),
        }
    }

    /// A statement with no statement of its own.
    fn leaf(&mut self, stmt: &'p DartStmt, at: &mut Point) {
        match stmt {
            DartStmt::Expr(value, _) => {
                self.expr(value, at);
                at.reached &= !matches!(value, DartExpr::Throw(_));
            }
            DartStmt::Assert { condition, .. } => self.expr(condition, at),
            DartStmt::Return(value, _) => {
                if let Some(value) = value {
                    self.expr(value, at);
                }
                at.reached = false;
            }
            DartStmt::Break(_) | DartStmt::Continue(_) => {
                merge(&mut self.jumps, at.names.clone());
                at.reached = false;
            }
            DartStmt::Rethrow(_) => at.reached = false,
            _ => {}
        }
    }

    fn for_in(&mut self, each: &'p DartForIn, at: &mut Point) {
        self.expr(&each.iterable, at);
        let held = shares(&each.iterable).map(|_| Shared::Name);
        let mut bound = vec![(each.variable.name.clone(), held)];
        bound.extend(each.index.iter().map(|index| (index.name.clone(), None)));
        self.frames.push(Frame::Each(each));
        self.scoped(&bound, at, |this, at| {
            this.around(at, |this, at| this.block(&each.body, at));
        });
        let _done = self.frames.pop();
    }

    fn repeated(&mut self, lp: &'p DartLoop, at: &mut Point) {
        let vars = lp.init.iter().flat_map(declared_by);
        let bound: Vec<_> = vars.map(|var| (var.name.clone(), None)).collect();
        self.frames.push(Frame::Loop(lp));
        self.scoped(&bound, at, |this, at| {
            lp.init.iter().for_each(|stmt| this.stmt(stmt, at));
            this.around(at, |this, at| {
                lp.condition.iter().for_each(|test| this.expr(test, at));
                this.block(&lp.body, at);
                lp.updates.iter().for_each(|update| this.expr(update, at));
            });
        });
        let _done = self.frames.pop();
    }

    /// A loop's `turn`, scanned until another one shares nothing more.
    fn around(&mut self, at: &mut Point, mut turn: impl FnMut(&mut Self, &mut Point)) {
        let outer = std::mem::take(&mut self.jumps);
        loop {
            let before = at.names.clone();
            turn(self, at);
            merge(&mut at.names, before.clone());
            merge(&mut at.names, std::mem::take(&mut self.jumps));
            at.reached = true;
            if at.names == before {
                break;
            }
        }
        self.jumps = outer;
    }

    fn tried(&mut self, t: &'p DartTry, at: &mut Point) {
        let mut thrown = at.clone();
        self.block(&t.body, at);
        merge(&mut thrown.names, at.names.clone());
        let mut caught = false;
        for clause in &t.catches {
            let mut inside = thrown.clone();
            let names = clause.exception.iter().chain(&clause.stack);
            let bound: Vec<_> = names.map(|name| (name.clone(), None)).collect();
            self.scoped(&bound, &mut inside, |this, at| this.block(&clause.body, at));
            caught |= inside.reached;
            at.join(inside);
        }
        self.note_read_after(t, caught);
        if let Some(cleanup) = &t.finally {
            let left = at.reached;
            at.join(thrown);
            self.block(cleanup, at);
            at.reached &= left;
        }
    }

    fn declared(&mut self, var: &'p DartVar, at: &mut Point) {
        at.set(&var.name, None);
        self.near = var.pos;
        if let Some(DartExpr::Lambda { params, body, .. }) = &var.init {
            return self.owned(&var.name, params, |this| {
                this.closure(params, &[], body, at);
            });
        }
        if let Some(init) = &var.init {
            self.expr(init, at);
            at.given(&var.name, None, init);
        }
    }

    /// `target = value` for an item or a field.
    fn member_given(
        &mut self,
        target: &'p DartExpr,
        value: &'p DartExpr,
        pos: Position,
        at: &mut Point,
    ) {
        self.expr(target, at);
        self.expr(value, at);
        if let DartExpr::Index { target, .. } = target {
            self.written(target, pos, at);
        }
        if let DartExpr::Field { target, field } = target
            && MEMBERS.iter().any(|(name, _)| name == field)
        {
            self.written(target, pos, at);
        }
        if let DartExpr::Field { field, .. } = target {
            self.writers.rebind(field);
            self.stored_in(field, value, at);
        }
        kept(value, at);
    }

    /// Notes the write to `place` when another name would miss it.
    fn written(&mut self, place: &'p DartExpr, pos: Position, at: &Point) {
        let (base, inside) = base_of(place, false);
        if let DartExpr::Field { target, field } = base {
            let own = self.class.filter(|_| named(target) == Some("this"));
            let class = own.map_or("", |class| class.name.as_str());
            return self.writers.add_field(class, field);
        }
        let Some(name) = named(base) else {
            return;
        };
        let read = self.binders.get(name).cloned();
        let name = read.as_deref().unwrap_or(name);
        let how = at.names.get(name).copied();
        if let Some(class) = self.class.filter(|_| self.declaration(name).is_none()) {
            self.writers.add_field(&class.name, name);
        }
        let Some(how) = how.filter(|how| inside || *how != Shared::Items) else {
            return;
        };
        if how != Shared::Caller || !self.changes_own(name) {
            self.refused.change(name, how, pos);
        }
    }

    pub(super) fn expr(&mut self, expr: &'p DartExpr, at: &mut Point) {
        match expr {
            DartExpr::Lambda { params, body, .. } => self.closure(params, &[], body, at),
            DartExpr::Call {
                callee, args, pos, ..
            } => self.call(callee, args, *pos, at),
            DartExpr::Assign {
                target,
                op,
                value,
                pos,
                ..
            } => match named(target) {
                Some(name) => {
                    self.expr(value, at);
                    self.writers.rebind(name);
                    at.given(name, op.as_deref(), value);
                }
                None => self.member_given(target, value, *pos, at),
            },
            DartExpr::Cascade {
                target,
                section,
                pos,
            } => {
                self.expr(target, at);
                self.expr(section, at);
                self.cascade(expr, *pos, at);
            }
            DartExpr::NullAware {
                target,
                binder,
                rest,
            } => {
                self.expr(target, at);
                let how = named(target).and_then(|name| at.names.get(name).copied());
                if let Some(name) = named(target) {
                    let _binder = self.binders.insert(binder.clone(), name.to_owned());
                }
                let bound = vec![(binder.clone(), how)];
                self.scoped(&bound, at, |this, at| this.expr(rest, at));
            }
            DartExpr::CollectionFor {
                variable,
                iterable,
                item,
                ..
            } => {
                self.expr(iterable, at);
                let how = shares(iterable).map(|_| Shared::Name);
                let bound = vec![(variable.name.clone(), how)];
                self.scoped(&bound, at, |this, at| this.expr(item, at));
            }
            _ => self.operands(expr, at),
        }
    }

    fn operands(&mut self, expr: &'p DartExpr, at: &mut Point) {
        if let DartExpr::SwitchExpr {
            scrutinee, arms, ..
        } = expr
        {
            self.expr(scrutinee, at);
            for arm in arms {
                self.scoped(&bound_by(&arm.pattern), at, |this, at| {
                    arm.guard.iter().for_each(|guard| this.expr(guard, at));
                    this.expr(&arm.body, at);
                });
            }
            return;
        }
        self.used_as_value(expr);
        for child in direct_children(expr) {
            self.expr(child, at);
            if holds_its_parts(expr) {
                kept(child, at);
            }
        }
    }

    /// A function literal, which may run at any later point or never.
    fn closure(
        &mut self,
        params: &'p [DartParam],
        own: &[usize],
        body: &'p DartFnBody,
        at: &mut Point,
    ) {
        let before = at.clone();
        self.body(params, own, body, at);
        merge(&mut at.names, before.names);
        at.reached = before.reached;
    }

    fn call(&mut self, callee: &'p DartExpr, args: &'p [DartArg], pos: Position, at: &mut Point) {
        self.near = pos;
        match callee {
            DartExpr::Ident(_) => {}
            DartExpr::Field { target, .. } => self.expr(target, at),
            _ => self.expr(callee, at),
        }
        let method = match callee {
            DartExpr::Field { target, field } => Some((target.as_ref(), field.as_str())),
            _ => None,
        };
        for DartArg { value, .. } in args {
            match (value, method) {
                // Its answer goes where its first parameter was.
                (DartExpr::Lambda { params, body, .. }, Some((_, "fold" | "update"))) => {
                    self.closure(params, &[0], body, at);
                }
                _ => self.expr(value, at),
            }
        }
        if let Some((target, method)) = method.filter(|(_, method)| is_mutator(method)) {
            self.written(target, pos, at);
            if KEEPS.contains(&method) {
                for arg in args {
                    kept(&arg.value, at);
                }
            }
        }
        self.given_to_writer(callee, args, pos, at);
        for value in self.fields_given(callee, args) {
            kept(value, at);
        }
    }

    /// `xs..add(1)..sort()`.
    fn cascade(&mut self, expr: &'p DartExpr, pos: Position, at: &Point) {
        let (receiver, sections) = super::lower_forms::cascade_steps(expr);
        if sections.iter().any(|(section, _)| writes_receiver(section)) {
            self.written(receiver, pos, at);
        }
    }
}

fn position_of(stmt: &DartStmt) -> Option<Position> {
    match stmt {
        DartStmt::Assign { pos, .. }
        | DartStmt::MemberAssign { pos, .. }
        | DartStmt::Expr(_, pos)
        | DartStmt::Return(_, pos) => Some(*pos),
        _ => None,
    }
}

fn declared_by(stmt: &DartStmt) -> &[DartVar] {
    match stmt {
        DartStmt::Vars(vars) => vars,
        _ => &[],
    }
}
