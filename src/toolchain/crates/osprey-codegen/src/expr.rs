//! Expression lowering — the type-driven walk dispatching on each AST node.
//! Every node returns a [`Value`] carrying its LLVM type, seeded by inference
//! (`osprey-types`) for the things a local walk cannot know: function parameter
//! and return types. Unsupported nodes fail loudly via
//! [`CodegenError::Unsupported`] rather than miscompiling.

use crate::builder::{Codegen, FnSig};
use crate::conv::as_i1;
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};
use crate::runtime::{gen_print, to_string_value};
use osprey_ast::{Expr, InterpolatedPart, NamedArgument, Parameter, Position, Stmt};

mod operators;
pub(crate) use operators::gen_comparison;
use operators::{checked_intrinsic, gen_binary, gen_checked_arith, gen_unary};
mod calls;
pub(crate) use calls::{callee_name, unapplied, with_application};
use calls::{gen_call_tail, gen_method_call};
mod lambdas;
use lambdas::{apply_bound_lambda, apply_lambda, with_lambda_captures};
pub(crate) use lambdas::{
    apply_fold_lambda_values, apply_lambda_values, concrete_lambda_type, eval_scoped_body,
    fit_lambda_return, inline_sig, reduce_lambda, LambdaArg,
};
mod arguments;
pub(crate) use arguments::{call_with_values, has_value_form};
use arguments::{eval_arg, gen_user_call};

mod block;
mod identifier;
pub(crate) use block::{gen_block_with, gen_body};

/// The Osprey type an expression has before it is generated, where the
/// checker published it or the expression's form decides it; `None` when
/// only generating the value can tell.
pub(crate) fn static_type(cg: &Codegen, expr: &Expr) -> Option<osprey_types::Type> {
    let scalar = |name: &str| Some(osprey_types::Type::con(name, Vec::new()));
    match expr {
        Expr::Integer(_) => scalar(osprey_types::names::INT),
        Expr::Float(_) => scalar(osprey_types::names::FLOAT),
        Expr::Bool(_) => scalar(osprey_types::names::BOOL),
        Expr::Str(_) | Expr::InterpolatedStr(_) => scalar(osprey_types::names::STRING),
        Expr::Call { function, .. } => call_return_type(cg, function),
        // An inline generic constructor carries no published type; its fields
        // fix it, so `Some { value: Dark }` renders and compares as
        // `Option<Shade>`, not with an untyped payload word (#669).
        Expr::TypeConstructor { .. } => crate::structural_equals::operand_type(cg, expr),
        Expr::List(_, position) => list_type(cg, *position),
        Expr::Perform { position, .. } => position
            .and_then(|p| cg.prog.performs.get(&(p.line, p.column)))
            .map(|site| site.op.ret.clone()),
        _ => None,
    }
}

fn call_return_type(cg: &Codegen, function: &Expr) -> Option<osprey_types::Type> {
    match cg.callee_fn_type(function)? {
        osprey_types::Type::Fun { ret, .. } => Some(*ret),
        _ => None,
    }
}

/// A list literal's type, from the element type inference published for it.
fn list_type(cg: &Codegen, position: Option<Position>) -> Option<osprey_types::Type> {
    cg.prog
        .list_elem_type(cg.source_function.as_deref(), position)
        .cloned()
        .map(|element| osprey_types::Type::con(osprey_types::names::LIST, vec![element]))
}

pub(crate) fn gen_expr(cg: &mut Codegen, expr: &Expr) -> Result<Value> {
    osprey_ast::with_stack(|| {
        let inferred = static_type(cg, expr);
        let folded = osprey_types::fold_arithmetic(expr).map_err(CodegenError::invalid)?;
        let enclosing = std::mem::replace(&mut cg.expression_type, inferred.clone());
        let lowered = folded.as_ref().map_or(expr, |value| value);
        let discarded = cg.value_discarded && hands_on(lowered);
        let value = cg.discarding(discarded, |cg| gen_expr_raw(cg, lowered));
        cg.expression_type = enclosing;
        let mut value = value?;
        match inferred {
            // A diverging value keeps its marker so every join drops it,
            // whatever type the checker gave the call ([TYPE-NEVER-BOTTOM]).
            _ if value.is_never() => {}
            // A constructor built here knows the type of every value in it, a
            // function's too, which its fields as written do not say.
            Some(ty) if !osprey_types::has_type_var(&ty) => {
                let made = matches!(expr, Expr::TypeConstructor { .. });
                let exact = value.exact().filter(|_| made).cloned();
                value.inferred_type = Some(exact.unwrap_or(ty));
            }
            // A half-known type says what kind of block the value is, and what the
            // value is once it becomes an `any` ([TYPE-ANY-REIFIED]).
            Some(ty) => value.fill_type(&cg.prog, ty),
            _ => {}
        }
        Ok(value)
    })
}

/// Whether the value of `expr` is the value of an expression inside it, which is
/// then discarded with it. Every other expression uses what its parts give: a
/// call its arguments, an operator its operands.
const fn hands_on(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::Match { .. }
            | Expr::Block { .. }
            | Expr::Handler { .. }
            | Expr::Mask { .. }
            | Expr::TypeApply { .. }
    )
}

/// A spawned fiber, typed for a conversion to `any` by what it runs
/// ([TYPE-ANY-REIFIED]).
fn spawned(cg: &mut Codegen, body: &Expr, deadline: Option<&Expr>) -> Result<Value> {
    let element =
        static_type(cg, body).map(|elem| osprey_types::Type::fiber(elem, deadline.is_some()));
    let mut fiber = crate::fiber::gen_spawn(cg, body, deadline)?;
    if let Some(ty) = element {
        fiber.fill_type(&cg.prog, ty);
    }
    Ok(fiber)
}

fn with_position<T>(
    cg: &mut Codegen,
    position: Option<Position>,
    emit: impl FnOnce(&mut Codegen) -> T,
) -> T {
    let prev = cg.abort_mod.trace_pos;
    if position.is_some() {
        cg.abort_mod.trace_pos = position;
    }
    let res = emit(cg);
    cg.abort_mod.trace_pos = prev;
    res
}

fn gen_handler_expr(
    cg: &mut Codegen,
    expr: &Expr,
    is_tail: crate::tco::TailPosition,
) -> Result<Value> {
    let Expr::Handler {
        effect,
        arms,
        return_clause,
        finally,
        body,
        position,
        ..
    } = expr
    else {
        return Err(CodegenError::invalid("expected handler expression"));
    };
    with_position(cg, *position, |cg| {
        crate::effects::gen_handler(
            cg,
            effect,
            arms,
            body,
            crate::effects::Clauses {
                return_clause: return_clause.as_deref(),
                cleanup: finally.as_deref(),
                last: is_tail.last,
            },
            *position,
        )
    })
}

fn gen_expr_raw(cg: &mut Codegen, expr: &Expr) -> Result<Value> {
    let is_tail = std::mem::take(&mut cg.tail.position);
    match expr {
        Expr::Integer(n) => Ok(Value::new(n.to_string(), LType::I64)),
        Expr::Float(f) => Ok(Value::new(fmt_double(*f), LType::F64)),
        Expr::Bool(b) => Ok(Value::new(if *b { "1" } else { "0" }, LType::I1)),
        Expr::Str(s) => Ok(cg.string_constant(s)),
        Expr::InterpolatedStr(parts) => gen_interpolation(cg, parts),
        Expr::Identifier(name) => identifier::r#gen(cg, name),
        Expr::TypeApply {
            function, position, ..
        } => match crate::builtin_values::intrinsic_value(cg, function, *position) {
            Some(value) => value,
            None => with_application(cg, function, *position, |cg| {
                cg.tail.position = is_tail;
                gen_expr(cg, function)
            }),
        },
        Expr::Binary {
            op,
            left,
            right,
            position,
        } => with_position(cg, *position, |cg| gen_binary(cg, expr, op, left, right)),
        Expr::Unary { op, operand } => gen_unary(cg, op, operand),
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } => {
            if is_tail.own
                && crate::tco::try_emit_self_tail_jump(cg, function, arguments, named_arguments)?
            {
                return Ok(Value::unit());
            }
            gen_call_tail(cg, function, arguments, named_arguments, is_tail)
        }
        Expr::MethodCall {
            target,
            method,
            arguments,
            named_arguments,
        } => gen_method_call(cg, target, method, arguments, named_arguments),
        Expr::Match { value, arms } => crate::pattern::gen_match_tail(cg, value, arms, is_tail),
        Expr::Block {
            statements,
            value,
            position,
        } => block::gen_block_tail(cg, statements, value.as_deref(), *position, is_tail),
        Expr::TypeConstructor {
            name,
            type_args,
            fields,
        } => crate::aggregate::gen_constructor(cg, name, type_args, fields),
        Expr::Update { record, fields } => crate::aggregate::gen_update(cg, record, fields),
        Expr::FieldAccess { target, field } => {
            crate::aggregate::gen_field_access(cg, target, field)
        }
        Expr::Object(fields) => crate::aggregate::gen_object(cg, fields),
        Expr::List(elements, position) => crate::listlit::gen_list(cg, elements, *position),
        Expr::Map(entries) => crate::collections::gen_map_literal(cg, entries),
        Expr::Index { target, index } => crate::listlit::gen_index(cg, target, index),
        Expr::Spawn { body, deadline } => spawned(cg, body, deadline.as_deref()),
        Expr::Await(e) => crate::fiber::gen_await(cg, e),
        Expr::Yield(e) => crate::fiber::gen_yield(cg, e.as_deref()),
        Expr::Send { channel, value } => crate::fiber::gen_send(cg, channel, value),
        Expr::Recv(e) => crate::fiber::gen_recv(cg, e),
        Expr::Select { operations, arms } => crate::fiber::gen_select(cg, operations, arms),
        Expr::Perform {
            effect,
            operation,
            arguments,
            position,
            ..
        } => crate::effects::gen_perform(cg, effect, operation, arguments, *position),
        Expr::Handler { .. } => gen_handler_expr(cg, expr, is_tail),
        Expr::Resume(value) => crate::effects::gen_resume(cg, value.as_deref(), is_tail.own),
        Expr::Mask {
            effect,
            body,
            position,
        } => crate::effects::gen_mask(cg, effect, body, *position, is_tail.last),
        Expr::Instance { .. } => Ok(crate::effects::gen_instance(cg)),
        // A lambda in plain value position (returned, block tail, stored in a
        // field) becomes a closure cell, typed by inference.
        Expr::Lambda {
            parameters,
            body,
            position,
            ..
        } => crate::closure::lambda_value(cg, parameters, body, *position),
        Expr::Path(_) => Err(CodegenError::unsupported("expression")),
    }
}

/// A top-level function's RAW code pointer (`i8*`) — exclusively for C-runtime
/// callback slots (`spawnProcess`/`spawnArgv`/`httpListen` handlers via
/// `extern_call`),
/// where the C side calls back through a plain function-pointer cast and a
/// closure cell would be jumped into as code. The source type of the bitcast is
/// the function's exact emitted signature — built the same way
/// `gen_function`/`coerce_return` spelled its `define` — so the cast is
/// well-typed. Mirrors the handler-pointer bitcast in `effects::gen_perform`.
pub(crate) fn fn_pointer(cg: &mut Codegen, name: &str) -> Value {
    let fty = fn_ptr_type(cg, name);
    let reg = cg.emit_reg(format!("bitcast {fty} @{name} to i8*"));
    Value::new(reg, LType::Ptr)
}

/// The raw code pointer of an emitted callback INSTANTIATION
/// ([`crate::monofn::specialize_callback`]). The instantiation was emitted at
/// the builtin's declared callback type, so that type — not the generic
/// original's — is what spells the bitcast.
pub(crate) fn mono_fn_pointer(
    cg: &mut Codegen,
    symbol: &str,
    declared: &(Vec<osprey_types::Type>, osprey_types::Type),
) -> Value {
    let (param_types, ret_type) = declared;
    let params = crate::llty::comma_join(param_types, |t| {
        crate::builder::ParamSig::of(&cg.prog, t).ty.to_string()
    });
    let ret = crate::llty::ret_spelling(
        crate::types::ltype_of(ret_type),
        crate::types::result_inner(ret_type),
    );
    let reg = cg.emit_reg(format!("bitcast {ret} ({params})* @{symbol} to i8*"));
    Value::new(reg, LType::Ptr)
}

/// The LLVM function-pointer type spelling for a top-level function, e.g.
/// `i64 (i64, i64, i8*)*` — return type (a `{ T, i8 }*` Result block, or the
/// inferred scalar; `Unit` rides as `i64`) then its parameter type list.
fn fn_ptr_type(cg: &Codegen, name: &str) -> String {
    let (ret, params) = fn_ptr_parts(cg, name);
    format!("{ret} ({params})*")
}

/// The return and comma-joined parameter spellings of `name`'s LLVM function type.
pub(crate) fn fn_ptr_parts(cg: &Codegen, name: &str) -> (String, String) {
    let params = crate::llty::comma_join(&cg.fn_param_ltypes(name).unwrap_or_default(), |t| {
        t.to_string()
    });
    (cg.fn_ret_spelling(name), params)
}

/// LLVM requires a decimal point or exponent in a `double` literal; render a
/// whole number as `N.0`.
fn fmt_double(f: f64) -> String {
    if f.is_finite() && f.fract() == 0.0 {
        format!("{f:.1}")
    } else {
        // Hex float is the exact, locale-free spelling LLVM accepts.
        format!("0x{:016X}", f.to_bits())
    }
}

/// Collect the string operands in evaluation order. Adjacent literal fragments
/// form one constant, even when the parser splits an escape into its own part.
fn gen_interpolation(cg: &mut Codegen, parts: &[InterpolatedPart]) -> Result<Value> {
    let parts: Vec<&InterpolatedPart> = parts
        .iter()
        .filter(|part| !matches!(part, InterpolatedPart::Text(t) if t.is_empty()))
        .collect();
    let mut operands = Vec::new();
    let mut idx = 0;
    while let Some(part) = parts.get(idx).copied() {
        let mut rendered = matches!(part, InterpolatedPart::Text(_));
        let value = match part {
            InterpolatedPart::Text(text) => {
                let mut joined = text.clone();
                while let Some(InterpolatedPart::Text(next)) = parts.get(idx + 1).copied() {
                    joined.push_str(next);
                    idx += 1;
                }
                cg.string_constant(&joined)
            }
            InterpolatedPart::Expr(expr) => {
                let value = gen_expr(cg, expr)?;
                rendered = !cg.ownership.on && value.ty != LType::Str;
                let string_val = to_string_value(cg, value)?;
                let later: Vec<&Expr> = parts
                    .get(idx + 1..)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|p| match p {
                        InterpolatedPart::Expr(e) => Some(e),
                        InterpolatedPart::Text(_) => None,
                    })
                    .collect();
                crate::arc::guard_cell_before_effect(cg, expr, &string_val, &later);
                string_val
            }
        };
        idx += 1;
        // A string segment may be borrowed (an extern's buffer, a field), and
        // under ownership a rendered bool or Result may borrow its string too:
        // concatenation gives a single such segment its own storage.
        if operands.is_empty() && idx == parts.len() && rendered {
            return Ok(value);
        }
        operands.push(value.operand);
    }
    Ok(crate::runtime::concat_strings(cg, &operands))
}

pub(crate) fn first_arg<'a>(arguments: &'a [Expr], named: &'a [NamedArgument]) -> Option<&'a Expr> {
    arguments
        .first()
        .or_else(|| named.first().map(|n| &n.value))
}

/// A call's argument expressions in call order — positional, or named in written
/// order — for callees with a fixed parameter list (runtime builtins, indirect
/// calls) that bind by position rather than reordering by parameter name.
pub(crate) fn arg_exprs<'a>(args: &'a [Expr], named: &'a [NamedArgument]) -> Vec<&'a Expr> {
    args.iter().chain(named.iter().map(|n| &n.value)).collect()
}
