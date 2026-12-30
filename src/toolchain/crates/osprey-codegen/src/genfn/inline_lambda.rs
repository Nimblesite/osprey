//! Direct beta-reduction of lambda literals passed to inlined generic helpers
//! (#512): avoids allocating a heap closure cell, retaining captures, and
//! calling indirectly when the callee only invokes the parameter directly.

use crate::builder::{CellSlot, Codegen, FnSig};
use crate::error::Result;
use crate::expr::arg_exprs;
use crate::llty::Value;
use osprey_ast::{Expr, NamedArgument, Parameter, Position, Stmt};
use std::collections::BTreeSet;

/// A lambda literal captured at an inlined call site for direct beta-reduction
/// without heap-allocating a closure cell (#512).
#[derive(Clone)]
pub(crate) struct InlineLambda {
    pub(crate) params: Vec<Parameter>,
    pub(crate) body: Expr,
    pub(crate) position: Option<Position>,
    pub(crate) sig: Option<FnSig>,
    pub(crate) caller_source_fn: Option<String>,
    pub(crate) caller_prog: osprey_types::ProgramTypes,
    /// The generic functions being inlined where the lambda was written: a
    /// call inside its body is recursive only against these, not against the
    /// helper it is beta-reduced into.
    pub(crate) caller_inlining: std::collections::HashSet<String>,
    pub(crate) captured: CapturedEnv,
}

#[derive(Clone, Default)]
pub(crate) struct CapturedEnv {
    values: Vec<(String, Value, Option<osprey_types::Type>)>,
    cells: Vec<(String, CellSlot)>,
    aliases: Vec<(String, String)>,
    inline_lambdas: Vec<(String, InlineLambda)>,
}

impl InlineLambda {
    /// Capture the caller's lexical environment for `params => body`, returning
    /// `None` if a free name refers to a `let`-bound local lambda whose own
    /// alias-based environment cannot cross `with_file_scope`.
    pub(crate) fn capture(
        cg: &Codegen,
        params: &[Parameter],
        body: &Expr,
        position: Option<Position>,
    ) -> Option<Self> {
        let captured = capture_env(cg, &crate::closure::free_names(params, body))?;
        Some(Self {
            params: params.to_vec(),
            body: body.clone(),
            position,
            sig: crate::expr::inline_sig(cg, position),
            caller_source_fn: cg.source_function.clone(),
            caller_prog: cg.prog.clone(),
            caller_inlining: cg.inlining.clone(),
            captured,
        })
    }

    /// The values this lambda reads out of its caller each time it is applied.
    pub(crate) fn captured_values(&self) -> Vec<&Value> {
        let nested = self.captured.inline_lambdas.iter();
        let own = self.captured.values.iter().map(|(_, value, _)| value);
        own.chain(nested.flat_map(|(_, lambda)| lambda.captured_values()))
            .collect()
    }

    /// Beta-reduce this captured lambda inside the caller's restored lexical
    /// bindings and type tables, preserving `is_tail` so self-tail calls inside
    /// the lambda loop via TCO (#512).
    pub(crate) fn apply(
        &self,
        cg: &mut Codegen,
        arg_values: Vec<Value>,
        is_tail: crate::tco::TailPosition,
    ) -> Result<Value> {
        let saved_prog = std::mem::replace(&mut cg.prog, self.caller_prog.clone());
        let saved_app = cg.application_caller.take();
        let saved_src = std::mem::replace(&mut cg.source_function, self.caller_source_fn.clone());
        let saved_inlining = std::mem::replace(&mut cg.inlining, self.caller_inlining.clone());
        let saved_own = self
            .caller_source_fn
            .as_deref()
            .map(|f| std::mem::replace(&mut cg.ownership.function, f.to_owned()));
        let result = self.apply_in_scope(cg, arg_values, is_tail);
        cg.inlining = saved_inlining;
        if let Some(own) = saved_own {
            cg.ownership.function = own;
        }
        cg.source_function = saved_src;
        cg.application_caller = saved_app;
        cg.prog = saved_prog;
        result
    }

    fn apply_in_scope(
        &self,
        cg: &mut Codegen,
        arg_values: Vec<Value>,
        is_tail: crate::tco::TailPosition,
    ) -> Result<Value> {
        cg.with_file_scope(|cg| {
            cg.cell_vars = crate::effects::captured_mut_vars(&self.body);
            self.captured.bind_into(cg);
            cg.tail.position = is_tail;
            let out = crate::expr::apply_lambda_values(
                cg,
                &self.params,
                &self.body,
                arg_values,
                self.sig.as_ref(),
                self.position,
            );
            cg.tail.position = crate::tco::TailPosition::default();
            out
        })
    }
}

fn capture_env(cg: &Codegen, free: &BTreeSet<String>) -> Option<CapturedEnv> {
    let mut env = CapturedEnv::default();
    for name in free {
        // A let-bound lambda keeps its definition only in its own scope: bound
        // here as a plain value it would lose GPU kernel extraction and its
        // debug scope, so the call keeps its closure.
        if cg.lambdas.contains_key(name) && !cg.file_lambdas.contains_key(name) {
            return None;
        }
        if let Some(cell) = cg.cell_slots.get(name).cloned() {
            env.cells.push((name.clone(), cell));
        } else if let Some(val) = cg.lookup(name) {
            env.values
                .push((name.clone(), val, cg.fn_value_types.get(name).cloned()));
        } else if let Some(inline) = cg.inline_lambdas.get(name).cloned() {
            env.inline_lambdas.push((name.clone(), inline));
        } else if let Some(target) = cg.call_aliases.get(name).cloned() {
            env.aliases.push((name.clone(), target));
        }
    }
    Some(env)
}

impl CapturedEnv {
    fn bind_into(&self, cg: &mut Codegen) {
        for (name, cell) in &self.cells {
            cg.bind_cell(name, cell.clone(), false);
        }
        for (name, val, fn_ty) in &self.values {
            if let Some(ty) = fn_ty {
                cg.bind_fn_local(name, ty.clone());
            }
            cg.bind(name.clone(), val.clone());
        }
        for (name, target) in &self.aliases {
            drop(cg.call_aliases.insert(name.clone(), target.clone()));
        }
        for (name, inline) in &self.inline_lambdas {
            drop(cg.inline_lambdas.insert(name.clone(), inline.clone()));
        }
    }
}

/// Whether `param` is only ever directly called with `arity` arguments inside
/// `body` (at least once and at most twice, never escaping as a value or across
/// a closure/spawn/handler boundary).
/// The lambda literal `arg` beta-reduced at each call of `param` inside
/// `callee_body`, when it is only ever called there and its captures can cross
/// into that scope. Debug builds keep every lambda's own scope.
pub(crate) fn inline_argument(
    cg: &Codegen,
    callee_body: &Expr,
    param: &str,
    arg: &Expr,
) -> Option<InlineLambda> {
    let Expr::Lambda {
        parameters,
        body,
        position,
        ..
    } = arg
    else {
        return None;
    };
    if cg.emits_debug_info() || !called_only(callee_body, param, parameters.len()) {
        return None;
    }
    InlineLambda::capture(cg, parameters, body, *position)
}

pub(crate) fn called_only(body: &Expr, param: &str, arity: usize) -> bool {
    let mut scan = CallOnlyScan {
        param,
        arity,
        calls: 0,
        escaped: false,
    };
    scan.visit_expr(body, &BTreeSet::new());
    !scan.escaped && scan.calls >= 1 && scan.calls <= 2
}

/// Whether `body` invokes `param(...)` in tail position (through blocks and
/// match arms, without shadowing `param`).
pub(crate) fn tail_calls_param(body: &Expr, param: &str) -> bool {
    tail_calls_param_in(body, param, &BTreeSet::new())
}

fn tail_calls_param_in(expr: &Expr, param: &str, shadowed: &BTreeSet<String>) -> bool {
    if shadowed.contains(param) {
        return false;
    }
    match expr {
        Expr::Block {
            statements,
            value: Some(tail),
            ..
        } => tail_calls_in_block(statements, tail, param, shadowed),
        Expr::Match { arms, .. } => arms.iter().any(|arm| {
            let mut inner = shadowed.clone();
            inner.extend(osprey_ast::freevars::pattern_bindings(&arm.pattern));
            tail_calls_param_in(&arm.body, param, &inner)
        }),
        Expr::Call { function, .. } => {
            matches!(crate::expr::unapplied(function), Expr::Identifier(name) if name == param)
        }
        _ => false,
    }
}

fn tail_calls_in_block(
    stmts: &[Stmt],
    tail: &Expr,
    param: &str,
    shadowed: &BTreeSet<String>,
) -> bool {
    let mut inner = shadowed.clone();
    for stmt in stmts {
        if let Stmt::Let { name, .. } = stmt {
            let _ = inner.insert(name.clone());
        }
    }
    tail_calls_param_in(tail, param, &inner)
}

struct CallOnlyScan<'a> {
    param: &'a str,
    arity: usize,
    calls: usize,
    escaped: bool,
}

impl CallOnlyScan<'_> {
    fn visit_expr(&mut self, expr: &Expr, shadowed: &BTreeSet<String>) {
        if self.escaped || shadowed.contains(self.param) {
            return;
        }
        match expr {
            Expr::Identifier(name) if name == self.param => self.escaped = true,
            Expr::Call {
                function,
                arguments,
                named_arguments,
            } => self.visit_call(function, arguments, named_arguments, shadowed),
            Expr::Block {
                statements, value, ..
            } => self.visit_block(statements, value.as_deref(), shadowed),
            Expr::Match { value, arms } => self.visit_match(value, arms, shadowed),
            other => self.visit_other(other, shadowed),
        }
    }

    fn visit_call(
        &mut self,
        function: &Expr,
        arguments: &[Expr],
        named_arguments: &[NamedArgument],
        shadowed: &BTreeSet<String>,
    ) {
        if matches!(crate::expr::unapplied(function), Expr::Identifier(name) if name == self.param)
        {
            if arg_exprs(arguments, named_arguments).len() != self.arity {
                self.escaped = true;
                return;
            }
            self.calls += 1;
        } else {
            self.visit_expr(function, shadowed);
        }
        for arg in arg_exprs(arguments, named_arguments) {
            self.visit_expr(arg, shadowed);
        }
    }

    fn visit_match(
        &mut self,
        value: &Expr,
        arms: &[osprey_ast::MatchArm],
        shadowed: &BTreeSet<String>,
    ) {
        self.visit_expr(value, shadowed);
        for arm in arms {
            let mut inner = shadowed.clone();
            inner.extend(osprey_ast::freevars::pattern_bindings(&arm.pattern));
            self.visit_expr(&arm.body, &inner);
        }
    }

    fn visit_block(&mut self, stmts: &[Stmt], tail: Option<&Expr>, shadowed: &BTreeSet<String>) {
        let mut inner = shadowed.clone();
        for stmt in stmts {
            match stmt {
                Stmt::Let { name, value, .. } => {
                    self.visit_expr(value, &inner);
                    let _ = inner.insert(name.clone());
                }
                Stmt::Assignment { name, value, .. } => {
                    if name == self.param && !inner.contains(self.param) {
                        self.escaped = true;
                    }
                    self.visit_expr(value, &inner);
                }
                Stmt::Expr { value, .. } => self.visit_expr(value, &inner),
                _ => {}
            }
        }
        if let Some(tail) = tail {
            self.visit_expr(tail, &inner);
        }
    }

    fn visit_other(&mut self, expr: &Expr, shadowed: &BTreeSet<String>) {
        let mut free = BTreeSet::new();
        osprey_ast::freevars::free_idents(expr, &mut free);
        if free.contains(self.param) && !shadowed.contains(self.param) {
            self.escaped = true;
        }
    }
}
