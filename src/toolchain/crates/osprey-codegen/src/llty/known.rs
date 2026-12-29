//! What is known of the type of a [`Value`]: the checker's type, the type the
//! value was built at, and what both say while a type argument in them is still
//! unknown ([TYPE-ANY-REIFIED]).

use super::{LType, Value};
use osprey_types::{has_type_var, names, ProgramTypes, Type};

impl Value {
    /// The checked payload type of a named generic container.
    pub(crate) fn element_type(&self, container: &str) -> Option<Type> {
        container_element(self.inferred_type.as_ref()?, container)
    }

    /// Whether this is the handle of a fiber whose result is managed: under
    /// ownership one `await` takes that result [MEM-OWNERSHIP-STATIC-FIBERS].
    pub(crate) fn awaited_once(&self) -> bool {
        let channel = names::CHANNEL;
        self.fiber_elem.is_some_and(LType::is_managed_ptr)
            && self.element_type(channel).is_none()
            && self.reified_element_type(channel).is_none()
    }

    /// Whether this is a handle that a program may share under ownership
    /// [MEM-OWNERSHIP-STATIC-HANDLES].
    pub(crate) fn shared_handle(&self) -> bool {
        self.fiber_elem.is_some() && !self.awaited_once()
    }

    /// The checker's type of this value, else the one it was built at.
    pub(crate) fn known_type(&self) -> Option<&Type> {
        self.inferred_type.as_ref().or_else(|| self.exact())
    }

    /// The half-known reified payload type of a named generic container.
    pub(crate) fn reified_element_type(&self, container: &str) -> Option<Type> {
        container_element(self.reified.as_ref()?, container)
    }

    /// The payload type of a named generic container whose own type is only partly
    /// known, such as the `Result<T, string>` in `Some { value: Error { .. } }`:
    /// what kind of block the payload is, is known. A payload of which nothing is
    /// known has none.
    pub(crate) fn partly_known_payload(&self, container: &str) -> Option<Type> {
        self.partly_known(|ty| container_element(ty, container))
    }

    /// What `part` finds in the type of this value where a type argument in it is
    /// still unknown: the type it was built at, else the checker's. Finding a type
    /// variable is finding nothing.
    pub(crate) fn partly_known(&self, part: impl Fn(&Type) -> Option<Type>) -> Option<Type> {
        let checked = self.inferred_type.as_ref();
        let checked = checked.filter(|ty| has_type_var(ty));
        let types = self.half_known().into_iter().chain(checked);
        types
            .filter_map(part)
            .find(|ty| !matches!(ty, Type::Var(_)))
    }

    /// The exact type this value was built at ([TYPE-ANY-REIFIED]).
    pub(crate) fn exact(&self) -> Option<&Type> {
        let built = self.reified.as_ref();
        built.filter(|ty| !has_type_var(ty))
    }

    /// The type this value was built at while a type argument in it is
    /// still unknown.
    pub(crate) fn half_known(&self) -> Option<&Type> {
        let built = self.reified.as_ref();
        built.filter(|ty| has_type_var(ty))
    }

    /// The complete Osprey type this value is known to have: the checker's,
    /// else the scalar its LLVM type spells.
    pub(crate) fn semantic_type(&self) -> Option<Type> {
        let complete = |ty: &Type| !has_type_var(ty);
        let known = self.inferred_type.clone().filter(complete);
        let known = known.or_else(|| self.exact().cloned());
        let scalar = |name: &str| Some(Type::con(name, Vec::new()));
        known.or_else(|| match self.ty {
            _ if self.result_inner.is_some() => None,
            LType::Num(numeric) => scalar(numeric.name()),
            LType::Str => scalar(names::STRING),
            LType::I1 => scalar(names::BOOL),
            LType::Any => scalar(names::ANY),
            LType::Ptr => None,
        })
    }

    /// The type of this value, complete or half-known. The word an arm takes out of a
    /// value of the other case is of any type: that arm never runs.
    pub(crate) fn built_type(&self) -> Option<Type> {
        if self.untyped_word {
            return Some(Type::Var(0));
        }
        self.semantic_type()
            .or_else(|| self.partly_known(|ty| Some(ty.clone())))
    }

    /// Take the checker's type `checked`; where it leaves something open too, the
    /// type this value was built at with its own holes filled from `checked`. Both
    /// are read in one spelling, or a record known by its fields fills nothing of
    /// one known by its type arguments.
    pub(crate) fn fill_type(&mut self, prog: &ProgramTypes, checked: Type) {
        self.reified = Some(match self.reified.take() {
            Some(built) if has_type_var(&checked) => {
                filled(&prog.nominal_type(built), &prog.nominal_type(checked))
            }
            _ => checked,
        });
    }
}

/// The type of a place that holds any of `values`, when one of them is half-known.
pub(crate) fn joined<'v>(values: impl IntoIterator<Item = &'v Value>) -> Option<Type> {
    let values: Vec<&Value> = values.into_iter().collect();
    let half_known = |value: &&Value| value.partly_known(|ty| Some(ty.clone())).is_some();
    let open = values.iter().any(half_known);
    let types = || values.iter().map(|value| value.built_type()).collect();
    open.then(types).and_then(joined_types)
}

/// The type of a place that holds values of all these types, each `None` where
/// nothing is known: a complete one, else what they say together. `None` beside
/// `Some { value: Error { .. } }` is an `Option<Result<T, string>>`. A hole that one
/// value leaves open and another one fills must not stay open, because an `any` arm
/// of every type matches a hole. A value of which nothing is known could fill any
/// hole, so then there is no type ([TYPE-ANY-REIFIED]).
pub(crate) fn joined_types(types: Vec<Option<Type>>) -> Option<Type> {
    let complete = types.iter().flatten().find(|ty| !has_type_var(ty));
    if complete.is_some() {
        return complete.cloned();
    }
    let types = types.into_iter().collect::<Option<Vec<Type>>>()?;
    types.into_iter().reduce(|known, ty| filled(&known, &ty))
}

/// `known` with every type variable in it replaced by the part of `other` that
/// stands in the same place.
pub(crate) fn filled(known: &Type, other: &Type) -> Type {
    match (known, other) {
        (Type::Var(_), _) => other.clone(),
        (
            Type::Con { name, args },
            Type::Con {
                name: same,
                args: more,
            },
        ) if name == same && args.len() == more.len() => {
            let args = args
                .iter()
                .zip(more)
                .map(|(known, other)| filled(known, other));
            Type::con(name.clone(), args.collect())
        }
        (Type::Record { name, fields }, Type::Record { fields: more, .. }) => {
            let field = |(field, ty): (&String, &Type)| {
                let ty = more
                    .get(field)
                    .map_or_else(|| ty.clone(), |other| filled(ty, other));
                (field.clone(), ty)
            };
            Type::Record {
                name: name.clone(),
                fields: fields.iter().map(field).collect(),
            }
        }
        _ => known.clone(),
    }
}

fn container_element(ty: &Type, container: &str) -> Option<Type> {
    match ty {
        Type::Con { name, args } if name == container => {
            let index = usize::from(container == names::MAP);
            args.get(index).cloned()
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{filled, joined_types};
    use osprey_types::{has_type_var, names, Type};

    fn leaves() -> Vec<Type> {
        let named = |name: &str| Type::con(name, Vec::new());
        vec![Type::Var(0), named(names::INT), named(names::STRING)]
    }

    /// Every `List` of one of `parts` and every `Result` of two of them.
    fn applied(parts: &[Type]) -> Vec<Type> {
        let lists = parts
            .iter()
            .map(|part| Type::con(names::LIST, vec![part.clone()]));
        let results = parts.iter().flat_map(|value| {
            let of = |error: &Type| Type::con(names::RESULT, vec![value.clone(), error.clone()]);
            parts.iter().map(of).collect::<Vec<_>>()
        });
        lists.chain(results).collect()
    }

    /// The partly known and complete types of up to three levels.
    fn types() -> Vec<Type> {
        let flat = [leaves(), applied(&leaves())].concat();
        let lists = flat
            .iter()
            .map(|part| Type::con(names::LIST, vec![part.clone()]));
        let deep = lists.collect::<Vec<_>>();
        [flat, deep].concat()
    }

    /// Whether an `any` arm of the complete type `arm` selects a value of `ty`.
    fn selects(arm: &Type, ty: &Type) -> bool {
        match (arm, ty) {
            (_, Type::Var(_)) => true,
            (
                Type::Con { name, args },
                Type::Con {
                    name: same,
                    args: of,
                },
            ) => {
                name == same
                    && args.len() == of.len()
                    && args.iter().zip(of).all(|(arm, ty)| selects(arm, ty))
            }
            _ => arm == ty,
        }
    }

    // [TYPE-ANY-REIFIED] Checked for every pair of types up to three levels: the
    // joined type is selected by exactly the arms that select both values. An arm
    // that selects it and not one of them would read that value at a wrong type.
    #[test]
    fn a_joined_type_is_selected_by_the_arms_that_select_both() {
        let types = types();
        let arms: Vec<&Type> = types.iter().filter(|ty| !has_type_var(ty)).collect();
        let mut joined_pairs = 0;
        for known in &types {
            for other in &types {
                let both = |arm: &Type| selects(arm, known) && selects(arm, other);
                if !arms.iter().any(|arm| both(arm)) {
                    continue;
                }
                joined_pairs += 1;
                for joined in [
                    filled(known, other),
                    joined_types(vec![Some(known.clone()), Some(other.clone())])
                        .unwrap_or_else(|| panic!("{known} and {other} say nothing together")),
                ] {
                    for arm in &arms {
                        assert_eq!(
                            selects(arm, &joined),
                            both(arm),
                            "{known} and {other} give {joined}, arm {arm}"
                        );
                    }
                }
            }
        }
        assert!(joined_pairs > 100, "only {joined_pairs} pairs were joined");
    }

    #[test]
    fn a_value_of_which_nothing_is_known_leaves_no_type() {
        let open = Type::con(names::LIST, vec![Type::Var(0)]);
        let whole = Type::con(names::LIST, vec![Type::con(names::INT, Vec::new())]);
        assert_eq!(joined_types(vec![Some(open.clone()), None]), None);
        assert_eq!(joined_types(vec![None, Some(whole.clone())]), Some(whole));
        assert_eq!(joined_types(vec![Some(open.clone())]), Some(open));
        assert_eq!(joined_types(Vec::new()), None);
    }
}
