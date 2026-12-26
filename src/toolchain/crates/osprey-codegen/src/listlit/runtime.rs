//! Direct runtime `OspreyList` construction for escaping and nested list
//! literals. Building `[[a, b], ...]` straight into `OspreyListBuilder` avoids
//! allocating a throwaway flat `{ length, data }` block and copying it back out
//! through a 4-basic-block range loop for every nested row, which otherwise
//! turns large constant tables (e.g. Unicode tables in `re`) into tens of
//! thousands of basic blocks and entry `alloca`s inside `@main`.

use super::{inferred_elem, open_list_type, sized_elem};
use crate::builder::Codegen;
use crate::cast::coerce_to;
use crate::error::{CodegenError, Result};
use crate::expr::gen_expr;
use crate::llty::{LType, Value};
use osprey_ast::Expr;
use osprey_types::numeric::Numeric;

/// Resolved element storage and metadata for a non-empty list literal.
pub(super) struct ElemSpec {
    pub(super) elem: LType,
    pub(super) owner: Option<String>,
    pub(super) half_known: Option<osprey_types::Type>,
}

/// Resolve the uniform slot type, handle owner tag, and partial-type witness
/// for a non-empty evaluated element list.
pub(super) fn classify_elements(
    vals: &[Value],
    sized: Option<Numeric>,
    any_inferred: bool,
) -> Result<ElemSpec> {
    let Some(first) = vals.first() else {
        return Err(CodegenError::unsupported("empty list literal"));
    };
    let any_elem = any_inferred || vals.iter().any(|v| v.ty == LType::Any);
    let elem = if any_elem {
        LType::Any
    } else {
        slot_type(first.ty, sized)
    };
    let owner = if any_elem { None } else { first.osp_ty.clone() };
    let half_known = vals.iter().find_map(|v| v.half_known().cloned());
    Ok(ElemSpec {
        elem,
        owner,
        half_known,
    })
}

fn slot_type(first: LType, sized: Option<Numeric>) -> LType {
    match sized {
        // The published sized element fixes the slot width so the literal and
        // its runtime conversion agree [TYPE-NUMERIC-WORD].
        Some(n) => LType::Num(n),
        None => match first {
            LType::F64 => LType::F64,
            LType::I1 => LType::I1,
            LType::Str | LType::Ptr => LType::Str,
            LType::Any => LType::Any,
            LType::Num(_) => LType::I64,
        },
    }
}

/// Coerce one evaluated element to the list's uniform storage type `elem`.
pub(super) fn coerce_element(
    cg: &mut Codegen,
    v: Value,
    elem: LType,
    sized: Option<Numeric>,
) -> Result<Value> {
    let v = if elem == LType::Any {
        v
    } else {
        crate::cast::erase_result(cg, v)
    };
    // [TYPE-NUMERIC-WORD] coerce before boxing so float literals narrow to
    // `float32` rather than boxing double bits.
    let v = match sized {
        Some(n) => crate::conv::as_num(cg, v, n)?,
        None => v,
    };
    coerce_to(cg, v, elem)
}

/// Whether `elements` is a non-empty list of nested list literals that can
/// stream straight into one owned outer `OspreyListBuilder`.
pub(super) fn can_stream_nested(
    cg: &Codegen,
    elements: &[Expr],
    position: Option<osprey_ast::Position>,
    sized: Option<Numeric>,
    any_inferred: bool,
) -> bool {
    !elements.is_empty()
        && sized.is_none()
        && !any_inferred
        && elements.iter().all(|e| matches!(e, Expr::List(..)))
        && !crate::arc::lends_list(cg, position)
}

/// Lower an element that escapes into an enclosing list, building nested list
/// literals directly as runtime `OspreyList` handles.
pub(super) fn eval_escaping_element(cg: &mut Codegen, expr: &Expr) -> Result<Value> {
    match expr {
        Expr::List(sub, pos) => gen_runtime_list(cg, sub, *pos, true),
        other => {
            let v = gen_expr(cg, other)?;
            Ok(super::escaping(cg, v))
        }
    }
}

/// Stream a list-of-lists `[[...], ...]` into one owned outer builder so the
/// whole table occupies a single ARC spill slot and zero copy loops.
pub(super) fn gen_list_of_lists(cg: &mut Codegen, elements: &[Expr], owned: bool) -> Result<Value> {
    let bld = crate::collections::list_builder_new_of(cg, "1");
    let mut first_owner = None;
    let mut half_known = None;
    for expr in elements {
        let Expr::List(sub, pos) = expr else {
            return Err(CodegenError::unsupported("expected nested list literal"));
        };
        let inner = gen_runtime_list(cg, sub, *pos, false)?;
        if first_owner.is_none() {
            first_owner.clone_from(&inner.osp_ty);
        }
        if half_known.is_none() {
            half_known = inner.half_known().cloned();
        }
        let word = crate::conv::box_to_i64(cg, inner);
        crate::collections::list_builder_push(cg, &bld, &word.operand, "1");
    }
    Ok(seal_owned_builder(
        cg,
        &bld,
        first_owner.as_deref(),
        half_known,
        owned,
    ))
}

fn seal_owned_builder(
    cg: &mut Codegen,
    bld: &str,
    elem_tag: Option<&str>,
    half_known: Option<osprey_types::Type>,
    owned: bool,
) -> Value {
    crate::arc::detach_entry(cg, bld);
    let raw = cg.call("i8*", "osprey_list_builder_seal", "i8*", &[bld]);
    finish_runtime_list(cg, raw, elem_tag, half_known, owned, false)
}

/// Lower a list literal directly into a runtime `OspreyList` (skipping flat
/// `{ length, data }` allocation and `to_runtime_list`'s range loop).
pub(super) fn gen_runtime_list(
    cg: &mut Codegen,
    elements: &[Expr],
    position: Option<osprey_ast::Position>,
    owned: bool,
) -> Result<Value> {
    let sized = sized_elem(cg, position);
    let any_inferred =
        inferred_elem(cg, position).as_deref() == Some(crate::llty::ANY_TAG_SPELLING);
    if elements.is_empty() {
        return Ok(gen_empty_runtime(cg, position, owned));
    }
    if can_stream_nested(cg, elements, position, sized, any_inferred) {
        return gen_list_of_lists(cg, elements, owned);
    }
    let mut vals = Vec::with_capacity(elements.len());
    for expr in elements {
        vals.push(eval_escaping_element(cg, expr)?);
    }
    if is_singleton_plain_scalar(&vals, sized, any_inferred)
        && let Some(only) = vals.pop()
    {
        return Ok(gen_singleton_scalar_raw(cg, only, owned));
    }
    build_runtime_from_vals(cg, vals, position, sized, any_inferred, owned)
}

fn gen_empty_runtime(
    cg: &mut Codegen,
    position: Option<osprey_ast::Position>,
    owned: bool,
) -> Value {
    let elem = inferred_elem(cg, position);
    let obj = cg.call("i8*", "osprey_list_empty", "", &[]);
    let mut v = Value::handle(obj, crate::collections::list_owner(elem.as_deref()));
    if owned {
        crate::arc::own(cg, &v);
    }
    v.reified = elem.is_none().then(open_list_type);
    v
}

pub(super) fn is_singleton_plain_scalar(
    vals: &[Value],
    sized: Option<Numeric>,
    any_inferred: bool,
) -> bool {
    vals.len() == 1
        && sized.is_none()
        && !any_inferred
        && vals.first().is_some_and(|v| {
            v.result_inner.is_none() && matches!(v.ty, LType::I64 | LType::F64 | LType::I1)
        })
}

pub(super) fn gen_singleton_scalar_raw(cg: &mut Codegen, only: Value, owned: bool) -> Value {
    let elem = crate::llty::elem_spelling(&only);
    let word = crate::conv::box_to_i64(cg, only);
    let obj = cg.call(
        "i8*",
        "osprey_list_append_of",
        "i8*, i64, i32",
        &["null", &word.operand, "0"],
    );
    finish_runtime_list(cg, obj, elem.as_deref(), None, owned, false)
}

pub(super) fn build_runtime_from_vals(
    cg: &mut Codegen,
    vals: Vec<Value>,
    position: Option<osprey_ast::Position>,
    sized: Option<Numeric>,
    any_inferred: bool,
    owned: bool,
) -> Result<Value> {
    let spec = classify_elements(&vals, sized, any_inferred)?;
    let lent = spec.elem.is_managed_ptr() && crate::arc::lends_list(cg, position);
    let mut coerced = Vec::with_capacity(vals.len());
    for v in vals {
        coerced.push(coerce_element(cg, v, spec.elem, sized)?);
    }
    let tag = crate::llty::elem_spelling(&Value::new("", spec.elem).with_owner(spec.owner));
    if coerced.len() == 1
        && !lent
        && let Some(only) = coerced.pop()
    {
        let raw = only_element(cg, only, spec.elem);
        return Ok(finish_runtime_list(
            cg,
            raw,
            tag.as_deref(),
            spec.half_known,
            owned,
            false,
        ));
    }
    // Every element is already evaluated and coerced, so nothing between
    // `builder_new_of` and `builder_seal` can abort: the builder needs no
    // hoisted ARC spill slot.
    let managed = if spec.elem.is_managed_ptr() && !lent {
        "1"
    } else {
        "0"
    };
    let bld = cg.call("i8*", "osprey_list_builder_new_of", "i32", &[managed]);
    for v in coerced {
        if !lent {
            crate::arc::store_owned(cg, spec.elem.as_str(), &v.operand);
        }
        let word = crate::conv::box_to_i64(cg, v);
        crate::collections::list_builder_push(cg, &bld, &word.operand, managed);
    }
    let raw = cg.call("i8*", "osprey_list_builder_seal", "i8*", &[&bld]);
    Ok(finish_runtime_list(
        cg,
        raw,
        tag.as_deref(),
        spec.half_known,
        owned,
        lent,
    ))
}

/// A list of one element: the empty list with it added, which needs no builder.
fn only_element(cg: &mut Codegen, only: Value, elem: LType) -> String {
    let managed = if elem.is_managed_ptr() {
        crate::arc::store_owned(cg, elem.as_str(), &only.operand);
        "1"
    } else {
        "0"
    };
    let word = crate::conv::box_to_i64(cg, only);
    cg.call(
        "i8*",
        "osprey_list_append_of",
        "i8*, i64, i32",
        &["null", &word.operand, managed],
    )
}

fn finish_runtime_list(
    cg: &mut Codegen,
    raw: String,
    elem_tag: Option<&str>,
    half_known: Option<osprey_types::Type>,
    owned: bool,
    lent: bool,
) -> Value {
    let mut v = Value::handle(raw, crate::collections::list_owner(elem_tag));
    v.reified =
        half_known.map(|elem| osprey_types::Type::con(osprey_types::names::LIST, vec![elem]));
    if owned {
        crate::arc::own(cg, &v);
        if lent {
            crate::arc::mark_lent(cg, &v);
        }
    }
    v
}

/// A list that is part of the program: nobody owns it, so no use of it counts.
pub(super) fn constant_list(list: String, elem: Option<&str>) -> Value {
    Value::handle(list, crate::collections::list_owner(elem))
}
