//! Substitute declared type arguments on Dart superclass edges ([FLAVOR-DART-GENERIC-VTABLES]).
use super::ast::{DartClass, DartField, DartFn, DartType};
use super::hierarchy::ProjectIndex;
use std::collections::BTreeSet;

impl ProjectIndex {
    pub(super) fn instance_member_type(&self, instance: &DartType, name: &str) -> Option<DartType> {
        self.inherited_type(instance, |class| declared_member(class, name))
    }

    /// What calling instance method `name` on `instance` returns, the nearest
    /// declaration's return type seen through `instance`'s type arguments.
    pub(super) fn instance_method_return(
        &self,
        instance: &DartType,
        name: &str,
    ) -> Option<DartType> {
        self.inherited_type(instance, |class| declared_method_return(class, name))
    }

    fn inherited_type<'c>(
        &'c self,
        instance: &DartType,
        declared: impl Fn(&'c DartClass) -> Option<&'c Option<DartType>>,
    ) -> Option<DartType> {
        let DartType::Named { name: class, .. } = instance else {
            return None;
        };
        for (owner, _) in self.instantiated_ancestors(class).into_iter().rev() {
            if let Some(found) = declared(owner) {
                let view = self.instantiated_supertype(instance, &owner.name)?;
                return Some(patch_type(found.as_ref()?, owner, &view, &[]));
            }
        }
        None
    }

    pub(super) fn instantiated_ancestors(&self, name: &str) -> Vec<(&DartClass, DartType)> {
        let Some((_, class)) = self.classes.get(name) else {
            return Vec::new();
        };
        let mut chain = Vec::new();
        let mut seen = BTreeSet::new();
        let mut next = Some(declared_instance(class));
        while let Some(ty) = next {
            let DartType::Named { name, .. } = &ty else {
                break;
            };
            if !seen.insert(name.clone()) {
                break;
            }
            let Some((_, class)) = self.classes.get(name) else {
                break;
            };
            let ty = pad_raw_type_args(ty, class);
            next = self
                .effective_supertype(class)
                .map(|base| patch_type(base, class, &ty, &[]));
            // `extends S with M1, M2` runs as the chain S, M1, M2, C.
            let mixins: Vec<DartType> = class
                .mixins
                .iter()
                .rev()
                .map(|mixin| patch_type(mixin, class, &ty, &[]))
                .collect();
            chain.push((class, ty));
            for mixin in mixins {
                let DartType::Named { name, .. } = &mixin else {
                    continue;
                };
                if let Some((_, applied)) = self.classes.get(name)
                    && seen.insert(name.clone())
                {
                    chain.push((applied, mixin));
                }
            }
        }
        chain.reverse();
        chain
    }

    pub(super) fn pad_raw_generics(&self, ty: &DartType) -> DartType {
        match ty {
            DartType::Named { name, args, pos } => {
                let mut padded: Vec<DartType> =
                    args.iter().map(|a| self.pad_raw_generics(a)).collect();
                if padded.is_empty()
                    && let Some((_, cls)) = self.classes.get(name)
                    && !cls.type_params.is_empty()
                {
                    padded = (0..cls.type_params.len())
                        .map(|_| DartType::Named {
                            name: "Object".to_owned(),
                            args: Vec::new(),
                            pos: *pos,
                        })
                        .collect();
                }
                DartType::Named {
                    name: name.clone(),
                    args: padded,
                    pos: *pos,
                }
            }
            DartType::Function { params, ret, pos } => DartType::Function {
                params: params.iter().map(|p| self.pad_raw_generics(p)).collect(),
                ret: Box::new(self.pad_raw_generics(ret)),
                pos: *pos,
            },
            DartType::Nullable(inner) => DartType::Nullable(Box::new(self.pad_raw_generics(inner))),
        }
    }

    pub(super) fn instantiated_supertype(
        &self,
        actual: &DartType,
        expected: &str,
    ) -> Option<DartType> {
        let mut seen = BTreeSet::new();
        let mut pending = vec![actual.clone()];
        while let Some(ty) = pending.pop() {
            let DartType::Named { name, .. } = &ty else {
                continue;
            };
            if name == expected {
                return Some(ty);
            }
            if seen.insert(name.clone())
                && let Some((_, class)) = self.classes.get(name)
            {
                pending.extend(
                    class
                        .superclass
                        .iter()
                        .chain(&class.mixins)
                        .chain(&class.interfaces)
                        .map(|base| patch_type(base, class, &ty, &[])),
                );
            }
        }
        None
    }
}

fn pad_raw_type_args(ty: DartType, class: &DartClass) -> DartType {
    match ty {
        DartType::Named {
            name,
            mut args,
            pos,
        } if args.len() < class.type_params.len() => {
            while args.len() < class.type_params.len() {
                args.push(DartType::Named {
                    name: "Object".to_owned(),
                    args: Vec::new(),
                    pos,
                });
            }
            DartType::Named { name, args, pos }
        }
        other => other,
    }
}

fn declared_member<'a>(class: &'a DartClass, name: &str) -> Option<&'a Option<DartType>> {
    if let Some(field) = class
        .fields
        .iter()
        .find(|field| !field.is_static && field.name == name)
    {
        return Some(&field.ty);
    }
    class
        .methods
        .iter()
        .find(|method| !method.is_static && method.is_getter && method.name == name)
        .map(|getter| &getter.return_type)
}

fn declared_method_return<'a>(class: &'a DartClass, name: &str) -> Option<&'a Option<DartType>> {
    class
        .methods
        .iter()
        .find(|method| !method.is_static && !method.is_getter && method.name == name)
        .map(|method| &method.return_type)
}

pub(super) fn declared_instance(class: &DartClass) -> DartType {
    DartType::Named {
        name: class.name.clone(),
        args: class
            .type_params
            .iter()
            .map(|name| DartType::Named {
                name: name.clone(),
                args: Vec::new(),
                pos: class.pos,
            })
            .collect(),
        pos: class.pos,
    }
}

pub(super) fn specialize_field(
    mut field: DartField,
    class: &DartClass,
    instance: &DartType,
) -> DartField {
    field.ty = field
        .ty
        .as_ref()
        .map(|ty| patch_type(ty, class, instance, &[]));
    field
}

pub(super) fn specialize_method(
    mut method: DartFn,
    class: &DartClass,
    instance: &DartType,
) -> DartFn {
    let shadowed = &method.type_params;
    for parameter in &mut method.params {
        parameter.ty = parameter
            .ty
            .as_ref()
            .map(|ty| patch_type(ty, class, instance, shadowed));
    }
    method.return_type = method
        .return_type
        .as_ref()
        .map(|ty| patch_type(ty, class, instance, shadowed));
    method
}

pub(super) fn patch_type(
    ty: &DartType,
    class: &DartClass,
    instance: &DartType,
    shadowed: &[String],
) -> DartType {
    let DartType::Named { args, .. } = instance else {
        return ty.clone();
    };
    let bindings = class
        .type_params
        .iter()
        .zip(args)
        .filter(|(name, _)| !shadowed.contains(name));
    substitute(ty, &|name| {
        bindings
            .clone()
            .find(|(key, _)| key.as_str() == name)
            .map(|(_, value)| value.clone())
    })
}

fn substitute(ty: &DartType, lookup: &impl Fn(&str) -> Option<DartType>) -> DartType {
    match ty {
        DartType::Named { name, args, pos } => {
            if args.is_empty()
                && let Some(mapped) = lookup(name)
            {
                return mapped;
            }
            DartType::Named {
                name: name.clone(),
                args: args.iter().map(|ty| substitute(ty, lookup)).collect(),
                pos: *pos,
            }
        }
        DartType::Function { params, ret, pos } => DartType::Function {
            params: params.iter().map(|ty| substitute(ty, lookup)).collect(),
            ret: Box::new(substitute(ret, lookup)),
            pos: *pos,
        },
        DartType::Nullable(value) => DartType::Nullable(Box::new(substitute(value, lookup))),
    }
}
