use super::*;

/// `Result<int, e>` — the exact-payload cases below keep needing it.
fn int_result(e: &str) -> Type {
    Type::result(Type::int(), Type::prim(e))
}

/// `(int) -> ret`.
fn int_to(ret: Type) -> Type {
    Type::fun(vec![Type::int()], ret)
}

#[test]
fn unifies_var_with_concrete() {
    let mut c = InferCtx::new();
    let v = c.fresh();
    unify(&mut c, &v, &Type::int()).unwrap();
    assert_eq!(c.apply(&v), Type::int());
}

#[test]
fn rejects_distinct_primitives() {
    let mut c = InferCtx::new();
    assert!(unify(&mut c, &Type::int(), &Type::string()).is_err());
}

#[test]
fn any_unifies_with_anything() {
    let mut c = InferCtx::new();
    unify(&mut c, &Type::any(), &Type::int()).unwrap();
    unify(&mut c, &Type::list(Type::string()), &Type::any()).unwrap();
}

#[test]
fn bare_collection_unifies_with_parameterized() {
    let mut c = InferCtx::new();
    unify(
        &mut c,
        &Type::prim("Fiber"),
        &Type::con("Fiber", vec![Type::int()]),
    )
    .unwrap();
}

#[test]
fn result_is_not_assignable_to_its_payload() {
    let mut c = InferCtx::new();
    let r = int_result("string");
    assert!(unify_assignable(&mut c, &Type::int(), &r).is_err());
    assert!(unify(&mut c, &Type::int(), &r).is_err());
}

/// Records unify by name and fields, never by fields alone: a declared record
/// is laid out in declared field order and an anonymous one by sorted name, so
/// accepting one for the other read the wrong slot (#503) [TYPE-RECORD-ANON].
#[test]
fn records_unify_by_name_and_fields_never_by_fields_alone() {
    let record = |name: &str, order: [&str; 2]| Type::Record {
        name: name.into(),
        fields: order
            .iter()
            .map(|field| ((*field).to_string(), Type::int()))
            .collect(),
    };
    let mut c = InferCtx::new();
    for name in ["A", ""] {
        assert!(
            unify(&mut c, &record(name, ["x", "y"]), &record(name, ["y", "x"])).is_ok(),
            "{name:?}"
        );
    }
    assert!(unify(&mut c, &record("A", ["x", "y"]), &record("B", ["x", "y"])).is_err());
    for (left, right) in [
        (record("A", ["x", "y"]), record("", ["y", "x"])),
        (record("", ["x", "y"]), record("A", ["x", "y"])),
    ] {
        let refused = unify(&mut c, &left, &right)
            .expect_err("a declared record is not an anonymous one")
            .message;
        assert!(
            refused.contains("`A`")
                && refused.contains("write `A { ... }`")
                && refused.contains("[TYPE-RECORD-ANON]"),
            "{refused}"
        );
    }
}

#[test]
fn occurs_check_blocks_infinite_type() {
    let mut c = InferCtx::new();
    let v = c.fresh();
    assert!(unify(&mut c, &v, &Type::list(v.clone())).is_err());
}

#[test]
fn function_types_unify_on_arity_params_and_return() {
    let mut c = InferCtx::new();
    let v = c.fresh();
    // (int) -> v  ~  (int) -> string  binds v := string.
    unify(
        &mut c,
        &Type::fun(vec![Type::int()], v.clone()),
        &Type::fun(vec![Type::int()], Type::string()),
    )
    .unwrap();
    assert_eq!(c.apply(&v), Type::string());
    // Arity mismatch is an error.
    let e = unify(
        &mut c,
        &Type::fun(vec![Type::int()], Type::int()),
        &Type::fun(vec![Type::int(), Type::int()], Type::int()),
    )
    .unwrap_err();
    assert!(
        e.message
            .contains("different numbers of parameters: 1 and 2"),
        "{e:?}"
    );
}

#[test]
fn assignable_wraps_bare_value_into_result_return() {
    let mut c = InferCtx::new();
    // A bare `bool` satisfies a `Result<bool, E>` slot (implicit Success).
    let want = Type::result(Type::bool(), Type::prim("E"));
    unify_assignable(&mut c, &want, &Type::bool()).unwrap();
}

#[test]
fn assignable_function_return_cannot_erase_result() {
    let mut c = InferCtx::new();
    let slot = int_to(Type::int());
    let lambda = int_to(int_result("string"));
    assert!(unify_assignable(&mut c, &slot, &lambda).is_err());
}

#[test]
fn record_mismatches_are_rejected() {
    use std::collections::BTreeMap;
    let mut c = InferCtx::new();
    let rec = |pairs: &[(&str, Type)]| Type::Record {
        name: "R".into(),
        fields: pairs
            .iter()
            .map(|(k, t)| ((*k).to_string(), t.clone()))
            .collect::<BTreeMap<_, _>>(),
    };
    // Same arity, different field name.
    assert!(unify(
        &mut c,
        &rec(&[("x", Type::int())]),
        &rec(&[("y", Type::int())])
    )
    .is_err());
    // Different number of fields.
    assert!(unify(
        &mut c,
        &rec(&[("x", Type::int())]),
        &rec(&[("x", Type::int()), ("y", Type::int())]),
    )
    .is_err());
}

#[test]
fn nominal_constructor_unifies_with_same_named_record() {
    use std::collections::BTreeMap;
    let mut c = InferCtx::new();
    let point_con = Type::con("Point", vec![]);
    let point_rec = Type::Record {
        name: "Point".into(),
        fields: BTreeMap::new(),
    };
    unify(&mut c, &point_con, &point_rec).unwrap();
    unify(&mut c, &point_rec, &point_con).unwrap();
    // Distinct constructor names still clash.
    assert!(unify(
        &mut c,
        &Type::con("List", vec![Type::int()]),
        &Type::con("Map", vec![Type::int(), Type::int()])
    )
    .is_err());
}

#[test]
fn binding_a_var_to_itself_is_a_noop() {
    let mut c = InferCtx::new();
    let v = c.fresh();
    // `t ~ t` short-circuits even after `v` aliases another fresh var.
    let w = c.fresh();
    unify(&mut c, &v, &w).unwrap();
    unify(&mut c, &v, &w).unwrap();
    assert_eq!(c.apply(&v), c.apply(&w));
}

#[test]
fn assignable_functions_reject_result_erasure_but_allow_success_wrapping() {
    let mut c = InferCtx::new();
    let slot = int_to(Type::int());
    let value = int_to(int_result("string"));
    assert!(unify_assignable(&mut c, &slot, &value).is_err());
    // The safe direction remains: a bare return is implicitly Success.
    let result_slot = int_to(int_result("E"));
    let bare = int_to(Type::int());
    unify_assignable(&mut c, &result_slot, &bare).unwrap();
}

#[test]
fn plain_unify_of_functions_keeps_result_returns_distinct() {
    let mut c = InferCtx::new();
    let res = |ok: Type| Type::result(ok, Type::prim("string"));
    assert!(unify(
        &mut c,
        &Type::fun(vec![Type::int()], Type::int()),
        &Type::fun(vec![Type::int()], res(Type::int())),
    )
    .is_err());
    assert!(unify(
        &mut c,
        &Type::fun(vec![Type::int()], res(Type::int())),
        &Type::fun(vec![Type::int()], Type::int()),
    )
    .is_err());
}

#[test]
fn unify_seq_rejects_length_mismatch() {
    let mut c = InferCtx::new();
    // Same constructor name, different arity is a sequence-length mismatch.
    assert!(unify(
        &mut c,
        &Type::con("Pair", vec![Type::int(), Type::int()]),
        &Type::con("Pair", vec![Type::int()]),
    )
    .is_err());
}

#[test]
fn incompatible_shapes_hit_the_final_mismatch_arm() {
    let mut c = InferCtx::new();
    // A function vs a constructor matches no structural arm: the catch-all
    // `_ => Err(mismatch)` fires.
    assert!(unify(
        &mut c,
        &Type::fun(vec![Type::int()], Type::int()),
        &Type::con("List", vec![Type::int()]),
    )
    .is_err());
}

#[test]
fn assignable_rejects_a_result_value_in_a_concrete_slot() {
    let mut c = InferCtx::new();
    let r = int_result("E");
    assert!(unify_assignable(&mut c, &Type::int(), &r).is_err());
}

#[test]
fn variance_argument_matching_is_exact_at_the_leaves() {
    // Implements [TYPE-VARIANCE-ASSIGN]: the coercive Result unwrap NEVER
    // applies under a container — it is a representation-changing
    // coercion codegen emits only at direct value sites — so a
    // Result-payload instantiation is rejected under EVERY variance.
    let mut c = InferCtx::new();
    c.set_variance("Feed", vec![Variance::Covariant]);
    c.set_variance("Gate", vec![Variance::Contravariant]);
    let feed = |t: Type| Type::con("Feed", vec![t]);
    let gate = |t: Type| Type::con("Gate", vec![t]);
    let res = Type::result(Type::int(), Type::prim("string"));
    assert!(unify_assignable(&mut c, &feed(Type::int()), &feed(res.clone())).is_err());
    assert!(unify_assignable(&mut c, &gate(res.clone()), &gate(Type::int())).is_err());
    // Function returns likewise remain exact beneath containers.
    let fnres = Type::fun(vec![Type::int()], res.clone());
    let fnint = Type::fun(vec![Type::int()], Type::int());
    assert!(unify_assignable(&mut c, &feed(fnint.clone()), &feed(fnres.clone())).is_err());
    // Directional recursion continues through nested variance-declared
    // constructors and still bottoms out exactly.
    assert!(unify_assignable(&mut c, &feed(feed(fnint)), &feed(feed(fnres))).is_err());
    assert!(unify_assignable(&mut c, &feed(feed(Type::int())), &feed(feed(res))).is_err());
}

#[test]
fn unions_unify_by_name_and_variants() {
    let mut c = InferCtx::new();
    let u = |name: &str, vs: Vec<Type>| Type::Union {
        name: name.into(),
        variants: vs,
    };
    unify(
        &mut c,
        &u("E", vec![Type::int()]),
        &u("E", vec![Type::int()]),
    )
    .unwrap();
    // Different name.
    assert!(unify(
        &mut c,
        &u("E", vec![Type::int()]),
        &u("F", vec![Type::int()])
    )
    .is_err());
    // Different variant count.
    assert!(unify(
        &mut c,
        &u("E", vec![Type::int()]),
        &u("E", vec![Type::int(), Type::bool()])
    )
    .is_err());
}

#[test]
fn assignment_never_recovers_erased_sum_payloads() {
    let sum = |payload| Type::Union {
        name: "HeldSum".into(),
        variants: vec![Type::Record {
            name: "Held".into(),
            fields: std::collections::BTreeMap::from([("value".into(), payload)]),
        }],
    };
    let mut context = InferCtx::new();
    assert!(unify_assignable(&mut context, &sum(Type::int()), &sum(Type::any())).is_err());
}

/// `any` stands for one value of any type. A list of them is a list of boxes,
/// which no other list is, whichever side it stands on (#935) [TYPE-ANY].
#[test]
fn an_any_inside_a_type_meets_only_an_any() {
    let option = |of: Type| Type::con("Option", vec![of]);
    let holds: [fn(Type) -> Type; 2] = [Type::list, option];
    for hold in holds {
        let (boxed, plain) = (hold(Type::any()), hold(Type::int()));
        let mut c = InferCtx::new();
        c.set_variance("Option", vec![Variance::Covariant]);
        c.set_variance("List", vec![Variance::Covariant]);
        let refused = unify(&mut c, &boxed, &plain).unwrap_err().message;
        assert!(refused.contains("`any` and `int`"), "{refused}");
        let refused = unify(&mut c, &plain, &boxed).unwrap_err().message;
        assert!(refused.contains("`int` and `any`"), "{refused}");
        let nested = [&boxed, &plain].map(|of| Type::fun(vec![Type::int()], hold(of.clone())));
        assert!(unify(&mut c, &nested[0], &nested[1]).is_err());
        unify(&mut c, &boxed, &hold(Type::any())).unwrap();
        let open = c.fresh();
        unify(&mut c, &boxed, &hold(open.clone())).unwrap();
        assert_eq!(c.apply(&open), Type::any());
        unify_assignable(&mut c, &boxed, &plain).unwrap();
        assert!(unify_assignable(&mut c, &plain, &boxed).is_err());
    }
}

/// A field that takes an `any` may be called with an `int`; one that takes an
/// `int` may not be called with an `any`, and no answer is converted.
#[test]
fn a_called_field_boxes_its_arguments_and_nothing_else() {
    let takes = |param: Type, ret: Type| Type::fun(vec![param], ret);
    let (any, int, bool) = (Type::any, Type::int, Type::bool);
    let called = |wanted: Type, held: Type| {
        let mut c = InferCtx::new();
        c.set_variance("List", vec![Variance::Covariant]);
        unify_called(&mut c, &wanted, &held).is_ok()
    };
    assert!(called(takes(int(), bool()), takes(any(), bool())));
    assert!(called(
        takes(Type::list(int()), bool()),
        takes(Type::list(any()), bool())
    ));
    assert!(called(takes(int(), bool()), takes(int(), bool())));
    assert!(!called(takes(any(), bool()), takes(int(), bool())));
    assert!(!called(takes(int(), int()), takes(int(), any())));
    assert!(!called(takes(int(), bool()), takes(Type::string(), bool())));
    assert!(!called(int(), takes(any(), bool())));
    let two = Type::fun(vec![int(), int()], bool());
    assert!(!called(two, takes(any(), bool())));
    let mut c = InferCtx::new();
    let answer = c.fresh();
    let wanted = takes(int(), answer.clone());
    unify_called(&mut c, &wanted, &takes(any(), bool())).unwrap();
    assert_eq!(c.apply(&answer), bool());
}

/// A constructor keeps a function as it is: once another field settles `T` as
/// `int`, `(T) -> bool` is no function of `any`, and an argument is converted.
#[test]
fn a_constructor_keeps_only_a_function_of_its_own_parameter() {
    let takes = |param: Type| Type::fun(vec![param], Type::bool());
    let gives = |ret: Type| Type::fun(vec![Type::int()], ret);
    let settled = |to: Type| {
        let mut c = InferCtx::new();
        let slot = c.fresh();
        unify(&mut c, &slot, &to).unwrap();
        (c, slot)
    };
    let (mut c, slot) = settled(Type::int());
    unify_assignable(&mut c, &takes(slot.clone()), &takes(Type::any())).unwrap();
    assert!(unify_stored(&mut c, &takes(slot.clone()), &takes(Type::any())).is_err());
    let lists = [slot.clone(), Type::any()].map(|of| Type::list(takes(of)));
    assert!(unify_stored(&mut c, &lists[0], &lists[1]).is_err());
    unify_stored(&mut c, &takes(slot), &takes(Type::int())).unwrap();
    unify_stored(&mut c, &takes(Type::int()), &takes(Type::any())).unwrap();
    let (mut c, slot) = settled(Type::any());
    unify_stored(&mut c, &gives(slot.clone()), &gives(Type::int())).unwrap();
    let lists = [slot, Type::int()].map(|of| gives(Type::list(of)));
    assert!(unify_stored(&mut c, &lists[0], &lists[1]).is_err());
    let mut c = InferCtx::new();
    let open = c.fresh();
    unify_stored(&mut c, &takes(open.clone()), &takes(Type::any())).unwrap();
    assert_eq!(c.apply(&open), Type::any());
}

/// `f(xs: List<T>, x: T)`: once `xs` settles `T`, code generation cannot box
/// what is inside `x`. It does box an `x` whose `T` is `any` itself.
#[test]
fn a_type_another_argument_settled_boxes_only_a_whole_value() {
    let boxes = Type::list(Type::any());
    let settle = |to: &Type| {
        let mut c = InferCtx::new();
        let slot = c.fresh();
        unify(&mut c, &slot, to).unwrap();
        (c, slot)
    };
    let (mut c, slot) = settle(&boxes);
    assert!(unify_assignable(&mut c, &slot, &Type::list(Type::int())).is_err());
    unify_assignable(&mut c, &slot, &boxes).unwrap();
    let (mut c, slot) = settle(&Type::any());
    unify_assignable(&mut c, &slot, &Type::int()).unwrap();
    unify_assignable(&mut c, &slot, &boxes).unwrap();
    assert!(unify_assignable(&mut c, &Type::list(slot.clone()), &Type::list(Type::int())).is_err());
    let gives = |ret: Type| Type::fun(vec![Type::int()], ret);
    assert!(unify_assignable(
        &mut c,
        &gives(Type::list(slot)),
        &gives(Type::list(Type::int()))
    )
    .is_err());
}
