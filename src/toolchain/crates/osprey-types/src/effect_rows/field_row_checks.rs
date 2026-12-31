//! Field-row checking and parametric forwarding ([EFFECTS-FIELD-ROWS]).
//!
//! Direct constructions with concrete closures check their field row
//! immediately; constructions that store a symbolic function parameter attach a
//! sealed [`Scope::FieldRow`] to that parameter use so every call site verifies
//! the stored callback against the field's written row without letting an
//! enclosing handler discharge it.
use super::field_rows::{present_callable, present_expression, stores_no_function, FieldInstance};
use super::{
    project_field, requirement_name, Analyzer, Callable, CallableEnv, Expr, FieldAssignment,
    ParameterUse, Position, Projection, Scope, Summary, TypeError, Value,
};
use osprey_ast::EffectRef;
use std::collections::BTreeSet;

/// A deferred check that a symbolic parameter stored into `constructor.field`
/// stays within the field's closed row.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) struct FieldRowCheck {
    pub(super) site: usize,
    pub(super) constructor: FieldInstance,
    pub(super) field: String,
    pub(super) allowed: String,
    pub(super) position: Option<(u32, u32)>,
}

/// One proven violation of a field's written effect row.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) struct FieldRowFailure {
    pub(super) site: usize,
    pub(super) constructor: String,
    pub(super) field: String,
    pub(super) allowed: String,
    pub(super) reason: String,
    pub(super) position: Option<(u32, u32)>,
}

impl FieldRowFailure {
    pub(super) fn from_check(
        check: &FieldRowCheck,
        reason: String,
        position: Option<(u32, u32)>,
    ) -> Self {
        Self {
            site: check.site,
            constructor: check.constructor.name.clone(),
            field: check.field.clone(),
            allowed: check.allowed.clone(),
            reason,
            position: position.or(check.position),
        }
    }

    pub(super) fn unproven(check: &FieldRowCheck) -> Self {
        Self::from_check(
            check,
            "the stored function's effects cannot be proven".to_owned(),
            None,
        )
    }

    pub(super) fn to_type_error(&self) -> TypeError {
        TypeError::new(format!(
            "The field `{}` of `{}` allows only the effects {}, but {}. Store a function that stays within them, or add the effect to the field's type.",
            self.field, self.constructor, self.allowed, self.reason
        ))
        .with_pos(self.position.map(|(line, column)| Position { line, column }))
    }
}

/// Record a fail-closed violation if a dropped `ParameterUse` carried a
/// deferred field-row check.
pub(super) fn fail_dropped_check(use_: &ParameterUse, summary: &mut Summary) {
    if let Some(Scope::FieldRow(check)) = use_.scopes.last() {
        let _ = summary
            .field_row_violations
            .insert(FieldRowFailure::unproven(check));
    }
}

impl Analyzer<'_> {
    /// Check every written field row on a construction or record update,
    /// returning any violations or deferred parameter-row obligations.
    pub(super) fn check_field_rows(
        &self,
        site: usize,
        constructor: &FieldInstance,
        fields: &[FieldAssignment],
        scope: &[String],
        env: &CallableEnv,
    ) -> Summary {
        let mut out = Summary::default();
        for field in fields {
            if self
                .index
                .field_rows
                .of(&constructor.name, &field.name)
                .is_none()
            {
                continue;
            }
            let value = self.value(&field.value, scope, env);
            out.union(self.check_field_row(site, constructor, field, value.as_ref()));
        }
        out
    }

    /// Check one field assignment using its already-modeled value.
    pub(super) fn check_field_row(
        &self,
        site: usize,
        constructor: &FieldInstance,
        field: &FieldAssignment,
        value: Option<&Value>,
    ) -> Summary {
        let Some(row) = self.index.field_rows.of(&constructor.name, &field.name) else {
            return Summary::default();
        };
        if stores_no_function(&field.value) {
            return Summary::default();
        }
        let optional = self
            .index
            .field_rows
            .optional(&constructor.name, &field.name);
        if optional && value.is_some_and(is_proven_none) {
            return Summary::default();
        }
        let check = FieldRowCheck {
            site,
            constructor: constructor.clone(),
            field: field.name.clone(),
            allowed: spelled(row),
            position: stored_position(&field.value),
        };
        let Some(callee) = stored_callable(value, optional) else {
            return failure_summary(FieldRowFailure::unproven(&check));
        };
        let invoked = self.invoke_with_values(callee, &[]);
        self.apply_field_row(invoked, &check, check.position)
    }

    /// Apply a callback use's recorded layers, innermost first, including any
    /// sealing [`Scope::FieldRow`] check.
    pub(super) fn apply_scopes(
        &self,
        summary: Summary,
        scopes: &[Scope],
        position: Option<(u32, u32)>,
    ) -> Summary {
        scopes.iter().fold(summary, |current, scope| match scope {
            Scope::Handled(excluded) => current.excluding(excluded),
            Scope::Masked { effect, arguments } => current.masked(effect, arguments),
            Scope::Crossed(place, arm) => current.at(*place, arm.as_deref()),
            Scope::Arms(arms) => current.reaching(arms),
            Scope::FieldRow(check) => self.apply_field_row(current, check, position),
        })
    }

    /// Enforce `check`'s closed row against `summary`: concrete excess fails
    /// immediately; unresolved parameter uses remain sealed under `check`.
    pub(super) fn apply_field_row(
        &self,
        summary: Summary,
        check: &FieldRowCheck,
        position: Option<(u32, u32)>,
    ) -> Summary {
        let row = self
            .index
            .field_rows
            .of(&check.constructor.name, &check.field);
        let reason = match row.and_then(|r| self.index.row_summary(r, &check.constructor)) {
            Some(allowed) => concrete_outside_row(&summary, &allowed),
            None => Some("the field's generic effect instance cannot be proven".to_owned()),
        };
        let mut out = Summary {
            field_row_violations: summary.field_row_violations,
            crossed_arms: summary.crossed_arms,
            ..Summary::default()
        };
        if let Some(reason) = reason {
            let _ = out
                .field_row_violations
                .insert(FieldRowFailure::from_check(check, reason, position));
        }
        for mut use_ in summary.parameter_uses {
            use_.under(Scope::FieldRow(Box::new(check.clone())));
            let _ = out.parameter_uses.insert(use_);
        }
        out
    }
}

/// Collect every field-row violation stored inside `value`'s closures or
/// nested structures (catches uncalled returned closures such as `maker(bad)`).
pub(super) fn collect_value_violations(value: &Value, out: &mut BTreeSet<FieldRowFailure>) {
    out.extend(value.deferred.field_row_violations.iter().cloned());
    if let Some(callable) = &value.callable {
        collect_callable_violations(callable, out);
    }
    for nested in value.nested() {
        collect_value_violations(nested, out);
    }
}

fn collect_callable_violations(callable: &Callable, out: &mut BTreeSet<FieldRowFailure>) {
    match callable {
        Callable::Known(known) => {
            out.extend(known.summary.field_row_violations.iter().cloned());
            if let Some(returned) = &known.returned {
                collect_value_violations(returned, out);
            }
        }
        Callable::Alternatives(choices) => {
            for choice in choices {
                collect_callable_violations(choice, out);
            }
        }
        Callable::Parameter { .. } | Callable::Unknown => {}
    }
}

fn is_proven_none(value: &Value) -> bool {
    value.performed.is_empty()
        && value.callable.is_none()
        && value.proves_projection_absent(&Projection::Field("value".into()))
}

fn stored_callable(value: Option<&Value>, optional: bool) -> Option<Callable> {
    let value = value?.clone();
    if !optional {
        return present_callable(value);
    }
    if !value.performed.is_empty() {
        return Some(Callable::Unknown);
    }
    project_field(value, "value").and_then(Analyzer::callable_from_value)
}

fn stored_position(value: &Expr) -> Option<(u32, u32)> {
    match present_expression(value) {
        Expr::Lambda {
            position: Some(pos),
            ..
        } => Some((pos.line, pos.column)),
        _ => None,
    }
}

fn failure_summary(failure: FieldRowFailure) -> Summary {
    let mut summary = Summary::default();
    let _ = summary.field_row_violations.insert(failure);
    summary
}

/// Concrete effects in `summary` that exceed `row`, leaving symbolic
/// `parameter_uses` to propagate to call sites.
fn concrete_outside_row(summary: &Summary, row: &Summary) -> Option<String> {
    let undeclared: Vec<_> = summary
        .required
        .iter()
        .filter(|requirement| {
            !row.required.iter().any(|allowed| {
                allowed.effect == requirement.effect && allowed.arguments == requirement.arguments
            })
        })
        .map(requirement_name)
        .collect();
    if !undeclared.is_empty() {
        return Some(format!(
            "the stored function performs {}",
            undeclared.join(", ")
        ));
    }
    if row.required.is_empty() && !summary.runtime_builtins.is_empty() {
        let builtins: Vec<_> = summary.runtime_builtins.iter().cloned().collect();
        return Some(format!("the stored function uses {}", builtins.join(", ")));
    }
    summary
        .unresolved_dynamic_call
        .then(|| "the stored function calls a function whose effects cannot be proven".to_owned())
}

fn spelled(row: &[EffectRef]) -> String {
    let names: Vec<_> = row.iter().map(|effect| effect.name.as_str()).collect();
    format!("![{}]", names.join(", "))
}

#[cfg(test)]
#[test]
fn dropping_a_field_row_parameter_use_fails_closed() {
    let check = FieldRowCheck {
        site: 1,
        constructor: FieldInstance {
            name: "Control".to_owned(),
            arguments: Vec::new(),
        },
        field: "press".to_owned(),
        allowed: "![]".to_owned(),
        position: None,
    };
    let mut use_ = ParameterUse::direct(0);
    use_.under(Scope::FieldRow(Box::new(check)));
    let mut summary = Summary::default();
    fail_dropped_check(&use_, &mut summary);
    assert_eq!(summary.field_row_violations.len(), 1);
}
