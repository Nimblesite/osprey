//! Effect row value shapes.
use super::{
    merge_optional_value, shift_summary_levels, shift_value_levels, BTreeMap, BTreeSet, Callable,
    KnownCallable, Projection, Requirement, Summary, Value,
};
pub(super) fn project_field(mut value: Value, field: &str) -> Option<Value> {
    project_field_value(
        value.fields.remove(field),
        value.unknown_structure,
        value.callable,
        field,
    )
}
pub(super) fn project_field_value(
    mut projected: Option<Value>,
    unknown: bool,
    callable: Option<Callable>,
    field: &str,
) -> Option<Value> {
    project_unknown_structure(unknown, &mut projected);
    project_callable(
        callable,
        Projection::Field(field.to_owned()),
        &mut projected,
    );
    projected
}
pub(super) fn project_borrowed_field_value(value: &Value, field: &str) -> Option<Value> {
    let mut projected = value.fields.get(field).cloned();
    project_unknown_structure(value.unknown_structure, &mut projected);
    if let Some(callable) = &value.callable {
        project_borrowed_callable_field(callable, field, &mut projected);
    }
    projected
}

fn project_borrowed_callable_field(
    callable: &Callable,
    field: &str,
    projected: &mut Option<Value>,
) {
    match callable {
        Callable::Alternatives(choices) => {
            for choice in choices {
                project_borrowed_callable_field(choice, field, projected);
            }
        }
        Callable::Parameter { .. } => {
            project_callable(
                Some(callable.clone()),
                Projection::Field(field.to_owned()),
                projected,
            );
        }
        Callable::Known(_) | Callable::Unknown => {}
    }
}

pub(super) fn project_element(mut value: Value) -> Option<Value> {
    let payload = value.element.take().map(|value| *value);
    project_from(payload, value, Projection::Element)
}
pub(super) fn project_success_value(mut value: Value) -> Option<Value> {
    let mut payload = value.result_payload.take().map(|value| *value);
    if let Some(field) = value.fields.remove("value") {
        merge_optional_value(&mut payload, field);
    }
    project_from(payload, value, Projection::SuccessValue)
}
pub(super) fn project_fiber_value(mut value: Value) -> Option<Value> {
    let payload = value.fiber_payload.take().map(|value| *value);
    project_from(payload, value, Projection::FiberValue)
}
/// Projects `payload` out of `value`, adding what `value`'s own erased box or
/// callable contributes.
fn project_from(mut payload: Option<Value>, value: Value, projection: Projection) -> Option<Value> {
    project_unknown_structure(value.unknown_structure, &mut payload);
    project_callable(value.callable, projection, &mut payload);
    payload
}
fn project_unknown_structure(unknown: bool, projected: &mut Option<Value>) {
    if unknown {
        merge_optional_value(projected, Value::unknown_value());
    }
}
/// Resolve [`Projection::Deep`]: the finite summary of a recursive aggregate.
/// Every callable stored anywhere below this value — fields, elements, result
/// and fiber payloads — merges into one flat value, so each stored closure's
/// effect provenance is counted no matter how deep the aggregate nests, while
/// the projection path itself stays finite. Implements [EFFECTS-PROVENANCE].
pub(super) fn project_deep(value: &Value) -> Value {
    let mut merged = Value::default();
    collect_deep(value, &mut merged);
    merged
}
fn collect_deep(value: &Value, merged: &mut Value) {
    let mut leaf = leaf_metadata(value);
    deepen_symbolic(&mut leaf);
    merged.union(leaf);
    for nested in value.nested() {
        collect_deep(nested, merged);
    }
}
fn deepen_symbolic(value: &mut Value) {
    match &mut value.callable {
        Some(Callable::Parameter { projection, .. }) => {
            *projection = extend_projection(std::mem::take(projection), Projection::Deep);
        }
        Some(Callable::Alternatives(choices)) => {
            super::provenance::map_alternatives(choices, deepen_symbolic);
        }
        _ => {}
    }
}
fn leaf_metadata(value: &Value) -> Value {
    Value {
        #[cfg(test)]
        clone_probe: super::provenance::CloneProbe,
        callable: value.callable.clone(),
        field_owner: value.field_owner.clone(),
        empty_case: value.empty_case,
        unknown_structure: value.unknown_structure,
        // A leaf stands for every value below it, and none of those is proved.
        never_callable: false,
        performed: value.performed.clone(),
        field_names: value.field_names.clone(),
        fields: BTreeMap::new(),
        element: None,
        result_payload: None,
        fiber_payload: None,
        channel_sites: value.channel_sites.clone(),
        c_registrar: value.c_registrar.clone(),
        deferred: value.deferred.clone(),
    }
}
/// Cut the one feedback a single fixed-point pass cannot complete on its own:
/// `fold`'s accumulator carries its callback's return, so a contribution that
/// still holds symbolic parameter USES would be consumed and re-grown every
/// pass and the recompute would oscillate between the unrolled levels forever.
/// Replace every merge-shaped callable — no named parameters, yet uses — with
/// `Unknown`: fail-closed and idempotent, so the recursion through values
/// reaches the finite fixed point [EFFECTS-PROVENANCE] requires. A real
/// closure always names its parameters, so only joined alternatives flatten.
pub(super) fn stabilize_merged_callables(value: &mut Value) {
    match &mut value.callable {
        Some(Callable::Alternatives(choices)) => {
            super::provenance::map_alternatives(choices, stabilize_merged_callables);
        }
        Some(Callable::Known(known))
            if known.parameters.is_empty() && !known.summary.parameter_uses.is_empty() =>
        {
            value.callable = Some(Callable::Unknown);
        }
        _ => {}
    }
    for child in value.container_children_mut() {
        stabilize_merged_callables(child);
    }
}

pub(super) fn project_callable(
    callable: Option<Callable>,
    next: Projection,
    projected: &mut Option<Value>,
) {
    let callable = match callable {
        Some(Callable::Alternatives(choices)) => {
            for choice in choices {
                project_callable(Some(choice), next.clone(), projected);
            }
            return;
        }
        Some(Callable::Parameter {
            level,
            index,
            mut projection,
        }) => {
            projection = extend_projection(projection, next);
            Callable::Parameter {
                level,
                index,
                projection,
            }
        }
        // A value's own unknown callable-ness is not stored at its fields or
        // elements: those keep exactly the provenance they merge, and a call
        // site whose projection finds no callable fails closed on the static
        // function type. Widening stays closed through the slots themselves —
        // a terminal value holds `unknown_callable` in every one. An
        // invocation-shaped step must still propagate the unknown callable.
        // Implements [EFFECTS-PROVENANCE].
        Some(Callable::Unknown) if next.is_structural() => return,
        Some(Callable::Unknown) => Callable::Unknown,
        // A plain `T` coerces to `Success` wherever `T?` is expected, so a
        // function stored in a nullable slot is still itself when the slot's
        // `Success` payload is read back: the payload is that function, with
        // its effects. Implements [EFFECTS-PROVENANCE].
        Some(known @ Callable::Known(_)) if matches!(next, Projection::SuccessValue) => known,
        Some(Callable::Known(_)) | None => return,
    };
    merge_optional_value(projected, Value::from_callable(callable));
}

/// Extend a projection path by one step while keeping it finite: a structural
/// step after a `Deep` summary is subsumed by it, and a path that repeats one
/// structural cycle is cut back to the first cycle plus `Deep`, so a recursion
/// through an aggregate cannot grow the path one cycle per fixed-point
/// iteration. Implements [EFFECTS-PROVENANCE].
fn extend_projection(mut projection: Vec<Projection>, next: Projection) -> Vec<Projection> {
    if subsumed_by_deep(&projection, &next) {
        return projection;
    }
    projection.push(next);
    compress_projection(projection)
}

fn subsumed_by_deep(projection: &[Projection], next: &Projection) -> bool {
    projection.last() == Some(&Projection::Deep)
        && (next.is_structural() || matches!(next, Projection::Deep))
}

/// The end of the first structural cycle that occurs twice in a row, so that
/// every later step is structural too. `None` means no cycle: the path is
/// already finite and stays verbatim.
fn structural_cycle(projection: &[Projection]) -> Option<usize> {
    structural_cycle_with(projection, Projection::is_structural)
}

fn structural_cycle_with(
    projection: &[Projection],
    is_structural: impl Fn(&Projection) -> bool,
) -> Option<usize> {
    let suffix = projection
        .iter()
        .rposition(|step| !is_structural(step))
        .map_or(0, |last| last + 1);
    (suffix..projection.len())
        .flat_map(|start| (1..=(projection.len() - start) / 2).map(move |len| (start, len)))
        .find(|&(start, len)| {
            projection.get(start..start + len) == projection.get(start + len..start + 2 * len)
        })
        .map(|(start, len)| start + len)
}

/// Cut a repeated structural cycle back to its first occurrence plus one
/// [`Projection::Deep`] step: every callable the repeated part and the
/// structural tail could reach is stored below that first occurrence, which is
/// exactly what `Deep` collects. A call-shaped step in that range keeps the
/// path verbatim — summarising across an invocation is not sound.
fn compress_projection(projection: Vec<Projection>) -> Vec<Projection> {
    match structural_cycle(&projection) {
        Some(cut) => projection
            .into_iter()
            .take(cut)
            .chain([Projection::Deep])
            .collect(),
        None => projection,
    }
}

pub(super) fn method_thunk(mut summary: Summary, mut returned: Option<Value>) -> Value {
    shift_summary_levels(&mut summary, 1);
    if let Some(returned) = &mut returned {
        shift_value_levels(returned, 1, 0);
    }
    Value::from_callable(Callable::Known(Box::new(KnownCallable {
        parameters: Vec::new(),
        summary,
        returned: returned.map(Box::new),
    })))
}

/// Built-in signatures can prove a primitive result has no fields without
/// inventing callable provenance for an otherwise opaque result.
pub(super) fn builtin_return_shape(name: &str) -> Option<Value> {
    // Effect summaries revisit calls during fixed-point inference and warning
    // comparisons. Their immutable builtin signatures need one shared table.
    let crate::ty::Type::Fun { ret, .. } = &builtin_environment().get(name)?.ty else {
        return None;
    };
    value_shape(ret)
}

pub(super) fn builtin_environment() -> &'static crate::env::TypeEnv {
    static BUILTINS: std::sync::LazyLock<crate::env::TypeEnv> =
        std::sync::LazyLock::new(crate::builtins::base_env);
    &BUILTINS
}

pub(super) fn arithmetic_builtin_operations(
    name: &str,
    ty: Option<&crate::ty::Type>,
) -> &'static [&'static str] {
    match name {
        "abs" if !crate::arithmetic::signed_overflow_possible(ty) => &[],
        "abs" => &["overflow"],
        "intDiv" if !crate::arithmetic::signed_overflow_possible(ty) => &["divideByZero"],
        "intDiv" => &["overflow", "divideByZero"],
        _ if crate::arithmetic::conversion_overflow_possible(name, ty) => &["overflow"],
        _ => &[],
    }
}

pub(super) fn builtin_callable_value(name: &str, ty: Option<&crate::ty::Type>) -> Option<Value> {
    let env = builtin_environment();
    if !env.is_runtime_builtin(name)
        && !crate::arithmetic::is_float_open(name)
        && !matches!(
            name,
            "abs"
                | "min"
                | "max"
                | "intDiv"
                | "toFloat"
                | "toFloat32"
                | "toFloat16"
                | "toInt"
                | "toInt8"
                | "toInt16"
                | "toInt32"
                | "toUint8"
                | "toUint16"
                | "toUint32"
                | "floatBits"
                | "floatFromBits"
                | "float32Bits"
                | "float32FromBits"
                | "float16Bits"
                | "float16FromBits"
                | "bitAnd"
                | "bitOr"
                | "bitXor"
                | "bitNot"
                | "shiftLeft"
                | "shiftRight"
                | "shiftRightLogical"
                | "toString"
                | "checkedAdd"
                | "checkedSub"
                | "checkedMul"
                | "wrapAdd"
                | "wrapSub"
                | "wrapMul"
                | "satAdd"
                | "satSub"
                | "satMul"
                | "gpuLoad"
                | "gpuLoadTensor"
                | "gpuMapFile"
        )
    {
        return None;
    }
    let crate::ty::Type::Fun { params, ret } = &env.get(name)?.ty else {
        return None;
    };
    let slots: BTreeSet<usize> = (0..params.len())
        .filter(|&index| crate::builtins::is_c_callback_slot(name, index))
        .collect();
    let parameter_uses = slots
        .iter()
        .map(|&i| super::ParameterUse::direct(i))
        .collect();
    let mut value = Value::from_callable(Callable::Known(Box::new(KnownCallable {
        parameters: (0..params.len()).map(|i| format!("arg{i}")).collect(),
        summary: Summary {
            runtime_builtins: env
                .is_runtime_builtin(name)
                .then(|| name.to_owned())
                .into_iter()
                .collect(),
            required: arithmetic_builtin_operations(name, ty)
                .iter()
                .map(|op| Requirement::new(osprey_ast::ARITH_EFFECT, op, Vec::new()))
                .collect(),
            parameter_uses,
            ..Summary::default()
        },
        returned: value_shape(ret).map(Box::new),
    })));
    value.c_registrar.slots = slots;
    Some(value)
}

pub(super) fn value_shape(ty: &crate::ty::Type) -> Option<Value> {
    use crate::ty::{names, Type};
    match ty {
        Type::Con { name, args } if name == names::RESULT => Some(Value {
            field_names: Some(["value".to_owned(), "message".to_owned()].into()),
            result_payload: args.first().and_then(value_shape).map(Box::new),
            ..Value::default()
        }),
        Type::Con { name, .. }
            if crate::numeric::Numeric::of_name(name).is_some()
                || matches!(
                    name.as_str(),
                    names::STRING
                        | names::BOOL
                        | names::UNIT
                        | names::LIST
                        | names::MAP
                        | names::ITERATOR
                        | names::FIBER
                        | names::CHANNEL
                        | names::PTR
                        | names::GPU_BUFFER
                ) =>
        {
            Some(Value {
                field_names: Some(BTreeSet::new()),
                ..Value::default()
            })
        }
        _ => None,
    }
}

#[cfg(test)]
#[test]
fn structural_cycle_checks_each_suffix_step_at_most_once() {
    let projection = (0..super::MAX_PROVENANCE_DEPTH)
        .map(|index| Projection::Field(index.to_string()))
        .collect::<Vec<_>>();
    let checks = std::cell::Cell::new(0);
    let cycle = structural_cycle_with(&projection, |step| {
        checks.set(checks.get() + 1);
        step.is_structural()
    });
    assert_eq!(cycle, None);
    let observed = checks.get();
    let length = projection.len();
    assert!(
        observed <= length,
        "{observed} suffix checks for {length} steps"
    );
}

#[cfg(test)]
#[test]
fn structural_cycle_preserves_earliest_start_then_shortest_cycle() {
    let field = |name: &str| Projection::Field(name.to_owned());
    assert_eq!(structural_cycle(&[]), None);
    assert_eq!(structural_cycle(&[field("a"), field("b")]), None);
    assert_eq!(structural_cycle(&[field("a"), field("a")]), Some(1));
    let steps = [field("a"), field("b"), field("b")];
    assert_eq!(structural_cycle(&steps), Some(2));
    let repeated = steps.iter().chain(&steps).cloned().collect::<Vec<_>>();
    assert_eq!(structural_cycle(&repeated), Some(3));
}

#[cfg(test)]
#[test]
fn structural_cycle_keeps_call_shaped_suffix_barriers() {
    for barrier in [
        Projection::Returned(Box::default()),
        Projection::Handled(BTreeMap::new()),
        Projection::Deep,
    ] {
        let mut steps = vec![Projection::Element, Projection::Element, barrier];
        assert_eq!(structural_cycle(&steps), None);
        steps.extend([Projection::SuccessValue, Projection::SuccessValue]);
        assert_eq!(structural_cycle(&steps), Some(4));
    }
}

#[cfg(test)]
fn leaf_test_metadata(owner: super::field_rows::FieldInstance) -> Value {
    let required = Requirement::new("Audit", "write", Vec::new());
    Value {
        field_owner: Some(owner),
        empty_case: Some(super::EmptyCase::Collection),
        unknown_structure: true,
        performed: [required.clone()].into_iter().collect(),
        field_names: Some(BTreeSet::from(["child".to_owned()])),
        channel_sites: BTreeSet::from([9]),
        deferred: Summary {
            required: [required].into_iter().collect(),
            unresolved_dynamic_call: true,
            ..Summary::default()
        },
        ..Value::parameter(1, 2)
    }
}

#[cfg(test)]
#[test]
fn deep_projection_leaf_retains_all_noncontainer_metadata() {
    let owner = super::field_rows::FieldInstance {
        name: "Box".to_owned(),
        arguments: vec!["int".to_owned()],
    };
    let expected = leaf_test_metadata(owner);
    let nested = || Some(Box::new(Value::channel(7)));
    let input = Value {
        fields: BTreeMap::from([("child".to_owned(), Value::channel(6))]),
        element: nested(),
        result_payload: nested(),
        fiber_payload: nested(),
        ..expected.clone()
    };
    assert_eq!(leaf_metadata(&input), expected);
}
