//! Named aggregate construction with complete semantic field values.
use crate::arc::Held;
use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};
use crate::meta::MetaField;
use osprey_ast::{FieldAssignment, TypeExpr};
use osprey_types::Type;

pub(crate) fn gen_constructor(
    cg: &mut Codegen,
    name: &str,
    type_args: &[TypeExpr],
    fields: &[FieldAssignment],
) -> Result<Value> {
    if !cg.is_ctor(name) {
        return Err(CodegenError::unknown(name));
    }
    if (name == "Success" || name == "Error") && !fields.is_empty() {
        return super::gen_result_ctor(cg, name, fields);
    }
    if name == super::HTTP_RESPONSE {
        return super::gen_http_response(cg, fields);
    }
    named_constructor(cg, name, type_args, fields)
}

fn named_constructor(
    cg: &mut Codegen,
    name: &str,
    type_args: &[TypeExpr],
    fields: &[FieldAssignment],
) -> Result<Value> {
    let view = cg
        .ctor_layout(name)
        .ok_or_else(|| CodegenError::unknown(name))?;
    if view.owner_is_record && !cg.ctor_type_params(name).is_empty() {
        return super::gen_generic_record(cg, name, type_args, fields);
    }
    tagged_constructor(cg, name, type_args, fields, view)
}

fn tagged_constructor(
    cg: &mut Codegen,
    name: &str,
    type_args: &[TypeExpr],
    fields: &[FieldAssignment],
    view: crate::builder::CtorView,
) -> Result<Value> {
    let mut settled = Vec::with_capacity(view.fields.len());
    for (field, _) in &view.fields {
        let value = constructor_field(cg, name, field, fields)?;
        settled.push((field.clone(), value));
    }
    let settled = erase_parameters(cg, name, type_args, settled)?;
    let types = written_types(&settled);
    let slots = view.fields.iter().map(|(_, ty)| *ty);
    let values = settled
        .into_iter()
        .zip(slots)
        .map(|((_, value), ty)| storage_value(cg, value, ty))
        .collect::<Result<Vec<_>>>()?;
    let places = view
        .fields
        .iter()
        .map(|(field, _)| {
            fields
                .iter()
                .any(|f| f.name == *field && is_place(&f.value))
        })
        .collect::<Vec<_>>();
    let made = materialize(cg, name, view, &values, &places)?;
    Ok(typed_by_fields(cg, name, &types, made))
}

/// Box every value whose field is declared as a type parameter that this
/// construction makes `any`, and what a function in a field returns there:
/// each such field is read back as an `any` ([TYPE-ANY]).
pub(super) fn erase_parameters(
    cg: &mut Codegen,
    name: &str,
    type_args: &[TypeExpr],
    values: Vec<(String, Value)>,
) -> Result<Vec<(String, Value)>> {
    let types = written_types(&values);
    let erased = crate::structural_equals::erased_fields(cg, name, type_args, &types);
    let boxed = |(field, value): (String, Value)| {
        let value = match erased.get(&field) {
            Some(Type::Fun { .. }) => {
                super::fields::coerce_field(cg, value, name, &field, erased.get(&field))?
            }
            Some(_) => crate::cast::coerce_to(cg, value, LType::Any)?,
            None => value,
        };
        Ok((field, value))
    };
    values.into_iter().map(boxed).collect()
}

/// The type each field's value is known to have, complete or half-known.
fn written_types(values: &[(String, Value)]) -> Vec<(String, Option<Type>)> {
    let known = |value: &Value| {
        value
            .semantic_type()
            .or_else(|| value.half_known().cloned())
    };
    values
        .iter()
        .map(|(field, value)| (field.clone(), known(value)))
        .collect()
}

/// A generic value built in place is typed by the values written into it,
/// so converting it to `any` reifies its exact type ([TYPE-ANY-REIFIED]).
pub(super) fn typed_by_fields(
    cg: &Codegen,
    name: &str,
    types: &[(String, Option<Type>)],
    mut made: Value,
) -> Value {
    if cg.ctor_type_params(name).is_empty() {
        return made;
    }
    let written = |field: &str| {
        let slot = types.iter().find(|(name, _)| name == field);
        slot.and_then(|(_, ty)| ty.clone())
    };
    let complete = |field: &str| written(field).filter(|ty| !osprey_types::has_type_var(ty));
    let built = |written: &dyn Fn(&str) -> Option<Type>| {
        crate::structural_equals::built_type(cg, name, written)
    };
    // The fields of known type decide the type; only when they leave a
    // parameter open do the half-known ones say what is missing.
    let open = || crate::structural_equals::open_type(cg, name);
    let half_known = || built(&written).or_else(open);
    made.reified = built(&complete).or_else(half_known);
    made
}

/// Whether `value` is written as a binding or a field of one: something whose
/// owner has a name, and so can outlive a value that only holds it.
fn is_place(value: &osprey_ast::Expr) -> bool {
    match value {
        osprey_ast::Expr::Identifier(_) => true,
        osprey_ast::Expr::FieldAccess { target, .. } => is_place(target),
        _ => false,
    }
}

pub(super) fn materialize(
    cg: &mut Codegen,
    name: &str,
    view: crate::builder::CtorView,
    values: &[(Value, MetaField)],
    places: &[bool],
) -> Result<Value> {
    if !view.owner_is_record && view.fields.is_empty() {
        return Ok(Value::handle(
            cg.nullary_singleton(name, view.tag),
            view.owner,
        ));
    }
    let held = hold_fields(cg, values, places);
    materialize_held(cg, name, view, values, &held)
}

fn materialize_held(
    cg: &mut Codegen,
    name: &str,
    view: crate::builder::CtorView,
    values: &[(Value, MetaField)],
    held: &[Held],
) -> Result<Value> {
    let struct_ty = cg
        .ctor_struct_ty(name)
        .ok_or_else(|| CodegenError::unknown(name))?;
    let obj = cg.malloc_struct_noinit(&struct_ty, constructor_meta(cg, view.meta, values, held));
    store_tagged_fields(cg, &struct_ty, &obj, &view, values, held);
    let made = super::own_struct_handle(cg, &struct_ty, &obj, view.owner);
    if held.iter().any(|held| held.lends()) {
        crate::arc::mark_lent(cg, &made);
    }
    Ok(made)
}

/// Build a named record directly from already-lowered `(Value, MetaField)`
/// pairs (used to re-box C struct-by-value FFI returns [FFI-STRUCT-VALUE]).
pub(crate) fn materialize_values(
    cg: &mut Codegen,
    name: &str,
    values: &[(Value, MetaField)],
) -> Result<Value> {
    let view = cg
        .ctor_layout(name)
        .ok_or_else(|| CodegenError::unknown(name))?;
    let mut record = materialize(cg, name, view, values, &[])?;
    record.inferred_type = Some(Type::con(name, vec![]));
    Ok(record)
}

/// The built-in record a failed list read holds, from its two words.
/// Implements [BUILTIN-LIST-GET].
pub(crate) fn index_out_of_bounds(cg: &mut Codegen, index: &str, length: &str) -> Result<Value> {
    let name = osprey_types::names::INDEX_OUT_OF_BOUNDS;
    let view = cg
        .ctor_layout(name)
        .ok_or_else(|| CodegenError::unknown(name))?;
    let words = [index, length].map(|word| (Value::new(word, LType::I64), MetaField::Word));
    let mut record = materialize(cg, name, view, &words, &[])?;
    record.inferred_type = Some(Type::con(name, vec![]));
    Ok(record)
}

/// The immortal singleton handle for an `ArithKind` nullary variant
/// (`Overflow`, `DivideByZero`, `RemainderByZero`). Implements [ARITH-EFFECT-OPS].
pub(crate) fn arith_kind_singleton(cg: &mut Codegen, kind: &str) -> Result<String> {
    let view = cg
        .ctor_layout(kind)
        .ok_or_else(|| CodegenError::unknown(kind))?;
    Ok(cg.nullary_singleton(kind, view.tag))
}

/// Build `ArithFault { kind }` from a resolved `ArithKind` handle operand.
pub(crate) fn arith_fault_with_kind(cg: &mut Codegen, kind_operand: String) -> Result<Value> {
    let kind_val = Value::handle(kind_operand, osprey_types::names::ARITH_KIND.to_owned());
    let name = osprey_types::names::ARITH_FAULT;
    let view = cg
        .ctor_layout(name)
        .ok_or_else(|| CodegenError::unknown(name))?;
    let fields = [(kind_val, MetaField::PtrDirect)];
    let mut record = materialize(cg, name, view, &fields, &[false])?;
    record.inferred_type = Some(Type::con(name, vec![]));
    Ok(record)
}

/// The built-in record an arithmetic fault holds: `ArithFault { kind }` for
/// one of `ArithKind`'s nullary variants (`Overflow`, `DivideByZero`,
/// `RemainderByZero`). Implements [ARITH-EFFECT-OPS].
pub(crate) fn arith_fault(cg: &mut Codegen, kind: &str) -> Result<Value> {
    let singleton = arith_kind_singleton(cg, kind)?;
    arith_fault_with_kind(cg, singleton)
}

/// Build `GpuBackendFault { operation, message }` for [GPU-KERNEL-FAILURE].
/// `operation` is static rodata; `message` is either static rodata or an owned
/// runtime string (moved under ownership, retained under ARC).
pub(crate) fn gpu_backend_fault(
    cg: &mut Codegen,
    operation: &str,
    message: &Value,
) -> Result<Value> {
    let name = osprey_types::names::GPU_BACKEND_FAULT;
    let view = cg
        .ctor_layout(name)
        .ok_or_else(|| CodegenError::unknown(name))?;
    let op_val = cg.string_constant(operation);
    let mut values = Vec::with_capacity(view.fields.len());
    for (field, _) in &view.fields {
        let pair = match field.as_str() {
            "operation" => (op_val.clone(), MetaField::PtrManaged),
            "message" => (message.clone(), MetaField::PtrManaged),
            other => {
                return Err(CodegenError::invalid(format!(
                    "unexpected field `{other}` on `{name}`"
                )))
            }
        };
        values.push(pair);
    }
    let mut record = materialize(cg, name, view, &values, &[false, false])?;
    record.inferred_type = Some(Type::con(name, vec![]));
    Ok(record)
}

/// Build `Option<string>` from a nullable C string: `None` when `raw == null`,
/// else `Some { value: raw }`. Implements [BUILTIN-INPUT].
pub(crate) fn option_from_nullable_str(cg: &mut Codegen, raw: &str) -> Result<Value> {
    let some_view = cg
        .ctor_layout(osprey_types::names::SOME)
        .ok_or_else(|| CodegenError::unknown(osprey_types::names::SOME))?;
    let none_view = cg
        .ctor_layout(osprey_types::names::NONE)
        .ok_or_else(|| CodegenError::unknown(osprey_types::names::NONE))?;
    let is_null = cg.emit_reg(format!("icmp eq i8* {raw}, null"));
    let mark = crate::arc::frame_mark(cg);
    let (none_bb, some_bb, end) = cg.diamond(&is_null);
    cg.start_block(&none_bb);
    let none_val = cg.nullary_singleton(osprey_types::names::NONE, none_view.tag);
    let from_none = cg.snapshot_to(&end);
    let owner = some_view.owner.clone();
    cg.start_block(&some_bb);
    let (some_operand, carried) = build_some_str(cg, some_view, raw, mark)?;
    let from_some = cg.snapshot_to(&end);
    cg.start_block(&end);
    let joined = cg.emit_reg(format!(
        "phi i8* [ {none_val}, %{from_none} ], [ {some_operand}, %{from_some} ]"
    ));
    Ok(finish_option_str(cg, joined, owner, carried))
}

fn build_some_str(
    cg: &mut Codegen,
    view: crate::builder::CtorView,
    raw: &str,
    mark: usize,
) -> Result<(String, bool)> {
    let field_ty = view.fields.first().map_or(LType::I64, |(_, ty)| *ty);
    crate::arc::open_conditional(cg, mark);
    let stored = storage_value(cg, Value::new(raw, LType::Str), field_ty)?;
    let made = materialize_held(
        cg,
        osprey_types::names::SOME,
        view,
        &[stored],
        &[Held::Moved],
    )?;
    let carried = crate::arc::consume_into_store(cg, &made.operand);
    crate::arc::close_conditional(cg);
    Ok((made.operand, carried))
}

fn finish_option_str(cg: &mut Codegen, joined: String, owner: String, carried: bool) -> Value {
    let mut out = Value::handle(joined, owner);
    let ty = Type::option(Type::string());
    out.inferred_type = Some(ty.clone());
    out.reified = Some(ty);
    if carried {
        crate::arc::own(cg, &out);
    }
    out
}

fn store_tagged_fields(
    cg: &mut Codegen,
    struct_ty: &str,
    obj: &str,
    view: &crate::builder::CtorView,
    values: &[(Value, MetaField)],
    held: &[Held],
) {
    super::store_tag(cg, struct_ty, obj, view.tag);
    let fields = view.fields.iter().zip(values).zip(held).enumerate();
    for (i, (((_, ty), (value, field_meta)), held)) in fields {
        if *held != Held::Stored || *field_meta == MetaField::PtrOpaque {
            super::store_held_field(cg, struct_ty, obj, i + 1, *ty, &value.operand);
            continue;
        }
        // A later initializer can abandon construction through a control effect.
        // Move or retain boxed children only after every initializer has completed.
        if *field_meta == MetaField::ManagedWord {
            let pointer = crate::conv::unbox_from_i64(cg, &value.operand, LType::Ptr);
            crate::arc::store_owned(cg, pointer.ty.as_str(), &pointer.operand);
        }
        super::store_field(cg, struct_ty, obj, i + 1, *ty, &value.operand);
    }
}

/// How the new value holds each field. Under ownership a managed field written
/// as a place is moved in or lent [MEM-OWNERSHIP-STATIC-BORROWS]; every other
/// field is stored as before.
fn hold_fields(cg: &mut Codegen, values: &[(Value, MetaField)], places: &[bool]) -> Vec<Held> {
    values
        .iter()
        .zip(places.iter().chain(std::iter::repeat(&false)))
        .map(|((value, meta), place)| match meta {
            MetaField::ManagedWord if !place => {
                let pointer = crate::conv::unbox_from_i64(cg, &value.operand, LType::Ptr);
                crate::arc::hold_temporary(cg, &pointer)
            }
            MetaField::PtrManaged | MetaField::PtrDirect if !place => {
                crate::arc::hold_temporary(cg, value)
            }
            _ if !place => Held::Stored,
            MetaField::ManagedWord => {
                let pointer = crate::conv::unbox_from_i64(cg, &value.operand, LType::Ptr);
                crate::arc::hold_field(cg, &pointer)
            }
            MetaField::PtrManaged | MetaField::PtrDirect => crate::arc::hold_field(cg, value),
            _ => Held::Stored,
        })
        .collect()
}

/// A field's storage word with its layout mark, and the type of the value
/// written into it.
fn constructor_field(
    cg: &mut Codegen,
    owner: &str,
    field: &str,
    fields: &[FieldAssignment],
) -> Result<Value> {
    let assignment = fields
        .iter()
        .find(|f| f.name == field)
        .ok_or_else(|| CodegenError::invalid(format!("missing field `{field}` for `{owner}`")))?;
    super::settled_field_value(cg, &assignment.value, owner, field, None)
}

pub(super) fn storage_value(
    cg: &mut Codegen,
    stored: Value,
    ty: LType,
) -> Result<(Value, MetaField)> {
    let meta = if ty == LType::I64 && stored.ty.is_managed_ptr() {
        MetaField::ManagedWord
    } else {
        MetaField::of_lty(ty)
    };
    if ty == LType::I64 {
        Ok((crate::conv::box_to_i64(cg, stored), meta))
    } else {
        Ok((crate::cast::coerce_to(cg, stored, ty)?, meta))
    }
}

/// The layout of a new value: the declared one, unless a field holds a boxed
/// pointer or lends. A lent field is laid out as a word the drop walk skips.
fn constructor_meta(
    cg: &Codegen,
    declared: i64,
    values: &[(Value, MetaField)],
    held: &[Held],
) -> i64 {
    let boxed = values
        .iter()
        .any(|(_, meta)| *meta == MetaField::ManagedWord);
    if !boxed && !held.contains(&Held::Lent) {
        return declared;
    }
    let stored = values
        .iter()
        .zip(held)
        .map(|((_, meta), held)| match (held, meta) {
            (Held::Lent, MetaField::ManagedWord) => MetaField::Word,
            (Held::Lent, _) => MetaField::PtrOpaque,
            _ => *meta,
        });
    let fields = std::iter::once(MetaField::Word)
        .chain(stored)
        .collect::<Vec<_>>();
    cg.struct_meta(&fields)
}
