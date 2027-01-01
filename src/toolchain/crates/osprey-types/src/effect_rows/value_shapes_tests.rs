//! Projection cycle compression and leaf metadata tests.
use super::*;

#[test]
fn structural_cycle_checks_each_suffix_step_at_most_once() {
    let projection = (0..super::super::MAX_PROVENANCE_DEPTH)
        .map(|index| Projection::Field(index.to_string().into()))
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

#[test]
fn structural_cycle_preserves_earliest_start_then_shortest_cycle() {
    let field = |name: &str| Projection::Field(name.into());
    assert_eq!(structural_cycle(&[]), None);
    assert_eq!(structural_cycle(&[field("a"), field("b")]), None);
    assert_eq!(structural_cycle(&[field("a"), field("a")]), Some(1));
    let steps = [field("a"), field("b"), field("b")];
    assert_eq!(structural_cycle(&steps), Some(2));
    let repeated = steps.iter().chain(&steps).cloned().collect::<Vec<_>>();
    assert_eq!(structural_cycle(&repeated), Some(3));
}

#[test]
fn ending_structural_cycle_matches_full_scan_on_extended_paths() {
    let alphabet = [
        Projection::Field("a".into()),
        Projection::Field("b".into()),
        Projection::Element,
        Projection::SuccessValue,
    ];
    let mut stack = vec![Vec::new()];
    while let Some(prefix) = stack.pop() {
        for step in &alphabet {
            let mut extended = prefix.clone();
            extended.push(step.clone());
            assert_eq!(
                ending_structural_cycle(&extended),
                structural_cycle(&extended),
                "extended={extended:?}"
            );
            if structural_cycle(&extended).is_none() && extended.len() < 5 {
                stack.push(extended);
            }
        }
    }
}

#[test]
fn structural_cycle_keeps_call_shaped_suffix_barriers() {
    for barrier in [
        Projection::Returned(Shared::default()),
        Projection::Handled(SharedMap::new()),
        Projection::Deep,
    ] {
        let mut steps = vec![Projection::Element, Projection::Element, barrier];
        assert_eq!(structural_cycle(&steps), None);
        steps.extend([Projection::SuccessValue, Projection::SuccessValue]);
        assert_eq!(structural_cycle(&steps), Some(4));
    }
}

fn leaf_test_metadata(owner: super::super::field_rows::FieldInstance) -> Value {
    let required = Requirement::new("Audit", "write", Vec::new());
    Value {
        field_owner: Some(owner),
        empty_case: Some(super::super::EmptyCase::Collection),
        unknown_structure: true,
        performed: [required.clone()].into_iter().collect(),
        field_names: Some(["child".to_owned()].into_iter().collect()),
        channel_sites: [9].into_iter().collect(),
        deferred: Summary {
            required: [required].into_iter().collect(),
            unresolved_dynamic_call: true,
            ..Summary::default()
        },
        ..Value::parameter(1, 2)
    }
}

#[test]
fn deep_projection_leaf_retains_all_noncontainer_metadata() {
    let owner = super::super::field_rows::FieldInstance {
        name: "Box".to_owned(),
        arguments: vec!["int".to_owned()],
    };
    let expected = leaf_test_metadata(owner);
    let nested = || Some(Shared::new(Value::channel(7)));
    let input = Value {
        fields: [("child".to_owned(), Shared::new(Value::channel(6)))]
            .into_iter()
            .collect(),
        element: nested(),
        result_payload: nested(),
        fiber_payload: nested(),
        ..expected.clone()
    };
    assert_eq!(leaf_metadata(&input), expected);
}
