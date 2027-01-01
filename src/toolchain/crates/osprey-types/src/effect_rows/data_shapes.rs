//! Values whose type can never hold a function.
//!
//! The effect proof tracks where a callable came from so a later call can be
//! charged its row. A value whose type, all the way down, holds no function,
//! fiber, channel, iterator or `any` can never be called and never resumes a
//! latent effect, so that tracking only costs: the proof kernel's terms and
//! environments carried hundreds of parameter projections per return and made
//! the Workbench's fixed point the slowest step of its build. Such a value
//! keeps exactly what a scalar keeps ([`super::value_shapes::value_shape`]):
//! its field names, which still let a method call fall back to a free
//! function.
use super::{BTreeSet, HashMap, SharedSet, Value};
use crate::check::CtorInfo;
use crate::ty::{names, Type};

/// Implements [EFFECTS-PROVENANCE]: declared names cannot regain builtin identity.
#[derive(Clone, Default)]
pub(crate) struct DataTypes {
    fields: HashMap<String, SharedSet<String>>,
    generic_fields: HashMap<String, (usize, SharedSet<String>)>,
    declared: BTreeSet<String>,
}

impl DataTypes {
    /// Whether `name` is a declared non-empty function-free record (such as an
    /// FFI C value struct) whose values can never carry a closure or effect.
    pub(super) fn is_data_record(&self, name: &str) -> bool {
        self.fields
            .get(name)
            .is_some_and(|fields| !fields.is_empty())
    }
}

/// Every declared type no value of which can hold a function, mapped to its
/// field names (none for a union, whose values have no fields of their own).
/// Generic types are tracked parametrically by arity: an instantiation is
/// function-free iff every type argument is itself function-free. A recursive
/// type is included unless some field reaches a function, so this is the
/// greatest set closed under "every field is function-free".
pub(crate) fn data_types(ctors: &HashMap<String, CtorInfo>) -> DataTypes {
    let owners = owners(ctors);
    let declared = owners.keys().cloned().collect();
    let data = closed_owners(&owners, &declared);
    let mut fields = HashMap::new();
    let mut generic_fields = HashMap::new();
    for (name, owner) in owners {
        if data.contains(&name) {
            insert_data_owner(&mut fields, &mut generic_fields, name, owner);
        }
    }
    DataTypes {
        fields,
        generic_fields,
        declared,
    }
}

fn insert_data_owner(
    fields: &mut HashMap<String, SharedSet<String>>,
    generic_fields: &mut HashMap<String, (usize, SharedSet<String>)>,
    name: String,
    owner: Owner,
) {
    let names = owner.field_names.into_iter().collect();
    if owner.arity == 0 {
        drop(fields.insert(name, names));
    } else {
        drop(generic_fields.insert(name, (owner.arity, names)));
    }
}

fn candidates(owners: &HashMap<String, Owner>) -> BTreeSet<&str> {
    owners
        .iter()
        .filter(|(_, owner)| !owner.inconsistent_arity)
        .map(|(name, _)| name.as_str())
        .collect()
}

fn closed_owners(owners: &HashMap<String, Owner>, declared: &BTreeSet<String>) -> BTreeSet<String> {
    let mut data = candidates(owners);
    loop {
        let kept = closed_subset(owners, &data, declared);
        if kept.len() == data.len() {
            break;
        }
        data = kept;
    }
    data.into_iter().map(str::to_owned).collect()
}

fn closed_subset<'a>(
    owners: &HashMap<String, Owner>,
    data: &BTreeSet<&'a str>,
    declared: &BTreeSet<String>,
) -> BTreeSet<&'a str> {
    data.iter()
        .copied()
        .filter(|name| {
            owners
                .get(*name)
                .is_some_and(|owner| owner.closed(owners, data, declared))
        })
        .collect()
}

/// Resolution of a named type constructor during [`function_free`].
enum KnownArity {
    /// Declared and parametrically function-free with this exact type-arg count.
    Closed(usize),
    /// Declared, but may hold a function (cannot fall back to a builtin).
    Opaque,
    /// Not declared in the program; fall back to [`builtin_data`].
    Undeclared,
}

/// The shape of a value of type `ty` when that type can never hold a
/// function, given the declared [`data_types`]; `None` otherwise.
pub(super) fn data_shape(ty: &Type, data: &DataTypes) -> Option<Value> {
    let known = |name: &str| {
        if !data.declared.contains(name) {
            KnownArity::Undeclared
        } else if data.fields.contains_key(name) {
            KnownArity::Closed(0)
        } else if let Some((arity, _)) = data.generic_fields.get(name) {
            KnownArity::Closed(*arity)
        } else {
            KnownArity::Opaque
        }
    };
    let field_names = match ty {
        _ if !function_free(ty, &known, None) => return None,
        Type::Record { fields, .. } => fields.keys().cloned().collect(),
        Type::Con { name, .. } => data
            .fields
            .get(name)
            .or_else(|| data.generic_fields.get(name).map(|(_, fields)| fields))
            .cloned()
            .unwrap_or_default(),
        _ => SharedSet::new(),
    };
    Some(Value {
        field_names: Some(field_names),
        ..Value::default()
    })
}

/// One declared type: every field type of every constructor, the field names
/// of a record, and its type-parameter arity.
#[derive(Default)]
struct Owner {
    fields: Vec<Type>,
    field_names: BTreeSet<String>,
    arity: usize,
    seen_ctor: bool,
    inconsistent_arity: bool,
}

impl Owner {
    fn closed(
        &self,
        owners: &HashMap<String, Owner>,
        data: &BTreeSet<&str>,
        declared: &BTreeSet<String>,
    ) -> bool {
        let known = |name: &str| {
            if !declared.contains(name) {
                KnownArity::Undeclared
            } else if data.contains(name) {
                owners
                    .get(name)
                    .map_or(KnownArity::Opaque, |owner| KnownArity::Closed(owner.arity))
            } else {
                KnownArity::Opaque
            }
        };
        let bound_vars = u32::try_from(self.arity).ok();
        self.fields
            .iter()
            .all(|ty| function_free(ty, &known, bound_vars))
    }
}

fn owners(ctors: &HashMap<String, CtorInfo>) -> HashMap<String, Owner> {
    let mut owners: HashMap<String, Owner> = HashMap::new();
    for info in ctors.values() {
        let owner = owners.entry(info.owner.clone()).or_default();
        if owner.seen_ctor && owner.arity != info.type_params.len() {
            owner.inconsistent_arity = true;
        }
        owner.seen_ctor = true;
        owner.arity = info.type_params.len();
        let params: HashMap<String, Type> = info
            .type_params
            .iter()
            .enumerate()
            .filter_map(|(idx, param)| {
                u32::try_from(idx)
                    .ok()
                    .map(|id| (param.clone(), Type::Var(id)))
            })
            .collect();
        for (name, written) in &info.fields {
            owner
                .fields
                .push(crate::convert::type_name_to_type(written, &params));
            if info.owner_is_record {
                let _ = owner.field_names.insert(name.clone());
            }
        }
    }
    owners
}

/// Whether no value of `ty` can hold a function, a fiber, a channel, an
/// iterator or an `any`, reading a named type through `known`.
/// When `bound_vars` is `Some(arity)`, `Type::Var(id)` with `id < arity`
/// stands for the enclosing declaration's own type parameter, which every
/// instantiation checks concretely.
fn function_free(ty: &Type, known: &impl Fn(&str) -> KnownArity, bound_vars: Option<u32>) -> bool {
    match ty {
        Type::Con { name, args } => constructor_free(name, args, known, bound_vars),
        Type::Record { fields, .. } => fields
            .values()
            .all(|field| function_free(field, known, bound_vars)),
        Type::Union { variants, .. } => variants
            .iter()
            .all(|variant| function_free(variant, known, bound_vars)),
        Type::Var(id) => bound_vars.is_some_and(|arity| *id < arity),
        Type::Fun { .. } => false,
    }
}

fn constructor_free(
    name: &str,
    args: &[Type],
    known: &impl Fn(&str) -> KnownArity,
    bound_vars: Option<u32>,
) -> bool {
    let head_free = match known(name) {
        KnownArity::Closed(arity) => args.len() == arity,
        KnownArity::Opaque => false,
        KnownArity::Undeclared => builtin_data(name, args.len()),
    };
    head_free && args.iter().all(|arg| function_free(arg, known, bound_vars))
}

fn builtin_data(name: &str, arity: usize) -> bool {
    crate::numeric::Numeric::of_name(name).is_some()
        || matches!(
            name,
            names::BOOL
                | names::STRING
                | names::UNIT
                | names::PTR
                | names::LIST
                | names::MAP
                | names::RESULT
        )
        || (name == names::OPTION && arity == 1)
}

#[cfg(test)]
#[path = "data_shapes_tests.rs"]
mod tests;
