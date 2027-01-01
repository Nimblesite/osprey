//! Values whose type can never hold a function carry no callable provenance.
use super::{data_shape, data_types};
use crate::check::CtorInfo;
use crate::effect_rows::{SharedSet, Value};
use crate::ty::Type;
use std::collections::{BTreeMap, HashMap};

fn ctor(owner: &str, record: bool, params: &[&str], fields: &[(&str, &str)]) -> CtorInfo {
    CtorInfo {
        owner: owner.to_owned(),
        owner_is_record: record,
        type_params: params.iter().map(|param| (*param).to_owned()).collect(),
        fields: fields
            .iter()
            .map(|(name, ty)| ((*name).to_owned(), (*ty).to_owned()))
            .collect(),
    }
}

fn names(fields: &[&str]) -> SharedSet<String> {
    fields.iter().map(|field| (*field).to_owned()).collect()
}

fn named(name: &str) -> Type {
    Type::Con {
        name: name.to_owned(),
        args: Vec::new(),
    }
}

fn kernel_like() -> HashMap<String, CtorInfo> {
    HashMap::from([
        (
            "Pair".into(),
            ctor("Pair", true, &[], &[("a", "int"), ("b", "string")]),
        ),
        (
            "Env".into(),
            ctor(
                "Env",
                true,
                &[],
                &[("left", "Pair"), ("decls", "List<Pair>")],
            ),
        ),
        (
            "Lam".into(),
            ctor("Term", false, &[], &[("body", "Term"), ("name", "string")]),
        ),
        ("Var".into(), ctor("Term", false, &[], &[("index", "int")])),
        (
            "Holder".into(),
            ctor("Holder", true, &[], &[("run", "fn() -> int")]),
        ),
        (
            "Wrap".into(),
            ctor("Wrap", true, &[], &[("inner", "Holder")]),
        ),
        ("Box".into(), ctor("Box", true, &["T"], &[("value", "T")])),
        (
            "Feed".into(),
            ctor("Feed", true, &[], &[("port", "Channel<int>")]),
        ),
        (
            "Loose".into(),
            ctor("Loose", true, &[], &[("anything", "any")]),
        ),
    ])
}

#[test]
fn data_types_are_the_named_types_no_value_of_which_can_be_called() {
    let data = data_types(&kernel_like());
    let expected = BTreeMap::from([
        ("Env".to_owned(), names(&["decls", "left"])),
        ("Pair".to_owned(), names(&["a", "b"])),
        ("Term".to_owned(), SharedSet::new()),
    ]);
    assert_eq!(
        data.fields.into_iter().collect::<BTreeMap<_, _>>(),
        expected
    );
}

#[test]
fn a_data_typed_value_keeps_only_its_field_names() {
    let data = data_types(&kernel_like());
    let shape = |ty: &Type| data_shape(ty, &data);
    let fields = |fields: &[&str]| {
        Some(Value {
            field_names: Some(names(fields)),
            ..Value::default()
        })
    };
    assert_eq!(shape(&named("Env")), fields(&["decls", "left"]));
    assert_eq!(shape(&named("Term")), fields(&[]));
    let list = Type::Con {
        name: "List".into(),
        args: vec![named("Pair")],
    };
    assert_eq!(shape(&list), fields(&[]));
    let record = Type::Record {
        name: "Point".into(),
        fields: BTreeMap::from([("x".into(), Type::int()), ("y".into(), Type::int())]),
    };
    assert_eq!(shape(&record), fields(&["x", "y"]));
}

#[test]
fn a_type_that_can_hold_a_function_keeps_its_provenance() {
    let data = data_types(&kernel_like());
    for name in ["Holder", "Wrap", "Box", "Feed", "Loose", "Undeclared"] {
        assert_eq!(data_shape(&named(name), &data), None, "{name}");
    }
    let callback = Type::Fun {
        params: Vec::new(),
        ret: Box::new(Type::int()),
    };
    let callbacks = Type::Con {
        name: "List".into(),
        args: vec![callback.clone()],
    };
    let holder = Type::Record {
        name: "Holder".into(),
        fields: BTreeMap::from([("run".into(), callback.clone())]),
    };
    for ty in [callback, callbacks, holder, Type::Var(0)] {
        assert_eq!(data_shape(&ty, &data), None, "{ty}");
    }
}

#[test]
fn generic_data_types_are_function_free_only_when_every_argument_is() {
    let mut ctors = kernel_like();
    drop(ctors.insert(
        "Some".into(),
        ctor("Option", false, &["T"], &[("value", "T")]),
    ));
    drop(ctors.insert("None".into(), ctor("Option", false, &["T"], &[])));
    drop(ctors.insert(
        "Style".into(),
        ctor(
            "Style",
            true,
            &[],
            &[("label", "Option<string>"), ("pair", "Option<Pair>")],
        ),
    ));
    drop(ctors.insert(
        "ActionStyle".into(),
        ctor("ActionStyle", true, &[], &[("run", "Option<fn() -> int>")]),
    ));
    drop(ctors.insert(
        "ClosureBox".into(),
        ctor(
            "ClosureBox",
            true,
            &["T"],
            &[("item", "T"), ("run", "fn() -> int")],
        ),
    ));
    let data = data_types(&ctors);
    let shape = |ty: &Type| data_shape(ty, &data);
    let fields = |fields: &[&str]| {
        Some(Value {
            field_names: Some(names(fields)),
            ..Value::default()
        })
    };
    let con = |name: &str, args: Vec<Type>| Type::Con {
        name: name.into(),
        args,
    };
    assert_eq!(shape(&named("Style")), fields(&["label", "pair"]));
    assert_eq!(shape(&con("Box", vec![Type::int()])), fields(&["value"]));
    assert_eq!(shape(&con("Box", vec![named("Pair")])), fields(&["value"]));
    assert_eq!(shape(&con("Option", vec![Type::int()])), fields(&[]));
    let callback = Type::Fun {
        params: Vec::new(),
        ret: Box::new(Type::int()),
    };
    for opaque in [
        named("ActionStyle"),
        named("Box"),
        con("Box", vec![callback.clone()]),
        con("Box", vec![named("Holder")]),
        con("Box", vec![Type::Var(0)]),
        con("Option", vec![callback]),
        con("Option", vec![Type::Var(0)]),
        con("ClosureBox", vec![Type::int()]),
    ] {
        assert_eq!(shape(&opaque), None, "{opaque}");
    }
}

#[test]
fn declared_shadow_of_option_cannot_regain_builtin_data_identity() {
    let ctors = HashMap::from([(
        "Option".into(),
        ctor("Option", true, &["T"], &[("run", "fn() -> int")]),
    )]);
    let data = data_types(&ctors);
    let shadowed = Type::Con {
        name: "Option".into(),
        args: vec![Type::int()],
    };
    assert_eq!(data_shape(&shadowed, &data), None);
}

#[test]
fn optional_callback_field_retains_effect_provenance() {
    let source = "effect Alarm { ring: fn() -> int }\n\
        type Option<T> = Some { value: T } | None\n\
        type Action = { onTap: Option<fn() -> int> }\n\
        fn invoke(action: Action) = match action.onTap {\n\
            Some { value } => value()\n\
            None => 0\n\
        }\n";
    crate::effect_rows_tests::assert_accepted(&format!(
        "{source}let ok = invoke(Action {{ onTap: Some {{ value: fn() => 1 }} }})\n"
    ));
    crate::effect_rows_tests::assert_rejected_with(
        &format!(
            "{source}let bad = invoke(Action {{ onTap: Some {{ value: fn() => perform Alarm.ring() }} }})\n"
        ),
        &["Alarm.ring"],
    );
}

#[test]
fn parameter_collection_transforms_keep_route_handler_provenance() {
    for transform in [
        "filterList(items, fn(item) => true)",
        "mapList(items, fn(item) => item)",
    ] {
        let source = format!(
            "effect Alarm {{ ring: fn() -> int }}\n\
            type Route = {{ handle: fn(int) -> int }}\n\
            fn dispatch(items) = match listGet({transform}, 0) {{\n\
                Success {{ value }} => value.handle(7)\nError {{ message: error }} => 0\n}}\n"
        );
        crate::effect_rows_tests::assert_accepted(&format!(
            "{source}let answer = dispatch([Route {{ handle: fn(x) => x }}])\n"
        ));
        crate::effect_rows_tests::assert_rejected_with(
            &format!(
                "{source}let answer = dispatch([Route {{ handle: fn(x) => perform Alarm.ring() }}])\n"
            ),
            &["Alarm.ring"],
        );
    }
}
