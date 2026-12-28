//! A `Result` block and its typed `Error` payload read at a checked type.
//! Implements [ERR-PAYLOAD].

use super::{load_disc, load_errmsg, make_result, TYPED_ERROR};
use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::{LType, Value};

/// The payload word of a typed Error read back as `ty`; zero on every other
/// discriminant, whose slot holds no box.
pub(super) fn typed_error_payload(
    cg: &mut Codegen,
    v: &Value,
    ty: &osprey_types::Type,
) -> Result<Value> {
    let slot = load_errmsg(cg, v);
    if ty.is_named(osprey_types::names::ANY) {
        return erased_error_payload(cg, v, &slot);
    }
    let (typed, plain, end) = typed_branch(cg, v);
    cg.start_block(&typed);
    let word = crate::anybox::typed_word(cg, &slot.operand);
    let from_typed = cg.snapshot_to(&end);
    cg.start_block(&plain);
    let from_plain = cg.snapshot_to(&end);
    cg.start_block(&end);
    let word = cg.emit_reg(format!(
        "phi i64 [ {word}, %{from_typed} ], [ 0, %{from_plain} ]"
    ));
    Ok(payload_word(cg, v, &word, ty))
}

/// The payload of an Error as an `any`: the box in `slot`, and a new box around the
/// text of an Error built at the type `string`, whose slot holds the text itself.
fn erased_error_payload(cg: &mut Codegen, v: &Value, slot: &Value) -> Result<Value> {
    let disc = load_disc(cg, v);
    let typed = cg.emit_reg(format!("icmp eq i8 {disc}, {TYPED_ERROR}"));
    let text = super::load_errmsg_str(cg, v);
    let none = cg.string_constant("").operand;
    let text = cg.emit_reg(format!(
        "select i1 {typed}, i8* {none}, i8* {}",
        text.operand
    ));
    let boxed = crate::anybox::box_any(cg, Value::new(text, LType::Str))?;
    let payload = cg.emit_reg(format!(
        "select i1 {typed}, i8* {}, i8* {}",
        slot.operand, boxed.operand
    ));
    // One of two owners holds it: the Result or the new box.
    crate::arc::retain_operand(cg, &payload);
    let mut erased = Value::new(payload, LType::Any);
    crate::arc::own(cg, &erased);
    erased.inferred_type = Some(osprey_types::Type::con(osprey_types::names::ANY, vec![]));
    Ok(erased)
}

/// Branch on whether `v` is a typed Error: `(typed, plain, end)` labels.
pub(super) fn typed_branch(cg: &mut Codegen, v: &Value) -> (String, String, String) {
    let disc = load_disc(cg, v);
    let typed = cg.emit_reg(format!("icmp eq i8 {disc}, {TYPED_ERROR}"));
    cg.diamond(&typed)
}

/// A machine word read as a value of the checked type `ty`.
pub(super) fn value_of_word(cg: &mut Codegen, word: &str, ty: &osprey_types::Type) -> Value {
    if ty.is_named(osprey_types::names::RESULT) {
        let block = cg.emit_reg(format!(
            "inttoptr i64 {word} to {}",
            crate::llty::result_pointer()
        ));
        return typed_result(cg, block, ty);
    }
    let owner = crate::types::owner_name(&cg.prog, ty);
    let mut value =
        crate::conv::unbox_from_i64(cg, word, crate::types::ltype_of(ty)).with_owner(owner);
    value.inferred_type = Some(ty.clone());
    value
}

/// The payload `word` of `container`, a value whose own type is only partly known,
/// where the payload's type `ty` says at least what kind of block it is. What is
/// open in it stays open for whoever looks inside.
pub(crate) fn payload_word(
    cg: &mut Codegen,
    container: &Value,
    word: &str,
    ty: &osprey_types::Type,
) -> Value {
    let mut value = value_of_word(cg, word, ty);
    if osprey_types::has_type_var(ty) && container.half_known().is_some() {
        value.reified = value.inferred_type.take();
    }
    value
}

/// The Result block `block` as a value of the checked Result type `ty`.
pub(crate) fn typed_result(cg: &Codegen, block: String, ty: &osprey_types::Type) -> Value {
    let mut whole = Value::result(block, crate::types::ltype_of(ty));
    whole.payload_owner = crate::types::result_payload_owner(&cg.prog, ty);
    whole.inferred_type = Some(ty.clone());
    whole
}

/// Re-lay a PLACEHOLDER `Result` argument onto the success slot inference gave
/// the parameter.
///
/// A bare `Error { message: m }` has no success value, so its block is built
/// with `m`'s own type in slot 0 and marked a placeholder
/// ([`crate::aggregate`]). Handed straight to an inlined generic body, the
/// `Success { value }` arm then binds that arbitrary slot: `resultScore(Error {
/// message: "x" })` matched a `string` success against an `int` error arm, the
/// arms disagreed, and the whole `match` collapsed to a discarded value that
/// printed `0` — a silently wrong answer, not a diagnostic. Implements
/// [ERR-PAYLOAD].
///
/// What `listGet` finds in a `[]` that nothing types is as unknown, and the
/// parameter says what it is ([TYPE-GENERICS-EMPTY]).
pub(crate) fn relaid_placeholder(
    cg: &mut Codegen,
    v: Value,
    declared: Option<&osprey_types::Type>,
) -> Result<Value> {
    let v = if untyped_success(&v) {
        v.with_result_inner_placeholder()
    } else {
        v
    };
    let settled = declared.filter(|ty| !crate::types::open_success(ty));
    let Some(inner) = settled.and_then(crate::types::result_inner) else {
        return Ok(v);
    };
    if !v.result_inner_is_placeholder || v.result_inner == Some(inner) {
        return Ok(v);
    }
    super::repack_to_inner(cg, v, inner)
}

/// Whether the success of the `Result` `v` is a word that nothing had typed
/// when its block was laid out: its type is open, or says another layout.
fn untyped_success(v: &Value) -> bool {
    let known = v.inferred_type.as_ref().or(v.reified.as_ref());
    v.result_inner == Some(LType::I64)
        && known.is_some_and(|ty| crate::types::result_inner(ty) != Some(LType::I64))
}

/// An argument in the layout of the parameter it fills in a generic body. A
/// bare value becomes a `Success` when the type argument written at the call
/// makes the parameter a `Result` ([TYPE-GENERICS-NO-WRAP]).
pub(crate) fn at_parameter(
    cg: &mut Codegen,
    v: Value,
    declared: Option<&osprey_types::Type>,
) -> Result<Value> {
    match declared.and_then(crate::types::result_inner) {
        Some(inner) if v.result_inner.is_none() => {
            let bare = crate::cast::coerce_to(cg, v, inner)?;
            super::make_ok(cg, bare, inner)
        }
        _ => relaid_placeholder(cg, v, declared),
    }
}

/// Build and box a typed failure payload inside a conditional branch; returns
/// `(boxed_operand, carried)` for [`join_error_slot`] to phi against `null`.
fn box_conditional_error(
    cg: &mut Codegen,
    mark: usize,
    build_error: impl FnOnce(&mut Codegen) -> Result<Value>,
) -> Result<(String, bool)> {
    crate::arc::open_conditional(cg, mark);
    let record = build_error(cg)?;
    let boxed = crate::anybox::box_typed(cg, record)?;
    // The box exists on this path alone: the join carries it, or null, into
    // the Result, which then owns it [GC-ARC-PERCEUS].
    let carried = crate::arc::consume_into_store(cg, &boxed.operand);
    crate::arc::close_conditional(cg);
    Ok((boxed.operand, carried))
}

/// Join `null` from `from_ok` with a conditionally boxed error from `from_err`.
fn join_error_slot(
    cg: &mut Codegen,
    from_ok: &str,
    boxed: &str,
    from_err: &str,
    carried: bool,
) -> String {
    let slot = cg.emit_reg(format!(
        "phi i8* [ null, %{from_ok} ], [ {boxed}, %{from_err} ]"
    ));
    if carried {
        crate::arc::own(cg, &Value::new(slot.clone(), LType::Ptr));
    }
    slot
}

/// A list read's `Result`: `Success(value)` when `in_bounds` (an `i1`) holds,
/// else `Error(IndexOutOfBounds { index, length })`, the record built on the
/// failing path alone. Both list layouts land here. Implements
/// [BUILTIN-LIST-GET].
pub(crate) fn make_list_read(
    cg: &mut Codegen,
    in_bounds: &str,
    value: Value,
    index: &str,
    length: impl FnOnce(&mut Codegen) -> String,
) -> Result<Value> {
    let inner = value.ty;
    let mark = crate::arc::frame_mark(cg);
    let (ok, oob, end) = cg.diamond(in_bounds);
    cg.start_block(&oob);
    let (boxed, carried) = box_conditional_error(cg, mark, |cg| {
        let length = length(cg);
        crate::aggregate::index_out_of_bounds(cg, index, &length)
    })?;
    let from_oob = cg.snapshot_to(&end);
    cg.start_block(&ok);
    let from_ok = cg.snapshot_to(&end);
    cg.start_block(&end);
    let slot = join_error_slot(cg, &from_ok, &boxed, &from_oob, carried);
    let disc = cg.emit_reg(format!("select i1 {in_bounds}, i8 0, i8 {TYPED_ERROR}"));
    let elem = value.known_type().or(value.half_known()).cloned();
    let read = osprey_types::list_read(elem.unwrap_or(osprey_types::Type::Var(0)));
    let mut out = make_result(cg, value, inner, &disc, &slot)?;
    out.inferred_type = Some(read);
    Ok(out)
}

/// A checked integer arithmetic `Result`: `Success(wrapped)` when `!bad`, else
/// `Error(ArithFault { kind: Overflow })` built on the failing path alone.
/// Implements [ARITH-EFFECT-OPS].
pub(crate) fn make_checked_arith(
    cg: &mut Codegen,
    bad: &str,
    numeric: osprey_types::numeric::Numeric,
    wrapped: String,
) -> Result<Value> {
    let inner = LType::Num(numeric);
    let mark = crate::arc::frame_mark(cg);
    let (bad_bb, ok_bb, end) = cg.diamond(bad);
    cg.start_block(&bad_bb);
    crate::effects::record_arith_trace_site(cg, "overflow");
    let (boxed, carried) = box_conditional_error(cg, mark, |cg| {
        crate::aggregate::arith_fault(cg, osprey_types::names::ARITH_OVERFLOW)
    })?;
    let from_bad = cg.snapshot_to(&end);
    cg.start_block(&ok_bb);
    let value = cg.emit_reg(wrapped);
    let from_ok = cg.snapshot_to(&end);
    cg.start_block(&end);
    let payload = cg.emit_reg(format!(
        "phi {} [ {value}, %{from_ok} ], [ 0, %{from_bad} ]",
        inner.as_str()
    ));
    let slot = join_error_slot(cg, &from_ok, &boxed, &from_bad, carried);
    let disc = cg.emit_reg(format!("select i1 {bad}, i8 {TYPED_ERROR}, i8 0"));
    let mut out = make_result(cg, Value::new(payload, inner), inner, &disc, &slot)?;
    out.inferred_type = Some(osprey_types::arith_checked(osprey_types::Type::con(
        numeric.name(),
        vec![],
    )));
    Ok(out)
}
