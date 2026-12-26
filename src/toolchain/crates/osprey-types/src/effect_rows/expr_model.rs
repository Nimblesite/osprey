//! Single-walk expression modeling for effect rows and value provenance.
//!
//! Computes an expression's immediate [`Summary`] and resulting [`Value`] in one
//! traversal for compound shapes (`Block`, `Match`, `TypeConstructor`, `Object`,
//! non-empty `List`, known calls, and eager collection combinators) so nested
//! expressions never re-walk their children for both passes.
use super::pipelines::iterator_consumer;
use super::{Analyzer, BTreeMap, BTreeSet, CallableEnv, Expr, Summary, Value};

impl Analyzer<'_> {
    pub(super) fn expr_model(
        &self,
        expression: &Expr,
        scope: &[String],
        env: &CallableEnv,
    ) -> (Summary, Option<Value>) {
        if self.empty_case(expression, env).is_none()
            && let Some(scalar) = self.scalar_shape(expression)
        {
            #[cfg(test)]
            super::field_rows::tests::record_value_visit(expression);
            return (
                self.expression(expression, scope, env),
                Some(self.finish_scalar_value(expression, scalar)),
            );
        }
        if matches!(expression, Expr::Block { .. }) {
            let mut local = env.clone();
            let (summary, raw) = self.lambda_body_model(expression, scope, &mut local);
            return (summary, self.value_with_raw(expression, env, || raw));
        }
        self.compound_expr_model(expression, scope, env)
    }

    fn compound_expr_model(
        &self,
        expression: &Expr,
        scope: &[String],
        env: &CallableEnv,
    ) -> (Summary, Option<Value>) {
        match expression {
            Expr::Match { value, arms } => {
                self.match_expr_model(expression, value, arms, scope, env)
            }
            Expr::Object(fields) => self.record_expr_model(expression, None, fields, scope, env),
            Expr::TypeConstructor { name, fields, .. }
                if self.index.constructors.contains_key(name) || !env.shadowed.contains(name) =>
            {
                self.record_expr_model(expression, Some(name), fields, scope, env)
            }
            Expr::List(items, _) if !items.is_empty() => {
                self.list_expr_model(expression, items, scope, env)
            }
            Expr::Lambda {
                parameters, body, ..
            } => self.lambda_expr_model(expression, parameters, body, scope, env),
            _ => self.call_or_fallback_model(expression, scope, env),
        }
    }

    fn call_or_fallback_model(
        &self,
        expression: &Expr,
        scope: &[String],
        env: &CallableEnv,
    ) -> (Summary, Option<Value>) {
        if let Some((summary, returned)) = self.known_call_model(expression, scope, env) {
            return (summary, Some(returned));
        }
        if let Some(model) = self.collection_builtin_call_model(expression, scope, env) {
            return model;
        }
        (
            self.expression(expression, scope, env),
            self.value(expression, scope, env),
        )
    }

    fn match_expr_model(
        &self,
        expression: &Expr,
        value: &Expr,
        arms: &[osprey_ast::MatchArm],
        scope: &[String],
        env: &CallableEnv,
    ) -> (Summary, Option<Value>) {
        let (mut summary, matched) = self.expr_model(value, scope, env);
        let owner = self.field_owner(value);
        let mut merged = None;
        for arm in arms {
            let mut local = env.clone();
            super::bind_pattern(
                &arm.pattern,
                matched.as_ref(),
                &owner,
                self.index,
                &mut local,
            );
            let (arm_summary, arm_value) = self.lambda_body_model(&arm.body, scope, &mut local);
            summary.union(arm_summary);
            super::merge_optional_value(
                &mut merged,
                arm_value.unwrap_or_else(Value::unknown_value),
            );
        }
        let returned = self.value_with_raw(expression, env, || merged);
        (
            self.finish_expression_summary(expression, summary),
            returned,
        )
    }

    fn lambda_expr_model(
        &self,
        expression: &Expr,
        parameters: &[osprey_ast::Parameter],
        body: &Expr,
        scope: &[String],
        env: &CallableEnv,
    ) -> (Summary, Option<Value>) {
        let names: Vec<String> = parameters.iter().map(|p| p.name.clone()).collect();
        let mut local = env.enter_lambda(&names);
        let (mut body_summary, returned) = self.lambda_body_model(body, scope, &mut local);
        body_summary.diverges |= super::knots::captures_cell(expression, &self.index.knot_cells);
        let own = Summary {
            field_row_violations: body_summary.field_row_violations.clone(),
            arms_on_fibers: body_summary.arms_on_fibers.clone(),
            ..Summary::default()
        };
        let value = Value::from_callable(super::Callable::Known(Box::new(super::KnownCallable {
            parameters: names,
            summary: body_summary,
            returned: returned.map(Box::new),
        })));
        (own, self.value_with_raw(expression, env, || Some(value)))
    }

    fn record_expr_model(
        &self,
        expression: &Expr,
        constructor: Option<&str>,
        fields: &[osprey_ast::FieldAssignment],
        scope: &[String],
        env: &CallableEnv,
    ) -> (Summary, Option<Value>) {
        let owner = constructor.map(|name| self.construction_owner(expression, name));
        let site = super::expression_site(expression);
        let mut summary = Summary::default();
        let mut field_names = BTreeSet::new();
        let mut values = BTreeMap::new();
        for field in fields {
            let _ = field_names.insert(field.name.clone());
            let (row, value) = self.expr_model(&field.value, scope, env);
            summary.union(row);
            if let Some(owner) = &owner {
                summary.union(self.check_field_row(site, owner, field, value.as_ref()));
            }
            if let Some(value) = value.filter(Value::carries_provenance) {
                drop(values.insert(field.name.clone(), value));
            }
        }
        let record = Value {
            field_names: Some(field_names),
            fields: values,
            ..Value::default()
        };
        (
            self.finish_expression_summary(expression, summary),
            self.value_with_raw(expression, env, || Some(record)),
        )
    }

    fn list_expr_model(
        &self,
        expression: &Expr,
        items: &[Expr],
        scope: &[String],
        env: &CallableEnv,
    ) -> (Summary, Option<Value>) {
        let mut summary = Summary::default();
        let values: Vec<_> = items
            .iter()
            .map(|item| {
                let (row, value) = self.expr_model(item, scope, env);
                summary.union(row);
                value
            })
            .collect();
        let raw = Self::collection_value(values.into_iter());
        (
            self.finish_expression_summary(expression, summary),
            self.value_with_raw(expression, env, || Some(raw)),
        )
    }

    fn collection_builtin_call_model(
        &self,
        expression: &Expr,
        scope: &[String],
        env: &CallableEnv,
    ) -> Option<(Summary, Option<Value>)> {
        let Expr::Call {
            function,
            arguments,
            named_arguments,
        } = expression
        else {
            return None;
        };
        if crate::methods::parts(expression).is_some() || !named_arguments.is_empty() {
            return None;
        }
        let name = self.builtin_callee(function, scope, env)?;
        if !matches!(name, "fold" | "foldList" | "mapList" | "filterList") {
            return None;
        }
        osprey_ast::with_stack(|| {
            let (summary, raw) = self.model_collection_builtin(name, arguments, scope, env);
            Some((
                self.finish_expression_summary(expression, summary),
                self.value_with_raw(expression, env, || Some(raw)),
            ))
        })
    }

    fn model_collection_builtin(
        &self,
        name: &str,
        arguments: &[Expr],
        scope: &[String],
        env: &CallableEnv,
    ) -> (Summary, Value) {
        let mut summary = Summary::default();
        let source = arguments.first().map_or_else(Value::default, |first| {
            let (row, value) = self.expr_model(first, scope, env);
            summary.union(row);
            if iterator_consumer(name) {
                summary.union(self.pipeline_effects(value.clone()));
            }
            value.unwrap_or_default()
        });
        let source_element = super::project_element(source);
        let raw = if matches!(name, "fold" | "foldList") {
            self.model_fold_builtin(arguments, source_element, scope, env, &mut summary)
        } else {
            self.model_map_filter_builtin(name, arguments, source_element, scope, env, &mut summary)
        };
        (summary, raw)
    }

    fn model_map_filter_builtin(
        &self,
        name: &str,
        arguments: &[Expr],
        source_element: Option<Value>,
        scope: &[String],
        env: &CallableEnv,
        summary: &mut Summary,
    ) -> Value {
        let callback = arguments.get(1).and_then(|arg| {
            summary.union(self.expression(arg, scope, env));
            self.callable(arg, scope, env)
        });
        for arg in arguments.iter().skip(2) {
            summary.union(self.expression(arg, scope, env));
        }
        let callback_arguments = vec![source_element.clone()];
        if let Some(callback) = callback.clone() {
            summary.union(self.invoke_with_values(callback, &callback_arguments));
        }
        let element = if name == "mapList" {
            callback.and_then(|cb| self.mapped_element_value(cb, &callback_arguments))
        } else {
            source_element
        };
        Value {
            element: element.map(Box::new),
            field_names: Some(BTreeSet::new()),
            ..Value::default()
        }
    }

    fn model_fold_builtin(
        &self,
        arguments: &[Expr],
        source_element: Option<Value>,
        scope: &[String],
        env: &CallableEnv,
        summary: &mut Summary,
    ) -> Value {
        let mut acc = arguments.get(1).map_or_else(Value::default, |init| {
            let (row, value) = self.expr_model(init, scope, env);
            summary.union(row);
            value.unwrap_or_default()
        });
        let callback = arguments.get(2).and_then(|arg| {
            summary.union(self.expression(arg, scope, env));
            self.callable(arg, scope, env)
        });
        for arg in arguments.iter().skip(3) {
            summary.union(self.expression(arg, scope, env));
        }
        if let Some(callback) = callback {
            self.apply_fold_callback(&mut acc, source_element.as_ref(), &callback);
            summary.union(self.invoke_with_values(callback, &[Some(acc.clone()), source_element]));
        }
        acc
    }
}
