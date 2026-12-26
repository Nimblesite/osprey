//! Value coercion to a wanted LLVM type (numeric promotion at call/return/store
//! boundaries). String/handle targets take the operand as-is, only re-tagging
//! the LLVM type.

use crate::builder::{Codegen, FiberSig, ParamSig};
use crate::conv::as_i1;
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};

/// Bind borrowed incoming registers, retaining each semantic type and owner.
pub(crate) fn bind_params(
    cg: &mut Codegen,
    parameters: &[osprey_ast::Parameter],
    params: &[ParamSig],
    owners: impl Iterator<Item = Option<String>>,
    first: usize,
) -> Vec<(LType, String)> {
    parameters
        .iter()
        .zip(params)
        .zip(owners)
        .enumerate()
        .map(|(i, ((p, sig), owner))| {
            let reg = crate::llty::param_register(first + i);
            let value = incoming_param(cg, format!("%{reg}"), sig.clone(), owner);
            if let Some(ty) = &value.inferred_type {
                cg.bind_fn_local(&p.name, ty.clone());
            }
            cg.bind(p.name.clone(), value);
            (sig.ty, reg)
        })
        .collect()
}

/// Coerce a plain value to the wanted type, preserving its aggregate owner tag.
/// Result is never a coercion source: callers must preserve it or handle it —
/// there is no implicit `Result<T, E>` → `T`. Implements [FAILURE-EXPLICIT].
pub(crate) fn coerce_to(cg: &mut Codegen, v: Value, want: LType) -> Result<Value> {
    // An `any` destination is exempt from the Result guard: a `Result` erases
    // WHOLE — discriminant intact, rendered as `Success(…)`/`Error(…)` — which
    // is preservation, not unwrapping ([`crate::anybox`], [TYPE-ANY]).
    if v.result_inner.is_some() && want != LType::Any {
        return Err(CodegenError::invalid(
            "cannot coerce an unhandled Result to a plain value",
        ));
    }
    if v.ty == want && v.result_inner.is_none() {
        return Ok(v);
    }
    let owner = v.osp_ty.clone();
    let out = match want {
        // The erasure boundary: box the value with its shape descriptor. The
        // reverse direction never appears here — the checker rejects every
        // recovery.
        LType::Any => return crate::anybox::box_any(cg, v),
        // A string/handle/box reaching an `i64` boundary is a generic value
        // travelling in the uniform machine-word representation — `ptrtoint`
        // it (the inverse `inttoptr` is the `Str`/`Ptr` arm below). Genuine
        // type mismatches are already rejected by the checker.
        LType::I64 if matches!(v.ty, LType::Str | LType::Ptr | LType::Any) => {
            crate::conv::box_to_i64(cg, v)
        }
        LType::Num(n) => crate::conv::as_num(cg, v, n)?,
        LType::I1 => as_i1(cg, v)?,
        // A pointer target. A boxed `i64` element (the uniform collection ABA)
        // must be `inttoptr`-converted back to a handle; an existing pointer
        // just retags (both are `i8*`). An erased box is NOT retagged — reading
        // it as a string/handle is the unchecked recovery [TYPE-ANY] deletes.
        LType::Str | LType::Ptr => {
            if v.ty == LType::Any {
                return Err(CodegenError::invalid(
                    "cannot read through an erased `any`: match its structure instead",
                ));
            }
            if v.ty == LType::I64 && matches!(want, LType::Str | LType::Ptr) {
                let reg = cg.emit_reg(format!("inttoptr i64 {} to i8*", v.operand));
                if cg.is_rodata(&v.operand) {
                    cg.mark_rodata(&reg);
                }
                crate::arc::same_as_word(cg, &reg, &v.operand);
                Value::new(reg, want)
            } else {
                Value::new(v.operand, want)
            }
        }
    };
    Ok(out.with_owner(owner))
}

/// Adapt an argument to a function parameter ABI slot. Result parameters use
/// an opaque pointer at the call boundary while retaining their complete block;
/// a plain value is safely promoted to Success, never the reverse.
pub(crate) fn coerce_param(cg: &mut Codegen, v: Value, want: &ParamSig) -> Result<Value> {
    crate::iter::reject_escape(cg, &v)?;
    let semantic = coerce_semantic_param(cg, v, want)?;
    Ok(erase_result(cg, semantic))
}

/// Store a complete Result block behind an opaque ABI pointer. [TYPE-RECORD-RESULT]
pub(crate) fn erase_result(cg: &mut Codegen, semantic: Value) -> Value {
    if semantic.result_inner.is_none() {
        return semantic;
    }
    let ptr = cg.emit_reg(format!(
        "bitcast {} {} to i8*",
        semantic.llvm_ty(),
        semantic.operand
    ));
    // Keep the existing ledger owner across the opaque ABI cast.
    crate::arc::same_value(cg, &ptr, &semantic.operand);
    let mut erased = Value::new(ptr, LType::Ptr);
    // What it is stays known to the value that stores it.
    erased.reified = semantic.known_type().cloned().or(semantic.reified);
    erased
}

/// Adapt an inline argument to the semantic parameter shape while keeping a
/// Result as a typed block (there is no emitted ABI boundary to erase here).
pub(crate) fn coerce_semantic_param(cg: &mut Codegen, v: Value, want: &ParamSig) -> Result<Value> {
    let v = crate::closure::adapt_to(cg, v, want)?;
    let v = crate::aggregate::erasure::adapt(cg, v, want)?;
    let v = erase_list_elements(cg, v, want)?;
    let v = erase_map_values(cg, v, want)?;
    let value = match want.result_inner {
        Some(inner) => coerce_result(cg, v, want, inner)?,
        None => coerce_to(cg, v, want.ty)?,
    };
    match want.fiber.clone() {
        Some(fiber) if erases_handle_element(&value, &fiber) => {
            Err(CodegenError::invalid(ERASED_HANDLE))
        }
        Some(fiber) => Ok(fiber.restore(value)),
        None => Ok(value),
    }
}

const ERASED_HANDLE: &str = "a fiber or channel with a concrete element cannot be passed as a \
     `Fiber<any>` or `Channel<any>`: its element travels unboxed, so write the element type or \
     leave the parameter to inference";

/// A handle's element crosses `await`/`recv` as an unboxed word, so an `any`
/// slot cannot take a concrete one: `await` read a raw `7` as an `any` box and
/// segfaulted [TYPE-ANY] [CONCURRENCY-HANDLES].
fn erases_handle_element(value: &Value, want: &FiberSig) -> bool {
    want.elem == LType::Any && value.fiber_elem.is_some_and(|elem| elem != LType::Any)
}

/// Result payloads retain their semantic target even when both ABIs are pointers.
fn coerce_result(cg: &mut Codegen, value: Value, want: &ParamSig, inner: LType) -> Result<Value> {
    let Some(payload) = erased_result_payload(cg, &value, want) else {
        return crate::result::fit_to_inner(cg, value, inner);
    };
    if value.result_inner.is_some() {
        crate::result::map_payload(cg, &value, inner, |cg, loaded| {
            coerce_semantic_param(cg, loaded, &payload)
        })
    } else {
        let payload = coerce_semantic_param(cg, value, &payload)?;
        crate::result::make_ok(cg, payload, inner)
    }
}

fn erased_result_payload(cg: &Codegen, value: &Value, want: &ParamSig) -> Option<ParamSig> {
    let osprey_types::Type::Con { args, .. } = want.inferred_type.as_ref()? else {
        return None;
    };
    let payload = ParamSig::of(&cg.prog, args.first()?);
    let target = payload.inferred_type.as_ref()?;
    let owner = semantic_owner(cg, &payload);
    let already_erased =
        owner.is_some() && value.payload_owner == owner && same_semantics(value, want);
    let source = value
        .element_type(osprey_types::names::RESULT)
        .or_else(|| value.result_payload_type.clone());
    let changing = erased_container(target) || source.as_ref().is_some_and(erased_container);
    (!target.is_named(osprey_types::names::ANY) && changing && !already_erased).then_some(payload)
}

fn erased_container(ty: &osprey_types::Type) -> bool {
    crate::aggregate::erasure::contains_any(ty)
}

fn same_semantics(value: &Value, want: &ParamSig) -> bool {
    value
        .inferred_type
        .as_ref()
        .zip(want.inferred_type.as_ref())
        .is_some_and(|(source, target)| {
            crate::types::abi_spelling(source) == crate::types::abi_spelling(target)
        })
}

fn erased_list_element(cg: &Codegen, value: &Value, want: &ParamSig) -> Option<ParamSig> {
    let osprey_types::Type::Con { name, args } = want.inferred_type.as_ref()? else {
        return None;
    };
    let element = args.first()?;
    let source = value.element_type(osprey_types::names::LIST);
    let changing = erased_container(element) || source.as_ref().is_some_and(erased_container);
    if name != osprey_types::names::LIST || !changing {
        return None;
    }
    let target = crate::types::elem_tag(&cg.prog, Some(element));
    let is_direct_any = target.as_deref() == Some(crate::llty::ANY_TAG_SPELLING);
    let already_any = is_direct_any
        && (crate::collections::tagged_elem(value).as_deref()
            == Some(crate::llty::ANY_TAG_SPELLING)
            || value.osp_ty.as_deref() == Some("[]any"));
    let already_erased = already_any
        || (target.is_some()
            && crate::collections::tagged_elem(value) == target
            && same_semantics(value, want));
    (!already_erased).then(|| ParamSig::of(&cg.prog, element))
}

fn erased_map_value(cg: &Codegen, value: &Value, want: &ParamSig) -> Option<(ParamSig, i32)> {
    let osprey_types::Type::Con { name, args } = want.inferred_type.as_ref()? else {
        return None;
    };
    let (key_ty, val_ty) = (args.first()?, args.get(1)?);
    let source = value.inferred_type.as_ref().and_then(|ty| match ty {
        osprey_types::Type::Con { name, args } if name == osprey_types::names::MAP => args.get(1),
        _ => None,
    });
    let changing = erased_container(val_ty) || source.is_some_and(erased_container);
    if name != osprey_types::names::MAP || !changing {
        return None;
    }
    let target = crate::types::elem_tag(&cg.prog, Some(val_ty));
    let already_any = target.as_deref() == Some(crate::llty::ANY_TAG_SPELLING)
        && crate::collections::tagged_map_elem(value).as_deref()
            == Some(crate::llty::ANY_TAG_SPELLING);
    let already_erased = already_any
        || (target.is_some()
            && crate::collections::tagged_map_elem(value) == target
            && same_semantics(value, want));
    let key_kind = match crate::types::ltype_of(key_ty) {
        LType::Str => 1,
        LType::I1 => 2,
        _ => 0,
    };
    (!already_erased).then(|| (ParamSig::of(&cg.prog, val_ty), key_kind))
}

fn erase_map_values(cg: &mut Codegen, value: Value, want: &ParamSig) -> Result<Value> {
    let Some((val_sig, key_kind)) = erased_map_value(cg, &value, want) else {
        return Ok(value);
    };
    let source = coerce_to(cg, value, LType::Ptr)?;
    let kind_str = key_kind.to_string();
    let bld = cg.call("i8*", "osprey_map_builder_new", "i32", &[&kind_str]);
    let iter = cg.call("i8*", "osprey_map_iter_new", "i8*", &[&source.operand]);
    let (kp, vp) = (cg.hoist_slot("i64"), cg.hoist_slot("i64"));
    let (cond, body, endl) = (cg.fresh_label(), cg.fresh_label(), cg.fresh_label());
    cg.emit(format!("br label %{cond}"));
    cg.start_block(&cond);
    let has = cg.call(
        "i32",
        "osprey_map_iter_next",
        "i8*, i64*, i64*",
        &[&iter, &kp, &vp],
    );
    let more = cg.emit_reg(format!("icmp ne i32 {has}, 0"));
    cg.emit(format!("br i1 {more}, label %{body}, label %{endl}"));
    cg.start_block(&body);
    put_erased_map_entry(cg, &source, &bld, (&kp, &vp), key_kind, &val_sig)?;
    cg.emit(format!("br label %{cond}"));
    cg.start_block(&endl);
    cg.call_void("osprey_map_iter_free", "i8*", &[&iter]);
    let raw = cg.call("i8*", "osprey_map_builder_seal", "i8*", &[&bld]);
    let mut output = Value::new(raw, LType::Ptr).with_owner(semantic_owner(cg, want));
    output.inferred_type.clone_from(&want.inferred_type);
    crate::arc::own(cg, &output);
    Ok(output)
}

fn put_erased_map_entry(
    cg: &mut Codegen,
    source: &Value,
    bld: &str,
    (kp, vp): (&str, &str),
    key_kind: i32,
    val_sig: &ParamSig,
) -> Result<()> {
    crate::arc::push_frame(cg, crate::arc::FrameKind::Scope);
    let kw = cg.emit_reg(format!("load i64, i64* {kp}"));
    let vw = cg.emit_reg(format!("load i64, i64* {vp}"));
    if key_kind == 1 {
        let ks = crate::conv::unbox_from_i64(cg, &kw, LType::Str);
        crate::arc::retain_operand(cg, &ks.operand);
    }
    let loaded = crate::collections::map_elem_value(cg, source, &vw);
    let adapted = coerce_semantic_param(cg, loaded, val_sig)?;
    let managed = crate::collections::managed_flag(&adapted);
    crate::arc::transfer_or_retain(cg, &adapted);
    let boxed = crate::conv::box_to_i64(cg, adapted);
    cg.call_void(
        "osprey_map_builder_put_of",
        "i8*, i64, i64, i32",
        &[bld, &kw, &boxed.operand, managed],
    );
    crate::arc::pop_frame(cg);
    Ok(())
}

fn erase_list_elements(cg: &mut Codegen, value: Value, want: &ParamSig) -> Result<Value> {
    let Some(element_sig) = erased_list_element(cg, &value, want) else {
        return Ok(value);
    };
    let source = crate::listlit::escaping(cg, value);
    let source = coerce_to(cg, source, LType::Ptr)?;
    let builder = crate::collections::list_builder_new_of(cg, "1");
    crate::iter::each_list_elem(cg, &source, |cg, _, element| {
        let adapted = coerce_semantic_param(cg, element, &element_sig)?;
        drop(crate::iter::push_built(cg, &builder, adapted));
        Ok(())
    })?;
    let owner = semantic_owner(cg, want);
    let mut output = crate::collections::list_builder_seal(cg, &builder).with_owner(owner);
    output.inferred_type.clone_from(&want.inferred_type);
    Ok(output)
}

fn semantic_owner(cg: &Codegen, signature: &ParamSig) -> Option<String> {
    signature
        .inferred_type
        .as_ref()
        .and_then(|ty| crate::types::owner_name(&cg.prog, ty))
}

/// Reconstruct an incoming parameter value from its emitted ABI register.
pub(crate) fn incoming_param(
    cg: &mut Codegen,
    operand: String,
    sig: ParamSig,
    owner: Option<String>,
) -> Value {
    let owner = owner.or_else(|| {
        sig.inferred_type
            .as_ref()
            .and_then(|ty| crate::types::owner_name(&cg.prog, ty))
    });
    let mut value = parameter_value(cg, operand, &sig, owner.clone());
    value.inferred_type = sig.inferred_type;
    match sig.fiber {
        Some(fiber) => {
            let mut restored = fiber.restore(value);
            restored.fiber_elem_owner = owner.or(restored.fiber_elem_owner);
            restored
        }
        None => value,
    }
}

fn parameter_value(
    cg: &mut Codegen,
    operand: String,
    sig: &ParamSig,
    owner: Option<String>,
) -> Value {
    match sig.result_inner {
        Some(inner) => {
            let struct_ty = crate::llty::RESULT_STRUCT;
            let typed = cg.emit_reg(format!("bitcast i8* {operand} to {struct_ty}*"));
            Value::result(typed, inner).with_payload_owner(
                sig.inferred_type
                    .as_ref()
                    .and_then(|ty| crate::types::result_payload_owner(&cg.prog, ty)),
            )
        }
        None => {
            Value::new(operand, sig.ty).with_owner(if sig.fiber.is_some() { None } else { owner })
        }
    }
}

/// Recover a complete Result stored as a collection word. [BUILTIN-LIST-FOLD]
pub(crate) fn result_element_word(
    cg: &mut Codegen,
    raw: &str,
    ty: Option<&osprey_types::Type>,
) -> Option<Value> {
    let ty = ty.filter(|ty| crate::types::result_inner(ty).is_some())?;
    let signature = ParamSig::of(&cg.prog, ty);
    let pointer = crate::conv::unbox_from_i64(cg, raw, LType::Ptr);
    Some(incoming_param(cg, pointer.operand, signature, None))
}
