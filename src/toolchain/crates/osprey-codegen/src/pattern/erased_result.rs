//! A `Result`-typed arm over a `Result` that was erased before its type was
//! known ([TYPE-ANY-REIFIED]).
//!
//! Such a `Result` (`Error { message: "x" }` passed straight to an `any`)
//! keeps its payload erased. It holds a value of only one of its two type
//! arguments, so the arm selects it by that one: a `Success` whose payload
//! is a `T`, an `Error` whose message is a string when `E` is `string`. The
//! arm is emitted a second time for this shape, after its exact test.
use super::erased::{cast, guard_desc};
use super::nested::{bind, guard, Capture};
use crate::anybox::{open_box, DescKey};
use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::{LType, Value, RESULT_STRUCT};
use crate::result::{load_disc, map_payload, TYPED_ERROR};
use osprey_ast::{MatchArm, Pattern};
use osprey_types::{names, Type};

/// The name and `Result` type of a `name: Result<T, E>` arm.
fn result_arm(cg: &Codegen, pattern: &Pattern) -> Option<(String, Type)> {
    let Pattern::TypeAnnotated { name, ty } = pattern else {
        return None;
    };
    let ty = cg.prog.annotation_type(ty);
    let complete =
        matches!(&ty, Type::Con { name, args } if name == names::RESULT && args.len() == 2);
    complete.then(|| (name.clone(), ty))
}

/// Emit `arm` once more for a `Result` erased with its payload, when it is a
/// `Result`-typed arm.
pub(super) fn open_result_arm(
    cg: &mut Codegen,
    arm: &MatchArm,
    boxed: &Value,
    phi_in: &mut Vec<(Value, String)>,
) -> Result<()> {
    let Some((name, ty)) = result_arm(cg, &arm.pattern) else {
        return Ok(());
    };
    let next = cg.fresh_label();
    let whole = cast_open(cg, boxed, &ty, &next)?;
    let captured = vec![Capture::Value(name, whole)];
    super::finish_checked_arm(cg, arm, phi_in, &next, false, |cg| bind(cg, captured))
}

/// The `Result` of type `ty` built from one erased with its payload, jumping
/// to `failed` unless the payload it holds is of `ty`'s matching argument.
fn cast_open(cg: &mut Codegen, boxed: &Value, ty: &Type, failed: &str) -> Result<Value> {
    let (desc_ptr, payload) = open_box(cg, boxed);
    guard_desc(cg, &desc_ptr, &DescKey::Result, failed)?;
    let block = cg.emit_reg(format!("inttoptr i64 {payload} to {RESULT_STRUCT}*"));
    let erased = Value::result(block, LType::Any);
    let Type::Con { args, .. } = ty else {
        return Ok(erased);
    };
    let [success, error] = args.as_slice() else {
        return Ok(erased);
    };
    guard_error(cg, &erased, error, failed);
    let inner = crate::types::ltype_of(success);
    let rebuilt = map_payload(cg, &erased, inner, |cg, held| {
        cast(cg, &held, success, failed)
    })?;
    Ok(crate::result::typed_result(cg, rebuilt.operand, ty))
}

/// Jump to `failed` when the `Result` is an `Error` whose payload cannot be
/// proved an `error`: a string message proves `string`, and a typed payload
/// erased without its type proves nothing.
fn guard_error(cg: &mut Codegen, erased: &Value, error: &Type, failed: &str) {
    let disc = load_disc(cg, erased);
    let allowed = if error.is_named(names::STRING) {
        cg.emit_reg(format!("icmp ne i8 {disc}, {TYPED_ERROR}"))
    } else {
        cg.emit_reg(format!("icmp eq i8 {disc}, 0"))
    };
    guard(cg, &allowed, failed);
}
