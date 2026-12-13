//! Generic-effect support: a generic effect's operations keep ONE erased ABI
//! program-wide (every type-parameter slot travels as a boxed `i64`), so the
//! C runtime's name-keyed handler stack needs no changes. Perform sites box
//! erased arguments and unbox erased results against the operation signature
//! inference resolved for that site; handler arms do the inverse at entry and
//! return. Implements [EFFECTS-GENERIC-RUNTIME].

use crate::builder::Codegen;
use crate::conv::box_to_i64;
use crate::effects::unbox_coro_value;
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};
use crate::types::{ltype_of, owner_name, result_inner};
use osprey_ast::Position;
use osprey_types::{HandlerSite, PerformSite, Type};

/// The instantiation inference resolved for the `perform` at `position`.
pub(crate) fn site_perform_op(cg: &Codegen, position: Option<Position>) -> Result<PerformSite> {
    site_ops(
        &cg.prog.performs,
        position,
        "perform is missing its checked operation signature",
    )
}

/// The instantiation inference resolved for the `handle` at `position`.
pub(crate) fn site_handler_ops(cg: &Codegen, position: Option<Position>) -> Result<HandlerSite> {
    site_ops(
        &cg.prog.handler_ops,
        position,
        "handler is missing its checked operation signatures",
    )
}

/// The signatures inference recorded for the site at `position`, or the error a
/// site the checker never saw must report.
fn site_ops<T: Clone>(
    table: &std::collections::HashMap<(u32, u32), T>,
    position: Option<Position>,
    missing: &str,
) -> Result<T> {
    position
        .and_then(|p| table.get(&(p.line, p.column)).cloned())
        .ok_or_else(|| CodegenError::invalid(missing))
}

/// The runtime handler-stack key for an effect instantiation: a generic
/// effect's RESOLVED type arguments are mangled into the name
/// (`Stash$int`), so a handler only satisfies performs of the SAME
/// instantiation — a mismatch fails loudly as an unhandled effect instead of
/// type-confusing values. Unresolved instantiations are rejected. The C
/// runtime treats keys as opaque strings. Implements
/// [EFFECTS-GENERIC-RUNTIME].
pub(crate) fn runtime_effect_key(cg: &Codegen, effect: &str, args: &[Type]) -> Result<String> {
    if args.iter().any(osprey_types::has_type_var) {
        return Err(CodegenError::invalid(format!(
            "effect `{effect}` has unresolved type arguments; specialize its operation before lowering"
        )));
    }
    if args.is_empty() {
        return Ok(effect.to_string());
    }
    let is_nullary_record = |name: &str| {
        cg.prog
            .ctors
            .get(name)
            .is_some_and(|ctor| ctor.owner_is_record && ctor.type_params.is_empty())
    };
    let rendered: Vec<String> = args
        .iter()
        .map(|ty| osprey_types::effect_instance_key(ty, &is_nullary_record))
        .collect();
    Ok(format!("{effect}${}", rendered.join("$")))
}

/// Adapt a value to an erased operation slot's resolved semantic type without
/// boxing it yet. Keeping this separate lets escaping handler returns retain the
/// adapted value itself, including a newly-created `Success` block.
pub(crate) fn adapt_erased(cg: &mut Codegen, value: Value, resolved: &Type) -> Result<Value> {
    let signature = crate::builder::ParamSig::of(&cg.prog, resolved);
    crate::cast::coerce_semantic_param(cg, value, &signature)
}

/// Box a value crossing an erased operation slot without losing a `Result`.
/// Floats bitcast (never `fptosi`) and pointers/strings use `ptrtoint`.
pub(crate) fn box_erased(cg: &mut Codegen, value: Value, resolved: &Type) -> Result<Value> {
    let value = adapt_erased(cg, value, resolved)?;
    Ok(box_raw_value(cg, value))
}

/// Box a codegen value exactly as represented, including the complete Result
/// block when present.
pub(crate) fn box_raw_value(cg: &mut Codegen, value: Value) -> Value {
    box_to_i64(cg, value)
}

/// Unbox an erased operation slot's `i64` to the type inference resolved for
/// this site, re-tagging nominal aggregates with their owner so field access
/// and pattern matching recover their layout.
pub(crate) fn unbox_erased(cg: &mut Codegen, raw: &str, resolved: &Type) -> Value {
    let target = ltype_of(resolved);
    let value = unbox_coro_value(cg, raw, target, result_inner(resolved));
    if value.osp_ty.is_none() && target == LType::Ptr {
        return value.with_owner(owner_name(&cg.prog, resolved));
    }
    value
}
