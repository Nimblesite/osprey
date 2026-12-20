//! Non-escaping list parameter and expression analysis for stack-allocated
//! `[..., ...rest]` list views (`osprey_list_view_into`).
//!
//! A parameter `p` of a top-level function is non-escaping when every path
//! through the function only inspects `p` (read-only list queries, pattern
//! matches, or passing `p` / its list tails to other non-escaping parameters)
//! and never returns, stores, captures, derives from, or suspends over it.
//! Proved by optimistic fixed-point iteration over the elaborated module.

use super::Codegen;
use osprey_ast::{AstNode, Expr, MatchArm, Parameter, Pattern, Program, Stmt};
use std::collections::{BTreeMap, BTreeSet};

/// For each top-level function, which parameters never escape.
pub(crate) type NonEscapingParams = BTreeMap<String, Vec<bool>>;

/// Read-only list builtins `(name, exact_arity)` whose first argument is only
/// inspected and never escapes or is alias-returned.
const READONLY_LIST_BUILTINS: [(&str, usize); 5] = [
    ("listLength", 1),
    ("length", 1),
    ("isEmpty", 1),
    ("listGet", 2),
    ("listContains", 2),
];

use crate::tco::unwrap_block;

fn free_mentions(expr: &Expr, name: &str) -> bool {
    let mut free = BTreeSet::new();
    osprey_ast::freevars::free_idents(expr, &mut free);
    free.contains(name)
}

fn is_ident(expr: &Expr, name: &str) -> bool {
    matches!(unwrap_block(expr), Expr::Identifier(id) if id == name)
}

fn contains_effect_or_spawn(node: AstNode<'_>) -> bool {
    let here = matches!(
        node,
        AstNode::Expression(
            Expr::Perform { .. } | Expr::Handler { .. } | Expr::Spawn { .. } | Expr::Resume { .. }
        )
    );
    if here {
        return true;
    }
    let mut below = false;
    node.for_each_child(|child| {
        if !below {
            below = contains_effect_or_spawn(child);
        }
    });
    below
}

fn non_escaping_in_block(
    statements: &[Stmt],
    tail: Option<&Expr>,
    name: &str,
    table: &NonEscapingParams,
    shadowed: &BTreeSet<String>,
) -> bool {
    let mut local = shadowed.clone();
    for stmt in statements {
        match stmt {
            Stmt::Let {
                name: bound, value, ..
            } => {
                if !non_escaping_in_expr(value, name, table, &local) {
                    return false;
                }
                let _ = local.insert(bound.clone());
                if bound == name {
                    return true;
                }
            }
            Stmt::Expr { value, .. } => {
                if !non_escaping_in_expr(value, name, table, &local) {
                    return false;
                }
            }
            Stmt::Function { name: bound, .. } => {
                if stmt_free_mentions(stmt, name) {
                    return false;
                }
                let _ = local.insert(bound.clone());
                if bound == name {
                    return true;
                }
            }
            other => {
                if stmt_free_mentions(other, name) {
                    return false;
                }
            }
        }
    }
    tail.is_none_or(|value| non_escaping_in_expr(value, name, table, &local))
}

fn non_escaping_in_scrutinee_arm(
    arm: &MatchArm,
    name: &str,
    table: &NonEscapingParams,
    shadowed: &BTreeSet<String>,
) -> bool {
    let mut inner = shadowed.clone();
    match &arm.pattern {
        Pattern::List { elements, rest } => {
            for pat in elements {
                inner.extend(osprey_ast::freevars::pattern_bindings(pat));
            }
            let tail_ok = match rest.as_deref() {
                Some(tail) if tail != "_" => {
                    let mut tail_shadowed = inner.clone();
                    let _ = tail_shadowed.remove(tail);
                    let ok = non_escaping_in_expr(&arm.body, tail, table, &tail_shadowed);
                    let _ = inner.insert(tail.to_owned());
                    ok
                }
                _ => true,
            };
            tail_ok && non_escaping_in_expr(&arm.body, name, table, &inner)
        }
        Pattern::Wildcard => non_escaping_in_expr(&arm.body, name, table, &inner),
        Pattern::Binding(bound) => {
            let bound_ok = if bound == "_" {
                true
            } else {
                let mut bound_shadowed = inner.clone();
                let _ = bound_shadowed.remove(bound);
                non_escaping_in_expr(&arm.body, bound, table, &bound_shadowed)
            };
            let _ = inner.insert(bound.clone());
            bound_ok && non_escaping_in_expr(&arm.body, name, table, &inner)
        }
        _ => false,
    }
}

fn non_escaping_in_match(
    value: &Expr,
    arms: &[MatchArm],
    name: &str,
    table: &NonEscapingParams,
    shadowed: &BTreeSet<String>,
) -> bool {
    if is_ident(value, name) {
        return arms
            .iter()
            .all(|arm| non_escaping_in_scrutinee_arm(arm, name, table, shadowed));
    }
    if !non_escaping_in_expr(value, name, table, shadowed) {
        return false;
    }
    arms.iter().all(|arm| {
        let mut inner = shadowed.clone();
        inner.extend(osprey_ast::freevars::pattern_bindings(&arm.pattern));
        non_escaping_in_expr(&arm.body, name, table, &inner)
    })
}

fn callee_borrows_arg(
    function: &Expr,
    index: usize,
    arg_count: usize,
    table: &NonEscapingParams,
    shadowed: &BTreeSet<String>,
) -> bool {
    let Some(Expr::Identifier(callee)) = super::params::named_callee(function) else {
        return false;
    };
    if shadowed.contains(callee) {
        return false;
    }
    if index == 0
        && READONLY_LIST_BUILTINS
            .iter()
            .any(|&(name, arity)| name == callee.as_str() && arity == arg_count)
    {
        return true;
    }
    table
        .get(callee.as_str())
        .filter(|flags| flags.len() == arg_count)
        .and_then(|flags| flags.get(index))
        .copied()
        .unwrap_or(false)
}

fn non_escaping_in_call(
    function: &Expr,
    arguments: &[Expr],
    named_arguments: &[osprey_ast::NamedArgument],
    name: &str,
    table: &NonEscapingParams,
    shadowed: &BTreeSet<String>,
) -> bool {
    if !named_arguments.is_empty() || free_mentions(function, name) {
        return false;
    }
    arguments.iter().enumerate().all(|(idx, arg)| {
        if is_ident(arg, name) {
            callee_borrows_arg(function, idx, arguments.len(), table, shadowed)
        } else {
            non_escaping_in_expr(arg, name, table, shadowed)
        }
    })
}

fn non_escaping_in_expr(
    expr: &Expr,
    name: &str,
    table: &NonEscapingParams,
    shadowed: &BTreeSet<String>,
) -> bool {
    if shadowed.contains(name) || !free_mentions(expr, name) {
        return true;
    }
    if contains_effect_or_spawn(AstNode::Expression(expr)) {
        return false;
    }
    match expr {
        Expr::Block {
            statements, value, ..
        } => non_escaping_in_block(statements, value.as_deref(), name, table, shadowed),
        Expr::Match { value, arms } => non_escaping_in_match(value, arms, name, table, shadowed),
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } => non_escaping_in_call(function, arguments, named_arguments, name, table, shadowed),
        Expr::Binary { left, right, .. } => {
            !is_ident(left, name)
                && !is_ident(right, name)
                && non_escaping_in_expr(left, name, table, shadowed)
                && non_escaping_in_expr(right, name, table, shadowed)
        }
        Expr::Unary { operand, .. } => {
            !is_ident(operand, name) && non_escaping_in_expr(operand, name, table, shadowed)
        }
        Expr::Index { target, index } => {
            !is_ident(index, name)
                && (is_ident(target, name) || non_escaping_in_expr(target, name, table, shadowed))
                && non_escaping_in_expr(index, name, table, shadowed)
        }
        _ => false,
    }
}

/// Infer which parameters of each top-level function never escape.
pub(crate) fn infer(cg: &mut Codegen, program: &Program) {
    let mut defs: Vec<(&str, &[Parameter], &Expr)> = Vec::new();
    let mut table: NonEscapingParams = BTreeMap::new();
    let mut globals = BTreeSet::new();
    for stmt in &program.statements {
        match stmt {
            Stmt::Function {
                name,
                parameters,
                body,
                ..
            } => {
                defs.push((name.as_str(), parameters.as_slice(), body));
                drop(table.insert(name.clone(), vec![true; parameters.len()]));
            }
            Stmt::Let { name, .. } => {
                let _ = globals.insert(name.clone());
            }
            _ => {}
        }
    }
    refine_non_escaping(&defs, &globals, &mut table);
    cg.ownership.non_escaping_params = table;
    cg.ownership.rodata_returns = infer_rodata_returns(&defs, &globals);
}

fn refine_non_escaping(
    defs: &[(&str, &[Parameter], &Expr)],
    globals: &BTreeSet<String>,
    table: &mut NonEscapingParams,
) {
    loop {
        let mut changed = false;
        for &(name, params, body) in defs {
            let mut shadowed = globals.clone();
            shadowed.extend(params.iter().map(|p| p.name.clone()));
            for (idx, param) in params.iter().enumerate() {
                if !table
                    .get(name)
                    .and_then(|v| v.get(idx))
                    .copied()
                    .unwrap_or(false)
                {
                    continue;
                }
                let mut others = shadowed.clone();
                let _ = others.remove(&param.name);
                if !non_escaping_in_expr(body, &param.name, table, &others)
                    && let Some(slot) = table.get_mut(name).and_then(|v| v.get_mut(idx))
                {
                    *slot = false;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

fn stmt_free_mentions(stmt: &Stmt, name: &str) -> bool {
    let mut free = BTreeSet::new();
    osprey_ast::freevars::free_idents_of_stmts(std::slice::from_ref(stmt), None, &mut free);
    free.contains(name)
}

fn bind_block_shadows(statements: &[Stmt], shadowed: &BTreeSet<String>) -> BTreeSet<String> {
    let mut local = shadowed.clone();
    for stmt in statements {
        if let Stmt::Let { name, .. } | Stmt::Function { name, .. } = stmt {
            let _ = local.insert(name.clone());
        }
    }
    local
}

fn expr_returns_rodata(
    expr: &Expr,
    known: &BTreeSet<String>,
    arities: &BTreeMap<String, usize>,
    shadowed: &BTreeSet<String>,
) -> bool {
    if contains_effect_or_spawn(AstNode::Expression(expr)) {
        return false;
    }
    match unwrap_block(expr) {
        Expr::Str(lit) => !lit.contains('\0'),
        Expr::Block {
            statements,
            value: Some(tail),
            ..
        } => {
            let local = bind_block_shadows(statements, shadowed);
            expr_returns_rodata(tail, known, arities, &local)
        }
        Expr::Match { arms, .. } => {
            !arms.is_empty()
                && arms.iter().all(|arm| {
                    let mut inner = shadowed.clone();
                    inner.extend(osprey_ast::freevars::pattern_bindings(&arm.pattern));
                    expr_returns_rodata(&arm.body, known, arities, &inner)
                })
        }
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } if named_arguments.is_empty() => matches!(
            super::params::named_callee(function),
            Some(Expr::Identifier(callee))
                if !shadowed.contains(callee)
                    && known.contains(callee)
                    && arities.get(callee) == Some(&arguments.len())
        ),
        _ => false,
    }
}

fn infer_rodata_returns(
    defs: &[(&str, &[Parameter], &Expr)],
    globals: &BTreeSet<String>,
) -> BTreeSet<String> {
    let arities: BTreeMap<String, usize> = defs
        .iter()
        .map(|&(name, params, _)| (name.to_owned(), params.len()))
        .collect();
    let mut known: BTreeSet<String> = defs.iter().map(|&(name, _, _)| name.to_owned()).collect();
    loop {
        let next: BTreeSet<String> = known
            .iter()
            .filter(|name| {
                defs.iter()
                    .find(|&&(def_name, _, _)| def_name == name.as_str())
                    .is_some_and(|&(_, params, body)| {
                        let mut shadowed = globals.clone();
                        shadowed.extend(params.iter().map(|p| p.name.clone()));
                        expr_returns_rodata(body, &known, &arities, &shadowed)
                    })
            })
            .cloned()
            .collect();
        if next.len() == known.len() {
            return next;
        }
        known = next;
    }
}

/// Whether every return path of `function` produces a static rodata string literal.
pub(crate) fn returns_rodata(cg: &Codegen, function: &str) -> bool {
    let written = crate::monofn::source_name(function);
    cg.ownership.rodata_returns.contains(written)
}

/// Whether `function`'s `index`-th parameter is statically proven non-escaping.
pub(crate) fn is_non_escaping_param(cg: &Codegen, function: &str, index: usize) -> bool {
    let written = crate::monofn::source_name(function);
    cg.ownership
        .non_escaping_params
        .get(written)
        .and_then(|flags| flags.get(index))
        .copied()
        .unwrap_or(false)
}

/// Whether `name` does not escape `expr` and `expr` performs no control effect
/// or fiber spawn that could outlive a stack-allocated list view.
pub(crate) fn expr_non_escaping(cg: &Codegen, expr: &Expr, name: &str) -> bool {
    fold_element_borrows(cg, expr, name, &[])
}

pub(crate) fn fold_element_borrows(
    cg: &Codegen,
    expr: &Expr,
    name: &str,
    params: &[Parameter],
) -> bool {
    let mut shadowed: BTreeSet<String> = cg.local_names().map(str::to_owned).collect();
    shadowed.extend(params.iter().map(|p| p.name.clone()));
    shadowed.extend(cg.inline_lambdas.keys().cloned());
    shadowed.extend(cg.fn_ptr_locals.keys().cloned());
    shadowed.extend(cg.lambdas.keys().cloned());
    shadowed.extend(cg.file_lambdas.keys().cloned());
    shadowed.extend(cg.call_aliases.keys().cloned());
    let _ = shadowed.remove(name);
    !contains_effect_or_spawn(AstNode::Expression(expr))
        && non_escaping_in_expr(expr, name, &cg.ownership.non_escaping_params, &shadowed)
}
