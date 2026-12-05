//! Deep-boxing a record into its erased row: one child box per field, built
//! by one emitted function per record layout ([TYPE-ANY]).
use super::{box_any, owned_call, row_block_ty};
use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};

/// Call (emitting on first use) the deep-box function for `owner`'s layout:
/// `i8* @osp.any.boxrow.<owner>(i8* src)` returns a fresh row block whose
/// slots hold one child box per field. A function rather than inline code so
/// a recursive record type terminates at emission time.
pub(super) fn call_row_boxer(cg: &mut Codegen, owner: &str, v: &Value) -> Result<Value> {
    let name = ensure_row_boxer(cg, owner, &typed(cg, v))?;
    Ok(owned_call(cg, LType::Ptr, &name, &v.operand))
}

/// `v` carrying the type its construction worked out, when the checker
/// published none for it: the boxer reads each field at that type.
fn typed(cg: &Codegen, v: &Value) -> Value {
    let mut typed = v.clone();
    let built = v.exact().cloned().map(|ty| cg.prog.canonical_type(ty));
    typed.inferred_type = typed.inferred_type.or(built);
    typed
}

fn ensure_row_boxer(cg: &mut Codegen, owner: &str, value: &Value) -> Result<String> {
    if value.inferred_type.is_none() && shares_pointer_layout(cg, owner) {
        let record = owner.split('#').next().unwrap_or(owner);
        return Err(CodegenError::invalid(format!(
            "cannot convert this `{record}` to `any`: its type arguments are not known here; bind it to a name with its type first"
        )));
    }
    let key = format!("{owner}:{:?}", value.inferred_type);
    if let Some(name) = cg.anys.boxers.get(&key) {
        return Ok(name.clone());
    }
    let slug: String = owner
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let name = format!("osp.any.boxrow.{slug}.{}", cg.anys.boxers.len());
    let _ = cg.anys.boxers.insert(key, name.clone());
    emit_row_boxer(cg, owner, value, &name)?;
    Ok(name)
}

fn emit_row_boxer(cg: &mut Codegen, owner: &str, value: &Value, name: &str) -> Result<()> {
    let (src_ty, fields) = cg
        .record_layout(owner)
        .ok_or_else(|| CodegenError::unknown(owner))?;
    let saved = cg.enter_nested_fn();
    let payload = boxed_row_payload(cg, owner, value, &src_ty, &fields)?;
    crate::arc::own(cg, &payload);
    crate::arc::epilogue(cg, Some(&payload));
    cg.emit(format!("ret i8* {}", payload.operand));
    cg.exit_nested_fn(saved, "i8*", name, &[(LType::Ptr, "src".into())]);
    Ok(())
}

fn boxed_row_payload(
    cg: &mut Codegen,
    owner: &str,
    value: &Value,
    src_ty: &str,
    fields: &[(String, LType)],
) -> Result<Value> {
    let row_ty = row_block_ty(fields.len());
    let meta = cg.struct_meta(&field_metas(fields.len()));
    let block = cg.malloc_struct_noinit(&row_ty, meta);
    let src = cg.emit_reg(format!("bitcast i8* %src to {src_ty}*"));
    for (i, (fname, fty)) in fields.iter().enumerate() {
        let inferred = crate::aggregate::field_type(cg, value, owner, fname);
        let child = boxed_field(cg, src_ty, &src, owner, (i, fname, *fty), inferred.as_ref())?;
        crate::aggregate::store_field(cg, &row_ty, &block, i, LType::Any, &child.operand);
    }
    let handle = cg.emit_reg(format!("bitcast {row_ty}* {block} to i8*"));
    Ok(Value::new(handle, LType::Ptr))
}

/// Load field `i` of a `{ i64 tag, fields… }` block and box it — the shared
/// step of deep-boxing a row and rendering a union variant's payload.
pub(super) fn boxed_field(
    cg: &mut Codegen,
    struct_ty: &str,
    src: &str,
    owner: &str,
    (i, fname, fty): (usize, &str, LType),
    inferred: Option<&osprey_types::Type>,
) -> Result<Value> {
    let loaded = crate::aggregate::load_record_field(cg, owner, struct_ty, src, i, fty);
    let value =
        crate::aggregate::restore_field(cg, Value::new(loaded, fty), owner, fname, inferred);
    box_any(cg, value)
}

/// The meta fields of a deep-boxed row block: every slot is a managed child
/// box.
fn field_metas(fields: usize) -> Vec<crate::meta::MetaField> {
    vec![crate::meta::MetaField::PtrManaged; fields]
}

/// Whether `owner` is a generic record instantiation with a pointer slot.
/// Instantiations that differ only in what such a slot points at share one
/// layout name, so only the value's own type tells them apart.
fn shares_pointer_layout(cg: &Codegen, owner: &str) -> bool {
    let generic = owner
        .split_once('#')
        .is_some_and(|(name, _)| !cg.ctor_type_params(name).is_empty());
    let pointer = |ty: &LType| matches!(ty, LType::Str | LType::Ptr | LType::Any);
    let slots = cg.record_layout(owner);
    generic && slots.is_some_and(|(_, fields)| fields.iter().any(|(_, ty)| pointer(ty)))
}
