//! Effect row check.
use super::reports::{CheckedEffects, LibraryExports};
use super::{
    anchor_since, converge, entry_errors, file_scope_env, full_application,
    map_parameter_use_values_if, map_projection_values_if, requirement_name, specialize_argument,
    validate_arithmetic_initializers, validate_handler_arms, validate_statement_handlers, Analyzer,
    BTreeSet, Callable, CallableEnv, Expr, Function, Index, Instances, Position, Program, Summary,
    TypeError, Value,
};

/// Check inferred rows and entry discharge. Implements
/// [EFFECTS-STATIC-DISCHARGE].
pub(crate) fn check(program: &Program, instances: &Instances) -> CheckedEffects {
    let renamed = super::capabilities::resolved(program, &instances.capabilities);
    let Some(renamed) = renamed else {
        return check_resolved(program, instances);
    };
    let sites = super::capabilities::relocated_sites(program, &renamed);
    let relocated = super::capabilities::relocated_instances(instances, &sites);
    let mut proof = check_resolved(&renamed, &relocated);
    drop(
        instances
            .handler_inference
            .replace(relocated.handler_inference.into_inner()),
    );
    let original = sites.into_iter().map(|(old, new)| (new, old)).collect();
    proof.signal_queries = super::capabilities::relocate_map(proof.signal_queries, &original);
    proof
}

/// Report the operation names `offenders` that a function's row does not
/// admit; `wording` turns the function and the backticked list into the message.
fn report_row_error(
    errors: &mut Vec<TypeError>,
    function: &Function<'_>,
    offenders: &BTreeSet<String>,
    wording: fn(&str, &str) -> String,
) {
    let listed = offenders
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ");
    errors.push(TypeError::new(wording(&function.qualified, &listed)).with_pos(function.position));
}

#[expect(
    clippy::too_many_lines,
    reason = "the fixed point, contract validation, and entry proof form one ordered checker pass"
)]
fn check_resolved(program: &Program, instances: &Instances) -> CheckedEffects {
    let mut index = Index::collect(program);
    let callees = super::recursion::Callees::of(&index);
    index.diverging = super::termination::diverging(&index, &callees, instances);
    let (knot_cells, opaque_cells) = super::knots::assigned_cells(program, instances);
    index.knot_cells = knot_cells;
    index.opaque_cells = opaque_cells;
    for function in &mut index.functions {
        let entries = function.position.and_then(|position| {
            instances
                .declared_rows
                .get(&(position.line, position.column))
        });
        if let Some(entries) = entries {
            for (declared, arguments) in function.declared_effects.iter_mut().zip(entries) {
                if let Some(arguments) = arguments {
                    declared.arguments = Some(arguments.clone());
                }
            }
        }
    }
    let axis = crate::multiplicity::OperationAxis::collect(program);
    let mut errors = Vec::new();
    for function in &index.functions {
        if function
            .effect_tail
            .as_ref()
            .is_some_and(|tail| !tail.chars().next().is_some_and(char::is_lowercase))
        {
            errors.push(
                TypeError::new(format!(
                    "function `{}` has an invalid effect row variable; use a lowercase name",
                    function.qualified
                ))
                .with_pos(function.position),
            );
        }
        let unknown: BTreeSet<_> = function
            .declared_effects
            .iter()
            .filter(|effect| effect.name != super::DIV && !index.effects.contains_key(&effect.name))
            .map(|effect| effect.name.clone())
            .collect();
        if !unknown.is_empty() {
            report_row_error(&mut errors, function, &unknown, |name, listed| {
                format!("The function `{name}` declares {listed}, which are not declared effects. Check their spelling, or declare or import them.")
            });
        }
    }
    let mut rows = super::solver::initial_rows(&index);
    let mut returns = vec![None; index.functions.len()];

    // TWO sweeps, not one. `unresolved_dynamic_call` is a property of the
    // CONVERGED rows, but a returned closure carries its OWN summary inside
    // `returns[id]`, and that summary is read back on the next iteration. A
    // verdict raised on the first iteration — when a self-call still reads
    // `returns[id] == None`, resolves to no callable, and fails closed — is
    // therefore laundered through the stored closure and re-derives itself
    // forever, condemning every recursive curried function. Sweep once for
    // structure, erase those transient verdicts, then sweep again from
    // converged provenance. Nothing genuine is lost: every verdict is
    // recomputed from the body, from a stored `Callable::Unknown`, or from a
    // callee whose own verdict the second sweep raises first and propagates.
    // Re-sweep only when the first sweep actually raised a dynamic-call verdict
    // or a deferred error. Otherwise `clear_verdicts` leaves every row and
    // return bit-for-bit unchanged at the converged fixed point, so a second
    // sweep would repeat identical work for identical output.
    let first = converge(
        &index,
        &callees,
        instances,
        &program.statements,
        &mut rows,
        &mut returns,
    );
    let cleared = clear_verdicts(&mut rows, &mut returns);
    let had_deferred = !index.deferred_errors.borrow().is_empty();
    if !cleared.is_empty() || had_deferred {
        index.deferred_errors.borrow_mut().clear();
        if had_deferred {
            drop(converge(
                &index,
                &callees,
                instances,
                &program.statements,
                &mut rows,
                &mut returns,
            ));
        } else {
            let mut seed = super::worklist::affected(&cleared, &first.reads.functions);
            seed.extend(first.non_initial.iter().copied());
            drop(super::solver::converge_from(
                &index,
                &callees,
                instances,
                &program.statements,
                (&mut rows, &mut returns),
                seed,
                first,
            ));
        }
    }

    let analyzer = Analyzer {
        index: &index,
        rows: &rows,
        returns: &returns,
        instances,
        file_scope: file_scope_env(&index, instances, &program.statements, &rows, &returns),
    };
    let boundary = super::validate_handlers::BoundaryContext::new(&analyzer, &axis);
    // An annotation is a row contract/instantiation hint, never a handler.
    // Inferred operations outside its named effects are therefore an error.
    for ((function, own), returned) in index.functions.iter().zip(&rows).zip(&returns) {
        if function.effect_row_present {
            let result_type = instances.signatures.get(&function.name).map(|(_, ret)| ret);
            let row = &full_application(function.body, own, returned.as_ref(), result_type);
            if row.diverges
                && function.effect_tail.is_none()
                && !function
                    .declared_effects
                    .iter()
                    .any(|effect| effect.name == super::DIV)
            {
                errors.push(TypeError::new(format!(
                    "Osprey cannot prove that `{}` terminates. Add `div` to its declared effects or use terminating calls.",
                    function.qualified
                )).with_pos(function.position));
            }
            let undeclared: BTreeSet<_> = row
                .required
                .iter()
                .filter(|requirement| {
                    !function.declared_effects.iter().any(|declared| {
                        declared.name == requirement.effect
                            && declared.arguments.as_ref().is_none_or(|arguments| {
                                let bindings = instances.binders.get(&function.name);
                                arguments
                                    .iter()
                                    .map(|arg| {
                                        bindings.map_or_else(
                                            || arg.clone(),
                                            |b| specialize_argument(arg, b),
                                        )
                                    })
                                    .eq(requirement.arguments.iter().cloned())
                            })
                    })
                })
                .map(requirement_name)
                .collect();
            if !undeclared.is_empty() {
                report_row_error(&mut errors, function, &undeclared, |name, listed| {
                    format!("The function `{name}` performs {listed}, which its declared effects do not include. Add them to its declared effects, or handle them inside `{name}`.")
                });
            }
            // Host operations are tracked separately from user-declared
            // effects. An explicitly empty row cannot turn `print` (or an
            // alias of it) into pure code merely because there was no
            // `perform` expression in the body.
            if function.declared_effects.is_empty() && !row.runtime_builtins.is_empty() {
                errors.push(
                    TypeError::new(format!(
                        "The function `{0}` calls `{1}`, which its declared effects do not include. Remove its effect annotation so Osprey infers the effects, or move the call out of `{0}`.",
                        function.qualified,
                        row.runtime_builtins
                            .iter()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join("`, `")
                    ))
                    .with_pos(function.position),
                );
            }
            if (function.effect_tail.is_none()
                && row
                    .parameter_uses
                    .iter()
                    .any(|use_| !use_.is_field_row_check()))
                || row.unresolved_dynamic_call
            {
                errors.push(
                    TypeError::new(format!(
                        "function `{}` calls a function with unproven effects outside its declared row",
                        function.qualified
                    ))
                    .with_pos(function.position),
                );
            }
        }
        let reported = errors.len();
        validate_handler_arms(
            &boundary,
            function.body,
            &function.scope,
            &analyzer.scoped_env(&function.parameters),
            &mut errors,
        );
        anchor_since(&mut errors, reported, function.position);
    }
    let mut top_level_env = CallableEnv::default();
    validate_statement_handlers(
        &boundary,
        &program.statements,
        &[],
        &mut top_level_env,
        &mut errors,
    );

    validate_arithmetic_initializers(&analyzer, &program.statements, &mut errors);

    // The entry is `main` when the program declares one, otherwise the
    // top-level let/assignment/expression sequence. Either way the file-scope
    // initializers run before it and are part of it: a `perform` in a top-level
    // `let` needs a handler exactly as one written inside `main` does.
    // Analysed one statement at a time over one threaded environment, which is
    // exactly what analysing them together does, so each statement's own
    // summary is kept: an entry diagnostic then names the first statement its
    // fault enters through instead of only the file (#402).
    let statement_rows: Vec<_> = {
        let mut env = CallableEnv::default();
        program
            .statements
            .iter()
            .map(|statement| {
                let row = analyzer.statements(std::slice::from_ref(statement), &[], &mut env);
                (osprey_ast::stmt_meta::statement_position(statement), row)
            })
            .collect()
    };
    let mut entry = Summary::default();
    for (_, row) in &statement_rows {
        entry.union(row.clone());
    }
    let main = index
        .functions
        .iter()
        .position(|function| function.scope.is_empty() && function.name == "main");
    if let Some(main) = main {
        entry.union(rows.get(main).cloned().unwrap_or_default());
    }
    let main = main.and_then(|main| index.functions.get(main));
    let main_rows = main.map_or_else(Vec::new, |main| body_rows(&analyzer, main));
    errors.extend(entry_errors(
        &entry,
        "program entry",
        !instances.non_callable_call_error,
        instances,
        &|fault| {
            statement_rows
                .iter()
                .chain(&main_rows)
                .find(|(position, row)| position.is_some() && fault(row))
                .and_then(|(position, _)| *position)
                .or_else(|| main.and_then(|main| main.position))
        },
    ));
    errors.extend(index.deferred_errors.borrow().values().cloned());
    errors.extend(index.field_row_errors());
    errors.extend(collect_field_row_errors(
        &rows,
        &returns,
        &statement_rows,
        &analyzer.file_scope.values,
    ));
    errors.extend(arm_errors(&rows, &statement_rows, &axis));
    CheckedEffects {
        errors,
        deferred_gpu_kernel: index.deferred_gpu_kernel.get(),
        signal_queries: instances.signal_queries.borrow().clone(),
        functions: super::reports::collect(&index, instances, &rows, &returns),
        library_exports: LibraryExports::proven(index.functions.iter().zip(&rows).map(
            |(function, row)| {
                let name = &function.qualified;
                let context = format!("library export `{name}`");
                let dynamic = !instances.non_callable_call_error;
                let locate = |_| function.position;
                (
                    name.clone(),
                    entry_errors(row, &context, dynamic, instances, &locate),
                )
            },
        )),
    }
}

/// Each statement of `function`'s block body with its own summary, so an
/// entry fault inside a `main` (declared, or TypeScript's gathered top-level
/// statements) names the statement it enters through, as a top-level one does.
fn body_rows(analyzer: &Analyzer<'_>, function: &Function<'_>) -> Vec<(Option<Position>, Summary)> {
    let Expr::Block {
        statements,
        value,
        position,
    } = function.body
    else {
        return Vec::new();
    };
    let mut env = analyzer.scoped_env(&function.parameters);
    let mut rows: Vec<_> = statements
        .iter()
        .map(|statement| {
            let row =
                analyzer.statements(std::slice::from_ref(statement), &function.scope, &mut env);
            (osprey_ast::stmt_meta::statement_position(statement), row)
        })
        .collect();
    // A block's position is its trailing value's: the parser records it there.
    rows.extend(
        value
            .iter()
            .map(|value| (*position, analyzer.expression(value, &function.scope, &env))),
    );
    rows
}

pub(super) fn clear_verdicts(
    rows: &mut [Summary],
    returns: &mut [Option<Value>],
) -> BTreeSet<usize> {
    let mut cleared = BTreeSet::new();
    for (id, (row, returned)) in rows.iter_mut().zip(returns.iter_mut()).enumerate() {
        let row_cleared = clear_summary_verdicts(row);
        let ret_cleared = returned.as_mut().is_some_and(clear_value_verdicts);
        if row_cleared || ret_cleared {
            let _ = cleared.insert(id);
        }
    }
    cleared
}

fn arm_errors(
    rows: &[Summary],
    statement_rows: &[(Option<Position>, Summary)],
    axis: &crate::multiplicity::OperationAxis,
) -> Vec<TypeError> {
    let mut crossed = super::SharedSet::default();
    for row in rows.iter().chain(statement_rows.iter().map(|(_, row)| row)) {
        crossed.merge(row.crossed_arms.clone());
    }
    super::fiber_arms::arm_errors(&crossed, axis)
}

fn collect_field_row_errors(
    rows: &[Summary],
    returns: &[Option<Value>],
    statement_rows: &[(Option<Position>, Summary)],
    file_values: &super::scope_values::ScopeValues,
) -> Vec<TypeError> {
    let mut violations = BTreeSet::new();
    for row in rows.iter().chain(statement_rows.iter().map(|(_, row)| row)) {
        violations.extend(row.field_row_violations.iter().cloned());
    }
    for value in returns.iter().flatten().chain(file_values.values()) {
        super::field_row_checks::collect_value_violations(value, &mut violations);
    }
    violations
        .iter()
        .map(super::field_row_checks::FieldRowFailure::to_type_error)
        .collect()
}

fn clear_summary_verdicts(summary: &mut Summary) -> bool {
    let mut cleared = std::mem::replace(&mut summary.unresolved_dynamic_call, false);
    if !summary.field_row_violations.is_empty() {
        summary.field_row_violations.clear();
        cleared = true;
    }
    if !summary.crossed_arms.is_empty() {
        summary.crossed_arms.clear();
        cleared = true;
    }
    if !summary.parameter_uses.is_empty() {
        summary.parameter_uses = std::mem::take(&mut summary.parameter_uses)
            .into_iter()
            .map(|use_| clear_use_verdicts(use_, &mut cleared))
            .collect();
    }
    cleared
}

fn clear_use_verdicts(mut use_: super::ParameterUse, cleared: &mut bool) -> super::ParameterUse {
    map_parameter_use_values_if(&mut use_, super::tree_guards::has_verdict_to_clear, |v| {
        *cleared |= clear_value_verdicts(v);
    });
    use_
}

fn clear_value_verdicts(value: &mut Value) -> bool {
    let mut cleared = clear_summary_verdicts(&mut value.deferred);
    match &mut value.callable {
        Some(Callable::Alternatives(choices)) => {
            super::provenance::map_alternatives(choices, |v| cleared |= clear_value_verdicts(v));
        }
        Some(Callable::Known(known)) => cleared |= clear_known_verdicts(known),
        Some(Callable::Parameter { projection, .. }) => {
            map_projection_values_if(projection, super::tree_guards::has_verdict_to_clear, |v| {
                cleared |= clear_value_verdicts(v);
            });
        }
        Some(Callable::Unknown) | None => {}
    }
    value.update_children_if(super::tree_guards::has_verdict_to_clear, |v| {
        cleared |= clear_value_verdicts(v);
    });
    cleared
}

fn clear_known_verdicts(known: &mut super::Shared<super::KnownCallable>) -> bool {
    let mut cleared = false;
    known.update_if(super::tree_guards::known_has_verdict, |k| {
        cleared |= clear_summary_verdicts(&mut k.summary);
        super::shared_tree::update_opt(
            &mut k.returned,
            super::tree_guards::has_verdict_to_clear,
            |r| cleared |= clear_value_verdicts(r),
        );
    });
    cleared
}
