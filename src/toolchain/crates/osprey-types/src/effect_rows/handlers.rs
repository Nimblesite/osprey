//! Effect row handlers.
use super::{
    merge_optional_value, walk_children, Analyzer, CallableEnv, Expr, HandlerArm, Position,
    Requirement, Value,
};

/// One handler as the row analysis sees it: the effect it answers, its arms,
/// the handled body, where it was written and when its arms run.
enum CachedContinuation {
    Uncomputed,
    Ready(Option<super::Shared<Value>>),
}

pub(super) struct HandlerSite<'a> {
    pub(super) effect: &'a str,
    pub(super) arms: &'a [HandlerArm],
    pub(super) body: &'a Expr,
    pub(super) position: Option<Position>,
    pub(super) stage: osprey_ast::Stage,
}

impl<'a> HandlerSite<'a> {
    /// The handler as written, whose arms run at `stage`.
    pub(super) fn new(
        effect: &'a str,
        arms: &'a [HandlerArm],
        body: &'a Expr,
        position: Option<Position>,
        stage: osprey_ast::Stage,
    ) -> Self {
        Self {
            effect,
            arms,
            body,
            position,
            stage,
        }
    }
}

/// Whether `expression` contains a `resume(...)` that can read `env.resume_result`.
fn uses_resume(expression: &Expr) -> bool {
    if matches!(expression, Expr::Resume(_)) {
        return true;
    }
    if matches!(expression, Expr::Lambda { .. }) {
        return false;
    }
    let mut found = false;
    walk_children(expression, |child| found = found || uses_resume(child));
    found
}

impl Analyzer<'_> {
    pub(super) fn handler_arm_envs(
        &self,
        site: &HandlerSite<'_>,
        scope: &[String],
        env: &CallableEnv,
    ) -> Vec<CallableEnv> {
        let mut continuation = CachedContinuation::Uncomputed;
        site.arms
            .iter()
            .map(|arm| {
                let mut local = self.arm_parameter_env(site, arm, scope, env);
                local.resume_result = uses_resume(&arm.body)
                    .then(|| self.cached_continuation(&mut continuation, site, scope, env))
                    .flatten();
                local
            })
            .collect()
    }

    fn cached_continuation(
        &self,
        slot: &mut CachedContinuation,
        site: &HandlerSite<'_>,
        scope: &[String],
        env: &CallableEnv,
    ) -> Option<super::Shared<Value>> {
        if let CachedContinuation::Uncomputed = slot {
            let value = self
                .continuation_result(site.body, site.effect, scope, env)
                .map(super::Shared::new);
            *slot = CachedContinuation::Ready(value);
        }
        match slot {
            CachedContinuation::Ready(value) => value.clone(),
            CachedContinuation::Uncomputed => None,
        }
    }

    fn arm_parameter_env(
        &self,
        site: &HandlerSite<'_>,
        arm: &HandlerArm,
        scope: &[String],
        env: &CallableEnv,
    ) -> CallableEnv {
        let mut local = env.clone();
        if arm.params.is_empty() {
            return local;
        }
        let mut arguments = vec![None; arm.params.len()];
        self.collect_operation_arguments(
            site.body,
            site.effect,
            &arm.operation,
            &arm.params,
            scope,
            env,
            &mut arguments,
        );
        for (index, parameter) in arm.params.iter().enumerate() {
            let _ = local.shadowed.insert(parameter.clone());
            if let Some(value) = arguments.get(index).cloned().flatten() {
                drop(local.values.insert(parameter.clone(), value));
            } else {
                drop(local.values.remove(parameter));
                if site.stage.is_compile_time() {
                    let _ = local.deferred_arm_parameters.insert(parameter.clone());
                }
            }
        }
        local
    }

    /// A handler runs the supplied computation before returning. Its dynamic
    /// operation answers determine the value produced by a perform inside that
    /// computation, even when the callback was constructed outside this scope.
    pub(super) fn resolve_handled_value(
        mut value: Value,
        answers: &super::SharedMap<Requirement, super::Shared<Value>>,
    ) -> Value {
        Self::resolve_handled_alternatives(&mut value, answers);
        if answers.is_empty() {
            return value;
        }
        value.map_children_if(
            |c| super::tree_guards::needs_handled_resolution(c, answers),
            |c| Self::resolve_handled_value(c, answers),
        );
        if let Some(super::Callable::Parameter { projection, .. }) = &mut value.callable {
            projection.push(super::Projection::Handled(answers.clone()));
        }
        Self::resolve_performed_answers(value, answers)
    }

    fn resolve_handled_alternatives(
        value: &mut Value,
        answers: &super::SharedMap<Requirement, super::Shared<Value>>,
    ) {
        if let Some(super::Callable::Alternatives(choices)) = &mut value.callable {
            super::provenance::map_alternatives(choices, |b| {
                *b = Self::resolve_handled_value(std::mem::take(b), answers);
            });
        }
    }

    fn resolve_performed_answers(
        mut value: Value,
        answers: &super::SharedMap<Requirement, super::Shared<Value>>,
    ) -> Value {
        if value.performed.iter().all(|req| !answers.contains_key(req)) {
            return value;
        }
        for requirement in std::mem::take(&mut value.performed) {
            match answers.get(&requirement) {
                Some(answer) => value.union_replacement((**answer).clone()),
                None => {
                    let _ = value.performed.insert(requirement);
                }
            }
        }
        value
    }

    /// The value resuming this arm's continuation produces: the handled
    /// body's own value, with this handler's answers left unknown so an arm
    /// that returns its own answer stays the conservative branch
    /// ([MULTI-HANDLE-MANY]).
    fn continuation_result(
        &self,
        body: &Expr,
        effect: &str,
        scope: &[String],
        env: &CallableEnv,
    ) -> Option<Value> {
        let base = osprey_ast::effect_name::base(effect).to_owned();
        let mut outer = env.clone();
        outer
            .handler_returns
            .retain(|requirement, _| osprey_ast::effect_name::base(&requirement.effect) != base);
        self.value(body, scope, &outer)
    }

    pub(super) fn handler_body_env(
        &self,
        site: &HandlerSite<'_>,
        scope: &[String],
        env: &CallableEnv,
    ) -> (CallableEnv, Vec<CallableEnv>) {
        let arguments = self.instance_arguments(
            site.effect,
            site.position,
            &self.instances.handlers,
            "handler",
        );
        let arm_envs = self.handler_arm_envs(site, scope, env);
        let mut local = env.clone();
        for (arm, arm_env) in site.arms.iter().zip(&arm_envs) {
            // Arms execute outside this handler, so resolve their returned
            // values using only the outer handler environment.
            let mut eval_env = arm_env.clone();
            let changes = self.flow_callable_assignments(&arm.body, scope, &mut eval_env);
            local.values.merge(changes);
            let value = self
                .returned_value(&arm.body, scope, &mut eval_env)
                .unwrap_or_else(Value::unknown_value);
            drop(local.handler_returns.insert(
                Requirement::new(site.effect, &arm.operation, arguments.clone()),
                super::Shared::new(value),
            ));
        }
        (local, arm_envs)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "operation payload provenance needs the lexical effect, arm, and value environment"
    )]
    pub(super) fn collect_operation_arguments(
        &self,
        expression: &Expr,
        effect: &str,
        operation: &str,
        parameters: &[String],
        scope: &[String],
        env: &CallableEnv,
        out: &mut [Option<Value>],
    ) {
        if let Expr::Perform {
            effect: performed_effect,
            operation: performed_operation,
            arguments,
            named_arguments,
            ..
        } = expression
            && performed_effect == effect
            && performed_operation == operation
        {
            for (index, argument) in arguments.iter().enumerate() {
                if let Some(slot) = out.get_mut(index) {
                    merge_optional_value(
                        slot,
                        self.value(argument, scope, env)
                            .unwrap_or_else(Value::unknown_value),
                    );
                }
            }
            for argument in named_arguments {
                if let Some(index) = parameters.iter().position(|name| name == &argument.name)
                    && let Some(slot) = out.get_mut(index)
                {
                    merge_optional_value(
                        slot,
                        self.value(&argument.value, scope, env)
                            .unwrap_or_else(Value::unknown_value),
                    );
                }
            }
        }
        walk_children(expression, |child| {
            self.collect_operation_arguments(child, effect, operation, parameters, scope, env, out);
        });
    }
}
