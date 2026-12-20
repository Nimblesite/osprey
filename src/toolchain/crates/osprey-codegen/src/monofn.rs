//! Shared instantiations of recursive generic functions and closed first-order
//! calls that exceed [`crate::genfn`]'s inline expansion budget.
//!
//! Each call selects concrete argument types. Recursive bodies cannot expand
//! indefinitely, and repeated generic fanout must not duplicate whole subtrees.
//!
//! Here the call site's argument types fix ONE instantiation, so that
//! instantiation is emitted as a real function `@name$N` with a concrete
//! signature and called. While its body is being emitted the instantiation is
//! already registered, so the self-call inside it resolves to the SAME symbol
//! and lowers to a direct recursive call. Two call sites with different
//! argument types get two definitions; two with the same types share one.
//!
//! Implements [GPU-KERNEL-FORM] (docs/specs/runtime/0034-GPUComputation.md): a
//! recursive helper reached from a kernel — a row walk over a flat matrix is
//! the canonical one — is a valid kernel, so it must compile without the
//! annotations Osprey's inference otherwise makes redundant. Also
//! [TYPE-GENERICS-FN], the function-value contract in
//! `docs/specs/language/0004-TypeSystem.md` (plan 0002 retired).

use crate::builder::{Codegen, FiberSig, FnSig, ParamSig};
use crate::error::{CodegenError, Result};
use crate::expr::gen_expr;
use crate::llty::{LType, Value};
use osprey_ast::{Expr, Parameter};

/// Symbol prefix of every emitted instantiation. The suffix is a
/// module-monotonic id advanced only by specialisation, so a symbol is a pure
/// function of AST walk order — identical for a Default/ML twin pair
/// [FLAVOR-IR-EQUIV].
const MONO_INFIX: &str = "$mono";

/// The function an instantiation symbol was made from, or `symbol` itself.
pub(crate) fn source_name(symbol: &str) -> &str {
    symbol
        .split_once(MONO_INFIX)
        .map_or(symbol, |(name, _)| name)
}

/// Whether `name` can be emitted as a real function: its return type has a
/// concrete representation.
pub(crate) fn instantiable(cg: &Codegen, name: &str) -> bool {
    return_slot(cg, name).is_ok()
}

/// One emitted instantiation: the symbol to call and the signature to call it
/// with.
#[derive(Clone, Debug)]
pub(crate) struct Instantiation {
    symbol: String,
    sig: FnSig,
    abort_abi: crate::effects::FnAbortAbi,
}

/// Whether `body` references `name` — direct self-recursion, which inlining
/// cannot specialise. Mutual recursion re-enters [`crate::genfn`] mid-inline
/// and is specialised the same way there. The free-identifier collector
/// already answers "which names does this body reach", parameters subtracted
/// ([`osprey_ast::freevars`]).
pub(crate) fn calls_itself(name: &str, body: &Expr) -> bool {
    let mut names = std::collections::BTreeSet::new();
    osprey_ast::freevars::free_idents(body, &mut names);
    names.contains(name)
}

/// Whether the generic function `name` can reach itself through the bodies of
/// the generic functions it names, directly or through others.
pub(crate) fn reaches_itself(cg: &Codegen, name: &str) -> bool {
    let mut seen = std::collections::BTreeSet::new();
    let mut open = vec![name.to_string()];
    while let Some(next) = open.pop() {
        let Some((_, body, _)) = cg.fn_defs.get(&next) else {
            continue;
        };
        let mut names = std::collections::BTreeSet::new();
        osprey_ast::freevars::free_idents(body, &mut names);
        if names.contains(name) {
            return true;
        }
        open.extend(names.into_iter().filter(|found| seen.insert(found.clone())));
    }
    false
}

/// Specialise `name` for this call site's argument types: emit the
/// instantiation if it is new, then call it.
pub(crate) fn specialize(
    cg: &mut Codegen,
    name: &str,
    parameters: &[Parameter],
    body: &Expr,
    args: &[&Expr],
) -> Result<Value> {
    if parameters.len() != args.len() {
        return Err(CodegenError::invalid(format!(
            "`{name}`: expected {} argument(s), got {}",
            parameters.len(),
            args.len()
        )));
    }
    // Caller expressions keep the caller's types: an argument that is itself a
    // call of `name` selects its own instantiation ([TYPE-GENERICS-APPLY]).
    let values = cg.with_caller_types(|cg| {
        args.iter()
            .map(|a| {
                let v = gen_expr(cg, a)?;
                crate::arc::share_cell_argument_for(cg, Some(name), a, &v);
                Ok(v)
            })
            .collect::<Result<Vec<_>>>()
    })?;
    specialize_values(cg, name, parameters, body, values)
}

/// Reuse an instantiation after the caller has normalized its argument values.
pub(crate) fn specialize_values(
    cg: &mut Codegen,
    name: &str,
    parameters: &[Parameter],
    body: &Expr,
    values: Vec<Value>,
) -> Result<Value> {
    let values = crate::anybox::erased_arguments(cg, parameters, values)?;
    let values = kept_values(cg, name, values);
    let key = format!(
        "{}{}",
        instantiation_key(name, &values),
        declared_spelling(cg, name)
    );
    let known = cg.monofns.get(&key).cloned();
    let target = match known {
        Some(existing) => existing,
        None => emit(cg, name, key, parameters, body, &values)?,
    };
    call(cg, &target, values)
}

/// The instantiation this call selects: the function name plus each argument's
/// lowered representation and inferred parameter types consumed by the emitted ABI.
fn instantiation_key(name: &str, values: &[Value]) -> String {
    let args: Vec<String> = values.iter().map(slot_spelling).collect();
    format!("{name}({})", args.join(","))
}

/// One argument's contribution to the key: its LLVM type, its owner tag (a
/// `Gpu#double` buffer and a bare handle are different instantiations), its
/// Result layout, its inferred ABI spelling and, for a fiber or channel handle,
/// the whole element ABI `param_of` stamps on the instantiation (#340).
fn slot_spelling(v: &Value) -> String {
    let owner = v.osp_ty.clone().unwrap_or_default();
    let result = v.result_inner.map_or_else(String::new, |i| i.to_string());
    let fiber = FiberSig::carried(v).map_or_else(String::new, |sig| format!("{sig:?}"));
    let inferred = v
        .inferred_type
        .as_ref()
        .map_or_else(String::new, crate::types::abi_spelling);
    format!("{}:{owner}:{result}:{inferred}:{fiber}", v.ty.as_str())
}

/// The callee's declared signature as the CURRENT call's specialization sees
/// it. A boxed argument value carries no element type (`Tree<int>` and
/// `Tree<string>` are both a bare handle), so the value spellings alone would
/// share one emitted body whose first-emission owner tags then type the
/// second call's payloads wrong. The checker resolves this per call site, so
/// its view of the signature is the distinguishing spelling (#278).
fn declared_spelling(cg: &Codegen, name: &str) -> String {
    let params = cg
        .prog
        .param_types(name)
        .unwrap_or(&[])
        .iter()
        .map(crate::types::abi_spelling)
        .collect::<Vec<_>>()
        .join(",");
    let ret = cg
        .prog
        .return_type(name)
        .map_or_else(String::new, crate::types::abi_spelling);
    format!("[{params}]->{ret}")
}

/// Emit `@name$monoN` for one instantiation and register it BEFORE lowering the
/// body, so the self-call inside resolves to the symbol being defined.
fn emit(
    cg: &mut Codegen,
    name: &str,
    key: String,
    parameters: &[Parameter],
    body: &Expr,
    values: &[Value],
) -> Result<Instantiation> {
    let ret = return_slot(cg, name)?;
    let params: Vec<ParamSig> = values.iter().map(param_of).collect();
    let owners: Vec<Option<String>> = values.iter().map(|v| v.osp_ty.clone()).collect();
    emit_at(
        cg,
        name,
        key,
        parameters,
        body,
        (&params, ret, &owners),
        false,
    )
}

/// One instantiation's lowered ABI: the parameter slots, the return slot paired
/// with its `Result` inner type and OWNER tag, and the owner tag each parameter
/// carries in. The return owner rides along so a specialisation handing back a
/// tagged collection stays element-typed at its call site
/// ([BUILTIN-LIST-GET]).
type Abi<'a> = (
    &'a [ParamSig],
    (LType, Option<LType>, Option<String>, osprey_types::Type),
    &'a [Option<String>],
);

/// Emit one instantiation of `name` from its lowered ABI: register the symbol
/// BEFORE the body so a self-call resolves to it, then lower the body into a
/// nested function.
fn emit_at(
    cg: &mut Codegen,
    name: &str,
    key: String,
    parameters: &[Parameter],
    body: &Expr,
    slots: Abi<'_>,
    is_callback: bool,
) -> Result<Instantiation> {
    let (params, ret, owners) = slots;
    let abort_abi = crate::effects::monofn_abort_abi(cg, name, is_callback);
    let spelling = crate::llty::ret_spelling(ret.0, ret.1);
    let target = Instantiation {
        symbol: format!("{name}{MONO_INFIX}{}", cg.next_monofn_id()),
        sig: (
            params.to_vec(),
            ret.0,
            ret.1,
            None,
            ret.2.clone(),
            Some(ret.3.clone()),
        ),
        abort_abi,
    };
    drop(cg.monofns.insert(key, target.clone()));
    let saved = cg.enter_nested_fn();
    cg.abort.set_abi(abort_abi, Some(spelling.clone()));
    let position = cg.fn_defs.get(name).and_then(|(_, _, position)| *position);
    // The body is its own caller: a call written inside it, the self-call
    // included, takes its argument types from this instantiation, not from
    // the call that selected it.
    let selecting_caller = cg.application_caller.take();
    // The instantiation is a real function shared by every call site with
    // these argument types, so nothing the selecting caller knew about its own
    // names may reach the body: an inlined caller aliases a function-valued
    // parameter to the callee it was given, and that alias would bind this
    // body's same-named parameter to one caller's function for all of them.
    let (plist, emitted) = cg.with_file_scope(|cg| {
        cg.within_source_function(name, |cg| {
            crate::closure::begin_source(cg, name, position);
            let plist = crate::cast::bind_params(cg, parameters, params, owners.iter().cloned(), 0);
            own_parameters(cg, name, parameters);
            crate::closure::source_parameters(cg, parameters, 0);
            // Inside the body, so the definition line is credited when the
            // instantiation RUNS rather than when it is emitted or handed to a C
            // callback slot — the same placement `gen_function` uses for a
            // monomorphic definition [TESTING-COVERAGE-CODEGEN].
            cg.cov_hit_inline_fn(name);
            let param_sig: Vec<_> = params.iter().cloned().zip(owners.iter().cloned()).collect();
            let lowered = lower_body(cg, name, parameters, body, &target.sig, &param_sig, &plist);
            (plist, lowered)
        })
    });
    cg.application_caller = selecting_caller;
    // Restore the enclosing function BEFORE propagating, so a failed body never
    // leaves the host's emission state clobbered ([`crate::gpu_kernel`] does
    // the same).
    cg.exit_nested_fn(saved, &spelling, &target.symbol, &plist);
    drop(emitted?);
    Ok(target)
}

/// Emit `name` as a REAL function at the types a C callback slot dictates, and
/// return its symbol — for `httpListen`/`spawnProcess`/`spawnArgv` handlers,
/// whose only caller is the C runtime.
///
/// A handler whose types are inferred rather than written is generic, and a
/// generic function has no `@name` symbol: it exists only as the body inlined
/// per Osprey call site ([`crate::genfn`]). A callback has no Osprey call site,
/// so codegen emitted the `@name` REFERENCE, never the body, and still returned
/// `Ok` — clang then rejected the module with `use of undefined value`. The
/// builtin's declared parameter type is the one instantiation the C side will
/// ever call, so it is the one to emit ([BUILTIN-HTTP], [BUILTIN-PROCESS]).
pub(crate) fn specialize_callback(
    cg: &mut Codegen,
    name: &str,
    declared: &(Vec<osprey_types::Type>, osprey_types::Type),
) -> Result<Option<String>> {
    let Some((parameters, body, _)) = cg.fn_defs.get(name).cloned() else {
        return Ok(None);
    };
    let (param_types, ret_type) = declared;
    if parameters.len() != param_types.len() {
        return Ok(None);
    }
    let params: Vec<ParamSig> = param_types
        .iter()
        .map(|t| ParamSig::of(&cg.prog, t))
        .collect();
    let key = format!("{name}$callback");
    if let Some(existing) = cg.monofns.get(&key) {
        return Ok(Some(existing.symbol.clone()));
    }
    let owners: Vec<Option<String>> = param_types
        .iter()
        .map(|t| crate::types::owner_name(&cg.prog, t))
        .collect();
    let ret = (
        crate::types::ltype_of(ret_type),
        crate::types::result_inner(ret_type),
        return_owner(cg, ret_type),
        ret_type.clone(),
    );
    let target = emit_at(
        cg,
        name,
        key,
        &parameters,
        &body,
        (&params, ret, &owners),
        true,
    )?;
    Ok(Some(target.symbol))
}

/// The instantiation's return slot, from the signature inference resolved for
/// the function. A hole anywhere the value representation travels has no slot to
/// emit, so the annotation diagnostic still stands for that case.
///
/// A hole in a `Result`'s ERROR channel is not one of those places: the channel
/// is phantom — the `Error` variant stores a string message and the slot is
/// `i8*` whatever `E` is ([`crate::result`]) — so inference leaves it open and
/// [`abi_shape_concrete`] skips it. Asking the whole type instead rejected
/// `-> Result<Term, _>`, the hole [TYPE-RENDER-HOLES] calls the honest spelling,
/// and told the author to annotate a signature that changes nothing emitted.
fn return_slot(
    cg: &Codegen,
    name: &str,
) -> Result<(LType, Option<LType>, Option<String>, osprey_types::Type)> {
    let ty = cg.prog.return_type(name).ok_or_else(|| unresolved(name))?;
    let unit = osprey_types::Type::unit();
    let ty = if never_returned(cg, name, ty) {
        &unit
    } else {
        ty
    };
    if !crate::types::abi_shape_concrete(ty) {
        return Err(unresolved(name));
    }
    Ok((
        crate::types::ltype_of(ty),
        crate::types::result_inner(ty),
        return_owner(cg, ty),
        ty.clone(),
    ))
}

/// Whether `name` is declared to return one of its own type parameters and
/// that variable is one none of its parameters mention, as in
/// `fn fail<T>(code: int) -> T`. A return type inference left open is not
/// this case: it keeps the annotation diagnostic. No argument can supply a
/// `T`, so the body only "returns" one by diverging or recursing, and a call
/// that leaves `T` free never receives a value: the result has no
/// representation to choose and travels as `Unit` ([TYPE-GENERICS-FN]).
fn never_returned(cg: &Codegen, name: &str, ty: &osprey_types::Type) -> bool {
    let osprey_types::Type::Var(var) = ty else {
        return false;
    };
    if !cg.param_returns.contains(source_name(name)) {
        return false;
    }
    let params = cg.prog.param_types(name).unwrap_or(&[]);
    !params
        .iter()
        .any(|param| osprey_types::any_type_var(param, &|found| found == *var))
}

/// Share the closure ABI's Result payload and ordinary return ownership rules.
fn return_owner(cg: &Codegen, ty: &osprey_types::Type) -> Option<String> {
    let signature = osprey_types::Type::fun(Vec::new(), ty.clone());
    Codegen::fn_value_sig(&cg.prog, &signature).and_then(|sig| sig.4)
}

/// The diagnostic for a recursive generic whose return type inference could not
/// resolve: its instantiations have no signature to emit, so annotating is
/// still the answer.
fn unresolved(name: &str) -> CodegenError {
    CodegenError::unsupported(format!(
        "`{name}` is recursive and its return type is not inferred; \
         annotate its return type so it is emitted as a real function"
    ))
}

/// The parameter slot an argument travels in, keeping its Result layout so a
/// `Result` argument stays one block rather than an erased word, and a handle's
/// element so `await` and `recv` inside the instantiation can unbox it (#340).
fn param_of(v: &Value) -> ParamSig {
    ParamSig {
        ty: v.ty,
        result_inner: v.result_inner,
        fiber: FiberSig::carried(v),
        inferred_type: v.inferred_type.clone(),
    }
}

/// Lower the instantiation's body and emit its `ret`, fitted to the declared
/// return slot exactly as a top-level function's body is.
fn lower_body(
    cg: &mut Codegen,
    name: &str,
    parameters: &[Parameter],
    body: &Expr,
    sig: &FnSig,
    param_sig: &[(ParamSig, Option<String>)],
    plist: &[(LType, String)],
) -> Result<Value> {
    // Cell promotion is per lowered body, and `enter_nested_fn` cleared the
    // host's set: without repopulating it here a `mut` this body declares and a
    // handler arm captures is never promoted, so the arm writes a private copy
    // and the read after the `handle` sees the initial value
    // ([EFFECTS-HANDLER-STATE]).
    cg.cell_vars = crate::effects::captured_mut_vars(body);
    let tco_in = crate::tco::SelfTcoInput {
        name,
        parameters,
        body,
        param_sig,
        llvm_params: plist,
    };
    match crate::tco::try_lower_self_tco(
        cg,
        &tco_in,
        |cg, expr| {
            let outer = std::mem::replace(&mut cg.value_discarded, false);
            let res = crate::expr::gen_body(cg, expr);
            cg.value_discarded = outer;
            res
        },
        |cg, val| {
            let val = crate::expr::fit_lambda_return(cg, val, Some(sig))?;
            crate::closure::emit_return(cg, &val);
            Ok(val)
        },
    )? {
        crate::tco::SelfTcoOutcome::FastSpan(val) => return Ok(val.unwrap_or_else(Value::unit)),
        crate::tco::SelfTcoOutcome::NotTco if crate::effects::fn_needs_deadline_poll(cg, name) => {
            crate::effects::emit_deadline_poll(cg);
        }
        _ => {}
    }
    cg.tail.position = true;
    let result = crate::closure::lower_fn_body(cg, body, Some(sig));
    cg.tail = crate::tco::TailState::default();
    result
}

/// A function that owns a parameter keeps what it is given, so a list literal
/// reaches it in the runtime layout, as it does any emitted function
/// [`crate::listlit::escaping`].
fn kept_values(cg: &mut Codegen, name: &str, values: Vec<Value>) -> Vec<Value> {
    if !crate::arc::owns_a_parameter(cg, name) {
        return values;
    }
    values
        .into_iter()
        .map(|value| crate::listlit::escaping(cg, value))
        .collect()
}

/// The instantiation of `name` owns the parameters `name` owns
/// [MEM-OWNERSHIP-STATIC-PARAMETERS].
fn own_parameters(cg: &mut Codegen, name: &str, parameters: &[Parameter]) {
    for (index, parameter) in parameters.iter().enumerate() {
        if let Some(value) = cg.lookup(&parameter.name) {
            crate::arc::own_parameter(cg, name, index, &parameter.name, &value);
        }
    }
}

/// Call one instantiation with the argument values the call site lowered.
fn call(cg: &mut Codegen, target: &Instantiation, args: Vec<Value>) -> Result<Value> {
    crate::arc::give_arguments(cg, &target.symbol, &args);
    crate::closure::call_symbol_abi(cg, &target.symbol, &target.sig, &[], args, target.abort_abi)
}

#[cfg(test)]
mod tests;
