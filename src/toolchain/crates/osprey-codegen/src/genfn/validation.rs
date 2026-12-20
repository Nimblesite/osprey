//! Immediate matches of scalar validators in inlined binds (#512).
//! A check returns the input scalar or a static error. Neither arm
//! retains the Result itself [ERR-PAYLOAD] [GC-ARC-PERCEUS].
use super::{gen_expr, Codegen, Expr, Parameter, Result, Value};
use crate::tco::unwrap_block;
use osprey_ast::{MatchArm, Pattern};

fn payload<'a>(arms: &'a [MatchArm], ok: bool, variant: &str) -> Option<&'a Expr> {
    let arm = arms.iter().find(|arm| matches!(&arm.pattern, Pattern::Literal(lit) if matches!(lit.as_ref(),Expr::Bool(b) if *b == ok)))?;
    let Expr::TypeConstructor { name, fields, .. } = unwrap_block(&arm.body) else {
        return None;
    };
    let [field] = fields.as_slice() else {
        return None;
    };
    (name == variant).then_some(&field.value)
}

pub(crate) fn record(cg: &mut Codegen, name: &str, params: &[Parameter], body: &Expr) {
    let [param] = params else { return };
    let Expr::Match { value, arms } = unwrap_block(body) else {
        return;
    };
    if arms.len() == 2
        && let Some(Expr::Identifier(id)) = payload(arms, true, "Success")
        && id == &param.name
        && let Some(Expr::Str(reason)) = payload(arms, false, "Error")
        && let Some([ty]) = cg.prog.param_types(name)
        && crate::types::ltype_of(ty) == crate::llty::LType::F64
        && pure_guard(cg, value, id)
    {
        drop(cg.validators.insert(
            name.into(),
            (id.clone(), value.as_ref().clone(), reason.clone()),
        ));
    }
}

fn consumes(body: &Expr, param: &str) -> bool {
    let Expr::Match { value, arms } = unwrap_block(body) else {
        return false;
    };
    matches!(value.as_ref(),Expr::Identifier(id) if id == param)
        && arms.len() == 2 && arms.iter().all(|arm| {
            matches!(&arm.pattern,Pattern::Constructor {name,..} if name == "Success" || name == "Error")
                && !crate::monofn::calls_itself(param,&arm.body)
        })
}

pub(super) fn matched(
    cg: &mut Codegen,
    body: &Expr,
    param: &str,
    arg: &Expr,
) -> Result<Option<Value>> {
    let Some((name, input)) = unary(arg) else {
        return Ok(None);
    };
    let Some((binding, predicate, reason)) = cg.validators.get(name) else {
        return Ok(None);
    };
    if cg.ownership.on || cg.is_local_binding(name) || !consumes(body, param) {
        return Ok(None);
    }
    let (binding, predicate, reason) = (binding.clone(), predicate.clone(), reason.clone());
    let input = gen_expr(cg, input)?;
    let input = crate::cast::coerce_to(cg, input, crate::llty::LType::F64)?;
    let ok = cg.with_file_scope(|cg| {
        cg.within_source_function(name, |cg| {
            cg.bind(binding, input.clone());
            gen_expr(cg, &predicate)
        })
    })?;
    Ok(Some(crate::result::local_check(
        cg,
        &input,
        &ok.operand,
        &reason,
    )))
}

/// Only inline comparisons and boolean combinations over the argument.
/// Calls with effects, captures and user-defined helpers keep their ABI.
fn pure_guard(cg: &Codegen, expr: &Expr, param: &str) -> bool {
    match expr {
        Expr::Float(_) | Expr::Bool(_) => true,
        Expr::Identifier(id) => id == param,
        Expr::Binary {
            op, left, right, ..
        } => {
            matches!(
                op.as_str(),
                "&&" | "||" | "==" | "!=" | "<" | "<=" | ">" | ">="
            ) && pure_guard(cg, left, param)
                && pure_guard(cg, right, param)
        }
        Expr::Call {
            arguments,
            named_arguments,
            ..
        } => {
            crate::expr::callee_name(expr) == Some("abs")
                && !crate::builtin_values::shadowed(cg, "abs")
                && named_arguments.is_empty()
                && matches!(arguments.as_slice(),[arg] if pure_guard(cg,arg,param))
        }
        _ => false,
    }
}

fn unary(arg: &Expr) -> Option<(&str, &Expr)> {
    let Expr::Call {
        arguments,
        named_arguments,
        ..
    } = arg
    else {
        return None;
    };
    let [input] = arguments.as_slice() else {
        return None;
    };
    named_arguments
        .is_empty()
        .then_some((crate::expr::callee_name(arg)?, input))
}
