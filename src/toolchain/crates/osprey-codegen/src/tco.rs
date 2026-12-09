//! Checked-add accumulator tail-call optimization (TRMC for non-negative `i64`
//! sums). Converts linear recursion like `1 + collatz(next)` or
//! `add(1, collatz(next))` into a register loop with exact checked-overflow
//! semantics: for non-negative summands `a, b, c >= 0`, `a + (b + c)` overflows
//! `i64` iff `(a + b) + c` does, so left-associating into `%tco.acc` preserves
//! both the value and every `Arith.overflow` trap.

mod scan;
mod self_loop;
pub(crate) use self_loop::{begin_self_tco, try_emit_self_tail_jump, TailState};

use crate::builder::{Codegen, ParamSig};
use crate::error::Result;
use crate::expr::gen_expr;
use crate::llty::{LType, Value};
use osprey_ast::{Expr, MatchArm, Parameter, Pattern};
use std::collections::BTreeSet;

fn is_int_type(ty: &osprey_types::Type) -> bool {
    matches!(ty, osprey_types::Type::Con { name, args } if name == osprey_types::names::INT && args.is_empty())
}

fn is_i64_ltype(ty: LType) -> bool {
    ty == LType::I64
}

fn unwrap_block(mut expr: &Expr) -> &Expr {
    while let Expr::Block {
        statements,
        value: Some(inner),
        ..
    } = expr
    {
        if !statements.is_empty() {
            break;
        }
        expr = inner;
    }
    expr
}

/// True when `fn name(a, b) = a + b` is a pure `i64` checked-addition wrapper.
pub(crate) fn is_add_wrapper(cg: &Codegen, name: &str, params: &[Parameter], body: &Expr) -> bool {
    if params.len() != 2 || !cg.prog.return_type(name).is_some_and(is_int_type) {
        return false;
    }
    if !cg
        .prog
        .param_types(name)
        .is_some_and(|ts| ts.len() == 2 && ts.iter().all(is_int_type))
    {
        return false;
    }
    let Expr::Binary {
        op, left, right, ..
    } = unwrap_block(body)
    else {
        return false;
    };
    if op != "+" {
        return false;
    }
    let [first, second] = params else {
        return false;
    };
    matches!(
        (unwrap_block(left), unwrap_block(right)),
        (Expr::Identifier(l), Expr::Identifier(r))
            if (l == &first.name && r == &second.name)
                || (l == &second.name && r == &first.name)
    )
}

fn references_name(expr: &Expr, name: &str) -> bool {
    let mut idents = BTreeSet::new();
    osprey_ast::freevars::free_idents(expr, &mut idents);
    idents.contains(name)
}

fn is_nonneg_literal(expr: &Expr) -> bool {
    matches!(unwrap_block(expr), Expr::Integer(n) if *n >= 0)
}

fn as_self_call<'a>(expr: &'a Expr, name: &str, arity: usize) -> Option<&'a [Expr]> {
    let Expr::Call {
        function,
        arguments,
        named_arguments,
    } = unwrap_block(expr)
    else {
        return None;
    };
    if !named_arguments.is_empty() || arguments.len() != arity {
        return None;
    }
    matches!(unwrap_block(function), Expr::Identifier(f) if f == name)
        .then_some(arguments.as_slice())
}

fn as_checked_add_self<'a>(
    cg: &Codegen,
    expr: &'a Expr,
    name: &str,
    arity: usize,
) -> Option<(&'a Expr, &'a [Expr])> {
    let (lhs, rhs) = match unwrap_block(expr) {
        Expr::Binary {
            op, left, right, ..
        } if op == "+" => (left.as_ref(), right.as_ref()),
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } if named_arguments.is_empty() => {
            let (Expr::Identifier(callee), [first, second]) =
                (unwrap_block(function), arguments.as_slice())
            else {
                return None;
            };
            if !cg.add_wrappers.contains(callee) {
                return None;
            }
            (first, second)
        }
        _ => return None,
    };
    if is_nonneg_literal(lhs)
        && let Some(args) = as_self_call(rhs, name, arity)
    {
        return Some((lhs, args));
    }
    if is_nonneg_literal(rhs)
        && let Some(args) = as_self_call(lhs, name, arity)
    {
        return Some((rhs, args));
    }
    None
}

fn supported_pattern(pat: &Pattern) -> bool {
    match pat {
        Pattern::Wildcard => true,
        Pattern::Literal(lit) => matches!(lit.as_ref(), Expr::Integer(_) | Expr::Bool(_)),
        _ => false,
    }
}

/// Returns `Some(has_accum)` when every leaf of `expr` is TCO-safe.
fn analyze_expr(cg: &Codegen, expr: &Expr, name: &str, arity: usize) -> Option<bool> {
    let expr = unwrap_block(expr);
    if let Expr::Match { value, arms } = expr {
        if references_name(value, name) || arms.is_empty() {
            return None;
        }
        let mut any_accum = false;
        for arm in arms {
            if !supported_pattern(&arm.pattern) {
                return None;
            }
            any_accum |= analyze_expr(cg, &arm.body, name, arity)?;
        }
        return Some(any_accum);
    }
    if let Some((_, args)) = as_checked_add_self(cg, expr, name, arity) {
        return args
            .iter()
            .all(|a| !references_name(a, name))
            .then_some(true);
    }
    if let Some(args) = as_self_call(expr, name, arity) {
        return args
            .iter()
            .all(|a| !references_name(a, name))
            .then_some(false);
    }
    (is_nonneg_literal(expr) && !references_name(expr, name)).then_some(false)
}

fn eligible(
    cg: &Codegen,
    name: &str,
    parameters: &[Parameter],
    body: &Expr,
    param_sig: &[(ParamSig, Option<String>)],
) -> bool {
    if parameters.is_empty() || cg.value_discarded || !cg.cell_vars.is_empty() {
        return false;
    }
    if !cg.prog.return_type(name).is_some_and(is_int_type) {
        return false;
    }
    let all_i64 = param_sig
        .iter()
        .all(|(pty, _)| is_i64_ltype(pty.ty) && pty.result_inner.is_none() && pty.fiber.is_none());
    all_i64 && analyze_expr(cg, body, name, parameters.len()) == Some(true)
}

struct LoopCtx<'a> {
    name: &'a str,
    arity: usize,
    loop_label: String,
    acc_slot: String,
    param_slots: Vec<String>,
}

fn emit_step(
    cg: &mut Codegen,
    ctx: &LoopCtx<'_>,
    k_expr: Option<&Expr>,
    args: &[Expr],
) -> Result<()> {
    let mut vals = Vec::with_capacity(args.len());
    for a in args {
        vals.push(gen_expr(cg, a)?);
    }
    if let Some(k_expr) = k_expr {
        let k_val = gen_expr(cg, k_expr)?;
        let acc = Value::new(
            cg.emit_reg(format!("load i64, i64* {}", ctx.acc_slot)),
            LType::I64,
        );
        let next = crate::arithmetic::binary(cg, "+", "add", acc, k_val)?;
        cg.emit(format!("store i64 {}, i64* {}", next.operand, ctx.acc_slot));
    }
    for (slot, v) in ctx.param_slots.iter().zip(vals) {
        cg.emit(format!("store i64 {}, i64* {slot}", v.operand));
    }
    cg.emit(format!("br label %{}", ctx.loop_label));
    Ok(())
}

fn emit_base(cg: &mut Codegen, ctx: &LoopCtx<'_>, expr: &Expr) -> Result<()> {
    let acc = Value::new(
        cg.emit_reg(format!("load i64, i64* {}", ctx.acc_slot)),
        LType::I64,
    );
    let res = if matches!(unwrap_block(expr), Expr::Integer(0)) {
        acc
    } else {
        let base = gen_expr(cg, expr)?;
        crate::arithmetic::binary(cg, "+", "add", acc, base)?
    };
    cg.emit(format!("ret i64 {}", res.operand));
    Ok(())
}

fn emit_match(cg: &mut Codegen, ctx: &LoopCtx<'_>, value: &Expr, arms: &[MatchArm]) -> Result<()> {
    let disc = gen_expr(cg, value)?;
    for (idx, arm) in arms.iter().enumerate() {
        let is_last = idx + 1 == arms.len();
        match &arm.pattern {
            Pattern::Wildcard => {
                emit_tco_expr(cg, ctx, &arm.body)?;
                return Ok(());
            }
            Pattern::Literal(lit) => {
                let (ty, rhs) = match lit.as_ref() {
                    Expr::Integer(n) => ("i64", n.to_string()),
                    Expr::Bool(b) => ("i1", if *b { "1" } else { "0" }.to_string()),
                    _ => return Err(unsupported_arm()),
                };
                let cmp = cg.emit_reg(format!("icmp eq {ty} {}, {rhs}", disc.operand));
                let hit = cg.fresh_label();
                let miss = cg.fresh_label();
                cg.emit(format!("br i1 {cmp}, label %{hit}, label %{miss}"));
                cg.start_block(&hit);
                emit_tco_expr(cg, ctx, &arm.body)?;
                cg.start_block(&miss);
                if is_last {
                    cg.emit("unreachable");
                }
            }
            _ => return Err(unsupported_arm()),
        }
    }
    Ok(())
}

/// A match arm `supported_pattern` should have refused reached the loop emitter.
fn unsupported_arm() -> crate::error::CodegenError {
    crate::error::CodegenError::unsupported(
        "tail-call loop: match arm pattern outside supported_pattern",
    )
}

fn emit_tco_expr(cg: &mut Codegen, ctx: &LoopCtx<'_>, expr: &Expr) -> Result<()> {
    let expr = unwrap_block(expr);
    if let Expr::Match { value, arms } = expr {
        return emit_match(cg, ctx, value, arms);
    }
    if let Some((k_expr, args)) = as_checked_add_self(cg, expr, ctx.name, ctx.arity) {
        return emit_step(cg, ctx, Some(k_expr), args);
    }
    if let Some(args) = as_self_call(expr, ctx.name, ctx.arity) {
        return emit_step(cg, ctx, None, args);
    }
    emit_base(cg, ctx, expr)
}

/// Emit `name` as a checked-add accumulator loop when eligible; returns `true`
/// if emitted (caller must not emit the normal body or `finish_function`).
pub(crate) fn try_emit_checked_add_tco(
    cg: &mut Codegen,
    name: &str,
    parameters: &[Parameter],
    body: &Expr,
    param_sig: &[(ParamSig, Option<String>)],
    llvm_params: &[(LType, String)],
) -> Result<bool> {
    if !eligible(cg, name, parameters, body, param_sig) {
        return Ok(false);
    }
    let acc_slot = cg.emit_reg("alloca i64");
    cg.emit(format!("store i64 0, i64* {acc_slot}"));
    let mut param_slots = Vec::with_capacity(parameters.len());
    for (_, reg) in llvm_params {
        let slot = cg.emit_reg("alloca i64");
        cg.emit(format!("store i64 %{reg}, i64* {slot}"));
        param_slots.push(slot);
    }
    let loop_label = cg.fresh_label();
    cg.emit(format!("br label %{loop_label}"));
    cg.start_block(&loop_label);
    for (p, slot) in parameters.iter().zip(&param_slots) {
        let loaded = cg.emit_reg(format!("load i64, i64* {slot}"));
        cg.bind(p.name.clone(), Value::new(loaded, LType::I64));
    }
    let ctx = LoopCtx {
        name,
        arity: parameters.len(),
        loop_label,
        acc_slot,
        param_slots,
    };
    emit_tco_expr(cg, &ctx, body)?;
    cg.finish_function("i64", name, llvm_params);
    Ok(true)
}

#[cfg(test)]
mod tests {
    fn compile(source: &str) -> String {
        let parsed = osprey_syntax::parse_program(source);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        crate::compile_program(&parsed.program).expect("codegen")
    }

    /// The text of the function `header` opens, up to its closing brace.
    fn function_body<'a>(ir: &'a str, header: &str) -> &'a str {
        let from = ir
            .split_once(header)
            .map(|(_, rest)| rest)
            .expect("function present");
        from.split_once("\n}\n")
            .map(|(body, _)| body)
            .expect("function closes")
    }

    #[test]
    fn checked_add_recursion_lowers_to_loop_with_overflow_check() {
        let ir = compile(
            "fn add(a, b) = a + b\n\
             fn steps(n) = match n {\n\
                 1 => 0\n\
                 _ => add(1, steps(n - 1))\n\
             }\n\
             fn main() = print(\"${steps(10)}\")\n",
        );
        let body = function_body(&ir, "define internal i64 @steps(");
        assert!(
            !body.contains("call i64 @steps("),
            "expected loop without recursive self-call:\n{body}"
        );
        assert!(
            body.contains("@llvm.sadd.with.overflow.i64"),
            "expected checked overflow add in accumulator loop:\n{body}"
        );
    }

    #[test]
    fn negative_summand_does_not_trigger_checked_add_tco() {
        let ir = compile(
            "fn down(n) = match n {\n\
                 0 => 0\n\
                 _ => -1 + down(n - 1)\n\
             }\n\
             fn main() = print(\"${down(5)}\")\n",
        );
        let body = function_body(&ir, "define internal i64 @down(");
        assert!(
            body.contains("call i64 @down("),
            "negative summand must stay recursive to preserve overflow semantics:\n{body}"
        );
    }
}
