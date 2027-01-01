//! `range`, `map` and `filter` build a pipeline and perform nothing. Its
//! callbacks run, and perform their effects, where a consumer runs it, so the
//! row travels with the value. Implements [BUILTIN-ITER], [EFFECTS-PROVENANCE].
use super::value_shapes::project_unknown_structure;
use super::{
    project_callable, project_element, Analyzer, Callable, CallableEnv, ExprArgs, KnownCallable,
    Projection, Summary, Value,
};

/// The builtins that run the pipeline in their first argument, so its callbacks
/// perform their effects at this call. Implements [BUILTIN-ITER].
pub(super) fn iterator_consumer(name: &str) -> bool {
    matches!(name, "forEach" | "fold" | "toList")
}

/// The run of the pipeline `value` holds, as a callable. One that came through
/// a parameter stays symbolic until the caller's argument is known, and a value
/// that nothing proves to be a pipeline is an unknown call.
pub(super) fn project_pipeline(value: Value) -> Option<Value> {
    let run = Callable::Known(super::Shared::new(KnownCallable {
        parameters: Vec::new(),
        summary: value.deferred,
        returned: None,
    }));
    let proved = value.pipeline || value.callable.is_some();
    let mut projected = Some(Value::from_callable(run));
    project_unknown_structure(value.unknown_structure || !proved, &mut projected);
    project_callable(value.callable, Projection::Pipeline, &mut projected);
    projected
}

impl Analyzer<'_> {
    /// Whether `expression`'s static type is known and is neither an iterator
    /// nor a type that could hide one.
    pub(super) fn never_iterator(&self, expression: &osprey_ast::Expr) -> bool {
        use crate::ty::{names, Type};
        self.instances
            .expression_types
            .borrow()
            .get(&super::expression_site(expression))
            .is_some_and(|ty| {
                !matches!(ty, Type::Var(_))
                    && !ty.is_named(names::ANY)
                    && !ty.is_named(names::ITERATOR)
            })
    }

    /// What the builtin `name` performs by running the pipeline it is given.
    pub(super) fn consumed_pipeline(
        &self,
        name: &str,
        arguments: ExprArgs<'_>,
        scope: &[String],
        env: &CallableEnv,
    ) -> Summary {
        if !iterator_consumer(name) {
            return Summary::default();
        }
        let pipeline = arguments
            .first()
            .and_then(|argument| self.value(argument, scope, env));
        self.pipeline_effects(pipeline)
    }

    /// What running `iterator` performs: the row of every `map` and `filter`
    /// callback in it. An iterator this pass lost track of fails closed.
    /// Implements [BUILTIN-ITER], [EFFECTS-PROVENANCE].
    pub(super) fn pipeline_effects(&self, iterator: Option<Value>) -> Summary {
        let run = iterator
            .and_then(project_pipeline)
            .and_then(|run| run.callable)
            .unwrap_or(Callable::Unknown);
        self.invoke_with_values(run, &[])
    }

    pub(super) fn lazy_iterator_value(
        &self,
        name: &str,
        arguments: ExprArgs<'_>,
        scope: &[String],
        env: &CallableEnv,
    ) -> Value {
        let source = arguments
            .first()
            .and_then(|argument| self.value(argument, scope, env));
        let mut deferred = self.pipeline_effects(source.clone());
        // Preserve symbolic parameter projections as well as concrete elements.
        let source_element = source.and_then(project_element);
        let callback = arguments
            .get(1)
            .and_then(|argument| self.callable(argument, scope, env));
        let callback_arguments = vec![source_element.clone()];
        if let Some(callback) = callback.clone() {
            deferred.union(self.invoke_with_values(callback, &callback_arguments));
        }
        let element = if name == "map" {
            callback.and_then(|callback| self.mapped_element_value(callback, &callback_arguments))
        } else {
            source_element
        };
        Value {
            element: element.map(super::Shared::new),
            deferred,
            pipeline: true,
            field_names: Some(super::SharedSet::new()),
            ..Value::default()
        }
    }
}

/// Read from the registry, so a new builtin that takes an iterator cannot be
/// left out of [`iterator_consumer`].
#[cfg(test)]
#[test]
fn every_builtin_given_an_iterator_makes_another_or_runs_it() {
    use std::collections::BTreeSet;
    let builtins = crate::builtins::base_env();
    let mut runs = BTreeSet::new();
    for name in builtins.bound_names() {
        let Some(crate::ty::Type::Fun { params, ret }) = builtins.get(&name).map(|it| &it.ty)
        else {
            continue;
        };
        let iterator = |ty: &crate::ty::Type| ty.is_named(crate::ty::names::ITERATOR);
        if params.iter().any(iterator) && !iterator(ret) {
            let _ = runs.insert(name.clone());
            assert!(iterator_consumer(&name), "`{name}` runs an iterator unseen");
        }
    }
    let expected = ["fold", "forEach", "toList"].map(str::to_owned);
    assert_eq!(runs, BTreeSet::from(expected));
}
