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
    /// twice, or leaves one out. The receiver of a method call and the arguments
    /// given by place fill the first ones. `true` once reported.
    pub(super) fn refuse_argument_names(
        &mut self,
        name: Option<&str>,
        receiver: Option<&Type>,
        arguments: &[Expr],
        named: &[NamedArgument],
        env: &TypeEnv,
    ) -> bool {
        if named.is_empty() {
            return false;
        }
        let mixed = receiver.is_none() && !arguments.is_empty();
        let declared = name.and_then(|name| Some((name, self.parameter_names(name, env)?)));
        let Some((name, parameters)) = declared else {
            // A function value's parameters have no names to place these by.
            return mixed && self.refuse_call(TypeError::partly_named(), arguments, named, env);
        };
        let placed = arguments
            .len()
            .saturating_add(usize::from(receiver.is_some()));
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
        // A call with every argument was placed on elaboration, if its function
        // is declared where the call sees it.
        let given = arguments.len().saturating_add(named.len());
        let problem = if given == parameters.len() {
            TypeError::partly_named()
        } else {
            TypeError::arity(parameters.len(), given)
        };
        mixed && self.refuse_call(problem, arguments, named, env)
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
