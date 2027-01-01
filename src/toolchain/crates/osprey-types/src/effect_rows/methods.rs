//! Effect row methods.
use super::{
    method_thunk, project_callable, project_field, specialize_summary, Analyzer, CallArguments,
    CallableEnv, Expr, ExprArgs, MethodProjection, Projection, Shared, Summary, Value,
};

impl Analyzer<'_> {
    /// The row a method call's own subexpressions contribute: its receiver,
    /// its positional arguments and its named arguments.
    fn method_children(
        &self,
        parts: &crate::methods::Parts<'_>,
        scope: &[String],
        env: &CallableEnv,
    ) -> Summary {
        let mut out = self.expression(parts.target, scope, env);
        out.union(self.expressions(parts.arguments, scope, env));
        out.union(self.named_expressions(parts.named, scope, env));
        out
    }

    /// The method spelled as a free function call, its receiver first.
    fn method_as_function<'a>(parts: &crate::methods::Parts<'a>) -> (Expr, ExprArgs<'a>) {
        (
            Expr::Identifier(parts.method.to_owned()),
            Self::receiver_first(parts.target, parts.arguments),
        )
    }

    pub(super) fn method_call(
        &self,
        expression: &Expr,
        parts: &crate::methods::Parts<'_>,
        scope: &[String],
        env: &CallableEnv,
    ) -> Summary {
        let site = std::ptr::from_ref(expression).addr();
        let mut out = match self.instances.methods.get(&site) {
            Some(crate::methods::Target::Field(field)) => {
                let mut out = self.method_children(parts, scope, env);
                let projected = self
                    .value(parts.target, scope, env)
                    .and_then(|value| project_field(value, field));
                let owner = self.field_owner(parts.target);
                let projected = self.owned_field_value(&owner, field, projected);
                let callee = projected.as_ref().and_then(|value| value.callable.clone());
                if let Some(callee) = callee {
                    out.union(self.invoke_lazy_arguments(callee, || {
                        self.call_arguments(ExprArgs::new(parts.arguments), parts.named, scope, env)
                            .in_written_order()
                    }));
                } else if projected.is_none() || self.may_be_callable_field(parts.target, field) {
                    out.unresolved_dynamic_call = true;
                }
                out
            }
            Some(crate::methods::Target::Deferred(field)) => {
                let mut out = self.method_children(parts, scope, env);
                let callee = self
                    .deferred_method(parts, field, scope, env)
                    .and_then(|value| value.callable);
                if let Some(callee) = callee {
                    out.union(self.invoke_with_values(callee, &[]));
                } else {
                    out.unresolved_dynamic_call = true;
                }
                out
            }
            Some(crate::methods::Target::Function) | None => {
                let (function, arguments) = Self::method_as_function(parts);
                self.call(&function, arguments, parts.named, scope, env)
            }
        };
        if let Some(bindings) = self.instances.instantiations.get(&site) {
            specialize_summary(&mut out, bindings);
        }
        out
    }

    pub(super) fn deferred_method(
        &self,
        parts: &crate::methods::Parts<'_>,
        field: &str,
        scope: &[String],
        env: &CallableEnv,
    ) -> Option<Value> {
        let (function, arguments) = Self::method_as_function(parts);
        let fallback = method_thunk(
            self.call_effects(&function, arguments, parts.named, scope, env),
            self.call_value(&function, arguments, parts.named, scope, env),
        );
        let method = MethodProjection {
            field: field.to_owned(),
            arguments: parts
                .arguments
                .iter()
                .map(|argument| self.value(argument, scope, env))
                .collect(),
            named: parts
                .named
                .iter()
                .map(|argument| {
                    (
                        argument.name.clone(),
                        self.value(&argument.value, scope, env),
                    )
                })
                .collect(),
            fallback,
        };
        self.value(parts.target, scope, env)
            .and_then(|value| self.project_method(value, method))
    }

    pub(super) fn project_method(
        &self,
        mut receiver: Value,
        method: MethodProjection,
    ) -> Option<Value> {
        let mut stored = receiver
            .fields
            .remove(&method.field)
            .map(Shared::into_inner);
        if let Some(owner) = &receiver.field_owner {
            stored = self.index.owned_field_value(owner, &method.field, stored);
        }
        let row_bounded = self.row_bounded_method(&receiver, &method.field);
        let mut projected = if let Some(value) = stored {
            value.callable.map(|callee| {
                let arguments = CallArguments {
                    positional: method.arguments.clone(),
                    named: method.named.clone(),
                }
                .in_written_order();
                // A field can hold a caller's symbolic callback. Retain its
                // returned-value projection until that callback is supplied.
                method_thunk(
                    self.invoke_with_arguments(callee.clone(), arguments.clone()),
                    self.project_call_return(Value::from_callable(callee), arguments),
                )
            })
        } else if receiver
            .field_names
            .as_ref()
            .is_some_and(|fields| !fields.contains(&method.field))
        {
            Some(method.fallback.clone())
        } else {
            None
        };
        if receiver.field_names.is_none() && !row_bounded {
            project_callable(
                receiver.callable,
                Projection::Method(Shared::new(method)),
                &mut projected,
            );
        }
        projected
    }

    fn row_bounded_method(&self, receiver: &Value, field: &str) -> bool {
        matches!(receiver.callable, Some(super::Callable::Unknown))
            && receiver
                .field_owner
                .as_ref()
                .is_some_and(|owner| self.index.field_rows.of(&owner.name, field).is_some())
    }

    pub(super) fn method_value(
        &self,
        expression: &Expr,
        parts: &crate::methods::Parts<'_>,
        scope: &[String],
        env: &CallableEnv,
    ) -> Option<Value> {
        let returned = match self
            .instances
            .methods
            .get(&std::ptr::from_ref(expression).addr())
        {
            Some(crate::methods::Target::Field(field)) => {
                let callee = self
                    .value(parts.target, scope, env)
                    .and_then(|value| project_field(value, field))
                    .and_then(|value| value.callable);
                if matches!(callee, None | Some(super::Callable::Unknown))
                    || matches!(&callee, Some(super::Callable::Known(known)) if known.returned.is_none())
                {
                    Some(Value::unknown_value())
                } else {
                    let arguments = self
                        .call_arguments(ExprArgs::new(parts.arguments), parts.named, scope, env)
                        .in_written_order();
                    self.called_value(callee, arguments)
                }
            }
            Some(crate::methods::Target::Deferred(field)) => self
                .deferred_method(parts, field, scope, env)
                .and_then(|value| self.project_returned(value)),
            Some(crate::methods::Target::Function) | None => {
                let (function, arguments) = Self::method_as_function(parts);
                return self.call_value(&function, arguments, parts.named, scope, env);
            }
        };
        returned.map(|value| Self::resolve_handled_value(value, &env.handler_returns))
    }
}
