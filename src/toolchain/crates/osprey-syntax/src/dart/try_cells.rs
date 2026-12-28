//! What a `try` writes before it throws ([FLAVOR-DART-THROW]). A `throw` drops
//! the outcome record of the region it leaves, so each local the region writes
//! lives in an effect cell for as long as the `try` runs: the clauses read it
//! there, and the joined outcome carries its last value out. A local a test can
//! narrow stays a plain binding, whose promotions the region needs, and a
//! mirror ([FLAVOR-DART-MIRRORED-LOCALS]) keeps its last value for the clauses.
use super::ast::{DartExpr, DartFnBody, DartParam, DartStmt, DartTry, DartType};
use super::imperative::Shape;
use super::local_slots::{LocalCell, Place};
use super::lower::Lowerer;
use osprey_ast::{Expr, Position, Stmt};

/// A local moved into a cell, with what its name meant there before.
struct Opened {
    name: String,
    cell: LocalCell,
    value: Expr,
    outer: Option<LocalCell>,
}

impl Lowerer<'_> {
    /// What `lower` makes of `t`, whose outcome has `shape`, inside a cell for
    /// each local `t` writes.
    pub(super) fn with_try_cells(
        &mut self,
        t: &DartTry,
        shape: Option<&Shape>,
        lower: impl FnOnce(&mut Self) -> Expr,
    ) -> Expr {
        let saved = self.bindings.clone();
        self.refuse_lost_writes(t, &self.lost_by_throw(t));
        let opened: Vec<Opened> = self
            .written_by_try(t)
            .into_iter()
            .map(|(name, ty)| self.open_try_cell(name, ty, t.pos))
            .collect();
        let narrowing = self.narrowing_in_try(t);
        let mirrors = self.open_try_mirrors(&narrowing, t.pos);
        let apart = shape.filter(|_| self.loops > 0 && !(opened.is_empty() && mirrors.is_empty()));
        self.thrown_past.push(narrowing);
        let body = lower(self);
        drop(self.thrown_past.pop());
        self.bindings = saved;
        let body = mirrors.into_iter().fold(body, |body, (cell, value)| {
            self.cell_around(&cell.name, value, &cell.ty, body, t.pos)
        });
        let held = opened.into_iter().rev().fold(body, |body, cell| {
            super::local_cells::restore(&mut self.local_cells, &cell.name, cell.outer);
            self.cell_around(&cell.cell.name, cell.value, &cell.cell.ty, body, t.pos)
        });
        match apart {
            Some(shape) => self.region_apart(held, shape, t.pos),
            None => held,
        }
    }

    /// The locals [`Self::lost_by_throw`] that never narrow.
    fn written_by_try(&self, t: &DartTry) -> Vec<(String, DartType)> {
        let mut written = self.lost_by_throw(t);
        written.retain(|(_, ty)| self.never_narrows(ty));
        written
    }

    /// The locals [`Self::lost_by_throw`] that a test can narrow.
    fn narrowing_in_try(&self, t: &DartTry) -> Vec<(String, DartType)> {
        let mut written = self.lost_by_throw(t);
        written.retain(|(_, ty)| !self.never_narrows(ty));
        written
    }

    /// A cell for each local of `narrowing` with no mirror yet, and the value
    /// it starts with.
    fn open_try_mirrors(
        &mut self,
        narrowing: &[(String, DartType)],
        pos: Position,
    ) -> Vec<(LocalCell, Expr)> {
        let mut opened = Vec::new();
        for (name, ty) in narrowing {
            if self.mirror(name).is_some() {
                continue;
            }
            let value = self.mirrored_value(name, ty);
            let cell = LocalCell {
                name: self.declare_cell(name, ty, pos),
                ty: ty.clone(),
                place: Place::Effect,
                for_try: true,
            };
            self.mirror_in(name, &cell, pos);
            opened.push((cell, value));
        }
        opened
    }

    /// The locals a `throw` leaves with their value from before the `try`, bound
    /// in `out` to the last value they had. `hidden` are the names of others.
    pub(super) fn catch_up(&mut self, hidden: &[&str], pos: Position, out: &mut Vec<Stmt>) {
        for (name, ty) in self.thrown_past.last().cloned().unwrap_or_default() {
            let Some(cell) = self.mirror(&name).cloned() else {
                continue;
            };
            if hidden.contains(&name.as_str()) {
                continue;
            }
            let value = cell.read(self.next_synth_pos(pos));
            let site = self.next_synth_pos(pos);
            out.push(super::lower_forms::let_stmt(&name, value, Some(site)));
            drop(self.bindings.insert(name, Some(ty)));
        }
    }

    /// The plain locals of a settled type that a `throw` in `t` would lose the
    /// writes of: those its body makes and, before a `finally`, its clauses.
    fn lost_by_throw(&self, t: &DartTry) -> Vec<(String, DartType)> {
        let written = self.branch_shape(&super::lost_writes::regions(t)).carried;
        let typed = written.into_iter().filter_map(|name| {
            let ty = self.bindings.get(&name)?.clone()?;
            let held = !self.is_open(&ty) && !self.holds_functions(&ty);
            held.then_some((name, ty))
        });
        typed.collect()
    }

    fn open_try_cell(&mut self, name: String, ty: DartType, pos: Position) -> Opened {
        let value = self.lower_expr(&DartExpr::Ident(name.clone()));
        let cell = LocalCell {
            name: self.declare_cell(&name, &ty, pos),
            ty,
            place: Place::Effect,
            for_try: true,
        };
        self.keeping_mirror(&name, |this| this.unbind_local(&name));
        let outer = self.local_cells.insert(name.clone(), cell.clone());
        Opened {
            name,
            cell,
            value,
            outer,
        }
    }

    /// Bind each `try` cell a function literal reads to the value it has where
    /// the literal is: the function may outlive the `try` and its cells. Answers
    /// what the literal itself has to run first, where nothing runs ahead of it,
    /// as in a branch of `?:`.
    pub(super) fn capture_try_cells(
        &mut self,
        params: &[DartParam],
        body: &DartFnBody,
        pos: Position,
    ) -> Vec<Stmt> {
        let mut own = Vec::new();
        if !self.local_cells.values().any(|cell| cell.for_try) {
            return own;
        }
        let literal = [DartStmt::Expr(
            DartExpr::Lambda {
                params: params.to_vec(),
                body: Box::new(body.clone()),
                pos,
            },
            pos,
        )];
        for (name, cell) in self.local_cells.clone() {
            let held = self.local_cell(&name).is_some_and(|cell| cell.for_try);
            let read = held && cell.for_try;
            if read && super::static_cells::closure_uses(&literal, &name) {
                let value = cell.read(self.next_synth_pos(pos));
                let site = self.next_synth_pos(pos);
                let seen = super::lower_forms::let_stmt(&name, value, Some(site));
                match self.pending {
                    Some(_) => self.run_first(seen),
                    None => own.push(seen),
                }
                drop(self.bindings.insert(name, Some(cell.ty)));
            }
        }
        own
    }

    /// Whether a value of type `ty` is or holds a function. Osprey follows a
    /// function from its binding to its call, which a cell would hide, so such
    /// a local stays plain (#896).
    pub(super) fn holds_functions(&self, ty: &DartType) -> bool {
        self.resolve_fn_signature(ty).is_some()
            || matches!(ty, DartType::Named { name, args, .. }
                if name == "Function" || args.iter().any(|arg| self.holds_functions(arg)))
    }

    /// Whether Dart never narrows a local of type `ty` where a test or an
    /// assignment proves more. A cell keeps one type, so a local with something
    /// to narrow stays plain (#896).
    fn never_narrows(&self, ty: &DartType) -> bool {
        let DartType::Named { name, args, .. } = ty else {
            return false;
        };
        let alone = |project: &super::hierarchy::ProjectIndex| {
            project.classes.contains_key(name) && project.vtable_family(name).is_none()
        };
        matches!(name.as_str(), "List" | "Map" | "Set")
            || super::lower_erased_test::scalar_name(ty).is_some()
            || (args.is_empty() && self.project.is_some_and(alone))
    }
}
