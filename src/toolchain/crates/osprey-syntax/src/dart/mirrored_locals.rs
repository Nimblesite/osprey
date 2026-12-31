//! [FLAVOR-DART-MIRRORED-LOCALS] A closure sees every later write to a local it
//! reads: `var a = 1; int f() => a; a = 2;` makes `f()` answer 2. A closure that
//! writes the local makes it a cell ([FLAVOR-DART-LOCAL-CELLS]). One that only
//! reads it leaves it the plain binding it is, promotions and all, and reads a
//! slot object ([FLAVOR-DART-LOCAL-SLOTS]) the code around it keeps up to date.
use super::ast::{DartStmt, DartType, DartVar};
use super::kept_cells::expr_stmt;
use super::local_slots::{plain_type, LocalCell};
use super::lower::Lowerer;
use super::nullable::some_expr;
use osprey_ast::{Expr, Position, Stmt};

const MIRROR: &str = "__dart#mirror_of_";

/// The binding that names the slot object the local `name` is mirrored in. It
/// leaves scope with its block, as every binding does.
fn marker(name: &str) -> String {
    format!("{MIRROR}{name}")
}

impl Lowerer<'_> {
    /// Declares `var` in `out` with a mirror for the closures in `rest` that
    /// read it before a later write. `false` when there are none, or the local
    /// has to be a cell.
    pub(super) fn lower_mirrored(
        &mut self,
        var: &DartVar,
        rest: &[DartStmt],
        out: &mut Vec<Stmt>,
    ) -> bool {
        if super::definite_assignment::starts_null(var).is_some()
            || super::static_cells::closure_writes(rest, &var.name)
            || !super::static_cells::closure_shares(rest, &var.name)
        {
            return false;
        }
        let init = || var.init.as_ref().and_then(|e| self.expression_type_hint(e));
        let Some(ty) = var.ty.clone().or_else(init) else {
            return false;
        };
        if self.holds_functions(&ty) {
            let construct = format!(
                "changing `{}`, a local that holds a function, after a closure that reads it",
                var.name
            );
            drop(self.unlowered(&construct, var.pos));
            return false;
        }
        let Some(class) = self.slot_class(&ty, var.pos) else {
            return false;
        };
        self.lower_local(var, rest, out);
        let value = self.mirrored_value(&var.name, &ty);
        let holder = self.allocate_slot(&var.name, (&class, ty), value, var.pos, out);
        let holder = Some(plain_type(&holder, var.pos));
        drop(self.bindings.insert(marker(&var.name), holder));
        true
    }

    /// From here on `cell`, which lives as long as a `try`, mirrors `name`.
    pub(super) fn mirror_in(&mut self, name: &str, cell: &LocalCell, pos: Position) {
        drop(self.slot_cells.insert(cell.name.clone(), cell.clone()));
        let holder = Some(plain_type(&cell.name, pos));
        drop(self.bindings.insert(marker(name), holder));
    }

    pub(super) fn mirror(&self, name: &str) -> Option<&LocalCell> {
        match self.bindings.get(&marker(name))? {
            Some(DartType::Named { name: holder, .. }) => self.slot_cells.get(holder),
            _ => None,
        }
    }

    /// Brings the mirror of the local `name`, just written, up to date.
    pub(super) fn update_mirror(&mut self, name: &str, pos: Position, out: &mut Vec<Stmt>) {
        let Some(cell) = self.mirror(name).cloned() else {
            return;
        };
        let value = match self.lower_local_cell_read(name) {
            Some(read) => read,
            None => self.mirrored_value(name, &cell.ty),
        };
        let site = self.next_synth_pos(pos);
        let written = cell.write(value, site);
        out.push(expr_stmt(written, self.next_synth_pos(pos)));
    }

    /// The plain local `name` as its mirror, of type `ty`, holds it.
    pub(super) fn mirrored_value(&self, name: &str, ty: &DartType) -> Expr {
        let nullable = |ty: &DartType| matches!(ty, DartType::Nullable(_));
        let own = Expr::Identifier(name.to_owned());
        match self.bindings.get(name) {
            Some(Some(now)) if nullable(ty) && !nullable(now) => some_expr(own),
            _ => own,
        }
    }

    /// Another local called `name` now hides a mirrored one or a second name.
    pub(super) fn drop_mirror(&mut self, name: &str) {
        drop(self.bindings.remove(&marker(name)));
        self.forget_second_name(name);
        self.forget_payload(name);
    }

    /// `move_it`, which gives the local `name` another home but the same mirror.
    pub(super) fn keeping_mirror(&mut self, name: &str, move_it: impl FnOnce(&mut Self)) {
        let kept = self.bindings.get(&marker(name)).cloned();
        move_it(self);
        if let Some(kept) = kept {
            drop(self.bindings.insert(marker(name), kept));
        }
    }

    /// Inside a closure, a mirrored local is its mirror, unless that lives only
    /// as long as a `try`: nothing changes the local after such a closure.
    pub(super) fn read_mirrors(&mut self) {
        let mirrored: Vec<(String, Option<DartType>)> = self
            .bindings
            .iter()
            .filter_map(|(key, holder)| {
                Some((key.strip_prefix(MIRROR)?.to_owned(), holder.clone()))
            })
            .collect();
        for (name, holder) in mirrored {
            let lasting = self.mirror(&name).is_some_and(|cell| !cell.for_try);
            self.drop_mirror(&name);
            if !lasting {
                continue;
            }
            self.unbind_local(&name);
            self.bind_slot(&name, holder);
        }
    }
}
