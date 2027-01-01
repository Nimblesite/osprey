//! Work-counting performance invariants for inference ([ANALYZER-PERF-INFER]).

use super::super::{Checker, Type, TypeEnv};
use crate::ctx::FREE_VAR_VISITS;
use crate::fields::{obligation_name, Use, FIELD_VISITS, RESOLVABLE_CHECKS};

fn field_read(name: &str, receiver: &Type, value: &Type) -> (String, Type) {
    (
        obligation_name(Use::Read, "", name, None),
        Type::fun(vec![receiver.clone()], value.clone()),
    )
}

fn value_record(kind: Type) -> Type {
    Type::Record {
        name: String::new(),
        fields: [("value".into(), kind)].into(),
    }
}

fn seeded_checker(count: usize, resolve: bool) -> (Checker, Vec<(String, Type)>) {
    let mut checker = Checker::new();
    let ops = ["+", "-", "*", "arith +", "numeric +"];
    let seeded: Vec<_> = ops
        .into_iter()
        .cycle()
        .take(count)
        .map(|op| {
            let operand = checker.ctx.fresh();
            let ty = Type::fun(vec![operand.clone(), operand.clone()], operand);
            (op.to_owned(), ty)
        })
        .collect();
    checker.builtin_uses.extend(seeded.clone());
    if resolve {
        checker.resolve_field_uses();
    }
    (checker, seeded)
}

fn seed_pending_fields(checker: &mut Checker, count: usize) -> Vec<(Type, Type)> {
    let fields: Vec<_> = (0..count)
        .map(|_| (checker.ctx.fresh(), checker.ctx.fresh()))
        .collect();
    for (receiver, value) in &fields {
        checker
            .builtin_uses
            .push(field_read("value", receiver, value));
    }
    fields
}

fn unify_unrelated(checker: &mut Checker, count: usize) {
    for _ in 0..count {
        let unrelated = checker.ctx.fresh();
        checker.push_unify(&unrelated, &Type::int());
        checker.resolve_field_uses();
    }
}

fn resolve_and_expect(checker: &mut Checker, receiver: &Type, value: &Type, kind: &Type) {
    checker.push_unify(receiver, &value_record(kind.clone()));
    checker.resolve_field_uses();
    assert_eq!(checker.ctx.apply(value), *kind);
}

fn check_selective_wake(checker: &mut Checker, fields: &[(Type, Type)]) {
    let Some((first_rec, first_val)) = fields.first() else {
        return;
    };
    let alias = checker.ctx.fresh();
    checker.push_unify(first_rec, &alias);
    checker.resolve_field_uses();
    resolve_and_expect(checker, &alias, first_val, &Type::int());
    let kinds = [Type::string(), Type::bool(), Type::float()];
    for ((rec, val), kind) in fields.iter().skip(1).zip(&kinds) {
        resolve_and_expect(checker, rec, val, kind);
    }
}

/// Binding an unrelated variable must not wake pending field relations waiting
/// on other receivers, and binding one receiver wakes only its own chain.
#[test]
fn field_resolution_wakes_only_receivers_whose_variable_was_bound() {
    let (mut checker, _) = seeded_checker(128, false);
    let fields = seed_pending_fields(&mut checker, 128);
    FIELD_VISITS.with(|visits| visits.set(0));
    checker.resolve_field_uses();
    assert_eq!(FIELD_VISITS.with(std::cell::Cell::get), 128);
    unify_unrelated(&mut checker, 64);
    assert_eq!(FIELD_VISITS.with(std::cell::Cell::get), 128);
    check_selective_wake(&mut checker, &fields);
    assert!(FIELD_VISITS.with(std::cell::Cell::get) <= 134);
    assert_eq!(checker.errors, []);
}

/// Solving concrete field accesses appended at the tail must not re-scan every
/// preceding operator obligation in `builtin_uses`.
#[test]
fn tail_field_resolution_does_not_rescan_preceding_obligations() {
    let (mut checker, seeded) = seeded_checker(256, true);
    RESOLVABLE_CHECKS.with(|checks| checks.set(0));
    let kinds = [Type::int(), Type::string(), Type::bool(), Type::float()];
    for kind in kinds.into_iter().cycle().take(64) {
        let value = checker.ctx.fresh();
        let read = field_read("value", &value_record(kind.clone()), &value);
        checker.builtin_uses.push(read);
        checker.resolve_field_uses();
        assert_eq!(checker.ctx.apply(&value), kind);
    }
    assert!(RESOLVABLE_CHECKS.with(std::cell::Cell::get) <= 128);
    assert_eq!((checker.builtin_uses, checker.errors), (seeded, vec![]));
}

fn check_independent_generalization(checker: &mut Checker, env: &TypeEnv, with_field: bool) {
    let param = checker.ctx.fresh();
    if !with_field {
        let scheme =
            checker.generalize_with_obligations(env, &Type::fun(vec![param.clone()], param));
        assert_eq!((scheme.vars.len(), scheme.obligations.len()), (1, 0));
        return;
    }
    let result = checker.ctx.fresh();
    checker
        .builtin_uses
        .push(field_read("value", &param, &result));
    let scheme = checker.generalize_with_obligations(env, &Type::fun(vec![param], result));
    assert_eq!((scheme.vars.len(), scheme.obligations.len()), (2, 1));
}

/// Generalizing an independent function must not walk unrelated pending
/// obligations left in `builtin_uses` by earlier declarations.
#[test]
fn generalize_with_obligations_skips_unrelated_pending_obligations() {
    let (mut checker, seeded) = seeded_checker(256, false);
    let env = TypeEnv::new();
    drop(checker.generalize_with_obligations(&env, &Type::int()));
    FREE_VAR_VISITS.with(|visits| visits.set(0));
    for index in 0..64 {
        check_independent_generalization(&mut checker, &env, index % 2 == 1);
    }
    assert!(FREE_VAR_VISITS.with(std::cell::Cell::get) <= 2048);
    assert_eq!(checker.builtin_uses.len(), seeded.len());
}

/// Checking whether an argument awaits a field relation must skip operator
/// obligations when no field relation is pending, and still catch a real one.
#[test]
fn late_slot_awaited_ignores_unrelated_operator_obligations() {
    let (mut checker, seeded) = seeded_checker(256, true);
    RESOLVABLE_CHECKS.with(|checks| checks.set(0));
    FREE_VAR_VISITS.with(|visits| visits.set(0));
    let slot = Type::list(Type::any());
    for _ in 0..64 {
        let fresh = checker.ctx.fresh();
        assert!(!checker.assigned_late(&slot, &fresh));
    }
    assert_eq!(RESOLVABLE_CHECKS.with(std::cell::Cell::get), 0);
    assert!(FREE_VAR_VISITS.with(std::cell::Cell::get) <= 64);
    assert_real_late_slot(&mut checker, &slot, &seeded);
}

fn assert_real_late_slot(checker: &mut Checker, slot: &Type, seeded: &[(String, Type)]) {
    let (receiver, awaited) = (checker.ctx.fresh(), checker.ctx.fresh());
    checker
        .builtin_uses
        .push(field_read("value", &receiver, &awaited));
    assert!(checker.assigned_late(slot, &awaited));
    checker.push_unify(&receiver, &value_record(Type::list(Type::int())));
    checker.resolve_field_uses();
    assert_eq!(checker.builtin_uses.as_slice(), seeded);
    assert_eq!(checker.errors, []);
}
