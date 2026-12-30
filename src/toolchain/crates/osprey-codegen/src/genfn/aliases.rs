//! Alias resolution and indirect function-value calls for generic inlining.

use crate::builder::{Codegen, FnSig};
use crate::error::Result;
use crate::llty::Value;
use osprey_ast::{Expr, NamedArgument};

/// When an argument is a bare name that is a callee (a function/builtin) rather
/// than a bound value or a nullary constructor, return the callee it stands for
/// so the parameter can redirect calls to it. A forwarded parameter of an
/// enclosing inline is itself an alias: it resolves to that callee, not to its
/// own name, which no symbol defines (#280).
pub(super) fn alias_target(cg: &Codegen, arg: &Expr) -> Option<String> {
    match arg {
        Expr::Identifier(n)
            if cg.lookup(n).is_none()
                && !cg.is_ctor(n)
                && (cg.lambda_def(n).is_some() || !value_binding(cg, n)) =>
        {
            Some(cg.call_aliases.get(n).cloned().unwrap_or_else(|| n.clone()))
        }
        _ => None,
    }
}

/// Whether `name` is a file-scope or handler-promoted binding holding a VALUE.
///
/// Absence from `lookup` does not mean "a bare callee name". Two ordinary
/// bindings are deliberately not scope-bound: a `mut` a handler arm reads,
/// which [EFFECTS-HANDLER-STATE] promotes to a heap cell, and a file-scope
/// binding read from inside a function body, which lives in its module global
/// ([`crate::globals`]). Reading either as a callee aliased it as a function,
/// and codegen then demanded a signature the author never wrote. A global that
/// really does hold a function keeps aliasing, which is what `let g = identity`
/// needs.
fn value_binding(cg: &Codegen, name: &str) -> bool {
    cg.cell_slots.contains_key(name)
        || (cg.module_globals.contains_key(name) && crate::globals::fn_type(cg, name).is_none())
}

/// The ABI of the function value `name`. One reached through a module global has
/// no entry in this frame's tables: its ABI comes from the global's inferred
/// type ([`crate::globals`]).
fn indirect_sig(cg: &Codegen, name: &str) -> Option<FnSig> {
    cg.fn_ptr_locals.get(name).cloned().or_else(|| {
        crate::globals::fn_type(cg, name)
            .as_ref()
            .and_then(|t| Codegen::fn_value_sig(&cg.prog, t))
    })
}

/// If `name` is a function-typed local (a higher-order parameter or a let-bound
/// function value), lower `f(x)` to a closure call: extract the fnptr from the
/// cell `name` holds and call it with the cell as env ([`crate::closure`]).
pub(crate) fn try_indirect(
    cg: &mut Codegen,
    name: &str,
    args: &[Expr],
    named: &[NamedArgument],
    is_tail: crate::tco::TailPosition,
) -> Result<Option<Value>> {
    let Some(sig) = indirect_sig(cg, name) else {
        return Ok(None);
    };
    let local = cg.cell_read(name).or_else(|| cg.lookup(name));
    let Some(handle) = local.or_else(|| crate::globals::read(cg, name)) else {
        return Ok(None);
    };
    crate::arc::share_cell_callee(cg, name, &handle);
    let exprs = crate::expr::arg_exprs(args, named);
    cg.tail.position = is_tail.inside();
    crate::closure::cell_call_exprs(cg, &handle.operand, &sig, &exprs).map(Some)
}
