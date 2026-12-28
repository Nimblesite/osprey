//! One spelling for every type. A declared record is known by its name and type
//! arguments (`Box<int>`) or by its name and fields (`Box { it: int }`), and
//! inference leaves both, at every depth. A runtime type tag is keyed by one of
//! them, so two spellings of one type would be two types ([TYPE-ANY-REIFIED]).

use crate::info::{CtorLayout, ProgramTypes};
use crate::matching::match_type;
use crate::ty::{Type, VarId};
use std::collections::HashMap;

impl ProgramTypes {
    /// `ty` in the canonical form a runtime type tag is keyed by: every
    /// declared record spelled by its fields, at every depth.
    #[must_use]
    pub fn canonical_type(&self, ty: Type) -> Type {
        self.by_fields(self.nominal_type(ty))
    }

    /// `ty` with every declared record in it spelled by its type arguments.
    #[must_use]
    pub fn nominal_type(&self, ty: Type) -> Type {
        let ty = with_parts(ty, &|part| self.nominal_type(part));
        match &ty {
            Type::Record { name, .. } if !name.is_empty() => {
                self.with_arguments(name, &ty).unwrap_or(ty)
            }
            _ => ty,
        }
    }

    /// The record `ty`, spelled by its fields, as `name` at the type arguments
    /// its fields give. A record with a parameter that no field mentions keeps
    /// its spelling: nothing in it says what that argument is.
    fn with_arguments(&self, name: &str, ty: &Type) -> Option<Type> {
        let layout = self.known_record(name)?;
        let mut found: HashMap<VarId, Type> = HashMap::new();
        for (field, declared) in &layout.fields {
            let actual = self.field_type(ty, field)?;
            match_type(declared, &actual, &mut |parameter, argument| {
                let _ = found.entry(parameter).or_insert_with(|| argument.clone());
            });
        }
        let count = u32::try_from(layout.type_params.len()).ok()?;
        let args = (0..count).map(|parameter| found.remove(&parameter));
        Some(Type::con(name, args.collect::<Option<_>>()?))
    }

    /// `ty` with every declared record in its nominal spelling spelled by its
    /// fields. The fields of a recursive record name that record again, so only
    /// what the type arguments bring in is spelled out.
    fn by_fields(&self, ty: Type) -> Type {
        let ty = with_parts(ty, &|part| self.by_fields(part));
        let Type::Con { name, .. } = &ty else {
            return ty;
        };
        let known = self.known_record(name);
        match known.and_then(|_| self.record_fields(&ty)) {
            Some(fields) => Type::Record {
                name: name.clone(),
                fields,
            },
            None => ty,
        }
    }

    /// The declared record `name`, when its fields say every type argument.
    fn known_record(&self, name: &str) -> Option<&CtorLayout> {
        let layout = self.ctors.get(name)?;
        (layout.owner_is_record && layout.carries_all_parameters()).then_some(layout)
    }
}

/// `ty` with `of` applied to each type directly inside it.
fn with_parts(ty: Type, of: &impl Fn(Type) -> Type) -> Type {
    let all = |types: Vec<Type>| types.into_iter().map(of).collect();
    match ty {
        Type::Con { name, args } => Type::con(name, all(args)),
        Type::Fun { params, ret } => Type::fun(all(params), of(*ret)),
        Type::Union { name, variants } => Type::Union {
            name,
            variants: all(variants),
        },
        Type::Record { name, fields } => Type::Record {
            name,
            fields: fields
                .into_iter()
                .map(|(field, ty)| (field, of(ty)))
                .collect(),
        },
        Type::Var(_) => ty,
    }
}

#[cfg(test)]
mod tests {
    use crate::ty::{names, Type};
    use crate::ProgramTypes;
    use std::collections::BTreeMap;

    const PROGRAM: &str = "\
type Box<T> = { it: T }
type Tag<T> = { name: string }
type Side<A, B> = L { a: A } | R { b: B }
let made = Box { it: 1 }
";

    fn program() -> ProgramTypes {
        let parsed = osprey_syntax::parse_program(PROGRAM);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        crate::infer_program(&parsed.program)
    }

    fn row(name: &str, field: &str, of: Type) -> Type {
        Type::Record {
            name: name.to_owned(),
            fields: BTreeMap::from([(field.to_owned(), of)]),
        }
    }

    fn nominal(of: Type) -> Type {
        Type::con("Box", vec![of])
    }

    fn by_fields(of: Type) -> Type {
        row("Box", "it", of)
    }

    /// One type in each mixture of the two spellings of `Box`, for every type of up
    /// to `depth` constructors.
    fn spellings(depth: usize) -> Vec<Vec<Type>> {
        let leaves = [Type::con(names::INT, vec![]), Type::Var(0)];
        let mut all: Vec<Vec<Type>> = leaves.into_iter().map(|leaf| vec![leaf]).collect();
        let mut newest = all.clone();
        for _ in 0..depth {
            let wrap = |same: &Vec<Type>| {
                let of = |wrapped: fn(Type) -> Type| same.iter().cloned().map(wrapped);
                [
                    of(nominal).chain(of(by_fields)).collect(),
                    of(|ty| Type::con(names::LIST, vec![ty])).collect(),
                    of(|ty| Type::con("Side", vec![ty, Type::con(names::STRING, vec![])]))
                        .collect(),
                    of(|ty| Type::fun(vec![ty.clone()], ty)).collect(),
                ]
            };
            newest = newest.iter().flat_map(wrap).collect();
            all.extend(newest.iter().cloned());
        }
        all
    }

    // [TYPE-ANY-REIFIED] An arm finds a value by the spelling of its type, so all the
    // spellings of one type must become one, and no two types may share one.
    #[test]
    fn every_spelling_of_a_type_has_one_form() {
        let program = program();
        let mut seen = Vec::new();
        for same in spellings(4) {
            let nominal = same.first().expect("a type has a spelling");
            let form = program.canonical_type(nominal.clone());
            for spelling in &same {
                assert_eq!(program.canonical_type(spelling.clone()), form);
                assert_eq!(program.nominal_type(spelling.clone()), *nominal);
            }
            assert_eq!(program.canonical_type(form.clone()), form);
            assert_eq!(program.nominal_type(form.clone()), *nominal);
            assert!(!seen.contains(&form), "{form:?}");
            seen.push(form);
        }
        assert_eq!(seen.len(), 2 * (1 + 4 + 16 + 64 + 256));
    }

    #[test]
    fn a_record_that_does_not_say_its_arguments_keeps_its_spelling() {
        let program = program();
        let text = || Type::con(names::STRING, vec![]);
        let kept = [
            row("Tag", "name", text()),
            Type::con("Tag", vec![text()]),
            row("", "it", text()),
            row("Unknown", "it", text()),
        ];
        for ty in kept {
            assert_eq!(program.canonical_type(ty.clone()), ty);
            assert_eq!(program.nominal_type(ty.clone()), ty);
        }
        let within = |of| Type::con(names::LIST, vec![of]);
        let open = within(row("Unknown", "it", nominal(text())));
        let spelled = within(row("Unknown", "it", by_fields(text())));
        assert_eq!(program.canonical_type(open), spelled);
    }
}
