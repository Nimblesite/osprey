//! Type checking: functions.
use std::ops::ControlFlow;

use super::binding_order::BindingOrder;
use super::{
    BTreeSet, Checker, EffectRef, Expr, HashMap, Parameter, Position, Program, Scheme, Stmt, Type,
    TypeEnv,
};

#[cfg(test)]
std::thread_local! {
    pub(crate) static LATE_TRIAL_BODY_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Asks whether the caller still wants the answer: `true` ends the work.
pub type Stop<'a> = &'a (dyn Fn() -> bool + Sync);

/// One annotation-search solve: when it may end early.
#[derive(Clone, Copy, Default)]
pub(crate) struct Trial<'a> {
    /// A function, and the signature it must keep.
    pub(crate) probe: Option<(&'a str, &'a Type)>,
    /// Asked before each function body ([ANALYZER-STOP]).
    pub(crate) stop: Option<Stop<'a>>,
}

impl Trial<'_> {
    pub(crate) fn stopped(&self) -> bool {
        self.stop.is_some_and(|stop| stop())
    }
}

impl Checker {
    /// Pass two: infer bodies and run top-level statements.
    pub(super) fn check(
        &mut self,
        program: &Program,
        env: &mut TypeEnv,
        trial: Trial<'_>,
    ) -> ControlFlow<()> {
        self.check_statements(&mut program.statements.iter(), env, trial)
    }

    pub(super) fn check_statements(
        &mut self,
        statements: &mut dyn Iterator<Item = &Stmt>,
        env: &mut TypeEnv,
        trial: Trial<'_>,
    ) -> ControlFlow<()> {
        let statements: Vec<&Stmt> = statements.collect();
        let mut order = BindingOrder::new(statements.clone());
        for (cursor, statement) in statements.into_iter().enumerate() {
            match statement {
                Stmt::Function { .. } => {
                    self.check_callees_first(&mut order, cursor, cursor, env, trial)?;
                }
                Stmt::Module { body, .. } => {
                    let mut inner = env.child();
                    // Module declarations live in their own lexical scope. Run
                    // both checker passes there: the old implementation only
                    // ran pass two, so module functions were never registered
                    // and their bodies were silently skipped.
                    self.collect_statements(
                        body.iter().map(|item| item.declaration.as_ref()),
                        &mut inner,
                    );
                    self.check_statements(
                        &mut body.iter().map(|item| item.declaration.as_ref()),
                        &mut inner,
                        trial,
                    )?;
                }
                Stmt::Namespace { body, .. } => {
                    let mut inner = env.child();
                    self.collect_statements(body.iter(), &mut inner);
                    self.check_statements(&mut body.iter(), &mut inner, trial)?;
                }
                // `let` / assignment / bare-expr statements infer the same way at
                // top level and inside a block. A top-level `let` carries its
                // linkage name as its lexical home so a hoisted module constant
                // keeps access to its own module's opaque types (#509).
                Stmt::Let { name, .. } if self.current_fn.is_none() => {
                    let outer = std::mem::replace(&mut self.site, name.clone());
                    let outer_site = self.ctx.enter(name.clone());
                    self.infer_block_stmt(statement, env);
                    drop(self.ctx.enter(outer_site));
                    self.site = outer;
                }
                other => self.infer_block_stmt(other, env),
            }
        }
        ControlFlow::Continue(())
    }

    /// Check the function at `index` after the later-defined functions it
    /// calls, so each is generalized before its caller uses it. A function
    /// already started (a recursive group) keeps its monomorphic signature,
    /// and one reading a `let` that has not run yet keeps its source position.
    /// Implements [TYPE-BINDING-ORDER].
    fn check_callees_first(
        &mut self,
        order: &mut BindingOrder<'_>,
        index: usize,
        cursor: usize,
        env: &mut TypeEnv,
        trial: Trial<'_>,
    ) -> ControlFlow<()> {
        let Some(statement) = order.start(index) else {
            return ControlFlow::Continue(());
        };
        if trial.stopped() {
            return ControlFlow::Break(());
        }
        for callee in order.callees(index, cursor) {
            self.check_callees_first(order, callee, cursor, env, trial)?;
        }
        self.check_function_stmt(statement, env);
        if self.refutes(statement, env, trial) {
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    }

    /// Whether `statement`, just checked, answers the trial's question.
    fn refutes(&self, statement: &Stmt, env: &TypeEnv, trial: Trial<'_>) -> bool {
        trial.probe.is_some_and(|(owner, expected)| {
            matches!(statement, Stmt::Function { name, .. }
                if name == owner && self.fixed_signature_mismatch(env, name, expected))
        })
    }

    /// A concrete signature cannot change under further substitution. A closed
    /// deferred relation can also certify the signature's quantified variables.
    fn fixed_signature_mismatch(&self, env: &TypeEnv, name: &str, expected: &Type) -> bool {
        self.fn_sigs.get(name).is_some_and(|(params, ret)| {
            let actual = Type::fun(
                params.iter().map(|ty| self.ctx.apply(ty)).collect(),
                self.ctx.apply(ret),
            );
            actual != *expected
                && (super::type_is_resolved(&actual)
                    || self.closed_deferred_signature(env, name, &actual))
        })
    }

    fn closed_deferred_signature(&self, env: &TypeEnv, name: &str, actual: &Type) -> bool {
        let Some(scheme) = env
            .get(name)
            .filter(|scheme| !scheme.obligations.is_empty())
        else {
            return false;
        };
        if crate::env::possibly_open(scheme)
            || !env.declared_params(name).is_empty()
            || super::has_open_handlers(self)
        {
            return false;
        }
        // Uses of a closed scheme instantiate fresh variables. The original
        // variables can only still be constrained by pending solver work.
        let mut free = BTreeSet::new();
        self.ctx.free_vars(actual, &mut free);
        if !free.iter().all(|id| scheme.vars.contains(id)) || env.shares_open_vars(&self.ctx, &free)
        {
            return false;
        }
        self.signature_vars_unshared(name, &free)
    }

    fn signature_vars_unshared(&self, name: &str, vars: &BTreeSet<crate::ty::VarId>) -> bool {
        let mut pending = BTreeSet::new();
        for (_, relation) in &self.builtin_uses {
            self.ctx.free_vars(relation, &mut pending);
        }
        for (other, (params, ret)) in &self.fn_sigs {
            if other != name {
                for ty in params.iter().chain(std::iter::once(ret)) {
                    self.ctx.free_vars(ty, &mut pending);
                }
            }
        }
        vars.is_disjoint(&pending)
    }

    fn check_function_stmt(&mut self, statement: &Stmt, env: &mut TypeEnv) {
        let Stmt::Function {
            name,
            parameters,
            effects,
            body,
            position,
            ..
        } = statement
        else {
            return;
        };
        #[cfg(test)]
        if name == "late_trial_body" {
            LATE_TRIAL_BODY_CHECKS.with(|checks| checks.set(checks.get() + 1));
        }
        let outer = std::mem::replace(&mut self.site, name.clone());
        let outer_site = self.ctx.enter(name.clone());
        self.check_function(name, parameters, effects, body, env, *position);
        drop(self.ctx.enter(outer_site));
        self.site = outer;
    }

    pub(super) fn check_function(
        &mut self,
        name: &str,
        parameters: &[Parameter],
        effects: &[EffectRef],
        body: &Expr,
        env: &mut TypeEnv,
        pos: Option<Position>,
    ) {
        let (params, ret) = match self.fn_sigs.get(name) {
            Some(sig) => sig.clone(),
            None => return,
        };
        let mut local = env.child();
        for (p, ty) in parameters.iter().zip(&params) {
            local.insert(p.name.clone(), Scheme::mono(ty.clone()));
        }
        // The declared effect row instantiates each referenced effect for the
        // body's `perform` sites (`!State<int>` pins `T` to `int`).
        // Implements [EFFECTS-GENERIC-ROWS].
        let typarams = self.fn_typarams.get(name).cloned().unwrap_or_default();
        let mut scopes = Vec::new();
        let mut declared_rows = Vec::new();
        for effect in effects {
            let scope = self.effect_row_scope(effect, &typarams, pos);
            declared_rows.push(
                (!effect.type_args.is_empty())
                    .then(|| scope.as_ref().map(|resolved| resolved.args.clone()))
                    .flatten(),
            );
            if let Some(scope) = scope {
                scopes.push(scope);
            }
        }
        if let Some(position) = pos {
            drop(
                self.declared_effect_rows
                    .insert((position.line, position.column), declared_rows),
            );
        }
        let pushed = scopes.len();
        self.handler_scopes.extend(scopes);
        self.current_fn_typarams = typarams;
        let enclosing = self.current_fn.replace(name.to_owned());
        // A call has no position of its own: its failures anchor at this function.
        let outer_position = self.expr_position;
        self.expr_position = pos.or(outer_position);
        let reported = self.errors.len();
        let body_ty = self.infer_expr(body, &local);
        self.settle_located(reported);
        self.expr_position = outer_position;
        self.current_fn = enclosing;
        self.current_fn_typarams = HashMap::new();
        self.handler_scopes
            .truncate(self.handler_scopes.len().saturating_sub(pushed));
        self.unify_or_err(&ret, &body_ty, &format!("In the body of `{name}`"), pos);
        let (final_ret, returned_capability) =
            self.function_return_capability(body, &ret, &local, pos);
        // Release the body's snapshot before publishing into the parent scope.
        drop(local);
        self.note_function_return(name, &final_ret, returned_capability, pos);
        // Generalize the now-constrained signature so later call sites can use
        // the function polymorphically (HM let-generalization for top-level fns).
        // Remove the function's own monomorphic entry first, else its signature
        // variables would count as "free in the environment" and nothing would
        // generalize.
        let fun_ty = Type::fun(params, ret);
        let declared = env.declared_params(name);
        env.remove(name);
        self.reject_less_general(name, &declared, pos);
        self.ctx.keep_binders_open(&declared);
        let mut scheme = self.generalize_with_obligations(env, &fun_ty);
        self.quantify_declared(env, &declared, &mut scheme);
        drop(
            self.scheme_obligations
                .insert(format!("fn {name}"), scheme.obligations.clone()),
        );
        env.insert_declaration(name, scheme);
        env.declare_type_params(name, declared);
    }

    /// Declared binders are rigid ([TYPE-GENERICS-FN]): after the body is
    /// checked, each must still be its own unsolved variable. A body that
    /// fixed a binder to a type or merged two binders is less general than its
    /// declaration, which plain HM unification would otherwise accept. A
    /// binder another member of a recursive group still mentions is not a
    /// fault: unannotated parameters stay monomorphic inside the group. Annotated variables
    /// are skolems (Peyton Jones, Vytiniotis, Weirich and Shields, "Practical
    /// type inference for arbitrary-rank types", JFP 2007, section 4.6).
    fn reject_less_general(&mut self, name: &str, declared: &[Type], pos: Option<Position>) {
        let mut seen = BTreeSet::new();
        let rigid = declared.iter().all(|param| match self.ctx.apply(param) {
            Type::Var(var) => seen.insert(var),
            _ => false,
        });
        if !rigid {
            self.record_err(
                crate::error::TypeError::new(format!(
                    "The body of `{name}` does not work for every type its signature promises: it fixes or merges a declared type parameter. Make the body generic, or make the signature specific."
                )),
                pos,
            );
        }
    }

    fn quantify_declared(&mut self, env: &TypeEnv, declared: &[Type], scheme: &mut Scheme) {
        if declared.is_empty() {
            return;
        }
        // Explicit binders are quantified even when the signature never uses
        // them. Two applications of a phantom binder are still independent.
        for param in declared {
            let mut vars = BTreeSet::new();
            self.ctx.free_vars(param, &mut vars);
            let env_vars = env.free_vars_among(&self.ctx, Some(&vars));
            for var in vars.difference(&env_vars) {
                if !scheme.vars.contains(var) {
                    scheme.vars.push(*var);
                }
            }
        }
    }
}
