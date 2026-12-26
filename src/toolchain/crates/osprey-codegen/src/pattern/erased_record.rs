//! A record-typed arm over an erased box ([TYPE-ANY-REIFIED]).
//!
//! An erased record is a row of erased fields, so its tag names the field
//! names alone. The arm tests that row, then each field against its declared
//! type, and builds the record from the fields it proved. A program with no
//! such arm never runs any of this ([TYPE-ANY-ZERO-COST]).
use super::erased::{cast, guard_desc};
use crate::anybox::{open_box, row_block_ty, DescKey};
use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};
use osprey_ast::{Expr, FieldAssignment};
use osprey_types::Type;
use std::collections::BTreeMap;

/// The record `ty` names, when it is a declared one: its constructor and
/// each field's type.
pub(super) fn record_parts(cg: &Codegen, ty: &Type) -> Option<(String, BTreeMap<String, Type>)> {
    let (name, fields) = match ty {
        Type::Record { name, fields } if !name.is_empty() => (name, fields.clone()),
        Type::Con { name, .. } => (name, cg.prog.record_fields(ty)?),
        _ => return None,
    };
    let layout = cg.prog.ctors.get(name)?;
    layout.owner_is_record.then(|| (name.clone(), fields))
}

/// The record a box holds, jumping to `failed` unless its row and every
/// field's type are the record's.
pub(super) fn cast_record(
    cg: &mut Codegen,
    boxed: &Value,
    (name, fields): (&str, &BTreeMap<String, Type>),
    failed: &str,
) -> Result<Value> {
    let order = field_order(cg, name)?;
    let (desc_ptr, payload) = open_box(cg, boxed);
    guard_desc(cg, &desc_ptr, &DescKey::Row(order.clone()), failed)?;
    let row_ty = row_block_ty(order.len());
    let block = cg.emit_reg(format!("inttoptr i64 {payload} to {row_ty}*"));
    let mut written = Vec::with_capacity(order.len());
    for (slot, field) in order.iter().enumerate() {
        let ty = fields
            .get(field)
            .ok_or_else(|| CodegenError::unknown(field))?;
        let child = crate::aggregate::load_field(cg, &row_ty, &block, slot, LType::Any);
        let proved = cast(
            cg,
            &Value::new(child, LType::Any),
            &cg.prog.canonical_type(ty.clone()),
            failed,
        )?;
        written.push(hold(cg, field, proved));
    }
    crate::aggregate::gen_constructor(cg, name, &[], &written)
}

/// The record's field names in layout order, which is the order its row
/// descriptor spells them in.
fn field_order(cg: &Codegen, name: &str) -> Result<Vec<String>> {
    let layout = cg.prog.ctors.get(name);
    let layout = layout.ok_or_else(|| CodegenError::unknown(name))?;
    Ok(layout
        .fields
        .iter()
        .map(|(field, _)| field.clone())
        .collect())
}

/// Bind a proved field under a name no source can spell, and write it into
/// the record through that name: construction then treats it as it treats
/// any field read from a binding.
fn hold(cg: &mut Codegen, field: &str, proved: Value) -> FieldAssignment {
    let local = format!("{field}#{}", cg.fresh_label());
    cg.bind(local.clone(), proved);
    FieldAssignment {
        name: field.to_string(),
        value: Expr::Identifier(local),
    }
}
