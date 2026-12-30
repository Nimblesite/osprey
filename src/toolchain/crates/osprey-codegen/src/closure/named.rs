//! A top-level function used as a value: its constant cell, or a specialised copy of a generic one
//! [TYPE-FN-CLOSURE] [TYPE-GENERICS-APPLY].

use super::{emit_closure_keyed, fnptr_const, ret_as_sig, returned, specialisation_key, spelling};
use crate::builder::{Codegen, FnSig};
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};
use osprey_ast::{Expr, Parameter, Position};

/// A top-level function used as an Osprey function value: emit (once per
/// module) a forwarder that drops the env argument and tail-calls the real
/// function, plus a constant cell pointing at it.
pub(crate) fn named_fn_cell(cg: &mut Codegen, name: &str) -> Result<Value> {
    if let Some((parameters, body, position)) = cg.fn_defs.get(name).cloned() {
        return cg.within_source_function(name, |cg| {
            specialized_named_cell(cg, name, &parameters, &body, position)
        });
    }
    let cell = match cg.fnval_cells.get(name) {
        Some(g) => g.clone(),
        None => emit_forwarder(cg, name)?,
    };
    let mut value = shared_cell(cg, &cell);
    value.inferred_type = cg.callee_fn_type(&Expr::Identifier(name.to_owned()));
    Ok(value)
}

/// The value of the constant cell `cell`: it is never freed, so it carries no
/// reference to count or own [GC-ARC-PERCEUS].
pub(crate) fn shared_cell(cg: &mut Codegen, cell: &str) -> Value {
    let reg = cg.emit_reg(format!("bitcast {{ i8* }}* {cell} to i8*"));
    cg.mark_rodata(&reg);
    Value::new(reg, LType::Ptr)
}

fn specialized_named_cell(
    cg: &mut Codegen,
    name: &str,
    parameters: &[Parameter],
    body: &Expr,
    position: Option<Position>,
) -> Result<Value> {
    let ty = specialized_type(cg, name).ok_or_else(|| {
        CodegenError::unsupported(format!("the generic function `{name}` as a function value"))
    })?;
    let sig = Codegen::fn_value_sig(&cg.prog, &ty)
        .ok_or_else(|| CodegenError::invalid("function value has no signature"))?;
    let key = format!("{}|{ty:?}", specialisation_key(name, &sig));
    let mut value = cg.with_file_scope(|cg| {
        emit_closure_keyed(cg, parameters, body, &sig, Some(key), position, Some(name))
    });
    value.inferred_type = Some(ty);
    Ok(value)
}

/// The type at which the generic function `name` is specialised as a value: its
/// type here, or else the one that its binding has. A part that nothing in the
/// program decides holds no value and takes `Unit`.
fn specialized_type(cg: &Codegen, name: &str) -> Option<osprey_types::Type> {
    let here = cg.callee_fn_type(&Expr::Identifier(name.to_owned()));
    let concrete = |ty: &osprey_types::Type| crate::types::fn_value_concrete(ty);
    here.clone()
        .filter(concrete)
        .or_else(|| selected_type(cg, name))
        .or_else(|| {
            here.map(|ty| cg.prog.undecided_as_unit(&ty))
                .filter(concrete)
        })
}

/// The checked type of the binding whose initializer selects `name` as a
/// value (`f = if flag => id else id`): a generic function is specialised at
/// it (#670).
fn selected_type(cg: &Codegen, name: &str) -> Option<osprey_types::Type> {
    cg.expected_lambda
        .as_ref()
        .filter(|expected| expected.functions.iter().any(|f| f == name))
        .map(|expected| expected.ty.clone())
}

/// Emit `@__fnval_{name}` (env-dropping forwarder) and its constant cell;
/// register and return the cell's global name. The cell exposes the canonical
/// value ABI ([`Codegen::fn_value_sig`]); inside, the real function is called
/// with its own emitted ABI and the complete return value preserved.
/// A forwarder's parameters, its environment first, and their values.
fn forwarded_params(sig: &FnSig) -> (Vec<(LType, String)>, Vec<Value>) {
    let mut params = vec![(LType::Ptr, String::from("__env"))];
    let mut values = Vec::with_capacity(sig.0.len());
    for (i, t) in sig.0.iter().enumerate() {
        let reg = crate::llty::param_register(i);
        values.push(Value::new(format!("%{reg}"), t.ty));
        params.push((t.ty, reg));
    }
    (params, values)
}

fn emit_forwarder(cg: &mut Codegen, name: &str) -> Result<String> {
    let sig = named_fn_sig(cg, name)
        .ok_or_else(|| CodegenError::invalid(format!("`{name}` has no resolved signature")))?;
    let real_ret = cg.foreign_return(name);
    let (ret_spelling, _) = spelling(&sig);
    let fwd = format!("__fnval_{name}");
    let saved = cg.enter_nested_fn();
    cg.abort.set_param(!crate::effects::is_wasm(cg));
    let (params, arg_vals) = forwarded_params(&sig);
    crate::effects::ask(cg);
    let emitted = match crate::c_struct::emit_extern_call(cg, name, &arg_vals) {
        Ok(Some(rv)) => ret_as_sig(cg, rv, &sig),
        Ok(None) => emit_standard_forwarder_body(cg, name, &sig, &real_ret, &arg_vals),
        Err(err) => Err(err),
    };
    cg.exit_nested_fn(saved, &ret_spelling, &fwd, &params);
    emitted?;
    let g = format!("@__fnval_cell_{name}");
    let fnptr = fnptr_const(cg, &fwd, &sig);
    cg.add_global(format!(
        "{g} = private unnamed_addr constant {{ i8* }} {{ i8* {fnptr} }}"
    ));
    drop(cg.fnval_cells.insert(name.to_string(), g.clone()));
    Ok(g)
}

/// Declare `name`, unless this module defines it.
fn declare_foreign(cg: &mut Codegen, name: &str, sig: &FnSig, real_ret: &str) {
    if !cg.fn_params.contains_key(name) {
        let parameters = crate::llty::comma_join(&sig.0, |slot| {
            cg.foreign_parameter(name, &Value::new("", slot.ty))
        });
        cg.add_extern(format!("declare {real_ret} @{name}({parameters})"));
    }
}

fn emit_standard_forwarder_body(
    cg: &mut Codegen,
    name: &str,
    sig: &FnSig,
    real_ret: &str,
    arg_vals: &[Value],
) -> Result<()> {
    declare_foreign(cg, name, sig, real_ret);
    let abi = crate::effects::user_fn_abort_abi(cg, name);
    let callee = crate::effects::callee_symbol(cg, name);
    let mut typed = Vec::new();
    if abi == crate::effects::FnAbortAbi::CtxParam {
        typed.push(String::from("i8* %__ctx"));
    }
    for v in arg_vals {
        typed.push(format!("{} {}", cg.foreign_parameter(name, v), v.operand));
    }
    let needs_check = matches!(
        abi,
        crate::effects::FnAbortAbi::CtxParam | crate::effects::FnAbortAbi::WasmGlobal
    );
    crate::effects::pass_answer(cg, name, true);
    let r = if matches!(
        abi,
        crate::effects::FnAbortAbi::ArithTag | crate::effects::FnAbortAbi::SwiftError
    ) {
        crate::effects::call_arith_abi_callee(cg, abi, &callee, real_ret, &typed.join(", "), false)
            .unwrap_or_default()
    } else {
        let r = cg.emit_call_result(real_ret, &callee, &typed.join(", "));
        if needs_check {
            crate::effects::check_after_call(cg);
        }
        r
    };
    let rv = returned(r, sig);
    // The forwarded call's +1 must be owned so `ret_as_sig`'s epilogue
    // transfers exactly one reference out [GC-ARC-PERCEUS].
    crate::arc::own(cg, &rv);
    ret_as_sig(cg, rv, sig)
}

/// The canonical value-ABI [`FnSig`] of a named top-level function.
fn named_fn_sig(cg: &Codegen, name: &str) -> Option<FnSig> {
    let (params, ret) = cg.prog.functions.get(name)?;
    Codegen::fn_value_sig(
        &cg.prog,
        &osprey_types::Type::fun(params.clone(), ret.clone()),
    )
}
