//! Read-only predicates guarding copy-on-write `Shared` value-tree traversals.
//!
//! Each tree pass (`widen`, `resolve_handled_value`, `substitute`, `shift`,
//! `specialize`, `stabilize`, `diverging`, `mark_symbolic_result`,
//! `clear_value_verdicts`) calls its predicate before `Arc::make_mut` so
//! shared subtrees that need no update keep their `Arc` storage untouched.
use super::provenance::{has_open_parameter, CALL_NESTING_STEP};
use super::shared_tree::{map_opt, update_opt, Shared, SharedMap};
use super::summary::bounded_parameter_use;
use super::validate_handlers::StaticEscape;
use super::{
    Callable, KnownCallable, ParameterUse, Projection, Requirement, Scope, Summary, Value,
    MAX_PROVENANCE_DEPTH, MAX_PROVENANCE_NODES,
};

pub(super) fn needs_handled_resolution(
    value: &Value,
    answers: &SharedMap<Requirement, Shared<Value>>,
) -> bool {
    if answers.is_empty() {
        return false;
    }
    value.performed.iter().any(|req| answers.contains_key(req))
        || callable_needs_handled(value.callable.as_ref())
        || value
            .nested()
            .any(|child| needs_handled_resolution(child, answers))
}

fn callable_needs_handled(callable: Option<&Callable>) -> bool {
    match callable {
        Some(Callable::Parameter { .. }) => true,
        Some(Callable::Alternatives(choices)) => choices
            .iter()
            .any(|choice| callable_needs_handled(Some(choice))),
        Some(Callable::Known(_) | Callable::Unknown) | None => false,
    }
}

pub(super) fn known_has_open_parameter(known: &KnownCallable, minimum_level: usize) -> bool {
    super::provenance::summary_has_open_parameter(&known.summary, minimum_level + 1)
        || known
            .returned
            .as_deref()
            .is_some_and(|value| has_open_parameter(value, minimum_level + 1))
}

pub(super) fn is_unknown_callable_shape(value: &Value) -> bool {
    matches!(value.callable, Some(Callable::Unknown))
        && value.field_owner.is_none()
        && value.empty_case.is_none()
        && !value.unknown_structure
        && !value.never_callable
        && !value.pipeline
        && value.performed.is_empty()
        && value.field_names.is_none()
        && value.fields.is_empty()
        && value.element.is_none()
        && value.result_payload.is_none()
        && value.fiber_payload.is_none()
        && value.channel_sites.is_empty()
        && value.c_registrar.is_empty()
        && value.deferred == Summary::default()
}

pub(super) fn is_call_shaped_projection(part: &Projection) -> bool {
    matches!(
        part,
        Projection::Method(_)
            | Projection::Returned(_)
            | Projection::Handled(_)
            | Projection::StaticEscape(_)
    )
}

pub(super) fn is_terminal_value(value: &Value) -> bool {
    summary_within_budget(&value.deferred, MAX_PROVENANCE_DEPTH, MAX_PROVENANCE_NODES)
        && value.nested().all(is_unknown_callable_shape)
        && value.callable.as_ref().is_none_or(is_terminal_callable)
}

fn is_terminal_callable(callable: &Callable) -> bool {
    match callable {
        Callable::Unknown => true,
        Callable::Parameter { projection, .. } => !projection.iter().any(is_call_shaped_projection),
        Callable::Known(known) => {
            summary_within_budget(&known.summary, MAX_PROVENANCE_DEPTH, MAX_PROVENANCE_NODES)
                && known
                    .returned
                    .as_deref()
                    .is_none_or(is_unknown_callable_shape)
        }
        Callable::Alternatives(choices) => {
            choices.len() <= MAX_PROVENANCE_NODES
                && choices.windows(2).all(|pair| pair.first() < pair.get(1))
                && choices.iter().all(is_terminal_callable)
        }
    }
}

pub(super) fn value_within_budget(value: &Value, depth: usize, budget: usize) -> bool {
    let children = value.child_count();
    if depth >= MAX_PROVENANCE_DEPTH || budget <= children {
        return is_terminal_value(value);
    }
    let child_budget = (budget - 1) / children.max(1);
    summary_within_budget(&value.deferred, depth, child_budget)
        && value.callable.as_ref().is_none_or(|callable| {
            callable_within_budget(
                callable,
                depth,
                child_budget,
                value.deferred.unresolved_dynamic_call,
            )
        })
        && value
            .nested()
            .all(|child| value_within_budget(child, depth + 1, child_budget))
}

pub(super) fn known_within_budget(known: &KnownCallable, depth: usize, budget: usize) -> bool {
    summary_within_budget(&known.summary, depth, budget)
        && known
            .returned
            .as_deref()
            .is_none_or(|returned| value_within_budget(returned, depth + 1, budget))
}

fn callable_within_budget(c: &Callable, depth: usize, budget: usize, unresolved: bool) -> bool {
    match c {
        Callable::Alternatives(choices) => {
            alternatives_within_budget(choices, depth, budget, unresolved)
        }
        Callable::Known(known) => known_within_budget(known, depth, budget),
        Callable::Parameter {
            level, projection, ..
        } => {
            *level < MAX_PROVENANCE_DEPTH
                && projection.len() < MAX_PROVENANCE_DEPTH
                && projection_within_budget(projection, depth, budget)
        }
        Callable::Unknown => unresolved,
    }
}

fn alternatives_within_budget(
    choices: &[Callable],
    depth: usize,
    budget: usize,
    unresolved: bool,
) -> bool {
    let child_budget = budget / choices.len().max(1);
    choices.len() <= MAX_PROVENANCE_NODES
        && choices.windows(2).all(|pair| pair.first() < pair.get(1))
        && choices
            .iter()
            .all(|choice| callable_within_budget(choice, depth + 1, child_budget, unresolved))
}

pub(super) fn projection_within_budget(
    projection: &[Projection],
    depth: usize,
    budget: usize,
) -> bool {
    let mut values = 0_usize;
    visit_projection_values(projection, &mut |_| values += 1);
    let share = budget / values.max(1);
    let mut ok = true;
    visit_projection_values(projection, &mut |value| {
        ok &= value_within_budget(value, depth + CALL_NESTING_STEP, share);
    });
    ok
}

pub(super) fn summary_within_budget(summary: &Summary, depth: usize, budget: usize) -> bool {
    if summary.parameter_uses.is_empty() {
        return true;
    }
    if !summary_uses_bounded(summary, depth) {
        return false;
    }
    let share = budget / count_summary_use_values(summary).max(1);
    let mut ok = true;
    for use_ in &summary.parameter_uses {
        visit_parameter_use_values(use_, &mut |v| {
            ok &= value_within_budget(v, depth + 1, share);
        });
    }
    ok
}

fn summary_uses_bounded(summary: &Summary, depth: usize) -> bool {
    summary.parameter_uses.len() <= MAX_PROVENANCE_NODES
        && summary
            .parameter_uses
            .iter()
            .all(|use_| bounded_parameter_use(use_, depth))
}

fn count_summary_use_values(summary: &Summary) -> usize {
    let mut values = 0_usize;
    for use_ in &summary.parameter_uses {
        visit_parameter_use_values(use_, &mut |_| values += 1);
    }
    values
}

pub(super) fn visit_projection_values(projection: &[Projection], visit: &mut impl FnMut(&Value)) {
    for part in projection {
        match part {
            Projection::Method(method) => {
                visit(&method.fallback);
                visit_arg_slices(&method.arguments, &method.named, visit);
            }
            Projection::Returned(args) => visit_arg_slices(&args.positional, &args.named, visit),
            Projection::Handled(answers) => answers.values().for_each(|v| visit(v)),
            _ => {}
        }
    }
}

fn visit_arg_slices(
    positional: &[Option<Value>],
    named: &[(String, Option<Value>)],
    visit: &mut impl FnMut(&Value),
) {
    for value in positional
        .iter()
        .chain(named.iter().map(|(_, value)| value))
        .flatten()
    {
        visit(value);
    }
}

pub(super) fn visit_args_mut_if(
    positional: &mut [Option<Value>],
    named: &mut [(String, Option<Value>)],
    needs: &impl Fn(&Value) -> bool,
    visit: &mut impl FnMut(&mut Value),
) {
    for value in positional
        .iter_mut()
        .chain(named.iter_mut().map(|(_, value)| value))
        .flatten()
    {
        if needs(value) {
            visit(value);
        }
    }
}

pub(super) fn args_match(
    positional: &[Option<Value>],
    named: &[(String, Option<Value>)],
    needs: &impl Fn(&Value) -> bool,
) -> bool {
    positional
        .iter()
        .chain(named.iter().map(|(_, value)| value))
        .flatten()
        .any(needs)
}

pub(super) fn visit_parameter_use_values(use_: &ParameterUse, visit: &mut impl FnMut(&Value)) {
    visit_projection_values(&use_.projection, visit);
    for scope in &use_.scopes {
        if let Scope::Arms(arms) = scope {
            for arm in arms {
                visit(&arm.row);
            }
        }
    }
    for value in use_
        .arguments
        .positional
        .iter()
        .chain(use_.arguments.named.iter().map(|(_, value)| value))
        .flatten()
    {
        visit(value);
    }
}

pub(super) fn has_merged_callable(value: &Value) -> bool {
    value.callable.as_ref().is_some_and(callable_has_merged)
        || value.nested().any(has_merged_callable)
}

fn callable_has_merged(callable: &Callable) -> bool {
    match callable {
        Callable::Known(known) => {
            known.parameters.is_empty() && !known.summary.parameter_uses.is_empty()
        }
        Callable::Alternatives(choices) => choices.iter().any(callable_has_merged),
        _ => false,
    }
}

pub(super) fn has_non_diverging_callable(value: &Value) -> bool {
    value.callable.as_ref().is_some_and(callable_not_diverging)
        || value.nested().any(has_non_diverging_callable)
}

fn callable_not_diverging(callable: &Callable) -> bool {
    match callable {
        Callable::Known(known) => !known.summary.diverges,
        Callable::Alternatives(choices) => choices.iter().any(callable_not_diverging),
        _ => false,
    }
}

pub(super) fn has_verdict_to_clear(value: &Value) -> bool {
    summary_has_verdict(&value.deferred)
        || value.callable.as_ref().is_some_and(callable_has_verdict)
        || value.nested().any(has_verdict_to_clear)
}

pub(super) fn summary_has_verdict(summary: &Summary) -> bool {
    summary.unresolved_dynamic_call
        || !summary.field_row_violations.is_empty()
        || !summary.crossed_arms.is_empty()
        || summary.parameter_uses.iter().any(|use_| {
            let mut found = false;
            visit_parameter_use_values(use_, &mut |value| found |= has_verdict_to_clear(value));
            found
        })
}

pub(super) fn known_has_verdict(known: &KnownCallable) -> bool {
    summary_has_verdict(&known.summary)
        || known.returned.as_deref().is_some_and(has_verdict_to_clear)
}

fn callable_has_verdict(callable: &Callable) -> bool {
    match callable {
        Callable::Alternatives(choices) => choices.iter().any(callable_has_verdict),
        Callable::Known(known) => known_has_verdict(known),
        Callable::Parameter { projection, .. } => {
            let mut found = false;
            visit_projection_values(projection, &mut |value| {
                found |= has_verdict_to_clear(value);
            });
            found
        }
        Callable::Unknown => false,
    }
}

pub(super) fn has_symbolic_escape_target(value: &Value, boundary: &StaticEscape) -> bool {
    value
        .callable
        .as_ref()
        .is_some_and(|c| callable_has_escape_target(c, boundary))
        || value
            .nested()
            .any(|child| has_symbolic_escape_target(child, boundary))
}

fn callable_has_escape_target(callable: &Callable, boundary: &StaticEscape) -> bool {
    match callable {
        Callable::Parameter { projection, .. } => {
            !matches!(projection.last(), Some(Projection::StaticEscape(last)) if last.as_ref() == boundary)
        }
        Callable::Alternatives(choices) => choices
            .iter()
            .any(|choice| callable_has_escape_target(choice, boundary)),
        Callable::Known(known) => known
            .returned
            .as_deref()
            .is_some_and(|ret| has_symbolic_escape_target(ret, boundary)),
        Callable::Unknown => false,
    }
}

pub(super) fn has_generic_arguments(value: &Value) -> bool {
    value
        .field_owner
        .as_ref()
        .is_some_and(|owner| !owner.arguments.is_empty())
        || value.performed.iter().any(|req| !req.arguments.is_empty())
        || summary_has_generic_arguments(&value.deferred)
        || value
            .callable
            .as_ref()
            .is_some_and(callable_has_generic_arguments)
        || value.nested().any(has_generic_arguments)
}

pub(super) fn known_has_generic_arguments(known: &KnownCallable) -> bool {
    summary_has_generic_arguments(&known.summary)
        || known.returned.as_deref().is_some_and(has_generic_arguments)
}

fn summary_has_generic_arguments(summary: &Summary) -> bool {
    summary.required.iter().any(|r| !r.arguments.is_empty())
        || summary.spawned.iter().any(|r| !r.arguments.is_empty())
        || summary.cleaned.iter().any(|r| !r.arguments.is_empty())
        || !summary.crossed_arms.is_empty()
        || !summary.parameter_uses.is_empty()
}

fn callable_has_generic_arguments(callable: &Callable) -> bool {
    match callable {
        Callable::Alternatives(choices) => choices.iter().any(callable_has_generic_arguments),
        Callable::Known(known) => known_has_generic_arguments(known),
        Callable::Parameter { projection, .. } => projection_has_generic_arguments(projection),
        Callable::Unknown => false,
    }
}

fn projection_has_generic_arguments(projection: &[Projection]) -> bool {
    let mut found = projection.iter().any(|part| match part {
        Projection::Handled(answers) => answers.keys().any(|r| !r.arguments.is_empty()),
        Projection::StaticEscape(b) => b.operations.iter().any(|r| !r.arguments.is_empty()),
        _ => false,
    });
    if !found {
        visit_projection_values(projection, &mut |value| {
            found |= has_generic_arguments(value);
        });
    }
    found
}

impl Shared<KnownCallable> {
    pub(super) fn take_summary(self) -> Summary {
        if self.is_unique() {
            self.into_inner().summary
        } else {
            self.summary.clone()
        }
    }

    pub(super) fn take_returned(self) -> Option<Shared<Value>> {
        if self.is_unique() {
            self.into_inner().returned
        } else {
            self.returned.clone()
        }
    }

    pub(super) fn take_parts(self) -> (Summary, Option<Shared<Value>>) {
        if self.is_unique() {
            let known = self.into_inner();
            (known.summary, known.returned)
        } else {
            (self.summary.clone(), self.returned.clone())
        }
    }
}

impl Value {
    pub(super) fn update_children_if(
        &mut self,
        needs: impl Fn(&Self) -> bool,
        mut update: impl FnMut(&mut Self),
    ) {
        self.fields.update_values_if(
            |child| needs(child),
            |child| child.update_if(|value| needs(value), &mut update),
        );
        for slot in [
            &mut self.element,
            &mut self.result_payload,
            &mut self.fiber_payload,
        ] {
            update_opt(slot, |value| needs(value), &mut update);
        }
    }

    pub(super) fn map_children_if(
        &mut self,
        needs: impl Fn(&Self) -> bool,
        mut update: impl FnMut(Self) -> Self,
    ) {
        self.fields.update_values_if(
            |child| needs(child),
            |child| child.map_owned_if(|value| needs(value), &mut update),
        );
        for slot in [
            &mut self.element,
            &mut self.result_payload,
            &mut self.fiber_payload,
        ] {
            map_opt(slot, |value| needs(value), &mut update);
        }
    }
}
