//! [FLAVOR-DART-LOCAL-CELLS] A Dart closure captures a local by reference, so
//! a local that a closure or local function writes is a single-slot effect
//! cell: its declaration opens a handler over the rest of the block, every
//! read performs `get` and every write performs `set`. Each run of the block
//! gets its own cell, and a closure that outlives the block cannot reach it:
//! a local a kept closure writes is a slot object ([FLAVOR-DART-LOCAL-SLOTS]).
use super::ast::{DartExpr, DartStmt, DartType, DartVar};
use super::local_slots::LocalCell;
use super::lower::Lowerer;
use super::static_cells::AssignMode;
use osprey_ast::{Expr, HandlerArm, Position, Stage, Stmt};

impl Lowerer<'_> {
    /// `var`, then `rest`, when a closure in `rest` writes `var`: the cell's
    /// handler over the lowered `rest`, ending the block. `None` keeps `var`
    /// a plain local: no closure writes it, or its type is unknown.
    pub(super) fn lower_local_cell(
        &mut self,
        var: &DartVar,
        rest: &[DartStmt],
        out: &mut Vec<Stmt>,
    ) -> Option<Expr> {
        let unset = super::definite_assignment::starts_null(var);
        let var = unset.as_ref().unwrap_or(var);
        let ty = var
            .ty
            .clone()
            .or_else(|| var.init.as_ref().and_then(|e| self.expression_type_hint(e)))?;
        if !super::static_cells::needs_cell(rest, &var.name, Some(&ty)) {
            return None;
        }
        if let Some(unset) = &unset {
            self.mark_unset(unset);
        }
        let value = match var.init.as_ref() {
            Some(init) => self.lower_typed_value(init, Some(&ty)),
            None => self.ctor_default_for_type(Some(&ty), var.pos),
        };
        let effect = format!("{}_LocalCell{}", var.name, self.synth_seq);
        self.hoisted
            .push(self.local_cell_effect(&effect, &ty, var.pos));
        let slot = format!("__dart#{effect}");
        out.push(Stmt::Let {
            name: slot.clone(),
            mutable: true,
            ty: Some(super::synthetic_type(self.lower_type(&ty))),
            value,
            doc: None,
            position: Some(var.pos),
        });
        let cell = LocalCell {
            name: effect.clone(),
            ty,
            slot: None,
        };
        let body = self.lower_with_cell(var, cell, rest);
        let handler = cell_handler(effect, &slot, body, (var.pos, self.next_synth_pos(var.pos)));
        Some(super::lower_expr::finish_block(
            std::mem::take(out),
            Some(handler),
            var.pos,
        ))
    }

    /// `rest`, with `var` read and written through `cell`.
    fn lower_with_cell(&mut self, var: &DartVar, cell: LocalCell, rest: &[DartStmt]) -> Expr {
        let shadowed = self.bindings.clone();
        self.unbind_local(&var.name);
        let outer = self.local_cells.insert(var.name.clone(), cell);
        let body = self.lower_stmts_tail(rest, var.pos);
        restore(&mut self.local_cells, &var.name, outer);
        self.bindings = shadowed;
        body
    }

    fn local_cell_effect(&self, effect: &str, ty: &DartType, pos: Position) -> Stmt {
        let ty = self.type_string(ty);
        Stmt::Effect {
            stage: Stage::Dynamic,
            name: effect.to_owned(),
            type_params: Vec::new(),
            operations: vec![
                super::mutable_store::op_decl("get", Vec::new(), &ty, pos),
                super::mutable_store::op_decl("set", vec![("value", &ty)], "Unit", pos),
            ],
            doc: None,
            position: Some(pos),
        }
    }

    /// A read of the local cell `name`, when `name` is one in scope.
    pub(super) fn lower_local_cell_read(&mut self, name: &str) -> Option<Expr> {
        let cell = self.local_cell(name)?.clone();
        Some(cell.read(self.next_synth_pos(Position::default())))
    }

    /// A write to the local cell `name` (a compound one reading it first),
    /// when `name` is one in scope.
    pub(super) fn lower_local_cell_assign(
        &mut self,
        target: &DartExpr,
        mode: AssignMode<'_>,
        value: &DartExpr,
        pos: Position,
    ) -> Option<Expr> {
        let DartExpr::Ident(name) = target else {
            return None;
        };
        let cell = self.local_cell(name)?.clone();
        let read = mode.op.and_then(|_| self.lower_local_cell_read(name));
        let set_pos = self.next_synth_pos(pos);
        let setter = |v| cell.write(v, set_pos);
        Some(self.emit_setter_assign(read, &setter, value, Some(&cell.ty), mode, pos))
    }
}

fn restore(
    cells: &mut std::collections::BTreeMap<String, LocalCell>,
    name: &str,
    outer: Option<LocalCell>,
) {
    match outer {
        Some(cell) => drop(cells.insert(name.to_owned(), cell)),
        None => drop(cells.remove(name)),
    }
}

/// `handle effect { get => slot; set next => slot = next }` over `body`.
fn cell_handler(
    effect: String,
    slot: &str,
    body: Expr,
    (pos, handler_pos): (Position, Position),
) -> Expr {
    let arm = |operation: &str, params: Vec<String>, body| HandlerArm {
        operation: operation.to_owned(),
        params,
        body,
        position: Some(pos),
    };
    let set_body = Expr::Block {
        statements: vec![Stmt::Assignment {
            name: slot.to_owned(),
            value: Expr::Identifier("next".to_owned()),
            position: Some(pos),
        }],
        value: Some(Box::new(super::lower_expr::unit_expr())),
        position: Some(pos),
    };
    Expr::Handler {
        stage: Stage::Dynamic,
        effect,
        arms: vec![
            arm("get", Vec::new(), Expr::Identifier(slot.to_owned())),
            arm("set", vec!["next".to_owned()], set_body),
        ],
        return_clause: None,
        finally: None,
        body: Box::new(body),
        position: Some(handler_pos),
    }
}
