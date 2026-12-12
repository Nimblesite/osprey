//! A `Result`-typed arm over a `Result` that was erased before its type was
//! known ([TYPE-ANY-REIFIED]).
//!
//! Such a `Result` (`Failure { error: "x" }` passed straight to an `any`)
//! keeps its payload erased. It holds a value of only one of its two type
//! arguments, so the arm selects it by that one: a `Success` whose payload
//! is a `T`, an `Error` whose message is a string when `E` is `string`.
use super::erased::{cast, guard_desc, payload_value};
use super::nested::guard;
use crate::anybox::{open_box, DescKey};
use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::{LType, Value, RESULT_STRUCT};
use crate::result::{load_disc, map_payload, TYPED_ERROR};
use osprey_types::{names, Type};

/// Whether `ty` is a complete `Result<T, E>`.
pub(super) fn is_result(ty: &Type) -> bool {
    matches!(ty, Type::Con { name, args } if name == names::RESULT && args.len() == 2)
}

/// The `Result` of type `ty` a box holds: its payload when the descriptor
/// `proved` it exactly, else one rebuilt from a `Result` erased with its
/// payload. Every checked capture comes here, so a nested or or-pattern arm
/// selects an open `Result` exactly as a top-level arm does.
pub(super) fn exact_or_open(
    cg: &mut Codegen,
    boxed: &Value,
    (proved, payload, key): (&str, &str, &DescKey),
    ty: &Type,
    failed: &str,
) -> Result<Value> {
    let exact = cg.fresh_label();
    let open = cg.fresh_label();
    let join = cg.fresh_label();
    cg.emit(format!("br i1 {proved}, label %{exact}, label %{open}"));
    cg.start_block(&exact);
    let held = payload_value(cg, key, payload, ty);
    let from_exact = cg.cur_block().to_string();
    cg.emit(format!("br label %{join}"));
    cg.start_block(&open);
    let rebuilt = cast_open(cg, boxed, ty, failed)?;
    let from_open = cg.cur_block().to_string();
    cg.emit(format!("br label %{join}"));
    cg.start_block(&join);
    let merged = cg.emit_reg(format!(
        "phi {} [ {}, %{from_exact} ], [ {}, %{from_open} ]",
        held.llvm_ty(),
        held.operand,
        rebuilt.operand
    ));
    let mut whole = held;
    whole.operand = merged;
    Ok(whole)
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
