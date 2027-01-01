//! Effect row environment.
use super::{shift_value_levels, CallableEnv, HandlerArm, Value};

impl CallableEnv {
    /// The environment of a handler's body: under a compile-time handler the
    /// operations its arms answer are statically discharged there.
    pub(super) fn under_handler(
        &self,
        effect: &str,
        arms: &[HandlerArm],
        stage: osprey_ast::Stage,
    ) -> Self {
        let mut body = self.clone();
        if stage.is_compile_time() {
            body.static_answers.extend(arms.iter().map(|arm| {
                (
                    osprey_ast::effect_name::base(effect).to_owned(),
                    arm.operation.clone(),
                )
            }));
        }
        body
    }
}

impl CallableEnv {
    /// The value names `other` rebinds, when values are all that differ; `None`
    /// when any other part of the environment changed too.
    pub(super) fn changed_values(&self, other: &CallableEnv) -> Option<super::BTreeSet<String>> {
        let rest_equal = self.shadowed == other.shadowed
            && self.channel_payloads == other.channel_payloads
            && self.handler_returns == other.handler_returns
            && self.static_answers == other.static_answers
            && self.deferred_arm_parameters == other.deferred_arm_parameters
            && self.resume_result == other.resume_result;
        rest_equal.then(|| self.values.changed_names(&other.values))
    }

    /// Whether `expression` names a compile-time arm parameter whose operand
    /// discharge will supply.
    pub(super) fn deferred_arm_parameter(&self, expression: &super::Expr) -> bool {
        matches!(expression, super::Expr::Identifier(name) if self.deferred_arm_parameters.contains(name))
    }

    /// Bind each parameter at the current level, shadowing any outer binding of
    /// the same name.
    pub(super) fn bind_parameters(&mut self, parameters: &[String]) {
        for (index, parameter) in parameters.iter().enumerate() {
            let _ = self.shadowed.insert(parameter.clone());
            drop(
                self.values
                    .insert(parameter.clone(), Value::parameter(0, index)),
            );
        }
    }

    pub(super) fn enter_lambda(&self, parameters: &[String]) -> Self {
        let mut env = self.clone();
        env.handler_returns.clear();
        // `resume` is illegal in a lambda body, and the body's value model
        // belongs to the enclosing level, so none survives the boundary.
        env.resume_result = None;
        env.values.shift_levels(1);
        env.channel_payloads.update_values_if(
            |value| super::provenance::has_open_parameter(value, 0),
            |value| {
                value.update_if(
                    |v| super::provenance::has_open_parameter(v, 0),
                    |v| shift_value_levels(v, 1, 0),
                );
            },
        );
        env.bind_parameters(parameters);
        env
    }
}
