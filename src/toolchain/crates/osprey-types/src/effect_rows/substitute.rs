//! Effect row substitute.
use super::projections::PathProjection;
use super::provenance::{has_open_parameter, projection_has_open_parameter};
use super::shared_tree::map_opt;
use super::tree_guards::known_has_open_parameter;
use super::{
    shift_value_levels, Analyzer, CallArguments, Callable, KnownCallable, MethodProjection,
    ParameterUse, Projection, Shared, Summary, Value,
};

pub(super) fn map_projection_values_if(
    projection: &mut [Projection],
    needs: impl Fn(&Value) -> bool,
    mut visit: impl FnMut(&mut Value),
) {
    for part in projection {
        match part {
            Projection::Method(m) => map_method_if(m, &needs, &mut visit),
            Projection::Returned(a) => map_returned_if(a, &needs, &mut visit),
            Projection::Handled(answers) => answers.update_values_if(
                |answer| needs(answer),
                |answer| answer.update_if(&needs, &mut visit),
            ),
            _ => {}
        }
    }
}

fn map_method_if(
    method: &mut Shared<MethodProjection>,
    needs: &impl Fn(&Value) -> bool,
    visit: &mut impl FnMut(&mut Value),
) {
    method.update_if(
        |m| needs(&m.fallback) || super::tree_guards::args_match(&m.arguments, &m.named, needs),
        |m| {
            if needs(&m.fallback) {
                visit(&mut m.fallback);
            }
            super::tree_guards::visit_args_mut_if(&mut m.arguments, &mut m.named, needs, visit);
        },
    );
}

fn map_returned_if(
    args: &mut Shared<CallArguments>,
    needs: &impl Fn(&Value) -> bool,
    visit: &mut impl FnMut(&mut Value),
) {
    args.update_if(
        |a| super::tree_guards::args_match(&a.positional, &a.named, needs),
        |a| super::tree_guards::visit_args_mut_if(&mut a.positional, &mut a.named, needs, visit),
    );
}

pub(super) fn map_parameter_use_values_if(
    use_: &mut ParameterUse,
    needs: impl Fn(&Value) -> bool,
    mut visit: impl FnMut(&mut Value),
) {
    map_projection_values_if(&mut use_.projection, &needs, &mut visit);
    for scope in &mut use_.scopes {
        if let super::Scope::Arms(arms) = scope {
            arms.iter_mut()
                .filter(|arm| needs(&arm.row))
                .for_each(|arm| visit(&mut arm.row));
        }
    }
    let a = &mut use_.arguments;
    super::tree_guards::visit_args_mut_if(&mut a.positional, &mut a.named, &needs, &mut visit);
}

impl Analyzer<'_> {
    pub(super) fn substitute_summary_at(
        &self,
        mut summary: Summary,
        target_level: usize,
        arguments: &[Option<Value>],
    ) -> Summary {
        let open = |v: &Value| has_open_parameter(v, target_level);
        for mut use_ in std::mem::take(&mut summary.parameter_uses) {
            map_parameter_use_values_if(&mut use_, open, |v| {
                *v = self.substitute_value_at(std::mem::take(v), target_level, arguments);
            });
            if use_.level == target_level {
                let argument = arguments.get(use_.index).and_then(Option::as_ref);
                // Walk the projection path once: proving structural absence and
                // resolving lifted caller provenance share the same traversal,
                // avoiding 2^D re-evaluation of nested `Returned` steps.
                // Lift only the callback into the callee's levels: shifting the
                // invoked summary instead re-attributes a returned closure's
                // own parameter to its maker's caller ([EFFECTS-PROVENANCE]).
                let callback = match argument.map_or(PathProjection::Missing, |value| {
                    self.resolve_lifted_path(value, &use_.projection, target_level)
                }) {
                    PathProjection::Absent => continue,
                    PathProjection::Found(projected) => projected.callable,
                    PathProjection::Missing => None,
                };
                if let Some(callback) = callback {
                    let invoked = self.invoke_with_arguments(callback, use_.arguments);
                    summary.union(self.apply_scopes(invoked, &use_.scopes, None));
                } else if !use_.is_field_row_check()
                    && use_.projection.is_empty()
                    && argument.is_some_and(|value| value.never_callable)
                {
                    // The argument is not a function, so the arm that calls
                    // this slot declines it at its type test and the call
                    // never runs ([TYPE-ANY-REIFIED]).
                } else if use_.index >= arguments.len() {
                    // No argument occupies this slot yet — the call is still
                    // under-applied, so the parameter stays symbolic for an
                    // enclosing scope to resolve. Keep its level: decrementing
                    // here is what re-attributes it to the wrong binder.
                    let _ = summary.parameter_uses.insert(use_);
                } else if let Some(super::Scope::FieldRow(check)) = use_.scopes.last() {
                    let _ = summary
                        .field_row_violations
                        .insert(super::field_row_checks::FieldRowFailure::unproven(check));
                } else {
                    // An argument IS supplied but carries no callable
                    // provenance, so nothing proves what this slot will invoke.
                    // Re-attributing it to the caller's parameter at the same
                    // index — which `target_level.saturating_sub(1)` did, since
                    // a direct call has `target_level == 0` and 0 - 1 saturates
                    // back to 0 — hands the requirement to an unrelated binder,
                    // and any pure argument the caller passes in that slot then
                    // discharges an effect it never supplied. That is fail-OPEN
                    // and it breaks [EFFECTS-STATIC-DISCHARGE]: the program
                    // compiles and aborts at runtime with `unhandled effect`.
                    summary.unresolved_dynamic_call = true;
                }
            } else {
                if use_.level > target_level {
                    use_.level -= 1;
                }
                let _ = summary.parameter_uses.insert(use_);
            }
        }
        summary
    }

    pub(super) fn substitute_value_at(
        &self,
        mut value: Value,
        target_level: usize,
        arguments: &[Option<Value>],
    ) -> Value {
        // Substitute the callee's children before inserting caller provenance.
        // A replacement already belongs to the caller: walking it again can
        // replace its parameter with itself indefinitely for nested records,
        // and can also attribute a callback to the wrong lexical binder.
        value.map_children_if(
            |nested| has_open_parameter(nested, target_level),
            |nested| self.substitute_value_at(nested, target_level, arguments),
        );
        value.deferred = self.substitute_summary_at(value.deferred, target_level, arguments);
        if let Some(Callable::Parameter { projection, .. }) = &mut value.callable
            && projection_has_open_parameter(projection, target_level)
        {
            map_projection_values_if(
                projection,
                |v| has_open_parameter(v, target_level),
                |v| *v = self.substitute_value_at(std::mem::take(v), target_level, arguments),
            );
        }
        if let Some(callable) = value.callable.take() {
            match callable {
                Callable::Alternatives(choices) => {
                    for choice in choices {
                        let branch = self.substitute_value_at(
                            Value::from_callable(choice),
                            target_level,
                            arguments,
                        );
                        if value.carries_provenance() {
                            value.union(branch);
                        } else {
                            value = branch;
                        }
                    }
                }
                Callable::Parameter {
                    level,
                    index,
                    projection,
                } if level == target_level => {
                    match arguments
                        .get(index)
                        .and_then(Option::as_ref)
                        .map_or(PathProjection::Missing, |argument| {
                            self.resolve_borrowed_path(argument, &projection)
                        }) {
                        PathProjection::Absent => return value,
                        PathProjection::Found(mut replacement) => {
                            shift_value_levels(&mut replacement, target_level, 0);
                            value.union_replacement(*replacement);
                        }
                        PathProjection::Missing if index >= arguments.len() => {
                            // Only an absent argument keeps the original binder.
                            // A supplied opaque value or failed projection must
                            // never be resolved through an unrelated caller slot.
                            value.callable = Some(Callable::Parameter {
                                level,
                                index,
                                projection,
                            });
                        }
                        PathProjection::Missing => {
                            value.callable = Some(Callable::Unknown);
                        }
                    }
                }
                Callable::Parameter {
                    mut level,
                    index,
                    projection,
                } => {
                    if level > target_level {
                        level -= 1;
                    }
                    value.callable = Some(Callable::Parameter {
                        level,
                        index,
                        projection,
                    });
                }
                Callable::Known(known) => {
                    value.callable = Some(Callable::Known(self.substitute_known(
                        known,
                        target_level,
                        arguments,
                    )));
                }
                Callable::Unknown => value.callable = Some(Callable::Unknown),
            }
        }
        value
    }

    fn substitute_known(
        &self,
        mut known: Shared<KnownCallable>,
        level: usize,
        args: &[Option<Value>],
    ) -> Shared<KnownCallable> {
        let next = level + 1;
        known.update_if(
            |k| known_has_open_parameter(k, level),
            |k| self.substitute_known_body(k, next, args),
        );
        known
    }

    fn substitute_known_body(&self, k: &mut KnownCallable, next: usize, args: &[Option<Value>]) {
        k.summary = self.substitute_summary_at(std::mem::take(&mut k.summary), next, args);
        map_opt(
            &mut k.returned,
            |r| has_open_parameter(r, next),
            |r| self.substitute_value_at(r, next, args),
        );
    }
}

#[test]
fn callback_substitution_only_copies_the_selected_field() {
    use super::{CallArguments, ParameterUse, Projection, Shared};
    super::identity_tests::with_empty_analyzer(|analyzer| {
        let receiver = Value {
            fields: (0..128)
                .map(|i| (format!("field{i}"), Shared::new(Value::unknown_value())))
                .collect(),
            ..Value::default()
        };
        let summary = Summary {
            parameter_uses: [ParameterUse {
                level: 0,
                index: 0,
                projection: vec![Projection::Field("field73".into())],
                arguments: CallArguments::default(),
                scopes: Vec::new(),
            }]
            .into_iter()
            .collect(),
            ..Summary::default()
        };
        for level in [0, 1, 3] {
            let mut case = summary.clone();
            case.parameter_uses = std::mem::take(&mut case.parameter_uses)
                .into_iter()
                .map(|mut requirement| {
                    requirement.level = level;
                    requirement
                })
                .collect();
            let arguments = [Some(receiver.clone())];
            let (result, clones) = super::provenance::measured_clones(|| {
                analyzer.substitute_summary_at(case, level, &arguments)
            });
            assert!(result.unresolved_dynamic_call);
            assert!(
                clones <= 1,
                "copied {clones} values to select one callback at level {level}"
            );
        }
    });
}

#[test]
fn invoking_owned_callback_moves_its_deferred_arguments() {
    use super::{CallArguments, KnownCallable, ParameterUse, Shared};
    super::identity_tests::with_empty_analyzer(|analyzer| {
        let deferred = ParameterUse {
            level: 1,
            index: 2,
            projection: Vec::new(),
            arguments: CallArguments {
                positional: vec![Some(Value::unknown_value())],
                named: Vec::new(),
            },
            scopes: Vec::new(),
        };
        let callback = KnownCallable {
            parameters: Vec::new(),
            returned: None,
            summary: Summary {
                parameter_uses: [deferred].into_iter().collect(),
                ..Summary::default()
            },
        };
        let (result, clones) = super::provenance::measured_clones(|| {
            analyzer.invoke_with_arguments(
                Callable::Known(Shared::new(callback)),
                CallArguments::default(),
            )
        });
        let captured = result
            .parameter_uses
            .first()
            .expect("preserved outer callback");
        assert_eq!((captured.level, captured.index), (0, 2));
        assert_eq!(
            captured.arguments.positional,
            [Some(Value::unknown_value())]
        );
        assert_eq!(clones, 0);
    });
}
