//! Effect row joins and provenance budgets.
use super::{
    BTreeMap, CallArguments, ParameterUse, Projection, Requirement, Summary, MAX_PROVENANCE_DEPTH,
    MAX_PROVENANCE_NODES,
};
#[test]
fn summary_widen_moves_owned_children_without_cloning() {
    let mut actual = widening_fixture();
    let expected = actual.clone();
    let ((), clones) = super::provenance::measured_clones(|| actual.widen());
    assert_eq!(actual, expected);
    assert_eq!(
        clones, 0,
        "owned summary children must move through widening"
    );
}

fn widening_arguments() -> CallArguments {
    CallArguments {
        positional: vec![Some(widening_child()), None],
        named: vec![
            ("given".to_owned(), Some(widening_child())),
            ("missing".to_owned(), None),
        ],
    }
}

fn widening_projections() -> Vec<Projection> {
    vec![
        widening_method(),
        Projection::Returned(Box::new(widening_arguments())),
        Projection::Handled(
            [(
                Requirement::new("Read", "get", Vec::new()),
                widening_child(),
            )]
            .into_iter()
            .collect(),
        ),
    ]
}

fn widening_fixture() -> Summary {
    Summary {
        parameter_uses: [ParameterUse {
            level: 1,
            index: 2,
            projection: widening_projections(),
            arguments: widening_arguments(),
            scopes: Vec::new(),
        }]
        .into_iter()
        .collect(),
        unresolved_dynamic_call: false,
        ..super::model_values::test_summary_metadata()
    }
}

#[test]
fn summary_widen_depth_limit_still_refuses_nested_invocations() {
    let mut actual = widening_fixture();
    let mut expected = actual.clone();
    expected.parameter_uses.clear();
    expected.unresolved_dynamic_call = true;
    actual.widen_at(MAX_PROVENANCE_DEPTH);
    assert_eq!(actual, expected);
}

fn widening_child() -> super::Value {
    let mut value = super::model_values::unknown_child_record();
    if let Some(child) = value.fields.get_mut("child") {
        child.deferred.unresolved_dynamic_call = true;
    }
    value
}

fn widening_method() -> Projection {
    let arguments = widening_arguments();
    Projection::Method(Box::new(super::MethodProjection {
        field: "callback".to_owned(),
        arguments: arguments.positional,
        named: arguments.named,
        fallback: widening_child(),
    }))
}

#[test]
fn inferred_row_mismatched_snapshot_keeps_its_own_changed_flag() {
    let mut row = super::model_values::test_summary_metadata();
    let expected = row.clone();
    assert!(!row.merge_inferred_row(
        Summary::default(),
        Some(&Summary::default()),
        super::solver::Merge::RetainUses,
    ));
    assert_eq!(row, expected);
}

/// A record of `width` fields, each a record of `width` unknown fields.
fn wide_record(width: usize, depth: usize) -> super::Value {
    let child = |_| match depth {
        0 => super::Value::unknown_value(),
        _ => wide_record(width, depth - 1),
    };
    super::Value {
        fields: (0..width).map(|at| (format!("f{at}"), child(at))).collect(),
        ..super::Value::default()
    }
}

/// Every value node under `value`'s fields, `value` included.
fn field_nodes(value: &super::Value) -> usize {
    1 + value.fields.values().map(field_nodes).sum::<usize>()
}

/// [EFFECTS-PROVENANCE] Many calls of one parameter, each passed a wide record, share one
/// budget: the workbench's driven tests once held 30,000 values in one summary and 5 GB in all.
#[test]
fn summary_widen_shares_one_budget_across_every_use() {
    let (uses, width) = (64, 32);
    let mut actual = Summary {
        parameter_uses: (0..uses)
            .map(|index| ParameterUse {
                level: 0,
                index,
                projection: Vec::new(),
                arguments: CallArguments {
                    positional: vec![Some(wide_record(width, 1))],
                    named: Vec::new(),
                },
                scopes: Vec::new(),
            })
            .collect(),
        ..Summary::default()
    };
    actual.widen();
    let kept: Vec<usize> = actual
        .parameter_uses
        .iter()
        .flat_map(|use_| use_.arguments.positional.iter().flatten().map(field_nodes))
        .collect();
    // Every use survives with its record's shape; only its nested children widen to unknown.
    assert_eq!(kept.len(), uses);
    assert!(kept.iter().all(|nodes| *nodes == width + 1), "{kept:?}");
    assert!(kept.iter().sum::<usize>() <= MAX_PROVENANCE_NODES + uses * (width + 1));
    assert!(!actual.unresolved_dynamic_call);
}

#[test]
fn fold_stabilization_moves_its_owned_container_children() {
    use super::{stabilize_merged_callables, Callable, KnownCallable, Value};
    let wrap = |value: Value| Value {
        fields: BTreeMap::from([("field".to_owned(), value.clone())]),
        element: Some(Box::new(value.clone())),
        result_payload: Some(Box::new(value.clone())),
        fiber_payload: Some(Box::new(value)),
        ..Value::channel(3)
    };
    let merged = Callable::Known(Box::new(KnownCallable {
        parameters: Vec::new(),
        summary: super::model_values::snapshot_row(),
        returned: None,
    }));
    let mut leaf = Value::from_callable(merged);
    let mut input = wrap(wrap(leaf.clone()));
    leaf.callable = Some(Callable::Unknown);
    let expected = wrap(wrap(leaf));
    let ((), clones) =
        super::provenance::measured_clones(|| stabilize_merged_callables(&mut input));
    assert_eq!(input, expected);
    assert_eq!(clones, 0, "fold stabilization copied owned values");
}

#[test]
fn joining_a_larger_row_keeps_the_callers_first_uses_at_the_limit() {
    let mut caller = Summary::default();
    let mut incoming = Summary::default();
    assert!(caller
        .parameter_uses
        .insert(ParameterUse::direct(MAX_PROVENANCE_NODES)));
    incoming
        .parameter_uses
        .extend((0..MAX_PROVENANCE_NODES).map(ParameterUse::direct));
    caller.union(incoming);
    assert!(caller.unresolved_dynamic_call);
    assert_eq!(caller.parameter_uses.len(), MAX_PROVENANCE_NODES);
    assert!(caller
        .parameter_uses
        .contains(&ParameterUse::direct(MAX_PROVENANCE_NODES)));
    assert!(!caller
        .parameter_uses
        .contains(&ParameterUse::direct(MAX_PROVENANCE_NODES - 1)));
}
