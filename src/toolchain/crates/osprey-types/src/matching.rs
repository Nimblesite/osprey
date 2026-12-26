//! What the type variables of a declared type stand for in one use of it.

use crate::ty::{Type, VarId};

/// Tell `found` what each type variable of `declared` stands for where `actual`
/// is an instance of it, in the order `declared` mentions them. A part where the
/// two differ in shape says nothing.
pub fn match_type(declared: &Type, actual: &Type, found: &mut impl FnMut(VarId, &Type)) {
    let mut all = |declared: &[Type], actual: &[Type]| {
        for (declared, actual) in declared.iter().zip(actual) {
            match_type(declared, actual, found);
        }
    };
    match (declared, actual) {
        (Type::Var(id), _) => found(*id, actual),
        (
            Type::Con { name, args },
            Type::Con {
                name: same,
                args: of,
            },
        ) if name == same => {
            all(args, of);
        }
        (
            Type::Fun { params, ret },
            Type::Fun {
                params: takes,
                ret: gives,
            },
        ) => {
            all(params, takes);
            match_type(ret, gives, found);
        }
        (Type::Record { fields, .. }, Type::Record { fields: of, .. }) => {
            for (field, declared) in fields {
                if let Some(actual) = of.get(field) {
                    match_type(declared, actual, found);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::match_type;
    use crate::ty::{names, Type, VarId};
    use std::collections::BTreeMap;

    fn plain(name: &str) -> Type {
        Type::con(name, Vec::new())
    }

    fn row(it: Type) -> Type {
        Type::Record {
            name: "Row".to_owned(),
            fields: BTreeMap::from([("it".to_owned(), it)]),
        }
    }

    fn found(declared: &Type, actual: &Type) -> Vec<(VarId, Type)> {
        let mut found = Vec::new();
        match_type(declared, actual, &mut |id, ty| found.push((id, ty.clone())));
        found
    }

    #[test]
    fn every_variable_is_told_what_stands_in_its_place() {
        let (int, text) = (plain(names::INT), plain(names::STRING));
        let shapes: [fn(Type, Type) -> Type; 4] = [
            |a, b| Type::con(names::MAP, vec![a, b]),
            |a, b| Type::fun(vec![a], b),
            |a, b| row(Type::con(names::RESULT, vec![a, b])),
            |a, b| Type::con(names::LIST, vec![Type::fun(vec![row(a)], row(b))]),
        ];
        for shape in shapes {
            let declared = shape(Type::Var(4), Type::Var(7));
            let used = shape(int.clone(), text.clone());
            assert_eq!(
                found(&declared, &used),
                [(4, int.clone()), (7, text.clone())]
            );
            assert_eq!(found(&used, &used), []);
            assert_eq!(found(&declared, &plain("Other")), []);
        }
        assert_eq!(found(&Type::Var(1), &row(int.clone())), [(1, row(int))]);
    }

    #[test]
    fn parts_that_differ_in_shape_say_nothing() {
        let of = |name: &str, arg: Type| Type::con(name, vec![arg]);
        let declared = Type::fun(vec![of("Box", Type::Var(0))], Type::Var(1));
        let other = Type::fun(vec![of("Bag", plain(names::INT))], plain(names::BOOL));
        assert_eq!(found(&declared, &other), [(1, plain(names::BOOL))]);
        let empty = Type::Record {
            name: "Row".to_owned(),
            fields: BTreeMap::new(),
        };
        assert_eq!(found(&row(Type::Var(2)), &empty), []);
    }
}
