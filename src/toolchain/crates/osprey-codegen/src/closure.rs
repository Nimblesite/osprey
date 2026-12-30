//! The one function-value representation: a closure cell. Implements
//! [TYPE-FN-CLOSURE].
//!
//! Every Osprey function VALUE — a lambda used as a value, a top-level function
//! passed to a function-typed parameter, a returned closure — is an `i8*`
//! pointing at a cell `{ i8* fnptr, capture0, capture1, … }`. The pointed-to
//! function takes a hidden leading `i8* %__env` (the cell itself) and reloads
//! its captures from it, so a closure returned from its maker keeps working
//! after the maker's frame is gone. A capture-free closure costs nothing at
//! runtime: its cell is one private constant global. A capturing closure
//! `malloc`s one cell per evaluation. Ordinary captures are immutable values;
//! handler-owned mutable bindings retain their existing shared heap cells.
//!
//! Callers extract the fnptr from the cell and pass the cell back as the env
//! ([`cell_call`]). Top-level functions used as values get a once-per-module
//! forwarder that drops the env ([`named_fn_cell`]). Callable handlers use this
//! representation and install their arms through the existing effect ABI.

mod adapt;
mod captures;
mod environment;
pub(crate) use adapt::{adapt_to, argument as adapted_argument};
mod source;

pub(crate) use captures::{capture_list, closure_captures, free_names, reload_captures};
pub(crate) use environment::{
    aliases, capture, is_alias, of_values, reach, within, within_env, Environment,
};
pub(crate) use source::{
    begin_named_source, begin_source, drain_deferred, emit_closure, emit_closure_keyed,
    forwarding_body, lambda_value, source_parameters, DeferredClosure,
};

use crate::arc::Held;
use crate::builder::{Codegen, FnSig, ParamSig};
use crate::error::{CodegenError, Result};
use crate::expr::gen_expr;
use crate::llty::{LType, Value};
use osprey_ast::{Expr, Parameter, Position};

/// One captured binding: its source name and the parent-scope [`Value`] whose
/// metadata (Result shape, owner tag) the reload inside the closure must keep.
#[derive(Clone)]
pub(crate) struct Capture {
    pub(crate) name: String,
    pub(crate) val: Value,
    cell: Option<crate::builder::CellSlot>,
}

/// The emit-once key of `target` specialised at `sig`: two uses share a body
/// only when both the function AND the whole ABI spelling match. The `|`
/// separator cannot occur in a function name, so a specialisation key can never
/// collide with the bare name [`emit_forwarder`] registers for a monomorphic
/// forwarder in the same map.
pub(crate) fn specialisation_key(target: &str, sig: &FnSig) -> String {
    let (ret, plist) = spelling(sig);
    let semantic_params = sig
        .0
        .iter()
        .map(|param| format!("{param:?}"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{target}|({semantic_params})->{}:{:?}:{:?}:{:?}:{:?}|{ret}({plist})",
        sig.1,
        sig.2,
        sig.3,
        sig.4,
        sig.5.as_ref().map(crate::types::abi_spelling)
    )
}

/// The LLVM struct spelling of a closure cell: the fnptr slot then one slot per
/// capture, each in the capture's own travelling type.
pub(crate) fn cell_struct_ty(caps: &[Capture]) -> String {
    let mut parts = vec!["i8*".to_string()];
    parts.extend(caps.iter().map(|c| c.val.llvm_ty()));
    format!("{{ {} }}", parts.join(", "))
}

/// Bind each lambda parameter as its incoming LLVM register and collect the
/// `define`'s parameter list. Binding starts at register index `first`, which
/// is 0 for a closure and the uniform count for a lifted GPU kernel, whose
/// captures hold the leading positional registers ([`crate::gpu_kernel`]).
pub(crate) fn bind_params_from(
    cg: &mut Codegen,
    parameters: &[Parameter],
    param_tys: &[ParamSig],
    first: usize,
) -> Vec<(LType, String)> {
    crate::cast::bind_params(cg, parameters, param_tys, std::iter::repeat(None), first)
}

/// The layout word of one capture slot: a managed pointer the cell releases,
/// or, in a cell that only borrows its captures, one it leaves alone.
pub(crate) fn capture_meta(slot_ty: &str, lending: bool) -> crate::meta::MetaField {
    match crate::meta::MetaField::of_slot_ty(slot_ty) {
        crate::meta::MetaField::PtrManaged if lending => crate::meta::MetaField::PtrOpaque,
        field => field,
    }
}

/// Build the cell and hand back its `i8*` handle. Capture-free closures share
/// one private constant global; capturing ones `malloc` a cell and store the
/// fnptr plus each captured value.
pub(crate) fn cell_value(
    cg: &mut Codegen,
    id: usize,
    fn_name: &str,
    cell_ty: &str,
    caps: &[Capture],
    sig: &FnSig,
) -> Value {
    let fnptr = fnptr_const(cg, fn_name, sig);
    cell_value_raw(cg, id, &fnptr, cell_ty, caps)
}

pub(crate) fn cell_value_raw(
    cg: &mut Codegen,
    id: usize,
    fnptr: &str,
    cell_ty: &str,
    caps: &[Capture],
) -> Value {
    if caps.is_empty() {
        let g = format!("@__closure_cell_{id}");
        cg.add_global(format!(
            "{g} = private unnamed_addr constant {{ i8* }} {{ i8* {fnptr} }}"
        ));
        let reg = cg.emit_reg(format!("bitcast {{ i8* }}* {g} to i8*"));
        return Value::new(reg, LType::Ptr);
    }
    // Layout word: the leading fnptr is a CODE pointer (never released); each
    // capture marks itself by its slot type ([`crate::meta`]).
    // A lent cell owns none of its captures, so its pointer slots are ones
    // the drop walk leaves alone [MEM-OWNERSHIP-STATIC-CLOSURES].
    let held: Vec<Held> = caps
        .iter()
        .map(|c| crate::arc::hold_capture(cg, &c.val))
        .collect();
    let mut mf = vec![crate::meta::MetaField::PtrOpaque];
    let lent = held.iter().map(|held| *held == Held::Lent);
    mf.extend(
        caps.iter()
            .zip(lent)
            .map(|(c, lent)| capture_meta(&c.val.llvm_ty(), lent)),
    );
    let meta = cg.struct_meta(&mf);
    let cell = cg.malloc_struct(cell_ty, meta);
    let fpp = cg.emit_reg(format!(
        "getelementptr {cell_ty}, {cell_ty}* {cell}, i32 0, i32 0"
    ));
    cg.emit(format!("store i8* {fnptr}, i8** {fpp}"));
    for (i, (c, held)) in caps.iter().zip(&held).enumerate() {
        let slot = i + 1;
        let lty = c.val.llvm_ty();
        // Each captured pointer is a new reference the cell's drop releases —
        // including the same variable captured by two closures [GC-ARC-PERCEUS].
        if *held == Held::Stored {
            crate::arc::store_owned(cg, &lty, &c.val.operand);
        }
        let p = cg.emit_reg(format!(
            "getelementptr {cell_ty}, {cell_ty}* {cell}, i32 0, i32 {slot}"
        ));
        cg.emit(format!("store {lty} {}, {lty}* {p}", c.val.operand));
    }
    let reg = cg.emit_reg(format!("bitcast {cell_ty}* {cell} to i8*"));
    Value::new(reg, LType::Ptr)
}

/// Lift a lambda crossing the C boundary (an FFI callback slot) to an
/// env-free top-level function and return its RAW `i8*` code pointer — C
/// calls it through a plain function-pointer cast, so a closure cell would be
/// jumped into as code. Captures cannot cross that boundary: a capturing
/// lambda is rejected loudly. Implements [FFI-CALLBACKS].
pub(crate) fn raw_callback_lambda(
    cg: &mut Codegen,
    parameters: &[Parameter],
    body: &Expr,
    sig: &FnSig,
    position: Option<Position>,
    source_name: Option<&str>,
) -> Result<Value> {
    if !closure_captures(cg, parameters, body).is_empty() {
        return Err(CodegenError::unsupported(
            "a capturing lambda as an FFI callback (captures cannot cross the C boundary; use a named function)",
        ));
    }
    let (param_tys, ..) = sig;
    let (ret_spelling, plist) = spelling(sig);
    let name = format!("__callback_{}", cg.next_lambda_id());
    let saved = cg.enter_nested_body(body);
    begin_named_source(cg, &name, source_name, position);
    let params = bind_params_from(cg, parameters, param_tys, 0);
    source_parameters(cg, parameters, 0);
    let emitted = closure_return(cg, body, sig);
    let boundary_type = if sig.2.is_some() { LType::Ptr } else { sig.1 };
    cg.exit_c_callback(saved, (&ret_spelling, boundary_type), &name, &params);
    emitted?;
    Ok(ffi_callback(cg, &name, (&ret_spelling, &plist), sig))
}

/// The [`c_callback`] pointer of a function handed to a user's `extern`. A wait
/// inside it is a wait inside that C library, so from here on no HTTP handler gives
/// up its turn while it waits. Wasm has no listener. Implements
/// [HTTP-SERVER-CONNECTIONS].
pub(crate) fn ffi_callback(
    cg: &mut Codegen,
    symbol: &str,
    abi: (&str, &str),
    sig: &FnSig,
) -> Value {
    if !crate::effects::is_wasm(cg) {
        cg.add_extern("declare void @fiber_turn_pin()");
        cg.emit("call void @fiber_turn_pin()");
    }
    c_callback(cg, symbol, abi, sig)
}

/// The raw C code pointer of `symbol` for a callback slot of signature `sig`.
/// C spells a callback that returns nothing `void (*)(...)`, while an Osprey
/// `Unit` function returns the canonical unit `i64`: a call through the C type
/// would mismatch the definition (a trap under wasm32's typed `call_indirect`),
/// so C gets a thunk that calls `symbol` and drops the unit. Implements
/// [FFI-CALLBACKS].
pub(crate) fn c_callback(
    cg: &mut Codegen,
    symbol: &str,
    (ret, plist): (&str, &str),
    sig: &FnSig,
) -> Value {
    let returns_unit = sig.5.as_ref() == Some(&osprey_types::Type::unit());
    let needs_abort_thunk = cg.only_entry_is_external()
        && crate::effects::user_fn_abort_abi(cg, symbol) != crate::effects::FnAbortAbi::None;
    let target = if returns_unit || needs_abort_thunk {
        crate::effects::emit_c_entry_thunk(cg, symbol, (ret, plist), sig, returns_unit)
    } else {
        symbol.to_owned()
    };
    let returns = if returns_unit { "void" } else { ret };
    let reg = cg.emit_reg(format!("bitcast {returns} ({plist})* @{target} to i8*"));
    Value::new(reg, LType::Ptr)
}

/// The constant-expression spelling of a closure function's address as `i8*`.
fn fnptr_const(cg: &Codegen, fn_name: &str, sig: &FnSig) -> String {
    let (ret, plist) = spelling_with_env(cg, sig);
    format!("bitcast ({ret} ({plist})* @{fn_name} to i8*)")
}

/// Coerce already-evaluated arguments to the signature's parameter types and
/// render each as a typed operand — the shared front half of every closure
/// call site.
pub(crate) fn coerce_typed_args(
    cg: &mut Codegen,
    sig: &FnSig,
    args: Vec<Value>,
) -> Result<Vec<String>> {
    let mut typed = Vec::with_capacity(args.len());
    for (want, a) in sig.0.iter().zip(args) {
        typed.push(crate::cast::coerce_param(cg, a, want)?.typed());
    }
    Ok(typed)
}

/// Coerce arguments for a call through a CLOSURE slot, which is typed but
/// UNTAGGED. A flat list literal handed through one arrives as
/// `{ i64 length, i8* data }` while the body reads it as an `OspreyList`
/// handle, so `osprey_list_length` read a foreign header and the walk that
/// followed segfaulted — the literal must escape to the runtime layout first
/// ([`crate::listlit::escaping`]).
///
/// A monomorphised generic is the OPPOSITE case and must NOT come through
/// here: [`crate::monofn`] builds the instantiation's signature FROM the
/// argument values and carries each one's owner tag into the body, so its flat
/// slot is real. Escaping there handed the callee an `OspreyList` handle
/// against a signature that reads `{ i64, i8* }` out of it — a garbage length
/// and a garbage data pointer, and the same segfault one level up.
pub(crate) fn coerce_closure_args(
    cg: &mut Codegen,
    sig: &FnSig,
    args: Vec<Value>,
) -> Result<Vec<String>> {
    let escaped = args
        .into_iter()
        .map(|a| crate::listlit::escaping(cg, a))
        .collect();
    coerce_typed_args(cg, sig, escaped)
}

/// Evaluate argument expressions, coerce them to the signature, and call
/// through the closure handle.
pub(crate) fn cell_call_exprs(
    cg: &mut Codegen,
    handle: &str,
    sig: &FnSig,
    exprs: &[&Expr],
) -> Result<Value> {
    let mut vals = Vec::with_capacity(exprs.len());
    for e in exprs {
        let v = gen_expr(cg, e)?;
        crate::arc::share_cell_argument(cg, e, &v);
        vals.push(v);
    }
    cell_call_values(cg, handle, sig, vals)
}

/// Call using values already lowered against their semantic parameter types.
pub(crate) fn cell_call_values(
    cg: &mut Codegen,
    handle: &str,
    sig: &FnSig,
    values: Vec<Value>,
) -> Result<Value> {
    let typed = coerce_closure_args(cg, sig, values)?;
    Ok(cell_call(cg, handle, sig, &typed))
}

/// Call through a closure handle: load the fnptr from the cell and call it with
/// the cell as the leading env argument. `typed_args` are already-coerced
/// `"{ty} {operand}"` renderings in call order.
pub(crate) fn cell_call(
    cg: &mut Codegen,
    handle: &str,
    sig: &FnSig,
    typed_args: &[String],
) -> Value {
    crate::effects::emit_deadline_poll(cg);
    let (ret_spelling, plist) = spelling_with_env(cg, sig);
    let cellp = cg.emit_reg(format!("bitcast i8* {handle} to {{ i8* }}*"));
    let fp8 = crate::aggregate::load_field(cg, "{ i8* }", &cellp, 0, LType::Str);
    let fp = cg.emit_reg(format!("bitcast i8* {fp8} to {ret_spelling} ({plist})*"));
    let mut args = Vec::with_capacity(typed_args.len() + 2);
    if !crate::effects::is_wasm(cg) {
        let ctx = crate::effects::ctx_ptr(cg);
        args.push(format!("i8* {ctx}"));
    }
    args.push(format!("i8* {handle}"));
    args.extend_from_slice(typed_args);
    let r = cg.emit_reg(format!("call {ret_spelling} {fp}({})", args.join(", ")));
    crate::effects::check_after_call(cg);
    let v = returned(r, sig);
    // Closure functions transfer +1 on return (their `ret_as_sig` epilogue).
    crate::arc::own(cg, &v);
    v
}

/// A call's result at the callee's return discipline: a `Result` block pointer
/// stays a Result, and a Fiber return keeps its element shape. Shared by every
/// caller that has a register and the signature it was produced under —
/// closure-cell calls here and extracted GPU kernels [GPU-KERNEL-EXTRACT].
pub(crate) fn returned(reg: String, sig: &FnSig) -> Value {
    let mut value = match sig.2 {
        Some(inner) => Value::result(reg, inner).with_payload_owner(sig.4.clone()),
        None => Value::new(reg, sig.1).with_owner(sig.4.clone()),
    };
    value.inferred_type.clone_from(&sig.5);
    match sig.3.clone() {
        Some(fiber) => fiber.restore(value),
        None => value,
    }
}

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
fn emit_forwarder(cg: &mut Codegen, name: &str) -> Result<String> {
    let sig = named_fn_sig(cg, name)
        .ok_or_else(|| CodegenError::invalid(format!("`{name}` has no resolved signature")))?;
    let real_ret = cg.foreign_return(name);
    let (ret_spelling, _) = spelling(&sig);
    let fwd = format!("__fnval_{name}");
    let saved = cg.enter_nested_fn();
    cg.abort.set_param(!crate::effects::is_wasm(cg));
    let mut params = vec![(LType::Ptr, String::from("__env"))];
    let mut arg_vals = Vec::with_capacity(sig.0.len());
    for (i, t) in sig.0.iter().enumerate() {
        let reg = crate::llty::param_register(i);
        arg_vals.push(Value::new(format!("%{reg}"), t.ty));
        params.push((t.ty, reg));
    }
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

fn emit_standard_forwarder_body(
    cg: &mut Codegen,
    name: &str,
    sig: &FnSig,
    real_ret: &str,
    arg_vals: &[Value],
) -> Result<()> {
    if !cg.fn_params.contains_key(name) {
        let parameters = crate::llty::comma_join(&sig.0, |slot| {
            cg.foreign_parameter(name, &Value::new("", slot.ty))
        });
        cg.add_extern(format!("declare {real_ret} @{name}({parameters})"));
    }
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

/// The LLVM return-type and parameter-list spellings of a function value's
/// signature (no env): the return is a Result block `{ T, i8 }*` when it
/// returns `Result<T, _>`, else the plain scalar.
fn spelling(sig: &FnSig) -> (String, String) {
    let (param_tys, ret_ty, ret_inner, ..) = sig;
    let ret = crate::llty::ret_spelling(*ret_ty, *ret_inner);
    (
        ret,
        param_tys
            .iter()
            .map(|param| param.ty.to_string())
            .collect::<Vec<_>>()
            .join(", "),
    )
}

/// [`spelling`] with the hidden leading `i8*` env (and on native, `i8*` ctx)
/// parameter — the uniform ABI every closure function and [`cell_call`] share.
fn spelling_with_env(cg: &Codegen, sig: &FnSig) -> (String, String) {
    let (ret, params) = spelling(sig);
    let prefix = if crate::effects::is_wasm(cg) {
        "i8*"
    } else {
        "i8*, i8*"
    };
    if params.is_empty() {
        (ret, prefix.to_owned())
    } else {
        (ret, format!("{prefix}, {params}"))
    }
}

/// Lower a closure body and emit its `ret` matching the signature's return
/// discipline.
fn closure_return(cg: &mut Codegen, body: &Expr, sig: &FnSig) -> Result<()> {
    let discarded = sig.5.as_ref() == Some(&osprey_types::Type::unit());
    let bv = cg.discarding(discarded, |cg| crate::expr::gen_body(cg, body))?;
    crate::iter::reject_escape(cg, &bv)?;
    ret_as_sig(cg, bv, sig)
}

/// All callback returns use their semantic target, including container erasure.
fn ret_as_sig(cg: &mut Codegen, value: Value, sig: &FnSig) -> Result<()> {
    if value.is_never() {
        cg.emit("unreachable");
        return Ok(());
    }
    let fitted = crate::expr::fit_lambda_return(cg, value, Some(sig))?;
    emit_return(cg, &fitted);
    Ok(())
}

/// Emit the nested-function epilogue and `ret`: the return transfers +1, owned
/// locals drop [GC-ARC-PERCEUS]. A scalar return makes the retain a no-op. The
/// one definition of the nested-body return discipline.
pub(crate) fn emit_return(cg: &mut Codegen, value: &Value) {
    if value.is_never() {
        cg.emit("unreachable");
        return;
    }
    crate::arc::epilogue(cg, Some(value));
    crate::effects::emit_fn_return(cg, &value.llvm_ty(), &value.operand);
}

/// Lower a nested function body in VALUE position and emit its `ret`: the body
/// is what the function returns, whatever the enclosing statement was doing
/// with the loop. The one shared lowering — GPU kernel bodies and
/// monomorphised instantiation bodies fit their declared return slot alike.
pub(crate) fn lower_fn_body(cg: &mut Codegen, body: &Expr, own: Option<&FnSig>) -> Result<Value> {
    let value = cg.discarding(false, |cg| crate::expr::gen_body(cg, body))?;
    // A body that never answers has no value to fit to the return type.
    if cg.tail.jumped || value.is_never() {
        cg.emit("unreachable");
        return Ok(value);
    }
    crate::tco::accumulator::flush_self_tco_deferred(cg);
    let value = crate::expr::fit_lambda_return(cg, value, own)?;
    emit_return(cg, &value);
    Ok(value)
}

/// Call a known symbol under a signature: coerce the arguments, emit the call
/// with any `leading` operands (a kernel's uniforms) ahead of them, take the
/// callee's +1 — callee epilogues transfer +1 on every return
/// [GC-ARC-PERCEUS]. The one direct call-by-symbol: extracted GPU kernels and
/// monomorphised instantiations.
pub(crate) fn call_symbol_abi(
    cg: &mut Codegen,
    symbol: &str,
    sig: &FnSig,
    leading: &[Value],
    args: Vec<Value>,
    abi: crate::effects::FnAbortAbi,
) -> Result<Value> {
    let typed = coerce_typed_args(cg, sig, args)?;
    let ret = crate::llty::ret_spelling(sig.1, sig.2);
    let takes_ctx = abi == crate::effects::FnAbortAbi::CtxParam;
    let mut parts = Vec::with_capacity(leading.len() + typed.len() + usize::from(takes_ctx));
    if takes_ctx {
        let ctx = crate::effects::ctx_ptr(cg);
        parts.push(format!("i8* {ctx}"));
    }
    parts.extend(leading.iter().map(Value::typed));
    parts.extend(typed);
    let operands = parts.join(", ");
    let reg = if matches!(
        abi,
        crate::effects::FnAbortAbi::ArithTag | crate::effects::FnAbortAbi::SwiftError
    ) {
        let Some(reg) =
            crate::effects::call_arith_abi_callee(cg, abi, symbol, &ret, &operands, false)
        else {
            return Ok(Value::never());
        };
        reg
    } else {
        let reg = cg.emit_reg(format!("call {ret} @{symbol}({operands})"));
        if matches!(
            abi,
            crate::effects::FnAbortAbi::CtxParam | crate::effects::FnAbortAbi::WasmGlobal
        ) {
            crate::effects::check_after_call(cg);
        }
        reg
    };
    let value = returned(reg, sig);
    crate::arc::own(cg, &value);
    Ok(value)
}
