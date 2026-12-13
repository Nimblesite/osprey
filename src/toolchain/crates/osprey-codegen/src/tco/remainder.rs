//! Hoist the pending abort check before the first taken Wasm remainder iteration.

use super::arith::is_int_type;
use super::{as_self_call, unwrap_block};
use crate::builder::Codegen;
use crate::effects::FnAbortAbi;
use osprey_ast::{Expr, Pattern};

pub(super) fn prepare(
    cg: &mut Codegen,
    name: &str,
    params: &[String],
    body: &Expr,
) -> Option<String> {
    if !cg.abort_mod.wasm_abort_target_global
        || cg.abort.abi != FnAbortAbi::WasmGlobal
        || cg.abort_mod.has_timed_spawn
        || cg.abort_mod.arith_trace_file.is_some()
        || !cg.prog.return_type(name).is_some_and(is_int_type)
        || !cg
            .prog
            .param_types(name)
            .is_some_and(|types| types.iter().all(is_int_type))
    {
        return None;
    }
    let [dividend, divisor] = params else {
        return None;
    };
    let wrapper = recognize(name, dividend, divisor, body)?;
    if !cg.arith_summaries.rem_wrappers.contains(wrapper) || cg.is_local_binding(wrapper) {
        return None;
    }
    let initial_divisor = cg.lookup(divisor)?.operand;
    emit_first_trip_guard(cg, &initial_divisor);
    Some(wrapper.to_owned())
}

fn recognize<'a>(name: &str, dividend: &str, divisor: &str, body: &'a Expr) -> Option<&'a str> {
    let Expr::Match { value, arms } = unwrap_block(body) else {
        return None;
    };
    let [zero, step] = arms.as_slice() else {
        return None;
    };
    if !identifies(value, divisor)
        || !matches!(&zero.pattern, Pattern::Literal(value) if matches!(value.as_ref(), Expr::Integer(0)))
        || !identifies(&zero.body, dividend)
        || !matches!(step.pattern, Pattern::Wildcard)
    {
        return None;
    }
    let [next_dividend, next_divisor] = as_self_call(&step.body, name, 2)? else {
        return None;
    };
    if !identifies(next_dividend, divisor) {
        return None;
    }
    remainder_wrapper(next_divisor, dividend, divisor)
}

fn remainder_wrapper<'a>(expr: &'a Expr, dividend: &str, divisor: &str) -> Option<&'a str> {
    let Expr::Call {
        function,
        arguments,
        named_arguments,
    } = unwrap_block(expr)
    else {
        return None;
    };
    let (Expr::Identifier(wrapper), [left, right]) = (unwrap_block(function), arguments.as_slice())
    else {
        return None;
    };
    (named_arguments.is_empty() && identifies(left, dividend) && identifies(right, divisor))
        .then_some(wrapper.as_str())
}

fn identifies(expr: &Expr, name: &str) -> bool {
    matches!(unwrap_block(expr), Expr::Identifier(symbol) if symbol == name)
}

fn emit_first_trip_guard(cg: &mut Codegen, initial_divisor: &str) {
    let taken = cg.emit_reg(format!("icmp ne i64 {initial_divisor}, 0"));
    let join = cg.open_guard(&taken);
    crate::effects::check_after_call(cg);
    cg.emit(format!("br label %{join}"));
    cg.start_block(&join);
}

pub(crate) fn is_loop_step(cg: &Codegen, callee: &str) -> bool {
    cg.tail
        .active
        .as_ref()
        .and_then(|state| state.wasm_remainder.as_deref())
        == Some(callee)
}
