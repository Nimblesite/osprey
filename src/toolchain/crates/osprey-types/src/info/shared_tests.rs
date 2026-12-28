//! What one specialization of a shared table rewrites, and what it leaves shared.

use super::{Bindings, Named};
use crate::ty::Type;
use std::collections::HashMap;
use std::sync::Arc;

type Signature = (Vec<Type>, Type);

fn table() -> Named<Signature> {
    Named::from(HashMap::from([
        ("id".to_owned(), (vec![Type::Var(1)], Type::Var(1))),
        (
            "pair".to_owned(),
            (vec![Type::Var(1)], Type::list(Type::Var(2))),
        ),
        ("size".to_owned(), (vec![Type::string()], Type::int())),
    ]))
}

fn shown(table: &Named<Signature>, name: &str) -> String {
    table.get(name).map_or_default(|(params, ret)| {
        let params: Vec<String> = params.iter().map(ToString::to_string).collect();
        format!("({}) -> {ret}", params.join(", "))
    })
}

#[test]
fn a_specialization_rewrites_only_the_values_that_mention_a_bound_variable() {
    let original = table();
    let mut called = original.clone();
    called.specialize(&Bindings::from([(2, Type::int())]));
    assert_eq!(
        shown(&called, "pair"),
        format!("({}) -> List<int>", Type::Var(1))
    );
    assert_eq!(shown(&called, "id"), shown(&original, "id"));
    assert_eq!(
        called.instantiated.len(),
        1,
        "the other entries stay shared"
    );
    assert!(Arc::ptr_eq(&called.shared, &original.shared));
    assert!(
        Arc::ptr_eq(&called.open, &original.open),
        "one index serves every copy"
    );
    assert_eq!(
        shown(&original, "pair"),
        format!("({}) -> {}", Type::Var(1), Type::list(Type::Var(2)))
    );
}

/// The index lists what the shared values mention; a variable that only an
/// earlier specialization brought in must still be found.
#[test]
fn a_variable_an_earlier_call_introduced_is_instantiated_by_the_next() {
    let mut called = table();
    called.specialize(&Bindings::from([(1, Type::list(Type::Var(9)))]));
    called.specialize(&Bindings::from([(9, Type::float())]));
    assert_eq!(shown(&called, "id"), "(List<float>) -> List<float>");
    assert!(shown(&called, "pair").starts_with("(List<float>) -> List<"));
    assert_eq!(shown(&called, "size"), "(string) -> int");
}

/// A value that mentions two bound variables is reached through both, and is
/// instantiated once: a second pass would wrap `Var(1)` in two lists.
#[test]
fn a_value_reached_through_two_variables_is_instantiated_once() {
    let mut called = table();
    called.specialize(&Bindings::from([
        (1, Type::list(Type::Var(1))),
        (2, Type::Var(1)),
    ]));
    let open = Type::list(Type::Var(1)).to_string();
    assert_eq!(shown(&called, "pair"), format!("({open}) -> {open}"));
}

#[test]
fn naming_one_value_leaves_the_rest_open() {
    let mut called = table();
    called.specialize_one("id", &Bindings::from([(1, Type::int())]));
    assert_eq!(shown(&called, "id"), "(int) -> int");
    assert_eq!(shown(&called, "pair"), shown(&table(), "pair"));
    called.specialize_one("absent", &Bindings::from([(1, Type::int())]));
    assert!(!called.contains_key("absent"));
}

/// Editing after a specialization keeps what it wrote and indexes the new value.
#[test]
fn an_edited_table_is_indexed_again() {
    let mut table = table();
    table.specialize(&Bindings::from([(2, Type::int())]));
    drop(
        table
            .entries_mut()
            .insert("late".to_owned(), (Vec::new(), Type::Var(7))),
    );
    table.specialize(&Bindings::from([(7, Type::bool())]));
    assert_eq!(shown(&table, "late"), "() -> bool");
    assert_eq!(
        shown(&table, "pair"),
        format!("({}) -> List<int>", Type::Var(1))
    );
    assert_eq!(table.iter().count(), 4);
}
