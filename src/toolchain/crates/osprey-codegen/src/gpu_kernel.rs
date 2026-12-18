//! Kernel extraction for the GPU combinators — implements [GPU-KERNEL-EXTRACT]
//! (docs/specs/runtime/0034-GPUComputation.md).
//!
//! A combinator's kernel is compiled ONCE, as a module-scope function with a
//! flat scalar signature, and the host loop calls that symbol per element. A
//! lambda kernel's captured free variables become LEADING parameters
//! (uniforms), so the emitted function carries no environment pointer and no
//! closure cell — the first-order shape a PTX/AIR/SPIR-V emitter consumes, so
//! [GPU-BACKEND-DEVICE] becomes a target driver rather than a rewrite.
//!
//! Extraction is a lowering choice, never a semantic one: the pre-extraction
//! inlined lowering is retained behind [`GPU_KERNELS_ENV`], and
//! `src/toolchain/crates/run_test_corpus.sh` compiles `src/osprey/tests/core/gpu` both ways and requires
//! byte-identical output.

mod builtin;

use crate::builder::{Codegen, FnSig, ParamSig};
use crate::effects::FnAbortAbi;
use crate::error::{CodegenError, Result};
use crate::iter::{callback_of, nth, Callback};
use crate::llty::{LType, Value};
use osprey_ast::{Expr, Parameter};
use std::collections::BTreeSet;

/// The environment switch selecting the GPU kernel lowering
/// [GPU-KERNEL-EXTRACT]. `extract` (the default) lifts each kernel to its own
/// function; `inline` keeps the pre-stage-3 host-loop lowering, which the
/// corpus harness uses as a differential oracle.
pub const GPU_KERNELS_ENV: &str = "OSPREY_GPU_KERNELS";

/// The value naming the extracted lowering.
const MODE_EXTRACT: &str = "extract";
/// The value naming the retained inlined lowering.
const MODE_INLINE: &str = "inline";

/// Symbol prefix of every lifted kernel. The suffix is a module-monotonic id
/// advanced only by extraction, so a kernel's name is a pure function of AST
/// walk order — identical for a Default/ML twin pair [FLAVOR-IR-EQUIV].
const KERNEL_PREFIX: &str = "__gpu_kernel_";

/// Which lowering the GPU combinators use for their kernels
/// [GPU-KERNEL-EXTRACT].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum GpuKernelMode {
    /// Lift each admissible kernel to a module-scope function.
    #[default]
    Extract,
    /// Beta-reduce each lambda kernel into the host loop, as before stage 3.
    Inline,
}

/// The lowering `value` names; an unset (or empty) value keeps extraction, and
/// anything unrecognised is an error rather than a silent fallback.
pub(crate) fn mode_of(value: Option<&str>) -> Result<GpuKernelMode> {
    match value.map(str::trim).filter(|v| !v.is_empty()) {
        None | Some(MODE_EXTRACT) => Ok(GpuKernelMode::Extract),
        Some(MODE_INLINE) => Ok(GpuKernelMode::Inline),
        Some(other) => Err(CodegenError::invalid(format!(
            "{GPU_KERNELS_ENV}={other}: expected `{MODE_EXTRACT}` or `{MODE_INLINE}`"
        ))),
    }
}

/// [`mode_of`] read from the process environment.
pub(crate) fn mode_from_env() -> Result<GpuKernelMode> {
    match std::env::var(GPU_KERNELS_ENV) {
        Ok(value) => mode_of(Some(&value)),
        Err(std::env::VarError::NotPresent) => Ok(GpuKernelMode::Extract),
        Err(std::env::VarError::NotUnicode(_)) => Err(CodegenError::invalid(format!(
            "{GPU_KERNELS_ENV} is not valid UTF-8"
        ))),
    }
}

/// A kernel lifted to a module-scope function with the flat scalar ABI. The
/// `uniforms` are the loop-invariant free variables the host evaluated once
/// before the loop and re-passes at every element.
#[derive(Clone, Debug)]
pub(crate) struct Extracted {
    symbol: String,
    pub(crate) uniforms: Vec<Value>,
    /// The element/accumulator slots only; `uniforms` are prepended at the call.
    sig: FnSig,
    /// The kernel's device form, or why it has none [GPU-BACKEND-DEVICE].
    pub(crate) device:
        std::result::Result<crate::gpu_device::DeviceBody, crate::gpu_device::DeviceFailure>,
    abort_abi: FnAbortAbi,
}

/// The `LType` of the kernel's element parameter at `slot`, when a concrete
/// signature is known — from the kernel expression's inferred function type
/// (named functions, fields, call chains), falling back to the callback's own
/// lowered signature (inline lambdas, closure locals). A generic kernel with
/// no concrete signature receives the raw buffer word, matching the eager
/// list combinators' behavior.
fn kernel_elem_ltype(
    cg: &Codegen,
    kernel_expr: &Expr,
    kernel: &Callback,
    slot: usize,
) -> Option<LType> {
    let sig: Option<FnSig> = cg
        .callee_fn_type(kernel_expr)
        .as_ref()
        .and_then(|t| Codegen::fn_value_sig(&cg.prog, t))
        .or_else(|| match kernel {
            Callback::Lambda(_, _, sig, _) | Callback::Closed(_, _, _, sig, _) => sig.clone(),
            Callback::Local(_, sig) | Callback::Value(_, sig) => Some(sig.clone()),
            Callback::Named(_) | Callback::Extracted(_) => None,
        });
    sig.and_then(|(params, ..)| params.get(slot).map(|param| param.ty))
}

/// The element `LType` a kernel's parameter at `slot` receives from `src`: the
/// buffer's own owner tag when it carries one, else the kernel signature's.
pub(crate) fn kernel_elem(
    cg: &Codegen,
    kernel_expr: &Expr,
    kernel: &Callback,
    src: &Value,
    slot: usize,
) -> Option<LType> {
    crate::gpu::tagged_elem(src).or_else(|| kernel_elem_ltype(cg, kernel_expr, kernel, slot))
}

/// The shared preamble of every combinator that runs a kernel over `src`: the
/// `arg_i`-th argument as a callback, plus the element `LType` recovered from
/// the buffer's owner tag or the kernel's parameter at `slot`.
///
/// Admits every kernel form [GPU-KERNEL-FORM] (docs/specs/runtime/0034-GPUComputation.md):
/// [`callback_of`] resolves a named top-level function, an inline lambda, a
/// block-bodied lambda, a let-bound lambda, a capturing closure local and a
/// computed function value alike, and each spelling has a lowering in
/// [`crate::iter::invoke`]. The effect checker proves purity [GPU-KERNEL-PURE]
/// before codegen; foreign C calls also require an ABI the device cannot carry.
pub(crate) fn kernel_of(
    cg: &mut Codegen,
    args: &[Expr],
    arg_i: usize,
    src: &Value,
    slot: usize,
) -> Result<(Callback, Option<LType>)> {
    let expr = nth(args, arg_i)?;
    let kernel = match builtin::callback(cg, expr) {
        Some(kernel) => kernel,
        None => callback_of(cg, expr)?,
    };
    let elem = kernel_elem(cg, expr, &kernel, src, slot);
    Ok((kernel, elem))
}

/// The kernel parameter `LType` for a buffer element whose type the owner tag
/// did not pin: the raw word, matching [`crate::gpu`]'s element fallback.
pub(crate) fn slot(elem: Option<LType>) -> LType {
    elem.unwrap_or(LType::I64)
}

/// Lift `cb` to a module-scope function when the mode and the kernel's shape
/// allow it, else hand it back unchanged for the inlined lowering. `slots` are
/// the combinator-derived `LType`s of the kernel's own parameters, in call
/// order (accumulator first for `gpuFold`/`gpuScan`).
///
/// A named kernel is left alone: it already has an emitted symbol with a
/// concrete signature and the host loop already calls it
/// ([`crate::expr::call_with_values`]), so re-lifting would emit a second copy
/// of a body that exists. A scalar builtin receives a wrapper containing its
/// intrinsic value form. A known local lambda lifts with the environment fixed
/// at its binding; an opaque computed cell retains its ordinary indirect call.
pub(crate) fn extract(cg: &mut Codegen, cb: Callback, slots: &[LType]) -> Result<Callback> {
    if cg.gpu_kernels() == GpuKernelMode::Inline {
        return Ok(cb);
    }
    match cb {
        Callback::Named(name) if builtin::admissible(&name, slots) => {
            builtin::lift(cg, name, slots)
        }
        Callback::Local(..) => extract_local(cg, cb, slots),
        Callback::Named(_) | Callback::Value(..) | Callback::Extracted(_) => Ok(cb),
        Callback::Closed(..) => extract_closed(cg, cb, slots),
        Callback::Lambda(parameters, body, own, position) => {
            lift(cg, (parameters, body, position), own, slots)
        }
    }
}

/// Lift a known cell's body using its definition's immutable capture snapshot.
fn extract_local(cg: &mut Codegen, cb: Callback, slots: &[LType]) -> Result<Callback> {
    let Callback::Local(name, own) = &cb else {
        return Ok(cb);
    };
    match local_candidate(cg, name, own)
        .map(|candidate| extract_closed(cg, candidate, slots))
        .transpose()?
    {
        Some(lifted @ Callback::Extracted(_)) => Ok(lifted),
        _ => Ok(cb),
    }
}

/// The lambda a local names, through any `let f = g` renaming a static
/// handler arm introduced, with the environment fixed at its definition.
fn local_candidate(cg: &Codegen, name: &str, own: &FnSig) -> Option<Callback> {
    let name = crate::gpu_device::aliased(cg, name);
    let (parameters, body, position) = cg.lambda_def(&name)?.clone();
    let env = cg.lambda_envs.get(&name).cloned()?;
    Some(Callback::Closed(
        env,
        parameters,
        body,
        Some(own.clone()),
        position,
    ))
}

/// Resolve lexical captures before lifting, and retain them if extraction declines.
fn extract_closed(cg: &mut Codegen, cb: Callback, slots: &[LType]) -> Result<Callback> {
    let Callback::Closed(env, parameters, body, own, position) = cb else {
        return Ok(cb);
    };
    let definition = (parameters.clone(), body.clone(), position);
    let lifted = crate::closure::within_env(cg, &env, &body, |cg| {
        lift(cg, definition, own.clone(), slots)
    })?;
    Ok(match lifted {
        Callback::Lambda(..) => Callback::Closed(env, parameters, body, own, position),
        _ => lifted,
    })
}

/// Lift a lambda kernel, or hand the callback back untouched when its shape
/// declines extraction. Declining is always safe: it is the pre-extraction
/// lowering, which produces the same values — so a shape the flat ABI cannot
/// carry still runs as a kernel [GPU-KERNEL-FORM], it just runs inlined.
fn lift(
    cg: &mut Codegen,
    (parameters, body, position): crate::builder::LambdaDef,
    own: Option<FnSig>,
    slots: &[LType],
) -> Result<Callback> {
    let caps = crate::closure::capture_list(cg, &parameters, &body);
    if !admissible(cg, &parameters, &body, own.as_ref(), &caps, slots) {
        return Ok(Callback::Lambda(parameters, body, own, position));
    }
    let params = param_sigs(&parameters, own.as_ref(), slots);
    let kernel = Lifting {
        caps: &caps,
        parameters: &parameters,
        body: &body,
        own: own.as_ref(),
        position,
    };
    emit(cg, &kernel, params)
}

/// The pieces of one lambda kernel being lifted, travelling together so the
/// emitter's signature names a kernel rather than six loose fragments.
struct Lifting<'a> {
    caps: &'a [crate::closure::Capture],
    parameters: &'a [Parameter],
    body: &'a Expr,
    own: Option<&'a FnSig>,
    position: Option<osprey_ast::Position>,
}

/// Whether this lambda's shape fits the extracted ABI.
fn admissible(
    cg: &Codegen,
    parameters: &[Parameter],
    body: &Expr,
    own: Option<&FnSig>,
    caps: &[crate::closure::Capture],
    slots: &[LType],
) -> bool {
    parameters.len() == slots.len()
        && !host_bound(cg, &crate::closure::free_names(parameters, body))
        && caps.iter().all(|c| uniform_admissible(&c.val))
        && own.is_none_or(flat_slots)
}

/// Whether every declared parameter slot is a plain value. A `Result` slot
/// travels as an erased `i8*` and a Fiber slot carries an element shape; both
/// are host-side structure the flat device ABI has no representation for, so a
/// kernel declaring one keeps the inlined lowering.
fn flat_slots(sig: &FnSig) -> bool {
    sig.0
        .iter()
        .all(|p| p.result_inner.is_none() && p.fiber.is_none())
}

/// Free names the lifted function cannot see. [`Codegen::enter_nested_fn`]
/// clears the scope stack, the cell slots and the ARC ledger, but NOT
/// `lambdas` / `fn_ptr_locals` / `call_aliases`: a body reaching one of those
/// would beta-reduce or indirect-call against enclosing state the kernel no
/// longer has, and fall through to `call @f` on a symbol that is never defined
/// — a link failure with no source location. Extraction declines instead.
fn host_bound(cg: &Codegen, names: &BTreeSet<String>) -> bool {
    names.iter().any(|n| {
        cg.cell_slots.contains_key(n)
            || cg.lambda_def(n).is_some()
            || cg.fn_ptr_locals.contains_key(n)
            || cg.call_aliases.contains_key(n)
    })
}

/// Whether a capture can travel as an extracted-kernel parameter: a scalar
/// word, or a GPU buffer handle. A string, a record/union handle, an erased
/// box, a `Result` block or a Fiber carries host-side structure the flat
/// device ABI has no slot for — the same restriction [GPU-BUFFER-ELEM] places
/// on element data, and the same predicate ([`crate::gpu::is_scalar`]).
pub(crate) fn uniform_admissible(v: &Value) -> bool {
    let buffer_handle =
        matches!(v.ty, LType::Ptr) && v.osp_ty.as_deref().is_some_and(crate::gpu::is_buffer_owner);
    v.result_inner.is_none()
        && v.fiber_elem.is_none()
        && (crate::gpu::is_scalar(v.ty) || buffer_handle)
}

/// A flat scalar parameter slot — no `Result` layout, no Fiber shape — the only
/// kind the extracted ABI declares for an undeclared element or a uniform.
fn word_slot(ty: LType, inferred_type: Option<osprey_types::Type>) -> ParamSig {
    ParamSig {
        ty,
        result_inner: None,
        fiber: None,
        inferred_type,
    }
}

/// The kernel's own parameter slots: its inferred signature where it has one,
/// else the combinator-derived element/accumulator types.
fn param_sigs(parameters: &[Parameter], own: Option<&FnSig>, slots: &[LType]) -> Vec<ParamSig> {
    (0..parameters.len())
        .map(|i| match own.and_then(|s| s.0.get(i)).cloned() {
            Some(declared) => declared,
            None => word_slot(slots.get(i).copied().unwrap_or(LType::I64), None),
        })
        .collect()
}

/// Emit the lifted `define` and hand back the callback that calls it.
fn emit(cg: &mut Codegen, k: &Lifting<'_>, params: Vec<ParamSig>) -> Result<Callback> {
    let symbol = format!("{KERNEL_PREFIX}{}", cg.next_kernel_id());
    let uniforms: Vec<Value> = k.caps.iter().map(|c| c.val.clone()).collect();
    let slots: Vec<LType> = params.iter().map(|p| p.ty).collect();
    let (value, abort_abi) = define(cg, k, &symbol, &params)?;
    let device = crate::gpu_device::compile(cg, k.parameters, k.body, &slots, k.caps, value.ty);
    let sig = (
        params,
        value.ty,
        value.result_inner,
        k.own.and_then(|s| s.3.clone()),
        value.osp_ty.clone(),
        k.own
            .and_then(|s| s.5.clone())
            .or(value.inferred_type.clone()),
    );
    Ok(Callback::Extracted(Extracted {
        symbol,
        uniforms,
        sig,
        device,
        abort_abi,
    }))
}

/// The lifted `define` itself: a nested function whose parameters are the
/// kernel's and whose body is lowered through the shared nested-body
/// discipline, which emits the `ret`. The body is always in VALUE position —
/// it is what the function returns — whatever the enclosing statement was
/// doing with the loop.
fn define(
    cg: &mut Codegen,
    k: &Lifting<'_>,
    symbol: &str,
    params: &[ParamSig],
) -> Result<(Value, FnAbortAbi)> {
    let saved = cg.enter_nested_fn();
    crate::closure::begin_source(cg, symbol, k.position);
    let plist = declare(cg, k, params);
    let emitted = crate::closure::lower_fn_body(cg, k.body, k.own);
    let ret = emitted
        .as_ref()
        .map_or_else(|_| LType::I64.to_string(), Value::llvm_ty);
    let abi = kernel_abort_abi(cg);
    // Restore the enclosing function BEFORE propagating, so a failed body never
    // leaves the host's emission state clobbered ([`crate::closure`] does the
    // same).
    cg.exit_nested_fn(saved, &ret, symbol, &plist);
    Ok((emitted?, abi))
}

fn kernel_abort_abi(cg: &mut Codegen) -> FnAbortAbi {
    if crate::effects::is_wasm(cg) {
        if cg.abort.used_abort_exit {
            return FnAbortAbi::WasmGlobal;
        }
    } else if cg.abort.source == crate::effects::AbortCtxSource::LocalAlloca {
        cg.abort.source = crate::effects::AbortCtxSource::Param;
        return FnAbortAbi::CtxParam;
    }
    FnAbortAbi::None
}

/// The lifted function's parameter list — uniforms first, then the element
/// slots — with every name bound in the nested function's fresh scope.
fn declare(cg: &mut Codegen, k: &Lifting<'_>, params: &[ParamSig]) -> Vec<(LType, String)> {
    let mut plist = bind_uniforms(cg, k.caps);
    plist.extend(crate::closure::bind_params_from(
        cg,
        k.parameters,
        params,
        k.caps.len(),
    ));
    crate::closure::source_parameters(cg, k.parameters, k.caps.len());
    plist
}

/// Bind each uniform to its leading parameter register and collect the
/// `define`'s leading parameter list.
fn bind_uniforms(cg: &mut Codegen, caps: &[crate::closure::Capture]) -> Vec<(LType, String)> {
    let mut out = Vec::with_capacity(caps.len());
    for (i, c) in caps.iter().enumerate() {
        let reg = crate::llty::param_register(i);
        let sig = word_slot(c.val.ty, c.val.inferred_type.clone());
        // `incoming_param` registers no ownership: a uniform buffer handle is
        // BORROWED for the call's duration, exactly as a top-level function's
        // parameters are [GC-ARC-PERCEUS].
        let value = crate::cast::incoming_param(cg, format!("%{reg}"), sig, c.val.osp_ty.clone());
        cg.emit_debug_local(&c.name, &value);
        cg.bind(c.name.clone(), value);
        out.push((c.val.ty, reg));
    }
    out
}

/// Call an extracted kernel: the uniforms first, then this element's slots.
pub(crate) fn extracted_call(
    cg: &mut Codegen,
    kernel: &Extracted,
    args: Vec<Value>,
) -> Result<Value> {
    crate::closure::call_symbol_abi(
        cg,
        &kernel.symbol,
        &kernel.sig,
        &kernel.uniforms,
        args,
        kernel.abort_abi,
    )
}

#[cfg(test)]
mod tests {
    use super::{mode_of, GpuKernelMode};

    /// The parsed mode, or the rendered error — assertable without requiring
    /// `PartialEq` on the codegen error type.
    fn parsed(value: Option<&str>) -> Result<GpuKernelMode, String> {
        mode_of(value).map_err(|e| e.to_string())
    }

    #[test]
    fn unset_and_named_modes_parse() {
        assert_eq!(parsed(None), Ok(GpuKernelMode::Extract));
        assert_eq!(parsed(Some("")), Ok(GpuKernelMode::Extract));
        assert_eq!(parsed(Some("extract")), Ok(GpuKernelMode::Extract));
        assert_eq!(parsed(Some(" inline ")), Ok(GpuKernelMode::Inline));
    }

    #[test]
    fn an_unrecognised_mode_is_an_error_not_a_fallback() {
        let message = parsed(Some("nope")).err().unwrap_or_default();
        crate::testkit::shows(&message, &["OSPREY_GPU_KERNELS=nope"]);
    }
}
