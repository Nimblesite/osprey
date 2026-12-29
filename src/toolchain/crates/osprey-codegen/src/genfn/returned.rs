//! What the call of an inlined function returns.

use crate::builder::{Codegen, ParamSig};
use crate::error::Result;
use crate::llty::Value;
use osprey_types::{names, Type};

/// An inlined body's value as the type `name` returns after `groups` more
/// argument groups: a `List<any>` made from the body's `List<int>`
/// ([TYPE-ANY-INSIDE]), a `Success` around a bare value.
pub(super) fn inline_result(
    cg: &mut Codegen,
    name: &str,
    value: Value,
    groups: usize,
) -> Result<Value> {
    let Some(ty) = returned_after(cg, name, groups) else {
        return Ok(value);
    };
    if crate::aggregate::erasure::contains_any(ty) {
        let signature = ParamSig::of(&cg.prog, ty);
        return with_any(cg, value, &signature);
    }
    if !returns_result(ty) || value.result_inner.is_some() {
        return Ok(value);
    }
    let inner = value.ty;
    crate::result::make_ok(cg, value, inner)
}

/// `value` as the type of `signature`, which holds an `any`.
fn with_any(cg: &mut Codegen, value: Value, signature: &ParamSig) -> Result<Value> {
    let value = crate::listlit::escaping(cg, value);
    crate::cast::coerce_semantic_param(cg, value, signature)
}

fn returns_result(ty: &Type) -> bool {
    matches!(ty, Type::Con { name, .. } if name == names::RESULT)
}

/// What a call of `name` with `groups` further argument groups returns.
fn returned_after<'a>(cg: &'a Codegen, name: &str, groups: usize) -> Option<&'a Type> {
    (0..groups).try_fold(cg.prog.return_type(name)?, |ty, _| match ty {
        Type::Fun { ret, .. } => Some(ret.as_ref()),
        _ => None,
    })
}
