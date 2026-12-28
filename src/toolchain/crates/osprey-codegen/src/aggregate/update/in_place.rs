//! Updating a record in the block it already has [MEM-REUSE-RECORD]
//! (docs/specs/compiler/0018-MemoryManagement.md §[MEM-REUSE]; Perceus TR §2.4).
//!
//! `r { f: v }` at the last use of `r`, where this function owns `r`, hands
//! the reference to the runtime's `osp_reuse`: it gives back `r`'s own block
//! when nothing else owns it, else a copy that holds every field. Either way
//! the block is this update's alone, so only the changed fields are written,
//! and each field value they replace is let go [MEM-REUSE-SAFETY].
use super::{store_record_field, Codegen, FieldAssignment, RecordBlock, Value};
use crate::llty::LType;
use crate::meta::MetaField;

const REUSE_DECL: &str = "declare i8* @osp_reuse(i8*, i64, i64)";
/// The layout kinds whose upper bits mark the words that hold children
/// (`OSP_MEM_MASK`, `OSP_MEM_MASK_DIRECT` in `memory_hooks.h`).
const MASKED_KINDS: [i64; 2] = [1, 5];
/// Whether the slot of field `index` is one the block's drop walk releases:
/// the layout mask's bit for the pointer-sized word at the field's offset.
fn held(cg: &Codegen, block: &RecordBlock, index: usize) -> bool {
    let mut layout = vec![MetaField::Word];
    layout.extend(block.fields.iter().map(|(_, ty)| MetaField::of_lty(*ty)));
    let offset = crate::meta::field_offsets_for(&layout, cg.pointer_bytes).nth(index + 1);
    let word = offset.and_then(|(at, _)| u32::try_from(at / cg.pointer_bytes).ok());
    let mask = u64::from_ne_bytes(block.meta.to_ne_bytes()) >> 8;
    let bit = word.and_then(|word| mask.checked_shr(word));
    MASKED_KINDS.contains(&(block.meta & 0xFF)) && bit.is_some_and(|bits| bits & 1 == 1)
}

/// Whether an update of this record can be written into the old block:
/// references are counted, and every changed field is either a pointer the
/// block releases or a slot it does not.
pub(super) fn fits(
    cg: &Codegen,
    owner: &str,
    block: &RecordBlock,
    fields: &[FieldAssignment],
) -> bool {
    let settled = |(index, (name, ty)): (usize, &(String, LType))| {
        !fields.iter().any(|field| &field.name == name)
            || ty.is_managed_ptr()
            || !held(cg, block, index)
    };
    crate::arc::reuses(cg)
        && super::super::record_has_tag(owner)
        && block.fields.iter().enumerate().all(settled)
}

/// The record `base` with `written` stored over its fields, in a block this
/// update alone owns, when the binding that names `base` gives its reference
/// up here. `None`, with nothing emitted, when it is read again.
pub(super) fn keep(
    cg: &mut Codegen,
    owner: &str,
    base: &Value,
    block: &RecordBlock,
    written: &[Option<String>],
) -> Option<Value> {
    if !crate::arc::consume_into_store(cg, &base.operand) {
        return None;
    }
    let ty = &block.struct_ty;
    let end = cg.emit_reg(format!("getelementptr {ty}, {ty}* null, i64 1"));
    let size = cg.emit_reg(format!("ptrtoint {ty}* {end} to i64"));
    cg.add_extern(REUSE_DECL);
    let kept = cg.emit_reg(format!(
        "call i8* @osp_reuse(i8* {}, i64 {size}, i64 {})",
        base.operand, block.meta
    ));
    let target = cg.emit_reg(format!("bitcast i8* {kept} to {ty}*"));
    let changed: Vec<(usize, LType, &String)> = block
        .fields
        .iter()
        .zip(written)
        .enumerate()
        .filter_map(|(index, ((_, field), new))| Some((index, *field, new.as_ref()?)))
        .collect();
    // Every new value is counted before any old one is let go: a field may be
    // stored over another, or over itself.
    let replaced: Vec<usize> = changed
        .iter()
        .map(|(index, ..)| *index)
        .filter(|index| held(cg, block, *index))
        .collect();
    let old: Vec<String> = replaced
        .into_iter()
        .map(|index| load_held(cg, ty, &target, index))
        .collect();
    for (index, field, value) in changed {
        store_record_field(cg, owner, ty, &target, index, field, value);
    }
    for gone in old {
        crate::arc::release_operand(cg, &gone);
    }
    Some(super::own_struct_handle(cg, ty, &target, owner))
}

/// The child field `index` of `target` holds now.
fn load_held(cg: &mut Codegen, ty: &str, target: &str, index: usize) -> String {
    let at = cg.emit_reg(format!(
        "getelementptr {ty}, {ty}* {target}, i32 0, i32 {}",
        index + 1
    ));
    cg.emit_reg(format!("load i8*, i8** {at}"))
}
