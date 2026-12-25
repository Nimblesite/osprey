//! What a `try` writes before it throws ([FLAVOR-DART-THROW]). A `throw` drops
//! the outcome record of the region it leaves, so each local the region writes
//! lives in an effect cell for as long as the `try` runs: the clauses read it
//! there, and the joined outcome carries its last value out.
use super::ast::{DartExpr, DartFnBody, DartParam, DartStmt, DartTry, DartType};
use super::imperative::Shape;
use super::local_slots::LocalCell;
use super::lower::Lowerer;
use osprey_ast::{Expr, Position};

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
        let opened: Vec<Opened> = self
            .written_by_try(t)
            .into_iter()
            .map(|(name, ty)| self.open_try_cell(name, ty, t.pos))
            .collect();
        let apart = shape.filter(|_| self.loops > 0 && !opened.is_empty());
        let body = lower(self);
        self.bindings = saved;
        let held = opened.into_iter().rev().fold(body, |body, cell| {
            super::local_cells::restore(&mut self.local_cells, &cell.name, cell.outer);
            self.cell_around(&cell.cell.name, cell.value, &cell.cell.ty, body, t.pos)
        });
        match apart {
            Some(shape) => self.region_apart(held, shape, t.pos),
            None => held,
        }
    }

    /// The plain locals of a settled type that a `throw` in `t` would lose the
    /// writes of: those its body makes and, before a `finally`, its clauses.
    fn written_by_try(&self, t: &DartTry) -> Vec<(String, DartType)> {
        let mut regions = vec![t.body.as_slice()];
        if t.finally.is_some() {
            regions.extend(t.catches.iter().map(|clause| clause.body.as_slice()));
        }
        let written = self.branch_shape(&regions).carried;
        let typed = written.into_iter().filter_map(|name| {
            let ty = self.bindings.get(&name)?.clone()?;
            let held = self.never_narrows(&ty) && !self.is_open(&ty) && !self.holds_functions(&ty);
            held.then_some((name, ty))
        });
        typed.collect()
    }

    fn open_try_cell(&mut self, name: String, ty: DartType, pos: Position) -> Opened {
        let value = self.lower_expr(&DartExpr::Ident(name.clone()));
        let cell = LocalCell {
            name: self.declare_cell(&name, &ty, pos),
            ty,
            slot: None,
            for_try: true,
        };
        self.unbind_local(&name);
        let outer = self.local_cells.insert(name.clone(), cell.clone());
        Opened {
            name,
            cell,
            value,
            outer,
        }
    }

    /// Bind each `try` cell a function literal reads to the value it has where
    /// the literal is: the function may outlive the `try` and its cells.
    pub(super) fn capture_try_cells(
        &mut self,
        params: &[DartParam],
        body: &DartFnBody,
        pos: Position,
    ) {
        if self.pending.is_none() || !self.local_cells.values().any(|cell| cell.for_try) {
            return;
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
            let read = cell.for_try && !self.bindings.contains_key(&name);
            if read && super::static_cells::closure_uses(&literal, &name) {
                let value = cell.read(self.next_synth_pos(pos));
                let site = self.next_synth_pos(pos);
                let seen = super::lower_forms::let_stmt(&name, value, Some(site));
                self.run_first(seen);
                drop(self.bindings.insert(name, Some(cell.ty)));
            }
        }
    }

    /// Whether a value of type `ty` is or holds a function. Osprey follows a
    /// function from its binding to its call, which a cell would hide, so such
    /// a local stays plain (#896).
    fn holds_functions(&self, ty: &DartType) -> bool {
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
