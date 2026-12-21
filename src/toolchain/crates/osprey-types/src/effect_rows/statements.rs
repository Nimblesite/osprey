//! Effect row statements.
use super::{Analyzer, CallableEnv, Expr, NamedArgument, Stmt, Summary};

impl Analyzer<'_> {
    pub(super) fn statements(
        &self,
        statements: &[Stmt],
        scope: &[String],
        env: &mut CallableEnv,
    ) -> Summary {
        let mut out = Summary::default();
        for statement in statements {
            // `let`, assignment and a bare expression all analyse their value
            // and flow its callable assignments; only the two binding forms go
            // on to re-point the name. The shadow mark lands AFTER the value is
            // analysed, so `let x = f(x)` still sees the outer `x`.
            match statement {
                Stmt::Let { name, value, .. } | Stmt::Assignment { name, value, .. }
                    if self.single_walk_binding(statement, name, value, scope, env) =>
                {
                    let (row, provenance) = self.expr_model(value, scope, env);
                    out.union(row);
                    if let Stmt::Let { .. } = statement {
                        let _ = env.shadowed.insert(name.clone());
                    }
                    Self::bind_provenance(name, provenance, env);
                    self.mark_knotted_cell(statement, env);
                }
                Stmt::Expr {
                    value: value @ Expr::Lambda { .. },
                    ..
                } => {
                    out.union(self.expr_model(value, scope, env).0);
                }
                Stmt::Let { value, .. }
                | Stmt::Assignment { value, .. }
                | Stmt::Expr { value, .. } => {
                    out.union(self.expression(value, scope, env));
                    self.statement_environment(statement, scope, env);
                }
                _ => {}
            }
        }
        out
    }

    fn single_walk_binding(
        &self,
        statement: &Stmt,
        name: &str,
        value: &Expr,
        scope: &[String],
        env: &CallableEnv,
    ) -> bool {
        !super::assignment_flow::has_assignment_or_send(value)
            && (matches!(statement, Stmt::Assignment { .. })
                || env.shadowed.contains(name)
                || !self.is_top_level_symbol(name, scope))
    }

    fn is_top_level_symbol(&self, name: &str, scope: &[String]) -> bool {
        self.index.resolve(scope, name).is_some()
            || self.index.constructors.contains_key(name)
            || self.index.extern_parameters(scope, name).is_some()
            || super::value_shapes::builtin_environment()
                .get(name)
                .is_some()
    }

    /// Each arm of `match value` beside the environment its pattern binds, so
    /// a function taken out of the matched value keeps its effects.
    pub(super) fn arm_environments<'m>(
        &self,
        value: &Expr,
        arms: &'m [osprey_ast::MatchArm],
        scope: &[String],
        env: &CallableEnv,
    ) -> Vec<(&'m osprey_ast::MatchArm, CallableEnv)> {
        let matched = self.value(value, scope, env);
        let owner = self.field_owner(value);
        arms.iter()
            .map(|arm| {
                let mut local = env.clone();
                super::bind_pattern(
                    &arm.pattern,
                    matched.as_ref(),
                    &owner,
                    self.index,
                    &mut local,
                );
                (arm, local)
            })
            .collect()
    }

    /// Flow the bindings and assignments of every statement in `statements`
    /// without computing or discarding their immediate effect rows.
    pub(super) fn statement_environments(
        &self,
        statements: &[Stmt],
        scope: &[String],
        env: &mut CallableEnv,
    ) {
        for statement in statements {
            self.statement_environment(statement, scope, env);
        }
    }

    /// Flow the bindings and assignments a statement executes. Constructing the
    /// file environment needs these values, while its discarded effect row is
    /// checked separately after convergence. A standalone call therefore need
    /// not analyse its callbacks or invalidate every function on each sweep.
    pub(super) fn statement_environment(
        &self,
        statement: &Stmt,
        scope: &[String],
        env: &mut CallableEnv,
    ) {
        let (name, value) = match statement {
            Stmt::Let { name, value, .. } | Stmt::Assignment { name, value, .. } => {
                (Some(name), value)
            }
            Stmt::Expr { value, .. } => (None, value),
            _ => return,
        };
        drop(self.flow_callable_assignments(value, scope, env));
        if let Stmt::Let { name, .. } = statement {
            let _ = env.shadowed.insert(name.clone());
        }
        if let Some(name) = name {
            self.rebind_value(name, value, scope, env);
        }
        self.mark_knotted_cell(statement, env);
    }

    /// A `mut` cell some arm gives a function the checker cannot follow back
    /// to it holds `div` on every call through it ([`super::knots`]). Only the
    /// cell itself: an unrelated binding of the same name is not touched.
    pub(super) fn mark_knotted_cell(&self, statement: &Stmt, env: &mut CallableEnv) {
        let (Stmt::Let {
            name,
            mutable: true,
            ..
        }
        | Stmt::Assignment { name, .. }) = statement
        else {
            return;
        };
        if !self.index.opaque_cells.contains(name) {
            return;
        }
        if let Some(value) = env.values.get(name).cloned() {
            drop(
                env.values
                    .insert(name.clone(), super::knots::diverging(value)),
            );
        }
    }

    /// Re-point `name` at the provenance of its new `value`, forgetting the old
    /// binding when the value carries none — the rebind `let` and assignment
    /// share.
    pub(super) fn rebind_value(
        &self,
        name: &str,
        value: &Expr,
        scope: &[String],
        env: &mut CallableEnv,
    ) {
        Self::bind_provenance(name, self.value(value, scope, env), env);
    }

    fn bind_provenance(name: &str, provenance: Option<super::Value>, env: &mut CallableEnv) {
        if let Some(provenance) = provenance {
            drop(env.values.insert(name.to_owned(), provenance));
        } else {
            drop(env.values.remove(name));
        }
    }

    /// The union of the rows every expression in `exprs` contributes. Every
    /// aggregate form performs this same fold — they differ only in what they
    /// hold their expressions in, so each passes its own projection.
    pub(super) fn union_over<'e>(
        &self,
        exprs: impl IntoIterator<Item = &'e Expr>,
        scope: &[String],
        env: &CallableEnv,
    ) -> Summary {
        let mut out = Summary::default();
        for expr in exprs {
            out.union(self.expression(expr, scope, env));
        }
        out
    }

    pub(super) fn expressions(
        &self,
        expressions: &[Expr],
        scope: &[String],
        env: &CallableEnv,
    ) -> Summary {
        self.union_over(expressions, scope, env)
    }

    pub(super) fn named_expressions(
        &self,
        arguments: &[NamedArgument],
        scope: &[String],
        env: &CallableEnv,
    ) -> Summary {
        self.union_over(arguments.iter().map(|argument| &argument.value), scope, env)
    }
}
