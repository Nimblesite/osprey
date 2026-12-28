//! Cell-mutation-free purity analysis for ARC mutable-cell pinning
//! ([GC-ARC-PERCEUS], OF-05 / Pi11 #4).
//!
//! Under ARC, a mutable cell's heap value can only be replaced and freed while a
//! borrow of it is live if some operation executes between the cell load and the
//! borrow's last use that can reassign a cell (`Stmt::Assignment`, `perform`,
//! `resume`, concurrency ops, non-`Arith` handlers, indirect/method/pipe/extern
//! calls, or calls to functions that transitively do any of those).
//!
//! Computing the module-wide fixed point of cell-mutation-free functions lets
//! ARC omit `osp_retain`/`osp_release` pins inside provably pure functions and
//! immediate non-borrowing consumers (pure scalar builtins, binary ops, pure
//! scalar field loads, pure `let`/cell initializers) while preserving every
//! OF-05 pin and `--memory=ownership` check wherever mutation is possible.

use crate::builder::Codegen;
use osprey_ast::{Expr, NamedArgument, Program, Stmt};
use std::collections::{BTreeMap, BTreeSet};

/// Execute `f` with ARC cell-read pinning elided when `elide` is true,
/// restoring the previous state afterwards.
pub(crate) fn with_elided_cell_pin<T>(
    cg: &mut Codegen,
    elide: bool,
    f: impl FnOnce(&mut Codegen) -> T,
) -> T {
    let depth = cg.arc.cell_pin_elide_depth;
    cg.arc.cell_pin_elide_depth = depth + usize::from(elide);
    let out = f(cg);
    // A lifted function that an error left half-written has its own depth.
    cg.arc.cell_pin_elide_depth = depth;
    out
}

const PURE_SCALAR_BUILTINS: &[&str] = &[
    "length",
    "listLength",
    "mapSize",
    "isEmpty",
    "byteLength",
    "stringLength",
    "contains",
    "startsWith",
    "endsWith",
    "indexOf",
    "mapContains",
    "structuralEquals",
];

const EXTRA_PURE_LEAF_BUILTINS: &[&str] = &[
    "toString",
    "listGet",
    "mapGet",
    "substring",
    "trim",
    "trimStart",
    "trimEnd",
    "toUpper",
    "toLower",
    "replace",
    "split",
    "join",
    "listAppend",
    "listPrepend",
    "listConcat",
    "listSlice",
    "listTake",
    "listDrop",
    "listReverse",
    "mapSet",
    "mapRemove",
    "mapMerge",
    "mapKeys",
    "mapValues",
    "List",
    "Map",
    "range",
];

/// Pure leaf builtins that execute no Osprey callbacks/effects and ALWAYS return
/// an unmanaged scalar (so their result can never borrow a mutable cell).
pub(crate) fn is_pure_scalar_builtin(name: &str) -> bool {
    PURE_SCALAR_BUILTINS.contains(&name)
        || (name != "toString" && crate::expr::has_value_form(name))
}

/// Pure leaf builtins that execute no Osprey callbacks/effects and cannot mutate
/// any mutable cell (superset of [`is_pure_scalar_builtin`] for purity scans).
fn is_cell_mutation_free_builtin(name: &str) -> bool {
    is_pure_scalar_builtin(name) || EXTRA_PURE_LEAF_BUILTINS.contains(&name)
}

/// Compute the module-wide fixed point of top-level functions whose bodies (and
/// transitive callees) can never mutate any mutable cell.
pub(crate) fn infer_pure_cell_fns(cg: &mut Codegen, program: &Program) {
    let file_lets: BTreeSet<String> = program
        .statements
        .iter()
        .filter_map(|s| match s {
            Stmt::Let { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect();
    let mut candidates: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for stmt in &program.statements {
        if let Stmt::Function {
            name,
            parameters,
            body,
            ..
        } = stmt
            && name != "main"
        {
            let mut bound: BTreeSet<String> = parameters.iter().map(|p| p.name.clone()).collect();
            let mut deps = BTreeSet::new();
            let ctx = ScanCtx::Module {
                cg,
                file_lets: &file_lets,
                deps: &mut deps,
            };
            if scan_expr(body, &mut bound, ctx) {
                drop(candidates.insert(name.clone(), deps));
            }
        }
    }
    cg.ownership.pure_cell_fns = solve_pure_fixpoint(&candidates);
}

fn solve_pure_fixpoint(candidates: &BTreeMap<String, BTreeSet<String>>) -> BTreeSet<String> {
    let mut pure: BTreeSet<String> = candidates.keys().cloned().collect();
    loop {
        let next: BTreeSet<String> = pure
            .iter()
            .filter(|name| {
                candidates
                    .get(*name)
                    .is_some_and(|deps| deps.iter().all(|dep| pure.contains(dep)))
            })
            .cloned()
            .collect();
        if next.len() == pure.len() {
            return next;
        }
        pure = next;
    }
}

/// Whether evaluating `expr` in `cg`'s current lexical scope may mutate any
/// mutable cell (directly or via effects, callbacks, externs, or non-pure calls).
pub(crate) fn expr_may_mutate(cg: &Codegen, expr: &Expr) -> bool {
    let mut bound = BTreeSet::new();
    !scan_expr(expr, &mut bound, ScanCtx::Live(cg))
}

/// Whether a direct call to resolved `name` with `args`/`named` can safely elide
/// ARC cell-read pinning across its arguments and call.
pub(crate) fn can_elide_cell_pins_for_call(
    cg: &Codegen,
    name: &str,
    args: &[Expr],
    named: &[NamedArgument],
) -> bool {
    let safe_callee = (is_pure_scalar_builtin(name) && !crate::builtin_values::shadowed(cg, name))
        || (cg.ownership.pure_cell_fns.contains(name) && !cg.fn_defs.contains_key(name));
    safe_callee
        && args.iter().all(|a| !expr_may_mutate(cg, a))
        && named.iter().all(|n| !expr_may_mutate(cg, &n.value))
}

/// Whether `expr` directly references any mutable cell in scope (ignoring
/// deferred lambda bodies).
pub(crate) fn expr_reads_mutable_cell(cg: &Codegen, expr: &Expr) -> bool {
    match expr {
        Expr::Identifier(name) => super::is_mutable_cell(cg, name),
        Expr::Update { record, fields } => {
            super::is_mutable_cell(cg, record)
                || fields.iter().any(|f| expr_reads_mutable_cell(cg, &f.value))
        }
        Expr::Lambda { .. } => false,
        Expr::FieldAccess { target, .. } => expr_reads_mutable_cell(cg, target),
        Expr::Index { target, index } => {
            expr_reads_mutable_cell(cg, target) || expr_reads_mutable_cell(cg, index)
        }
        _ => {
            let mut names = BTreeSet::new();
            osprey_ast::freevars::free_idents(expr, &mut names);
            names.iter().any(|n| super::is_mutable_cell(cg, n))
        }
    }
}

enum ScanCtx<'a> {
    Module {
        cg: &'a Codegen,
        file_lets: &'a BTreeSet<String>,
        deps: &'a mut BTreeSet<String>,
    },
    Live(&'a Codegen),
}

impl ScanCtx<'_> {
    fn reborrow(&mut self) -> ScanCtx<'_> {
        match self {
            ScanCtx::Module {
                cg,
                file_lets,
                deps,
            } => ScanCtx::Module {
                cg,
                file_lets,
                deps,
            },
            ScanCtx::Live(cg) => ScanCtx::Live(cg),
        }
    }

    fn check_callee(&mut self, callee: &str, bound: &BTreeSet<String>) -> bool {
        if bound.contains(callee) {
            return false;
        }
        match self {
            ScanCtx::Module {
                cg,
                file_lets,
                deps,
            } => {
                if file_lets.contains(callee) || cg.extern_params.contains_key(callee) {
                    return false;
                }
                if cg.fn_params.contains_key(callee) {
                    let _ = deps.insert(callee.to_owned());
                    return true;
                }
                is_cell_mutation_free_builtin(callee)
            }
            ScanCtx::Live(cg) => {
                let shadowed = cg.is_local_binding(callee)
                    || cg.lambda_def(callee).is_some()
                    || cg.inline_lambdas.contains_key(callee)
                    || cg.call_aliases.contains_key(callee)
                    || cg.extern_params.contains_key(callee)
                    || cg.module_globals.contains_key(callee);
                if shadowed {
                    return false;
                }
                if cg.fn_params.contains_key(callee) {
                    return cg.ownership.pure_cell_fns.contains(callee);
                }
                is_cell_mutation_free_builtin(callee)
            }
        }
    }
}

fn scan_expr(expr: &Expr, bound: &mut BTreeSet<String>, mut ctx: ScanCtx<'_>) -> bool {
    match expr {
        Expr::Integer(_)
        | Expr::Float(_)
        | Expr::Str(_)
        | Expr::Bool(_)
        | Expr::Identifier(_)
        | Expr::Path(_)
        | Expr::Lambda { .. }
        | Expr::Instance { .. } => true,
        Expr::Perform { .. }
        | Expr::MethodCall { .. }
        | Expr::Resume(_)
        | Expr::Spawn { .. }
        | Expr::Yield(_)
        | Expr::Await(_)
        | Expr::Send { .. }
        | Expr::Recv(_)
        | Expr::Select { .. } => false,
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } => scan_call(function, arguments, named_arguments, bound, ctx),
        Expr::Block {
            statements, value, ..
        } => scan_block(statements, value.as_deref(), bound, ctx),
        Expr::Match { value, arms } => scan_match(value, arms, bound, ctx),
        Expr::Handler {
            effect,
            arms,
            return_clause,
            finally,
            body,
            ..
        } => {
            effect == "Arith"
                && scan_expr(body, bound, ctx.reborrow())
                && arms
                    .iter()
                    .all(|a| scan_handler_arm(a, bound, ctx.reborrow()))
                && return_clause
                    .as_deref()
                    .is_none_or(|e| scan_expr(e, bound, ctx.reborrow()))
                && finally
                    .as_deref()
                    .is_none_or(|e| scan_expr(e, bound, ctx.reborrow()))
        }
        other => scan_simple_children(other, bound, ctx),
    }
}

fn scan_call(
    function: &Expr,
    arguments: &[Expr],
    named_arguments: &[NamedArgument],
    bound: &mut BTreeSet<String>,
    mut ctx: ScanCtx<'_>,
) -> bool {
    let Expr::Identifier(callee) = crate::expr::unapplied(function) else {
        return false;
    };
    ctx.check_callee(callee, bound)
        && arguments
            .iter()
            .all(|a| scan_expr(a, bound, ctx.reborrow()))
        && named_arguments
            .iter()
            .all(|n| scan_expr(&n.value, bound, ctx.reborrow()))
}

fn scan_block(
    statements: &[Stmt],
    value: Option<&Expr>,
    bound: &mut BTreeSet<String>,
    mut ctx: ScanCtx<'_>,
) -> bool {
    let saved = bound.clone();
    let ok = statements
        .iter()
        .all(|stmt| scan_stmt(stmt, bound, ctx.reborrow()))
        && value.is_none_or(|v| scan_expr(v, bound, ctx.reborrow()));
    *bound = saved;
    ok
}

fn scan_stmt(stmt: &Stmt, bound: &mut BTreeSet<String>, ctx: ScanCtx<'_>) -> bool {
    match stmt {
        Stmt::Let { name, value, .. } => {
            let ok = scan_expr(value, bound, ctx);
            let _ = bound.insert(name.clone());
            ok
        }
        Stmt::Expr { value, .. } => scan_expr(value, bound, ctx),
        Stmt::Function { name, .. } => {
            let _ = bound.insert(name.clone());
            true
        }
        // Assignments and any other statement forms conservatively allow cell mutation.
        _ => false,
    }
}

fn scan_match(
    value: &Expr,
    arms: &[osprey_ast::MatchArm],
    bound: &mut BTreeSet<String>,
    mut ctx: ScanCtx<'_>,
) -> bool {
    if !scan_expr(value, bound, ctx.reborrow()) {
        return false;
    }
    arms.iter().all(|arm| {
        let saved = bound.clone();
        bound.extend(osprey_ast::freevars::pattern_bindings(&arm.pattern));
        let ok = scan_expr(&arm.body, bound, ctx.reborrow());
        *bound = saved;
        ok
    })
}

fn scan_handler_arm(
    arm: &osprey_ast::HandlerArm,
    bound: &mut BTreeSet<String>,
    ctx: ScanCtx<'_>,
) -> bool {
    let saved = bound.clone();
    bound.extend(arm.params.iter().cloned());
    let ok = scan_expr(&arm.body, bound, ctx);
    *bound = saved;
    ok
}

fn scan_simple_children(expr: &Expr, bound: &mut BTreeSet<String>, mut ctx: ScanCtx<'_>) -> bool {
    match expr {
        Expr::Binary { left, right, .. } => {
            scan_expr(left, bound, ctx.reborrow()) && scan_expr(right, bound, ctx)
        }
        Expr::Unary { operand, .. }
        | Expr::FieldAccess {
            target: operand, ..
        }
        | Expr::TypeApply {
            function: operand, ..
        }
        | Expr::Mask { body: operand, .. } => scan_expr(operand, bound, ctx),
        Expr::Index { target, index } => {
            scan_expr(target, bound, ctx.reborrow()) && scan_expr(index, bound, ctx)
        }
        Expr::List(items, _) => items.iter().all(|e| scan_expr(e, bound, ctx.reborrow())),
        Expr::Map(entries) => entries.iter().all(|e| {
            scan_expr(&e.key, bound, ctx.reborrow()) && scan_expr(&e.value, bound, ctx.reborrow())
        }),
        Expr::Object(fields)
        | Expr::TypeConstructor { fields, .. }
        | Expr::Update { fields, .. } => fields
            .iter()
            .all(|f| scan_expr(&f.value, bound, ctx.reborrow())),
        Expr::InterpolatedStr(parts) => parts.iter().all(|p| match p {
            osprey_ast::InterpolatedPart::Text(_) => true,
            osprey_ast::InterpolatedPart::Expr(e) => scan_expr(e, bound, ctx.reborrow()),
        }),
        _ => false,
    }
}

#[cfg(test)]
#[path = "cell_purity_tests.rs"]
mod tests;
