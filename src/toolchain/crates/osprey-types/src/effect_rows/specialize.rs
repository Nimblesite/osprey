//! Effect row specialize.
use super::shared_tree::{update_opt, Shared, SharedMap};
use super::tree_guards::{has_generic_arguments, known_has_generic_arguments};
use super::{
    fiber_arms::CrossedArm, map_parameter_use_values_if, map_projection_values_if, BTreeMap,
    Callable, HashMap, Projection, Requirement, Requirements, Scope, SharedSet, Summary, Value,
};

/// Substitute complete type-name tokens, so `t3` never rewrites `t30`.
pub(super) fn specialize_argument(argument: &str, bindings: &HashMap<String, String>) -> String {
    let mut result = String::new();
    let mut token = String::new();
    for character in argument.chars().chain(std::iter::once('\0')) {
        if character.is_alphanumeric() || character == '_' {
            token.push(character);
        } else {
            result.push_str(bindings.get(&token).unwrap_or(&token));
            token.clear();
            if character != '\0' {
                result.push(character);
            }
        }
    }
    result
}

pub(super) fn specialize_requirements(
    requirements: &mut Requirements,
    bindings: &HashMap<String, String>,
) {
    if bindings.is_empty()
        || requirements
            .iter()
            .all(|requirement| requirement.arguments.is_empty())
    {
        return;
    }
    *requirements = std::mem::take(requirements)
        .into_iter()
        .map(|mut requirement| {
            specialize_requirement(&mut requirement, bindings);
            requirement
        })
        .collect();
}

/// Specialize the type arguments of every requirement `answers` keys, keeping
/// the answer each one carries.
fn specialize_answers<A>(
    answers: &mut BTreeMap<Requirement, A>,
    bindings: &HashMap<String, String>,
) {
    if !bindings.is_empty() && answers.keys().any(|r| !r.arguments.is_empty()) {
        specialize_map_keys(answers, bindings);
    }
}

fn specialize_shared_answers(
    answers: &mut SharedMap<Requirement, Shared<Value>>,
    bindings: &HashMap<String, String>,
) {
    if !bindings.is_empty() && answers.keys().any(|r| !r.arguments.is_empty()) {
        specialize_map_keys(answers, bindings);
    }
}

fn specialize_map_keys<A, M>(answers: &mut M, bindings: &HashMap<String, String>)
where
    M: Default + IntoIterator<Item = (Requirement, A)> + FromIterator<(Requirement, A)>,
{
    *answers = std::mem::take(answers)
        .into_iter()
        .map(|(mut requirement, answer)| {
            specialize_requirement(&mut requirement, bindings);
            (requirement, answer)
        })
        .collect();
}

fn specialize_requirement(requirement: &mut Requirement, bindings: &HashMap<String, String>) {
    for argument in &mut requirement.arguments {
        *argument = specialize_argument(argument, bindings);
    }
}

fn specialize_arms(arms: &mut SharedSet<CrossedArm>, bindings: &HashMap<String, String>) {
    if arms.is_empty() {
        return;
    }
    *arms = std::mem::take(arms)
        .into_iter()
        .map(|mut arm| {
            specialize_requirement(&mut arm.site.operation, bindings);
            if let Some(need) = &mut arm.need {
                specialize_requirement(need, bindings);
            }
            arm
        })
        .collect();
}

fn specialize_scope(scope: &mut Scope, bindings: &HashMap<String, String>) {
    match scope {
        Scope::Handled(answers) => specialize_answers(answers, bindings),
        Scope::Masked { arguments, .. } => {
            for argument in arguments {
                *argument = specialize_argument(argument, bindings);
            }
        }
        Scope::Crossed(_, None) => {}
        Scope::Crossed(_, Some(site)) => specialize_requirement(&mut site.operation, bindings),
        Scope::Arms(arms) => {
            for arm in arms {
                specialize_requirement(&mut arm.site.operation, bindings);
            }
        }
        Scope::FieldRow(check) => {
            for argument in &mut check.constructor.arguments {
                *argument = specialize_argument(argument, bindings);
            }
        }
    }
}

fn specialize_requests(summary: &mut Summary, bindings: &HashMap<String, String>) {
    for requests in summary.requests() {
        specialize_requirements(requests, bindings);
    }
    specialize_arms(&mut summary.crossed_arms, bindings);
}

pub(super) fn specialize_summary(summary: &mut Summary, bindings: &HashMap<String, String>) {
    if bindings.is_empty() {
        return;
    }
    specialize_requests(summary, bindings);
    if summary.parameter_uses.is_empty() {
        return;
    }
    summary.parameter_uses = std::mem::take(&mut summary.parameter_uses)
        .into_iter()
        .map(|mut use_| {
            for scope in &mut use_.scopes {
                specialize_scope(scope, bindings);
            }
            map_parameter_use_values_if(&mut use_, has_generic_arguments, |value| {
                specialize_value(value, bindings);
            });
            use_
        })
        .collect();
}

pub(super) fn specialize_value(value: &mut Value, bindings: &HashMap<String, String>) {
    if bindings.is_empty() {
        return;
    }
    if let Some(owner) = &mut value.field_owner {
        for argument in &mut owner.arguments {
            *argument = specialize_argument(argument, bindings);
        }
    }
    specialize_summary(&mut value.deferred, bindings);
    specialize_requirements(&mut value.performed, bindings);
    if let Some(callable) = &mut value.callable {
        specialize_callable(callable, bindings);
    }
    value.update_children_if(has_generic_arguments, |nested| {
        specialize_value(nested, bindings);
    });
}

fn specialize_callable(callable: &mut Callable, bindings: &HashMap<String, String>) {
    match callable {
        Callable::Alternatives(choices) => {
            super::provenance::map_alternatives(choices, |b| specialize_value(b, bindings));
        }
        Callable::Parameter { projection, .. } => specialize_projection(projection, bindings),
        Callable::Known(known) => known.update_if(known_has_generic_arguments, |k| {
            specialize_summary(&mut k.summary, bindings);
            update_opt(&mut k.returned, has_generic_arguments, |r| {
                specialize_value(r, bindings);
            });
        }),
        Callable::Unknown => {}
    }
}

fn specialize_projection(projection: &mut [Projection], bindings: &HashMap<String, String>) {
    for part in projection.iter_mut() {
        match part {
            Projection::Handled(answers) => specialize_shared_answers(answers, bindings),
            Projection::StaticEscape(b) => specialize_requirements(&mut b.operations, bindings),
            _ => {}
        }
    }
    map_projection_values_if(projection, has_generic_arguments, |value| {
        specialize_value(value, bindings);
    });
}
