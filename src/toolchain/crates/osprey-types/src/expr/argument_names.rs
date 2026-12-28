//! The names a call gives its arguments. Implements [CALL-ARGUMENTS].
use crate::check::Checker;
use crate::env::TypeEnv;
use crate::error::TypeError;
use crate::ty::Type;
use osprey_ast::{Expr, NamedArgument};

impl Checker {
    /// The parameter names that a call of `name` may use: those of the
    /// declaration or builtin it reaches here, and none for a function value.
    pub(super) fn parameter_names(&self, name: &str, env: &TypeEnv) -> Option<Vec<String>> {
        if env.is_builtin(name) {
            return crate::builtin_docs::parameter_names(name);
        }
        env.is_declaration(name)
            .then(|| self.fn_params.get(name).cloned())
            .flatten()
    }

    /// Refuse a call that names a parameter `name` doesn't have, names one
    /// twice, or names only some. In a method call the receiver and the
    /// arguments given by place fill the first ones. `true` once reported.
    pub(super) fn refuse_argument_names(
        &mut self,
        name: Option<&str>,
        receiver: Option<&Type>,
        arguments: &[Expr],
        named: &[NamedArgument],
        env: &TypeEnv,
    ) -> bool {
        let Some(name) = name.filter(|_| !named.is_empty()) else {
            return false;
        };
        let Some(parameters) = self.parameter_names(name, env) else {
            return false;
        };
        let placed = receiver.map_or(0, |_| arguments.len().saturating_add(1));
        let mut filled: Vec<&String> = parameters.iter().take(placed).collect();
        for argument in named {
            let problem = if !parameters.contains(&argument.name) {
                TypeError::unknown_argument(name, &argument.name, &parameters)
            } else if filled.contains(&&argument.name) {
                TypeError::repeated_argument(name, &argument.name)
            } else {
                filled.push(&argument.name);
                continue;
            };
            return self.refuse_call(problem, arguments, named, env);
        }
        receiver.is_none()
            && !arguments.is_empty()
            && self.refuse_call(TypeError::partly_named(), arguments, named, env)
    }

    /// Report `problem` at this call, then what is wrong inside its arguments.
    fn refuse_call(
        &mut self,
        problem: TypeError,
        arguments: &[Expr],
        named: &[NamedArgument],
        env: &TypeEnv,
    ) -> bool {
        self.errors.push(problem.with_pos(self.expr_position));
        let named = named.iter().map(|argument| &argument.value);
        for argument in arguments.iter().chain(named) {
            drop(self.infer_expr(argument, env));
        }
        true
    }
}
