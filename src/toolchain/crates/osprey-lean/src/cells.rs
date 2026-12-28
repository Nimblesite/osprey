//! Cells of the fragment [MATH-CODE-CELLS]: a row of words read by number.
//! Lean's `Int64 → Int64` is C's pointer to the first word. `cells n` reads a
//! cell. A store is a definition of exactly this shape, whatever its names:
//!
//! ```lean
//! def stored (cells : Int64 → Int64) (slot value other : Int64) : Int64 :=
//!   if other == slot then value else cells other
//! ```
//!
//! Given all but its last argument it is the row with one cell changed, and C
//! writes that cell in place. Lean still holds the old row afterwards and C
//! does not, so a store stands only where nothing can read the old row again:
//! as a field of the record a definition answers. Every other field is worked
//! out first, then the cell is written, then the record is returned. No other
//! field may be a row, and a call of such a definition is the whole answer of
//! the one that makes it, so nothing after the write can name the old row.

use crate::c::{c_type, refused, show, Cx, INDENT};
use crate::c_names::spelled;
use crate::model::{Def, Expr, Module, Op, Tail, Ty};
use crate::reader::Reader;
use crate::refusal::{Code, Refusal};
use crate::term::{require, Val};

/// Whether a definition with these parameters, result and body is a store.
pub(crate) fn is_store(params: &[(String, Ty)], result: Ty, body: &Tail) -> bool {
    let [(cells, Ty::Cells), (slot, Ty::Int64), (value, Ty::Int64), (other, Ty::Int64)] = params
    else {
        return false;
    };
    let Tail::If(Expr::Binary(Op::Eq, left, right), yes, no) = body else {
        return false;
    };
    let name = |name: &String| Expr::Name(name.clone());
    let kept = Expr::Read(Box::new(name(cells)), Box::new(name(other)));
    result == Ty::Int64
        && **left == name(other)
        && **right == name(slot)
        && **yes == Tail::Expr(name(value))
        && **no == Tail::Expr(kept)
}

impl Module {
    /// Refuses a module with cells, for a target that has no pointer.
    pub(crate) fn without_cells(&self, target: &str) -> Result<(), Refusal> {
        let holds = |def: &&Def| {
            let mut types = def.params.iter().map(|(_, ty)| *ty);
            def.result == Ty::Cells || types.any(|ty| ty == Ty::Cells)
        };
        let Some(def) = self.defs.iter().find(holds) else {
            return Ok(());
        };
        let message = format!(
            "`{}` cannot be {target}: only the C target reads and writes cells.",
            def.name
        );
        Err(Refusal::at(Code::UnsupportedType, (1, 0), message))
    }
}

impl Reader<'_> {
    /// `Int64 → Int64` once `Int64` is read: the type of cells.
    pub(crate) fn cells_after(&mut self, ty: Ty) -> Result<Ty, Refusal> {
        if ty != Ty::Int64 || !self.sym("→") {
            return Ok(ty);
        }
        self.at += 1;
        if self.ident() != Some("Int64") {
            let fix = "cells are `Int64 → Int64`: a word for each number";
            return self.refuse(Code::UnsupportedType, fix);
        }
        self.at += 1;
        Ok(Ty::Cells)
    }

    /// `cells n`, or the cells themselves when no number follows.
    pub(crate) fn applied(&mut self, cells: Expr) -> Result<Val, Refusal> {
        if !self.at_atom() || self.on_new_line() {
            return Ok((cells, Ty::Cells, None));
        }
        let at = self.place();
        let (number, ty, _) = self.argument(Some(Ty::Int64))?;
        require(at, ty, Ty::Int64, "the number of a cell")?;
        let read = Expr::Read(Box::new(cells), Box::new(number));
        Ok((read, Ty::Int64, None))
    }

    /// A store given all but its last argument: the cells with one changed.
    pub(crate) fn store(&self, callee: &str, arguments: &[Expr]) -> Option<Expr> {
        let mut defs = self.defs.iter();
        let known = defs.any(|def| def.store && def.name == callee);
        match arguments {
            [cells, slot, value] if known => {
                let boxed = |expr: &Expr| Box::new(expr.clone());
                Some(Expr::Store(boxed(cells), boxed(slot), boxed(value)))
            }
            _ => None,
        }
    }
}

/// Whether a record's fields hold a store.
pub(crate) fn stores(fields: &[(String, Expr)]) -> bool {
    fields
        .iter()
        .any(|(_, value)| matches!(value, Expr::Store(..)))
}

/// Returns a record that holds a store: every field is worked out into a
/// local of its own, then the one cell is written, then the record is built
/// from the locals. Nothing reads the cells after the write.
pub(crate) fn answer(
    cx: &Cx<'_>,
    index: usize,
    fields: &[(String, Expr)],
    depth: usize,
    out: &mut String,
) -> Result<(), Refusal> {
    let pad = INDENT.repeat(depth);
    let record = cx.module.records.get(index);
    let types = record.map(|record| record.fields.as_slice());
    let mut write = None;
    let mut named = Vec::with_capacity(fields.len());
    for ((field, value), (_, ty)) in fields.iter().zip(types.unwrap_or_default()) {
        let local = format!("{}_", spelled(field));
        let shown = if let Expr::Store(cells, slot, value) = value {
            if write.is_some() {
                return Err(refused(cx.def, "it stores two cells in one answer"));
            }
            let (slot, value) = (show(cx, slot)?, show(cx, value)?);
            write = Some(format!("{pad}{local}[{slot}] = {value};\n"));
            show(cx, cells)?
        } else if *ty == Ty::Cells {
            let why =
                "it stores a cell and answers a second row beside it, which may be the same one";
            return Err(refused(cx.def, why));
        } else {
            show(cx, value)?
        };
        let ty = c_type(cx, *ty)?;
        out.extend([format!("{pad}{ty} const {local} = {shown};\n")]);
        named.push(format!(".{} = {local}", spelled(field)));
    }
    out.push_str(&write.unwrap_or_default());
    let ty = c_type(cx, Ty::Record(index))?;
    out.extend([format!("{pad}return ({ty}){{{}}};\n", named.join(", "))]);
    Ok(())
}
