//! Immutable updates preserve the concrete record ABI and source. [TYPE-RECORD-UPDATE]
use super::{
    gen_expr, load_record_field, own_struct_handle, record_block, store_record_field, store_tag,
};
use super::{Codegen, CodegenError, Expr, FieldAssignment, RecordBlock, Result, Value};

#[path = "update/in_place.rs"]
mod in_place;

pub(crate) fn gen_update(
    cg: &mut Codegen,
    record: &str,
    fields: &[FieldAssignment],
) -> Result<Value> {
    // Resolve through normal lookup so module globals and promoted cells agree.
    let base = gen_expr(cg, &Expr::Identifier(record.to_owned()))?;
    let owner = base
        .osp_ty
        .clone()
        .ok_or_else(|| CodegenError::invalid(format!("`{record}` is not a record")))?;
    let block = record_block(cg, &owner, base.inferred_type.as_ref())
        .ok_or_else(|| CodegenError::unknown(&owner))?;
    let base = record_pointer(cg, base);
    copy_record(cg, &owner, &base, &block, fields)
}

/// A record that came back through the uniform word ABI (a list element, a
/// handler's answer) is still its word here: recover the pointer the copy reads.
fn record_pointer(cg: &mut Codegen, base: Value) -> Value {
    if base.ty != crate::llty::LType::I64 {
        return base;
    }
    let pointer = crate::conv::unbox_from_i64(cg, &base.operand, crate::llty::LType::Ptr);
    Value {
        operand: pointer.operand,
        ty: pointer.ty,
        ..base
    }
}

fn copy_record(
    cg: &mut Codegen,
    owner: &str,
    base: &Value,
    block: &RecordBlock,
    fields: &[FieldAssignment],
) -> Result<Value> {
    let ty = &block.struct_ty;
    let source = cg.emit_reg(format!("bitcast i8* {} to {ty}*", base.operand));
    // A base nothing reads again gives the copy the fields it keeps
    // [MEM-OWNERSHIP-STATIC-PATHS].
    crate::arc::same_value(cg, &source, &base.operand);
    // Every tag and field is initialized before the new allocation escapes.
    if crate::tco::accumulator::record::reuse(cg, fields) {
        copy_fields(cg, owner, base, block, &source, &source, fields)?;
        return Ok(base.clone());
    }
    if in_place::fits(cg, owner, block, fields) {
        let written = new_values(cg, owner, base, block, fields)?;
        if let Some(kept) = in_place::keep(cg, owner, base, block, &written) {
            return Ok(kept);
        }
        let target = fresh_block(cg, block);
        store_fields(cg, owner, block, &source, &target, &written);
        return Ok(own_struct_handle(cg, ty, &target, owner));
    }
    let target = fresh_block(cg, block);
    copy_fields(cg, owner, base, block, &source, &target, fields)?;
    Ok(own_struct_handle(cg, ty, &target, owner))
}

/// A new block of the record's layout, its tag written.
fn fresh_block(cg: &mut Codegen, block: &RecordBlock) -> String {
    let target = cg.malloc_struct_noinit(&block.struct_ty, block.meta);
    if let Some(tag) = block.tag {
        store_tag(cg, &block.struct_ty, &target, tag);
    }
    target
}

/// The value an update gives one field, lowered and erased to the slot.
fn new_value(
    cg: &mut Codegen,
    owner: &str,
    base: &Value,
    field: &FieldAssignment,
) -> Result<String> {
    let inferred = super::field_type(cg, base, owner, &field.name);
    let value =
        super::settled_field_value(cg, &field.value, owner, &field.name, inferred.as_ref())?;
    Ok(crate::cast::erase_result(cg, value).operand)
}

/// Every new field value of an update, by field index, lowered before any
/// block is written: the values may still read the base.
fn new_values(
    cg: &mut Codegen,
    owner: &str,
    base: &Value,
    block: &RecordBlock,
    overrides: &[FieldAssignment],
) -> Result<Vec<Option<String>>> {
    let mut written = Vec::with_capacity(block.fields.len());
    for (name, _) in &block.fields {
        let value = match overrides.iter().find(|field| &field.name == name) {
            Some(field) => Some(new_value(cg, owner, base, field)?),
            None => None,
        };
        written.push(value);
    }
    Ok(written)
}

/// Fill `target` from the lowered new values, and from `source` for the rest.
fn store_fields(
    cg: &mut Codegen,
    owner: &str,
    block: &RecordBlock,
    source: &str,
    target: &str,
    written: &[Option<String>],
) {
    for (index, ((_, ty), new)) in block.fields.iter().zip(written).enumerate() {
        let value = match new {
            Some(value) => value.clone(),
            None => load_record_field(cg, owner, &block.struct_ty, source, index, *ty),
        };
        store_record_field(cg, owner, &block.struct_ty, target, index, *ty, &value);
    }
}

fn copy_fields(
    cg: &mut Codegen,
    owner: &str,
    base: &Value,
    block: &RecordBlock,
    source: &str,
    target: &str,
    overrides: &[FieldAssignment],
) -> Result<()> {
    for (index, (name, ty)) in block.fields.iter().enumerate() {
        let value = match overrides.iter().find(|field| &field.name == name) {
            Some(field) => new_value(cg, owner, base, field)?,
            None if source == target => continue,
            None => load_record_field(cg, owner, &block.struct_ty, source, index, *ty),
        };
        store_record_field(cg, owner, &block.struct_ty, target, index, *ty, &value);
    }
    Ok(())
}
