//! Work-counting tests proving effect-row value trees share children on clone,
//! comparison, projection, substitution, widening, handler resolution and join.
use super::identity_tests::with_empty_analyzer;
use super::projections::PathProjection;
use super::provenance::{measured_clones, shift_value_levels, widen_value, CloneProbe};
use super::{Callable, KnownCallable, Projection, Requirement, Shared, SharedMap, Summary, Value};

const WIDTH: usize = 64;

fn leaf_record(seed: usize) -> Value {
    let left = Shared::new(Value::channel(seed * 2));
    let right = Shared::new(Value::channel(seed * 2 + 1));
    Value {
        fields: [("left".to_owned(), left), ("right".to_owned(), right)]
            .into_iter()
            .collect(),
        ..Value::default()
    }
}

fn wide_fields(width: usize, base: usize) -> SharedMap<String, Shared<Value>> {
    (0..width)
        .map(|i| (format!("f{i}"), Shared::new(leaf_record(base + i))))
        .collect()
}

fn record_of(width: usize, base: usize) -> Shared<Value> {
    Shared::new(Value {
        fields: wide_fields(width, base),
        ..Value::default()
    })
}

fn wide_closed_tree(width: usize) -> Value {
    let known = KnownCallable {
        parameters: vec!["x".to_owned()],
        summary: Summary::default(),
        returned: Some(record_of(16, 1000)),
    };
    Value {
        callable: Some(Callable::Known(Shared::new(known))),
        fields: wide_fields(width, 0),
        element: Some(record_of(16, 2000)),
        ..Value::default()
    }
}

fn with_field(mut base: Value, name: &str, value: Value) -> Value {
    drop(base.fields.insert(name.to_owned(), Shared::new(value)));
    base
}

fn record_with_slot(width: usize) -> Value {
    let mut fields = wide_fields(width, 0);
    drop(fields.insert("slot".to_owned(), Shared::new(Value::parameter(0, 0))));
    Value {
        fields,
        ..Value::default()
    }
}

#[test]
fn cloning_and_comparing_a_wide_value_tree_shares_children() {
    let tree = wide_closed_tree(WIDTH);
    let (copies, clones) = measured_clones(|| (0..32).map(|_| tree.clone()).collect::<Vec<_>>());
    assert_eq!(copies.len(), 32);
    assert!(clones <= 32, "32 clones copied {clones} values");
    let (equal, comparisons) = CloneProbe::measured_value_comparisons(|| {
        copies
            .iter()
            .all(|copy| copy == &tree && copy.cmp(&tree).is_eq())
    });
    assert!(equal);
    assert!(comparisons <= 64, "32 comparisons visited {comparisons}");
}

#[test]
fn resolve_lifted_path_shares_closed_argument_subtrees() {
    with_empty_analyzer(|analyzer| {
        let selected = wide_closed_tree(WIDTH);
        let arg = with_field(
            record_of(WIDTH, 500).into_inner(),
            "selected",
            selected.clone(),
        );
        let path = [Projection::Field("selected".into())];
        let (all_match, clones) = measured_clones(|| {
            (0..32).all(|_| match analyzer.resolve_lifted_path(&arg, &path, 2) {
                PathProjection::Found(found) => *found == selected,
                PathProjection::Absent | PathProjection::Missing => false,
            })
        });
        assert!(all_match);
        assert!(clones <= 32, "32 lifted projections copied {clones}");
    });
}

#[test]
fn substitute_and_shift_preserve_closed_shared_subtrees() {
    with_empty_analyzer(|analyzer| {
        let (held, arg) = (record_with_slot(WIDTH), wide_closed_tree(WIDTH));
        let (results, clones) = measured_clones(|| {
            (0..16)
                .map(|_| {
                    let mut out =
                        analyzer.substitute_value_at(held.clone(), 0, &[Some(arg.clone())]);
                    shift_value_levels(&mut out, 2, 0);
                    out
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(results.len(), 16);
        assert!(results.iter().all(|out| out.fields.len() == WIDTH + 1
            && out.fields.get("slot").map(Shared::as_ref) == Some(&arg)));
        assert!(clones <= 64, "16 substitutions copied {clones} values");
    });
}

fn merge_pair(left: &Value, right: &Value) -> Value {
    let mut joined = left.clone();
    joined.union(right.clone());
    joined
}

#[test]
fn updating_one_field_and_merging_branches_skips_identical_siblings() {
    let base = wide_closed_tree(WIDTH);
    let left_branch = with_field(base.clone(), "f0", Value::channel(101));
    let right_branch = with_field(base, "f0", Value::channel(202));
    let (merged, clones) = measured_clones(|| {
        (0..16)
            .map(|_| merge_pair(&left_branch, &right_branch))
            .collect::<Vec<_>>()
    });
    assert_eq!(merged.len(), 16);
    assert!(merged.iter().all(|j| j.fields.len() == WIDTH
        && j.fields
            .get("f0")
            .is_some_and(|v| v.channel_sites.contains(&101) && v.channel_sites.contains(&202))));
    assert!(clones <= 64, "16 branch merges copied {clones} values");
}

#[test]
fn resolve_handled_and_widen_share_unchanged_subtrees() {
    let tree = widen_value(wide_closed_tree(WIDTH), 0);
    let req = Requirement::new("Read", "get", Vec::new());
    let answers = [(req, Shared::new(Value::channel(9)))]
        .into_iter()
        .collect();
    let (results, clones) = measured_clones(|| {
        (0..16)
            .map(|_| {
                let handled = super::Analyzer::resolve_handled_value(tree.clone(), &answers);
                widen_value(handled, 0)
            })
            .collect::<Vec<_>>()
    });
    assert_eq!(results.len(), 16);
    assert!(results.iter().all(|value| value == &tree));
    assert!(clones <= 16, "16 handle+widen passes copied {clones}");
}

fn handled_answers() -> SharedMap<Requirement, Shared<Value>> {
    (0..WIDTH)
        .map(|i| {
            let req = Requirement::new("Ui", &format!("op{i}"), Vec::new());
            (req, Shared::new(leaf_record(i)))
        })
        .collect()
}

fn shared_handled_use() -> super::ParameterUse {
    let returned = super::CallArguments {
        positional: vec![Some(wide_closed_tree(16))],
        named: Vec::new(),
    };
    super::ParameterUse {
        level: 2,
        index: 0,
        projection: vec![
            Projection::Handled(handled_answers()),
            Projection::Returned(Shared::new(returned)),
        ],
        arguments: super::CallArguments::default(),
        scopes: Vec::new(),
    }
}

#[test]
fn substitute_summary_shares_closed_handled_and_returned_projections() {
    with_empty_analyzer(|analyzer| {
        let base = Summary {
            parameter_uses: [shared_handled_use()].into_iter().collect(),
            ..Summary::default()
        };
        let (results, clones) = measured_clones(|| {
            (0..16)
                .map(|_| analyzer.substitute_summary_at(base.clone(), 0, &[]))
                .collect::<Vec<_>>()
        });
        assert_eq!(results.len(), 16);
        assert!(results
            .iter()
            .all(|s| s.parameter_uses.first().is_some_and(|u| u.level == 1)));
        assert!(clones <= 16, "16 summary substitutions copied {clones}");
    });
}

#[test]
fn shared_map_take_borrows_when_shared_and_moves_when_unique() {
    let original: SharedMap<String, Shared<Value>> = wide_fields(WIDTH, 0);
    let held = original.clone();
    let (taken, clones) = measured_clones(|| original.take("f0"));
    assert!(taken
        .as_ref()
        .is_some_and(|v| held.get("f0").is_some_and(|h| v.ptr_eq(h))));
    assert_eq!(clones, 0);
}
