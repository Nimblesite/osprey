//! Syntactic verification of counted self-TCO loops eligible for flat-span
//! fast-loop versioning (#565).

use super::FastSpanPlan;
use crate::builder::{Codegen, ParamSig};
use crate::llty::LType;
use crate::tco::scan::{callee_ident, match_call_args};
use crate::tco::self_loop::{PreparedSelfTco, VaryingParam};
use crate::tco::{arm_bool_value, references_name, unwrap_block};
use osprey_ast::{AstNode, Expr, Parameter, Stmt};
use std::collections::BTreeSet;

/// Whether a varying slot holds a scalar `List<T>` eligible for flat reservation.
pub(in crate::tco) fn is_scalar_list_slot(slot: &VaryingParam) -> bool {
    if let Some(osprey_types::Type::Con { name, args }) = &slot.inferred_type {
        return name == osprey_types::names::LIST
            && args.first().is_some_and(crate::iter::is_scalar_type);
    }
    slot.owner
        .as_deref()
        .and_then(|o| o.strip_prefix("List<")?.strip_suffix('>'))
        .is_some_and(|e| {
            matches!(
                e,
                "int"
                    | "float"
                    | "bool"
                    | "i8"
                    | "i16"
                    | "i32"
                    | "i64"
                    | "u8"
                    | "u16"
                    | "u32"
                    | "u64"
                    | "f16"
                    | "f32"
                    | "f64"
            )
        })
}

/// Extract `(idx_index, idx_name, start_reg, end_operand)` for a top-level
/// `match idx < end { .. }` where `idx` is an `i64` varying parameter and `end`
/// is a positive integer literal or invariant `i64` parameter.
fn counted_bounds<'a>(
    body: &'a Expr,
    parameters: &[Parameter],
    varying: &[VaryingParam],
    invariants: &[(usize, String)],
    llvm_params: &[(LType, String)],
) -> Option<(usize, &'a str, String, String, &'a [osprey_ast::MatchArm])> {
    let Expr::Match { value, arms } = unwrap_block(body) else {
        return None;
    };
    let Expr::Binary {
        op, left, right, ..
    } = unwrap_block(value)
    else {
        return None;
    };
    if op != "<" {
        return None;
    }
    let Expr::Identifier(idx_name) = unwrap_block(left) else {
        return None;
    };
    let idx_vp = varying
        .iter()
        .find(|vp| vp.name == *idx_name && vp.sig.ty == LType::I64)?;
    let start = format!("%{}", llvm_params.get(idx_vp.index)?.1);
    let end = bound_operand(right, parameters, invariants, llvm_params)?;
    Some((idx_vp.index, idx_name.as_str(), start, end, arms.as_slice()))
}

fn bound_operand(
    expr: &Expr,
    parameters: &[Parameter],
    invariants: &[(usize, String)],
    llvm_params: &[(LType, String)],
) -> Option<String> {
    match unwrap_block(expr) {
        Expr::Integer(n) if *n > 0 => Some(n.to_string()),
        Expr::Identifier(end_name) => {
            let (pos, op) = invariants
                .iter()
                .find(|(i, _)| parameters.get(*i).is_some_and(|p| p.name == *end_name))?;
            (llvm_params.get(*pos)?.0 == LType::I64).then(|| op.clone())
        }
        _ => None,
    }
}

/// Analyze `body` for counted flat-span eligibility on top of `prep`.
pub(in crate::tco) fn plan<'a>(
    cg: &Codegen,
    prep: &PreparedSelfTco,
    parameters: &[Parameter],
    body: &'a Expr,
    param_sig: &[(ParamSig, Option<String>)],
    llvm_params: &[(LType, String)],
) -> Option<FastSpanPlan<'a>> {
    if cg.coverage.is_some() {
        return None;
    }
    let (idx_index, idx_name, start, end, arms) = counted_bounds(
        body,
        parameters,
        &prep.varying,
        &prep.invariants,
        llvm_params,
    )?;
    let (body_true, body_false) = split_bool_arms(arms)?;
    if references_name(body_false, &prep.name) {
        return None;
    }
    let (mono_ok, has_early_exit) = steps_monotonically(cg, prep, idx_index, idx_name, body_true);
    if !mono_ok {
        return None;
    }
    let read_lists = collect_fast_reads(cg, prep, parameters, param_sig, idx_name, body_true);
    let write_candidates = if !has_early_exit && !contains_effect_or_spawn(body_true) {
        prep.write_candidates.clone()
    } else {
        Vec::new()
    };
    if read_lists.is_empty() && write_candidates.is_empty() {
        return None;
    }
    Some(FastSpanPlan {
        idx_index,
        start,
        end,
        body_true,
        body_false,
        read_lists,
        write_candidates,
    })
}

fn split_bool_arms(arms: &[osprey_ast::MatchArm]) -> Option<(&Expr, &Expr)> {
    if arms.len() != 2 {
        return None;
    }
    let (mut seen_true, mut seen_false) = (false, false);
    let (mut on_true, mut on_false) = (None, None);
    for arm in arms {
        if arm_bool_value(&arm.pattern, &mut seen_true, &mut seen_false)? {
            on_true = Some(&arm.body);
        } else {
            on_false = Some(&arm.body);
        }
    }
    Some((on_true?, on_false?))
}

struct StepCtx<'a> {
    cg: &'a Codegen,
    prep: &'a PreparedSelfTco,
    idx_index: usize,
    idx_name: &'a str,
    saw_step: bool,
    has_early_exit: bool,
}

/// Verify every reference to `prep.name` in `body_true` is a tail self-call
/// that preserves invariants and advances `idx` by exactly `+1`. Also returns
/// whether any tail path in `body_true` exits early (without self-calling).
fn steps_monotonically(
    cg: &Codegen,
    prep: &PreparedSelfTco,
    idx_index: usize,
    idx_name: &str,
    body_true: &Expr,
) -> (bool, bool) {
    let mut ctx = StepCtx {
        cg,
        prep,
        idx_index,
        idx_name,
        saw_step: false,
        has_early_exit: false,
    };
    let ok = ctx.check_tail(body_true, &BTreeSet::new()) && ctx.saw_step;
    (ok, ctx.has_early_exit)
}

/// Whether `expr` performs an effect, spawns, awaits, or installs a handler
/// (which could abort mid-loop before all `end - start` iterations finish).
fn contains_effect_or_spawn(expr: &Expr) -> bool {
    let mut found = false;
    visit_effect(AstNode::Expression(expr), &mut found);
    found
}

fn visit_effect(node: AstNode<'_>, found: &mut bool) {
    if *found {
        return;
    }
    if matches!(
        node,
        AstNode::Expression(
            Expr::Perform { .. }
                | Expr::Handler { .. }
                | Expr::Spawn { .. }
                | Expr::Select { .. }
                | Expr::Await { .. }
        )
    ) {
        *found = true;
        return;
    }
    node.for_each_child(|child| visit_effect(child, found));
}

impl StepCtx<'_> {
    fn check_tail(&mut self, expr: &Expr, shadowed: &BTreeSet<String>) -> bool {
        match expr {
            Expr::Block {
                statements,
                value: Some(tail),
                ..
            } => self.check_block_tail(statements, tail, shadowed),
            Expr::Match { value, arms } => {
                !mentions_unshadowed(value, &self.prep.name, shadowed)
                    && arms.iter().all(|arm| {
                        let mut inner = shadowed.clone();
                        inner.extend(osprey_ast::freevars::pattern_bindings(&arm.pattern));
                        self.check_tail(&arm.body, &inner)
                    })
            }
            Expr::Call {
                function,
                arguments,
                named_arguments,
            } if !shadowed.contains(&self.prep.name)
                && callee_ident(function) == Some(self.prep.name.as_str()) =>
            {
                self.check_self_step(arguments, named_arguments, shadowed)
            }
            other => {
                self.has_early_exit = true;
                !mentions_unshadowed(other, &self.prep.name, shadowed)
            }
        }
    }

    fn check_block_tail(
        &mut self,
        statements: &[Stmt],
        tail: &Expr,
        shadowed: &BTreeSet<String>,
    ) -> bool {
        let mut inner = shadowed.clone();
        for stmt in statements {
            if stmt_mentions_unshadowed(stmt, &self.prep.name, &inner) {
                return false;
            }
            if let Stmt::Let { name, .. } | Stmt::Function { name, .. } = stmt {
                let _ = inner.insert(name.clone());
            }
        }
        self.check_tail(tail, &inner)
    }

    fn check_self_step(
        &mut self,
        arguments: &[Expr],
        named_arguments: &[osprey_ast::NamedArgument],
        shadowed: &BTreeSet<String>,
    ) -> bool {
        let Some(ordered) = match_call_args(&self.prep.param_names, arguments, named_arguments)
        else {
            return false;
        };
        if ordered
            .iter()
            .any(|arg| mentions_unshadowed(arg, &self.prep.name, shadowed))
        {
            return false;
        }
        let inv_ok = self.prep.invariants.iter().all(|(i, _)| {
            self.prep.param_names.get(*i).is_some_and(|p| {
                !shadowed.contains(p) && ordered.get(*i).is_some_and(|arg| is_ident(arg, p))
            })
        });
        let step_ok = ordered
            .get(self.idx_index)
            .is_some_and(|arg| is_step_plus_one(self.cg, arg, self.idx_name, shadowed));
        self.saw_step = true;
        inv_ok && step_ok
    }
}

fn is_step_plus_one(
    cg: &Codegen,
    expr: &Expr,
    idx_name: &str,
    shadowed: &BTreeSet<String>,
) -> bool {
    if shadowed.contains(idx_name) {
        return false;
    }
    let pair = match unwrap_block(expr) {
        Expr::Binary {
            op, left, right, ..
        } if op == "+" => (left.as_ref(), right.as_ref()),
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } if named_arguments.is_empty() => {
            let (Some(callee), [a, b]) = (callee_ident(function), arguments.as_slice()) else {
                return false;
            };
            if !matches!(callee, "satAdd" | "wrapAdd")
                || shadowed.contains(callee)
                || crate::builtin_values::shadowed(cg, callee)
                || cg.inline_lambdas.contains_key(callee)
            {
                return false;
            }
            (a, b)
        }
        _ => return false,
    };
    (is_ident(pair.0, idx_name) && is_one(pair.1)) || (is_one(pair.0) && is_ident(pair.1, idx_name))
}

fn is_ident(expr: &Expr, name: &str) -> bool {
    matches!(unwrap_block(expr), Expr::Identifier(id) if id == name)
}

fn is_one(expr: &Expr) -> bool {
    matches!(unwrap_block(expr), Expr::Integer(1))
}

fn mentions_unshadowed(expr: &Expr, target: &str, shadowed: &BTreeSet<String>) -> bool {
    !shadowed.contains(target) && references_name(expr, target)
}

fn stmt_mentions_unshadowed(stmt: &Stmt, target: &str, shadowed: &BTreeSet<String>) -> bool {
    if shadowed.contains(target) {
        return false;
    }
    let mut found = matches!(stmt, Stmt::Assignment { name, .. } if name == target);
    AstNode::Statement(stmt).for_each_child(|child| match child {
        AstNode::Expression(e) => found |= references_name(e, target),
        AstNode::Statement(s) => found |= stmt_mentions_unshadowed(s, target, shadowed),
    });
    found
}

fn collect_fast_reads(
    cg: &Codegen,
    prep: &PreparedSelfTco,
    parameters: &[Parameter],
    param_sig: &[(ParamSig, Option<String>)],
    idx_name: &str,
    body_true: &Expr,
) -> Vec<String> {
    if crate::builtin_values::shadowed(cg, "listGet") || cg.inline_lambdas.contains_key("listGet") {
        return Vec::new();
    }
    let lists: Vec<(&str, &str)> = prep
        .invariants
        .iter()
        .filter_map(|(pos, op)| {
            let (pty, owner) = param_sig.get(*pos)?;
            let name = parameters.get(*pos)?.name.as_str();
            (pty.ty == LType::Ptr && !crate::listlit::is_lit_owner(owner.as_deref()))
                .then_some((name, op.as_str()))
        })
        .collect();
    if lists.is_empty() {
        return Vec::new();
    }
    let mut found = BTreeSet::new();
    scan_reads(body_true, idx_name, &lists, &BTreeSet::new(), &mut found);
    found.into_iter().collect()
}

fn scan_reads(
    expr: &Expr,
    idx_name: &str,
    lists: &[(&str, &str)],
    shadowed: &BTreeSet<String>,
    found: &mut BTreeSet<String>,
) {
    match expr {
        Expr::Lambda { .. } | Expr::Handler { .. } | Expr::Spawn { .. } => {}
        Expr::Block {
            statements, value, ..
        } => {
            let mut inner = shadowed.clone();
            for stmt in statements {
                scan_stmt_reads(stmt, idx_name, lists, &inner, found);
                if let Stmt::Let { name, .. } | Stmt::Function { name, .. } = stmt {
                    let _ = inner.insert(name.clone());
                }
            }
            if let Some(tail) = value {
                scan_reads(tail, idx_name, lists, &inner, found);
            }
        }
        Expr::Match { value, arms } => {
            scan_reads(value, idx_name, lists, shadowed, found);
            for arm in arms {
                let mut inner = shadowed.clone();
                inner.extend(osprey_ast::freevars::pattern_bindings(&arm.pattern));
                scan_reads(&arm.body, idx_name, lists, &inner, found);
            }
        }
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } => {
            record_read_call(
                function,
                arguments,
                named_arguments,
                idx_name,
                lists,
                shadowed,
                found,
            );
            scan_reads(function, idx_name, lists, shadowed, found);
            for arg in arguments {
                scan_reads(arg, idx_name, lists, shadowed, found);
            }
            for na in named_arguments {
                scan_reads(&na.value, idx_name, lists, shadowed, found);
            }
        }
        other => {
            AstNode::Expression(other).for_each_child(|child| match child {
                AstNode::Expression(e) => scan_reads(e, idx_name, lists, shadowed, found),
                AstNode::Statement(s) => scan_stmt_reads(s, idx_name, lists, shadowed, found),
            });
        }
    }
}

fn scan_stmt_reads(
    stmt: &Stmt,
    idx_name: &str,
    lists: &[(&str, &str)],
    shadowed: &BTreeSet<String>,
    found: &mut BTreeSet<String>,
) {
    AstNode::Statement(stmt).for_each_child(|child| match child {
        AstNode::Expression(e) => scan_reads(e, idx_name, lists, shadowed, found),
        AstNode::Statement(s) => scan_stmt_reads(s, idx_name, lists, shadowed, found),
    });
}

fn record_read_call(
    function: &Expr,
    arguments: &[Expr],
    named_arguments: &[osprey_ast::NamedArgument],
    idx_name: &str,
    lists: &[(&str, &str)],
    shadowed: &BTreeSet<String>,
    found: &mut BTreeSet<String>,
) {
    if !named_arguments.is_empty()
        || shadowed.contains("listGet")
        || shadowed.contains(idx_name)
        || callee_ident(function) != Some("listGet")
    {
        return;
    }
    let [list_arg, idx_arg] = arguments else {
        return;
    };
    if !is_ident(idx_arg, idx_name) {
        return;
    }
    if let Expr::Identifier(xs) = unwrap_block(list_arg)
        && !shadowed.contains(xs)
        && let Some((_, op)) = lists.iter().find(|(name, _)| *name == xs)
    {
        let _ = found.insert((*op).to_owned());
    }
}
