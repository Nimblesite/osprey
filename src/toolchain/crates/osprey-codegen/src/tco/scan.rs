//! Tail-position call scanner for general self-tail recursion (#507, #512).
//!
//! Finds every self-tail call reachable through blocks, match arms, and
//! inlined generic helpers whose call-only lambda argument sits in tail
//! position, and records which parameters stay invariant across all jumps.

use super::unwrap_block;
use crate::builder::Codegen;
use osprey_ast::{Expr, NamedArgument, Parameter, Stmt};
use std::collections::BTreeSet;

/// Peel single-expression blocks and type applications around a callee.
pub(super) fn callee_ident(mut expr: &Expr) -> Option<&str> {
    loop {
        match expr {
            Expr::Block {
                statements,
                value: Some(inner),
                ..
            } if statements.is_empty() => expr = inner,
            Expr::TypeApply { function, .. } => expr = function,
            Expr::Identifier(name) => return Some(name.as_str()),
            _ => return None,
        }
    }
}

/// Ordered argument references for a call to `param_names` (positional or named).
pub(super) fn match_call_args<'a>(
    param_names: &[String],
    arguments: &'a [Expr],
    named_arguments: &'a [NamedArgument],
) -> Option<Vec<&'a Expr>> {
    if named_arguments.is_empty() {
        return (arguments.len() == param_names.len()).then(|| arguments.iter().collect());
    }
    if !arguments.is_empty() || named_arguments.len() != param_names.len() {
        return None;
    }
    param_names
        .iter()
        .map(|p| {
            named_arguments
                .iter()
                .find(|n| &n.name == p)
                .map(|n| &n.value)
        })
        .collect()
}

/// Scan `body` for tail-position self-calls; returns `Some(varying_flags)`
/// when at least one self-tail call exists.
pub(super) fn scan_self_tail(
    cg: &Codegen,
    name: &str,
    param_names: &[String],
    body: &Expr,
) -> Option<Vec<bool>> {
    let mut scan = TailScan::new(cg, name, param_names);
    scan.visit(body, &BTreeSet::new());
    scan.found_tail_call.then_some(scan.varying)
}

struct TailScan<'a> {
    cg: &'a Codegen,
    name: &'a str,
    param_names: &'a [String],
    found_tail_call: bool,
    varying: Vec<bool>,
    visited_helpers: BTreeSet<String>,
}

impl<'a> TailScan<'a> {
    fn new(cg: &'a Codegen, name: &'a str, param_names: &'a [String]) -> Self {
        Self {
            cg,
            name,
            param_names,
            found_tail_call: false,
            varying: vec![false; param_names.len()],
            visited_helpers: BTreeSet::new(),
        }
    }

    fn visit(&mut self, expr: &Expr, shadowed: &BTreeSet<String>) {
        if shadowed.contains(self.name) {
            return;
        }
        match expr {
            Expr::Block {
                statements,
                value: Some(tail),
                ..
            } => self.visit_block(statements, tail, shadowed),
            Expr::Match { arms, .. } => self.visit_match(arms, shadowed),
            Expr::Call {
                function,
                arguments,
                named_arguments,
            } => self.visit_call(function, arguments, named_arguments, shadowed),
            _ => {}
        }
    }

    fn visit_block(&mut self, stmts: &[Stmt], tail: &Expr, shadowed: &BTreeSet<String>) {
        let mut inner = shadowed.clone();
        for stmt in stmts {
            if let Stmt::Let { name, .. } = stmt {
                let _ = inner.insert(name.clone());
            }
        }
        self.visit(tail, &inner);
    }

    fn visit_match(&mut self, arms: &[osprey_ast::MatchArm], shadowed: &BTreeSet<String>) {
        for arm in arms {
            let mut inner = shadowed.clone();
            inner.extend(osprey_ast::freevars::pattern_bindings(&arm.pattern));
            self.visit(&arm.body, &inner);
        }
    }

    fn visit_call(
        &mut self,
        function: &Expr,
        arguments: &[Expr],
        named_arguments: &[NamedArgument],
        shadowed: &BTreeSet<String>,
    ) {
        if callee_ident(function) == Some(self.name) {
            self.record_self_call(arguments, named_arguments, shadowed);
        } else {
            self.visit_inline_helper_tail(function, arguments, named_arguments, shadowed);
        }
    }

    fn record_self_call(
        &mut self,
        arguments: &[Expr],
        named_arguments: &[NamedArgument],
        shadowed: &BTreeSet<String>,
    ) {
        let Some(args) = match_call_args(self.param_names, arguments, named_arguments) else {
            return;
        };
        self.found_tail_call = true;
        for (i, (param, arg)) in self.param_names.iter().zip(args).enumerate() {
            let same = !shadowed.contains(param)
                && matches!(unwrap_block(arg), Expr::Identifier(id) if id == param);
            if !same && let Some(slot) = self.varying.get_mut(i) {
                *slot = true;
            }
        }
    }

    fn visit_inline_helper_tail(
        &mut self,
        function: &Expr,
        arguments: &[Expr],
        named_arguments: &[NamedArgument],
        shadowed: &BTreeSet<String>,
    ) {
        let Some(helper) = callee_ident(function) else {
            return;
        };
        if shadowed.contains(helper) || !self.visited_helpers.insert(helper.to_owned()) {
            return;
        }
        if let Some((hparams, hbody, _)) = self.cg.fn_defs.get(helper)
            && !crate::monofn::calls_itself(helper, hbody)
        {
            self.visit_helper_lambdas(hparams, hbody, arguments, named_arguments, shadowed);
        }
        let _ = self.visited_helpers.remove(helper);
    }

    fn visit_helper_lambdas(
        &mut self,
        hparams: &[Parameter],
        hbody: &Expr,
        arguments: &[Expr],
        named_arguments: &[NamedArgument],
        shadowed: &BTreeSet<String>,
    ) {
        let hnames: Vec<String> = hparams.iter().map(|p| p.name.clone()).collect();
        let Some(args) = match_call_args(&hnames, arguments, named_arguments) else {
            return;
        };
        for (hp, arg) in hparams.iter().zip(args) {
            if let Expr::Lambda {
                parameters, body, ..
            } = arg
                && crate::genfn::called_only(hbody, &hp.name, parameters.len())
                && crate::genfn::tail_calls_param(hbody, &hp.name)
            {
                let mut inner = shadowed.clone();
                inner.extend(parameters.iter().map(|p| p.name.clone()));
                self.visit(body, &inner);
            }
        }
    }
}
