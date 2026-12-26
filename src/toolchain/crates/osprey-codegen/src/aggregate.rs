//! Records & union variants. Each constructed value is a heap block laid out as
//! `{ i64 tag, fields… }` (the leading tag is the variant index within its
//! union, `0` for a record), handed around as an `i8*` handle that carries its
//! Osprey owner type so field access and `match` can recover the layout.
//! Construction, record update, field access and anonymous object literals all
//! share this one block shape.

mod debug;
mod fields;
mod update;
pub(crate) use update::gen_update;
mod http;
pub(crate) use debug::{record_fields as debug_record_fields, DebugRecord};
pub(crate) use fields::{
    field_type, gen_field_access, partly_known_field, restore_field, restored_operand,
    variant_field_type_on,
};
use http::gen_http_response;
pub(crate) use http::{HTTP_RESPONSE, HTTP_RESPONSE_STRUCT};

use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use crate::expr::gen_expr;
use crate::llty::{LType, Value};
use osprey_ast::{Expr, FieldAssignment};

mod construct;
pub(crate) use construct::{
    arith_fault, arith_fault_with_kind, arith_kind_singleton, gen_constructor, gpu_backend_fault,
    index_out_of_bounds, materialize_values, option_from_nullable_str,
};
pub(crate) mod erasure;

/// A field's value as a record stores it: a list literal takes the runtime
/// layout first, because the field's declared `List<T>` promises an
/// `OspreyList` to every later read; then the value is coerced to the field
/// and its `Result` wrapper erased. Construction and update share this so a
/// literal stored by either reads back the same way (#293) [TYPE-RECORD-UPDATE].
fn settled_field_value(
    cg: &mut Codegen,
    expr: &Expr,
    owner: &str,
    field: &str,
    inferred: Option<&osprey_types::Type>,
) -> Result<Value> {
    let value = gen_expr(cg, expr)?;
    let value = crate::listlit::escaping(cg, value);
    let value = fields::coerce_field(cg, value, owner, field, inferred)?;
    Ok(crate::cast::erase_result(cg, value))
}

/// `{ field: value, … }` — an anonymous object literal: the same `{ i64 tag,
/// fields… }` heap block as a named record, with a synthetic layout registered so
/// field access can recover the slots.
pub(crate) fn gen_object(cg: &mut Codegen, fields: &[FieldAssignment]) -> Result<Value> {
    let mut vals = object_field_values(cg, fields, &field_names(fields))?;
    vals.sort_by(|(left, _), (right, _)| left.cmp(right));
    let owner = cg.register_obj_layout(layout_of(&vals));
    let mut made = build_tagged_object(cg, owner, &vals);
    made.reified = row_type(&vals);
    Ok(made)
}

/// The type of an object literal, from its values. A slot of `{ a: any }`
/// converts a literal `{ a: 1 }` by it; with no type the plain field was read
/// as a box ([TYPE-ANY-INSIDE]).
fn row_type(vals: &[(String, Value)]) -> Option<osprey_types::Type> {
    let typed = |(field, value): &(String, Value)| Some((field.clone(), value.built_type()?));
    let fields = vals.iter().map(typed).collect::<Option<_>>()?;
    let name = String::new();
    Some(osprey_types::Type::Record { name, fields })
}

/// A generic record instantiation. Its layout name is derived from the concrete
/// field types rather than minted per construction site: two `Envelope<int,
/// string>` values built in different places — a list element and the fallback
/// beside it — must share one owner, or the phi that joins them keeps neither,
/// `find_field_owner` falls back to the DECLARED layout whose `U` slot is a
/// machine word, and `r.metadata` reads a string pointer as an integer.
/// Implements [TYPE-GENERICS-DECL].
fn gen_generic_record(
    cg: &mut Codegen,
    name: &str,
    type_args: &[osprey_ast::TypeExpr],
    fields: &[FieldAssignment],
) -> Result<Value> {
    let declared = cg
        .ctor_layout(name)
        .ok_or_else(|| CodegenError::unknown(name))?;
    let order: Vec<String> = declared.fields.iter().map(|(f, _)| f.clone()).collect();
    let vals = object_field_values(cg, fields, &order)?
        .into_iter()
        .map(|(field, value)| {
            let value = fields::coerce_field(cg, value, name, &field, None)?;
            Ok((field, value))
        })
        .collect::<Result<Vec<_>>>()?;
    let vals = construct::erase_parameters(cg, name, type_args, vals)?;
    let shape: Vec<String> = vals
        .iter()
        .map(|(_, v)| {
            crate::llty::record_slot_key(
                v,
                crate::types::record_owner(&cg.prog, held_name(v).as_deref()),
            )
        })
        .collect();
    let owner = cg.register_layout(format!("{name}#{}", shape.join(",")), layout_of(&vals));
    let types: Vec<_> = vals
        .iter()
        .map(|(f, v)| (f.clone(), v.semantic_type()))
        .collect();
    let built = build_tagged_object(cg, owner, &vals);
    Ok(construct::typed_by_fields(cg, name, &types, built))
}

/// The nominal type a field value carries: its owner tag, else the name of its
/// inferred type, so a value read through a variable keys like a fresh literal.
fn held_name(value: &Value) -> Option<String> {
    value
        .osp_ty
        .clone()
        .or_else(|| match value.inferred_type.as_ref()? {
            osprey_types::Type::Record { name, .. } | osprey_types::Type::Con { name, .. } => {
                Some(name.clone())
            }
            _ => None,
        })
}

/// The declared field order of a literal, when there is no declaration to
/// impose one.
fn field_names(fields: &[FieldAssignment]) -> Vec<String> {
    fields.iter().map(|fa| fa.name.clone()).collect()
}

/// Lower each field's value in `order`, so two constructions of one record
/// agree on their slots however the source spelled them.
fn object_field_values(
    cg: &mut Codegen,
    fields: &[FieldAssignment],
    order: &[String],
) -> Result<Vec<(String, Value)>> {
    let mut vals = Vec::with_capacity(order.len());
    for fname in order {
        let fa = fields
            .iter()
            .find(|f| &f.name == fname)
            .ok_or_else(|| CodegenError::invalid(format!("missing field `{fname}`")))?;
        let v = gen_expr(cg, &fa.value)?;
        let v = crate::listlit::escaping(cg, v);
        vals.push((fname.clone(), v));
    }
    Ok(vals)
}

/// The registered layout of lowered field values: each slot's LLVM type plus
/// the owner tag the value carried, so field access restores it.
fn layout_of(vals: &[(String, Value)]) -> Vec<crate::builder::ObjField> {
    vals.iter()
        .map(|(n, v)| {
            (
                n.clone(),
                Value {
                    operand: String::new(),
                    ..v.clone()
                },
            )
        })
        .collect()
}

/// Build a `{ i64 tag, fields… }` heap block under an already-registered owner.
fn build_tagged_object(cg: &mut Codegen, owner: String, vals: &[(String, Value)]) -> Value {
    let mut parts = vec!["i64".to_string()];
    parts.extend(vals.iter().map(|(_, v)| v.ty.as_str().to_string()));
    let struct_ty = format!("{{ {} }}", parts.join(", "));
    let meta = tagged_fields_meta(cg, &layout_of(vals));
    // noinit: the tag and every field are stored below before the block
    // escapes, so ARC skips its drop-safety pre-zero.
    let obj = cg.malloc_struct_noinit(&struct_ty, meta);
    store_tag(cg, &struct_ty, obj.as_str(), 0);
    for (i, (_, v)) in vals.iter().enumerate() {
        let stored = crate::cast::erase_result(cg, v.clone());
        store_field(
            cg,
            &struct_ty,
            obj.as_str(),
            i + 1,
            stored.ty,
            &stored.operand,
        );
    }
    own_struct_handle(cg, &struct_ty, &obj, owner)
}

/// The layout word for an ANONYMOUS-object block `{ i64 tag, fields… }`
/// ([`crate::meta`]), from runtime value `LTypes` (named constructors carry the
/// stronger Osprey-typed `CtorView::meta` instead): the leading discriminant
/// is a scalar word; each field marks itself by its LLVM type. Generic-variant
/// boxed pointer slots get their managed-word metadata in `construct`.
fn tagged_fields_meta(cg: &Codegen, fields: &[crate::builder::ObjField]) -> i64 {
    let mut mf = Vec::with_capacity(fields.len() + 1);
    mf.push(crate::meta::MetaField::Word);
    mf.extend(
        fields
            .iter()
            .map(|(_, value)| crate::meta::MetaField::of_lty(value.ty)),
    );
    cg.struct_meta(&mf)
}

/// Bitcast a freshly-built struct block to the `i8*` handle callers receive,
/// tag it with its Osprey `owner` type, and register it with ARC — the shared
/// tail every record/object constructor ends on.
fn own_struct_handle(
    cg: &mut Codegen,
    struct_ty: &str,
    obj: &str,
    owner: impl Into<String>,
) -> Value {
    let handle = cg.emit_reg(format!("bitcast {struct_ty}* {obj} to i8*"));
    let v = Value::handle(handle, owner);
    crate::arc::own(cg, &v);
    v
}

/// Build a `Success`/`Error` value in the Result ABI. `Success { value }`
/// stores its field as the payload (slot 0, disc `0`); `Error { message: error }`
/// stores its field — of any type — as the error payload
/// ([`crate::result::make_error`]), so the matching arm and `toString` read
/// exactly what was written. Implements [ERR-PAYLOAD].
fn gen_result_ctor(cg: &mut Codegen, name: &str, fields: &[FieldAssignment]) -> Result<Value> {
    let fa = fields
        .first()
        .ok_or_else(|| CodegenError::invalid(format!("`{name}` needs one field")))?;
    // The payload escapes into the Result's heap block like any constructor
    // field, so a list literal takes the runtime layout before it is stored.
    let v = gen_expr(cg, &fa.value)?;
    let v = crate::listlit::escaping(cg, v);
    let failed = name == "Error";
    let half_known = result_type(&v, failed);
    // What a match takes out of a `None` or an `Error` as the other case has no type:
    // a success around it says no more of its type than a failure does.
    let untyped = failed || v.untyped_word;
    let mut made = if failed {
        crate::result::make_error(cg, v)?
    } else {
        let inner = v.ty;
        crate::result::make_ok(cg, v, inner)?
    };
    if untyped {
        made = made.with_result_inner_placeholder();
    }
    made.reified = half_known;
    Ok(made)
}

/// The half-known type of a `Result` built in place: the side that was not
/// written is open until something names it. A value that holds the `Result`
/// says by it what the block is ([TYPE-ANY-REIFIED]).
fn result_type(payload: &Value, failed: bool) -> Option<osprey_types::Type> {
    use osprey_types::{names, Type};
    let known = payload.built_type();
    let sides = if failed {
        vec![Type::Var(0), known.unwrap_or(Type::Var(1))]
    } else {
        vec![known?, Type::Var(1)]
    };
    Some(Type::con(names::RESULT, sides))
}

/// The heap block an update rebuilds: struct spelling, ordered slots, the
/// discriminant and the allocation meta word.
#[derive(PartialEq)]
pub(crate) struct RecordBlock {
    pub(crate) struct_ty: String,
    pub(crate) fields: Vec<(String, LType)>,
    tag: Option<i64>,
    meta: i64,
}

/// A record owner's block — a declared constructor (its Osprey-typed
/// `CtorView::meta` proves more than the erased slots), or a registered
/// synthetic layout: an object literal or a generic-record instantiation such
/// as `Box#i64`, which construction names after its concrete field types
/// ([`gen_generic_record`]) and `ctor_layout` has never heard of. An
/// instantiation nothing in this module has built yet is derived from the
/// value's inferred record type and registered, exactly as construction would.
/// Implements [TYPE-RECORD-UPDATE].
pub(crate) fn record_block(
    cg: &mut Codegen,
    owner: &str,
    inferred: Option<&osprey_types::Type>,
) -> Option<RecordBlock> {
    if let Some(view) = cg.ctor_layout(owner) {
        return Some(RecordBlock {
            struct_ty: cg.ctor_struct_ty(owner)?,
            fields: view.fields,
            tag: record_has_tag(owner).then_some(view.tag),
            meta: if owner == HTTP_RESPONSE {
                http::layout_meta(cg)
            } else {
                view.meta
            },
        });
    }
    if cg.obj_layout(owner).is_none() {
        let slots = derived_slots(cg, inferred?)?;
        drop(cg.register_layout(owner.to_string(), slots));
    }
    let meta = tagged_fields_meta(cg, cg.obj_layout(owner)?);
    let (struct_ty, fields) = cg.record_layout(owner)?;
    Some(RecordBlock {
        struct_ty,
        fields,
        tag: Some(0),
        meta,
    })
}

/// Whether two owners name one physical block — the proof a join needs before
/// one owner may stand for both. A row's derived layout registers on first
/// sight, exactly as field access would. Implements [TYPE-RECORD].
pub(crate) fn same_block(
    cg: &mut Codegen,
    left: (&str, Option<&osprey_types::Type>),
    right: (&str, Option<&osprey_types::Type>),
) -> bool {
    let left = record_block(cg, left.0, left.1);
    left.is_some() && left == record_block(cg, right.0, right.1)
}

/// The slots of a generic-record instantiation from its inferred record type,
/// in declared field order — the layout `gen_generic_record` registers when it
/// builds one, derived here from the types alone.
fn derived_slots(
    cg: &Codegen,
    inferred: &osprey_types::Type,
) -> Option<Vec<crate::builder::ObjField>> {
    let (osprey_types::Type::Record { name, .. } | osprey_types::Type::Con { name, .. }) = inferred
    else {
        return None;
    };
    if let osprey_types::Type::Record { name, fields } = inferred
        && name.is_empty()
    {
        return Some(
            fields
                .iter()
                .map(|(field, ty)| (field.clone(), fields::shape_of(cg, ty)))
                .collect(),
        );
    }
    let declared = cg.ctor_layout(name)?;
    declared
        .fields
        .iter()
        .map(|(field, _)| {
            let ty = cg.prog.field_type(inferred, field)?;
            Some((field.clone(), fields::shape_of(cg, &ty)))
        })
        .collect()
}

/// Store `val` (LLVM type `fty`) into the `idx`-th element of a `{TY}*` block.
pub(crate) fn store_field(
    cg: &mut Codegen,
    struct_ty: &str,
    obj: &str,
    idx: usize,
    fty: LType,
    val: &str,
) {
    // Dup-on-store: the block's drop mask releases pointer fields, so a stored
    // pointer is normally a new reference. But a freshly-produced owner this
    // region still holds is MOVED into the field instead — the Perceus
    // constructor transfer skips the dup and the region-end drop. [GC-ARC-PERCEUS]
    crate::arc::store_owned(cg, fty.as_str(), val);
    store_held_field(cg, struct_ty, obj, idx, fty, val);
}

/// Store `val` into the `idx`-th element of a `{TY}*` block whose hold on it
/// is already settled: moved in, lent, or not a managed value.
pub(crate) fn store_held_field(
    cg: &mut Codegen,
    struct_ty: &str,
    obj: &str,
    idx: usize,
    fty: LType,
    val: &str,
) {
    let p = cg.emit_reg(format!(
        "getelementptr {struct_ty}, {struct_ty}* {obj}, i32 0, i32 {idx}"
    ));
    cg.emit(format!("store {fty} {val}, {fty}* {p}"));
}

/// Write the leading variant tag into slot 0 of a `{ i64 tag, fields… }` block.
/// The tag is slot 0 with LLVM type `i64`, so this is `store_field` specialised —
/// named for the one job every record/variant/update block starts with.
fn store_tag(cg: &mut Codegen, struct_ty: &str, obj: &str, tag: i64) {
    store_field(cg, struct_ty, obj, 0, LType::I64, &tag.to_string());
}

/// Load the `idx`-th element of a `{TY}*` block, returning the value register.
pub(crate) fn load_field(
    cg: &mut Codegen,
    struct_ty: &str,
    obj: &str,
    idx: usize,
    fty: LType,
) -> String {
    let p = cg.emit_reg(format!(
        "getelementptr {struct_ty}, {struct_ty}* {obj}, i32 0, i32 {idx}"
    ));
    let r = cg.emit_reg(format!("load {fty}, {fty}* {p}"));
    crate::arc::note_field(cg, &r, obj, &p, fty.as_str());
    r
}

/// C ABI records omit Osprey's discriminant. [TYPE-RECORD-C-ABI]
pub(crate) fn record_has_tag(owner: &str) -> bool {
    owner != HTTP_RESPONSE
}

pub(crate) fn load_record_field(
    cg: &mut Codegen,
    owner: &str,
    ty: &str,
    source: &str,
    index: usize,
    field: LType,
) -> String {
    if owner == HTTP_RESPONSE && field == LType::I1 {
        http::load_bool(cg, ty, source, index)
    } else {
        load_field(
            cg,
            ty,
            source,
            index + usize::from(record_has_tag(owner)),
            field,
        )
    }
}

fn store_record_field(
    cg: &mut Codegen,
    owner: &str,
    ty: &str,
    target: &str,
    index: usize,
    field: LType,
    value: &str,
) {
    if owner == HTTP_RESPONSE && field == LType::I1 {
        http::store_bool(cg, ty, target, index, value);
    } else {
        store_field(
            cg,
            ty,
            target,
            index + usize::from(record_has_tag(owner)),
            field,
            value,
        );
    }
}
