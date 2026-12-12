//! Effect row analyze.
use super::{
    bind_pattern, site_arguments, Analyzer, Callable, CallableEnv, Expr, ExprArgs, Function,
    HashMap, HashSet, InterpolatedPart, Position, Requirement, Summary, Value,
};

impl Analyzer<'_> {
    pub(super) fn instance_arguments(
        &self,
        effect: &str,
        position: Option<Position>,
        sites: &HashMap<(u32, u32), Vec<String>>,
        role: &str,
    ) -> Vec<String> {
        if let Some(arguments) = site_arguments(position, sites) {
            return arguments;
        }
        if self.index.effects.get(effect).copied().unwrap_or_default() == 0 {
            return Vec::new();
        }
        let location = position.map_or_else(
            || "unknown".to_string(),
            |position| format!("{}:{}", position.line, position.column),
        );
        vec![format!("$unresolved-{role}-{location}")]
    }

    pub(super) fn perform_instance_arguments(
        &self,
        effect: &str,
        position: Option<Position>,
    ) -> Vec<Vec<String>> {
        if let Some(arguments) = position
            .and_then(|position| {
                self.instances
                    .performs
                    .get(&(position.line, position.column))
            })
            .filter(|arguments| !arguments.is_empty())
        {
            return arguments.clone();
        }
        if self.index.effects.get(effect).copied().unwrap_or_default() == 0 {
            return vec![Vec::new()];
        }
        let location = position.map_or_else(
            || "unknown".to_string(),
            |position| format!("{}:{}", position.line, position.column),
        );
        vec![vec![format!("$unresolved-perform-{location}")]]
    }

    /// A function's starting environment: the file-scope bindings with the
    /// function's own parameters bound over the top, so a parameter shadows a
    /// top-level `let` of the same name.
    pub(super) fn scoped_env(&self, parameters: &[String]) -> CallableEnv {
        let mut env = self.file_scope.clone();
        env.bind_parameters(parameters);
        env
    }

    #[cfg(test)]
    pub(super) fn function_body(&self, function: &Function<'_>) -> Summary {
        self.expression(
            function.body,
            &function.scope,
            &self.scoped_env(&function.parameters),
        )
    }

    #[cfg(test)]
    pub(super) fn function_return(&self, function: &Function<'_>) -> Option<Value> {
        let mut env = self.scoped_env(&function.parameters);
        self.returned_value(function.body, &function.scope, &mut env)
    }

    /// Share ordinary-call argument models without changing the inferred domain.
    /// Implements [EFFECTS-PROVENANCE].
    pub(super) fn function_body_model(&self, function: &Function<'_>) -> (Summary, Option<Value>) {
        let mut env = self.scoped_env(&function.parameters);
        self.lambda_body_model(function.body, &function.scope, &mut env)
    }

    /// After the complete effect walk, a known ordinary call has already modeled
    /// every argument; its proven primitive result contains no callable payload.
    pub(super) fn known_scalar_call_value(
        &self,
        expression: &Expr,
        scope: &[String],
        env: &CallableEnv,
    ) -> Option<Value> {
        let function = match expression {
            Expr::Call { function, .. } => function.as_ref(),
            _ => return None,
        };
        match function {
            Expr::Identifier(_) | Expr::Path(_) | Expr::Lambda { .. } => {}
            _ => return None,
        }
        let value = self.scalar_shape(expression)?;
        let callee = self.callable(function, scope, env);
        matches!(callee, Some(Callable::Known(_)))
            .then(|| self.typed_value(expression, value, None))
    }

    pub(super) fn returned_value(
        &self,
        expression: &Expr,
        scope: &[String],
        env: &mut CallableEnv,
    ) -> Option<Value> {
        if let Expr::Block {
            statements, value, ..
        } = expression
        {
            // Bind value provenance in execution order, without re-walking
            // every statement's immediate effect row.
            self.statement_environments(statements, scope, env);
            return value
                .as_deref()
                .and_then(|value| self.value(value, scope, env));
        }
        self.value(expression, scope, env)
    }

    pub(super) fn lambda_body_model(
        &self,
        body: &Expr,
        scope: &[String],
        env: &mut CallableEnv,
    ) -> (Summary, Option<Value>) {
        if let Expr::Block {
            statements, value, ..
        } = body
        {
            let mut summary = self.statements(statements, scope, env);
            let returned = value.as_deref().and_then(|tail| {
                let (tail_summary, tail_value) = self.lambda_body_model(tail, scope, env);
                summary.union(tail_summary);
                tail_value
            });
            return (self.finish_expression_summary(body, summary), returned);
        }
        if let Some((summary, returned)) = self.known_call_model(body, scope, env) {
            return (summary, Some(returned));
        }
        let summary = self.expression(body, scope, env);
        let returned = self
            .known_scalar_call_value(body, scope, env)
            .or_else(|| self.returned_value(body, scope, env));
        (summary, returned)
    }

    /// An expression's own requirements: its children's, plus the `Arith`
    /// operation its operator may perform. Implements [ARITH-EFFECT-DISCHARGE].
    pub(super) fn expression(
        &self,
        expression: &Expr,
        scope: &[String],
        env: &CallableEnv,
    ) -> Summary {
        osprey_ast::with_stack(|| {
            self.finish_expression_summary(
                expression,
                self.expression_children(expression, scope, env),
            )
        })
    }

    pub(super) fn finish_expression_summary(
        &self,
        expression: &Expr,
        mut summary: Summary,
    ) -> Summary {
        let types = self.instances.expression_types.borrow();
        let ty = types.get(&std::ptr::from_ref(expression).addr());
        if let Some(operation) = crate::arithmetic::operation(expression, ty) {
            let _ = summary.required.insert(Requirement::new(
                osprey_ast::ARITH_EFFECT,
                operation,
                Vec::new(),
            ));
        }
        summary
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the exhaustive AST effect fold is clearest as one variant-complete match"
    )]
    pub(super) fn expression_children(
        &self,
        expression: &Expr,
        scope: &[String],
        env: &CallableEnv,
    ) -> Summary {
        match expression {
            Expr::Integer(_)
            | Expr::Float(_)
            | Expr::Str(_)
            | Expr::Bool(_)
            | Expr::Identifier(_)
            | Expr::Path(_)
            // A fresh capability is a plain value ([EFFECTS-INSTANCE]).
            | Expr::Instance { .. }
            // Constructing a closure is pure. Its latent row is included only
            // when the closure is called or passed to an eager callback slot.
            | Expr::Lambda { .. } => Summary::default(),
            Expr::InterpolatedStr(parts) => {
                let mut out = Summary::default();
                for part in parts {
                    if let InterpolatedPart::Expr(expression) = part {
                        out.union(self.expression(expression, scope, env));
                    }
                }
                out
            }
            Expr::List(items, _) => self.expressions(items, scope, env),
            Expr::Map(entries) => {
                let mut out = Summary::default();
                for entry in entries {
                    out.union(self.expression(&entry.key, scope, env));
                    out.union(self.expression(&entry.value, scope, env));
                }
                out
            }
            Expr::TypeConstructor { name, fields, .. } => {
                let owner = self.construction_owner(expression, name);
                self.check_field_rows(super::expression_site(expression), &owner, fields, scope, env);
                self.union_over(fields.iter().map(|field| &field.value), scope, env)
            }
            // `record { field: value }` writes the same declared slots a
            // construction does, so it owes the same rows. Its declaration is
            // named by the resolved type of the update, since the base is
            // spelled as a binding. An anonymous record names no declaration
            // and so owns no written row.
            Expr::Update { fields, .. } => {
                let owners = self.index.field_rows.has_written_fields(fields)
                    .then(|| self.updated_records(expression));
                for constructor in owners.into_iter().flatten() {
                    self.check_field_rows(
                        super::expression_site(expression),
                        &constructor,
                        fields,
                        scope,
                        env,
                    );
                }
                self.union_over(fields.iter().map(|field| &field.value), scope, env)
            }
            Expr::Object(fields) => {
                self.union_over(fields.iter().map(|field| &field.value), scope, env)
            }
            Expr::Binary { left, right, .. } => {
                let mut out = self.expression(left, scope, env);
                out.union(self.expression(right, scope, env));
                out
            }
            Expr::Pipe { left, right } => self.pipe_call(left, right, scope, env),
            Expr::TypeApply { function: operand, .. } | Expr::Unary { operand, .. }
            | Expr::FieldAccess {
                target: operand, ..
            } => self.expression(operand, scope, env),
            Expr::Await(operand) | Expr::Recv(operand) => {
                let mut out = self.expression(operand, scope, env);
                out.diverges = true;
                out
            }
            Expr::Spawn { body, deadline } => {
                let mut out = deadline
                    .as_deref()
                    .map_or_else(Summary::default, |budget| self.expression(budget, scope, env));
                let mut worker = self.expression(body, scope, env);
                if deadline.is_some() {
                    worker.diverges = false;
                }
                out.union(worker);
                out
            }
            Expr::Yield(value) | Expr::Resume(value) => value
                .as_deref()
                .map_or_else(Summary::default, |v| self.expression(v, scope, env)),
            Expr::Send { channel, value }
            | Expr::Index {
                target: channel,
                index: value,
            } => {
                let mut out = self.expression(channel, scope, env);
                out.union(self.expression(value, scope, env));
                out.diverges |= matches!(expression, Expr::Send { .. });
                out
            }
            Expr::Call {
                function,
                arguments,
                named_arguments,
            } => match crate::methods::parts(expression) {
                Some(parts) => self.method_call(expression, &parts, scope, env),
                None => self.call(function, ExprArgs::new(arguments), named_arguments, scope, env),
            },
            Expr::MethodCall { .. } => crate::methods::parts(expression)
                .map_or_default(|parts| self.method_call(expression, &parts, scope, env)),
            Expr::Match { value, arms } => {
                let mut out = self.expression(value, scope, env);
                let matched = self.value(value, scope, env);
                for arm in arms {
                    let mut local = env.clone();
                    bind_pattern(&arm.pattern, matched.as_ref(), &self.field_owner(value), self.index, &mut local);
                    out.union(self.expression(&arm.body, scope, &local));
                }
                out
            }
            Expr::Select { operations, arms } => {
                use osprey_ast::SelectOperation::{Default, Timeout};
                let mut out = self.union_over(
                    operations
                        .iter()
                        .flat_map(osprey_ast::SelectOperation::operands)
                        .chain(arms.iter().map(|arm| &arm.body)),
                    scope,
                    env,
                );
                out.diverges |= !operations.iter().any(|op| matches!(op, Default | Timeout(_)));
                out
            }
            Expr::Block { statements, value, .. } => {
                let mut local = env.clone();
                let mut out = self.statements(statements, scope, &mut local);
                if let Some(value) = value {
                    out.union(self.expression(value, scope, &local));
                }
                out
            }
            Expr::Perform {
                effect,
                operation,
                arguments,
                named_arguments,
                position,
            } => {
                let mut out = self.expressions(arguments, scope, env);
                out.union(self.named_expressions(named_arguments, scope, env));
                for instance in self.perform_instance_arguments(effect, *position) {
                    let _ = out
                        .required
                        .insert(Requirement::new(effect, operation, instance));
                }
                out
            }
            // A mask passes its body's requests one answering activation
            // further out ([EFFECTS-MASK]); a capability is a plain value.
            Expr::Mask {
                effect,
                body,
                position,
            } => {
                let arguments =
                    self.instance_arguments(effect, *position, &self.instances.handlers, "mask");
                self.expression(body, scope, env)
                    .masked(osprey_ast::effect_name::base(effect), &arguments)
            }
            Expr::Handler {
                effect,
                arms,
                body,
                return_clause,
                finally,
                position,
                stage,
            } => {
                // Arm bodies run outside this handler's discharge. In
                // particular, a same-effect arm is diagnosed separately rather
                // than being incorrectly removed here.
                let handled: HashSet<String> =
                    arms.iter().map(|arm| arm.operation.clone()).collect();
                let effect_arguments = self.instance_arguments(
                    effect,
                    *position,
                    &self.instances.handlers,
                    "handler",
                );
                let site =
                    super::handlers::HandlerSite::new(effect, arms, body, *position, *stage);
                let (local, arm_envs) = self.handler_body_env(&site, scope, env);
                let body_summary = self.expression(body, scope, &local);
                let effect = osprey_ast::effect_name::base(effect);
                if let Some(position) = position {
                    let candidates = body_summary.required.iter().filter(|requirement| {
                        requirement.effect == effect && handled.contains(&requirement.operation)
                            && self.instances.argument_types.contains_key(&requirement.arguments)
                    }).map(|requirement| requirement.arguments.clone());
                    self.instances.handler_inference.borrow_mut()
                        .entry((position.line, position.column)).or_default().extend(candidates);
                }
                let mut out = body_summary.without_operations(
                    effect,
                    &effect_arguments,
                    &handled,
                    stage.is_compile_time(),
                );
                for (arm, arm_env) in arms.iter().zip(&arm_envs) {
                    out.union(self.expression(&arm.body, scope, arm_env));
                }
                if let Some(clause) = return_clause {
                    let callee = self.callable(clause, scope, env).unwrap_or(Callable::Unknown);
                    let summary = match callee {
                        Callable::Known(known) if known.summary.parameter_uses.is_empty() => {
                            known.summary
                        }
                        callee => self.invoke_with_values(callee, &[self.value(body, scope, &local)]),
                    };
                    out.union(summary);
                }
                // Cleanup runs outside this activation, so its requirements
                // belong to the enclosing row ([EFFECTS-FINALIZATION]).
                if let Some(cleanup) = finally {
                    out.union(self.expression(cleanup, scope, env));
                }
                out
            }
        }
    }
}
