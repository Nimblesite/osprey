//! Reified types ([TYPE-ANY-REIFIED]). A value converted to `any` takes a
//! descriptor keyed by the canonical spelling of its exact type, so an arm
//! `x: T` over `any` is one pointer comparison against `T`'s descriptor. The
//! descriptors are constants, and a value that is never erased never meets
//! one ([TYPE-ANY-ZERO-COST]).

use super::DescKey;
use crate::builder::Codegen;
use crate::collections::{LIST_OWNER, LIST_TAG};
use crate::llty::{LType, Value};
use osprey_types::{has_type_var, names, Type};

/// The key of a list whose element type is not known where it is erased. Only
/// an empty list is ever in that state, and an empty list is a list of every
/// element type.
const OPEN_LIST: &str = "List<_>";
/// The label an erased map and an erased function render as.
pub(super) const MAP_LABEL: &str = "<map>";
const FN_LABEL: &str = "<handle>";

/// The descriptor a value of the complete type `ty` is erased under, or
/// `None` when no descriptor names `ty`.
pub(crate) fn key_of_type(cg: &mut Codegen, ty: &Type) -> Option<DescKey> {
    let spelled = spelling(ty)?;
    match ty {
        Type::Fun { .. } => Some(DescKey::Labelled(FN_LABEL, spelled)),
        Type::Con { name, args } => match name.as_str() {
            names::INT => Some(DescKey::Int),
            names::FLOAT => Some(DescKey::Float),
            names::STRING => Some(DescKey::Str),
            names::BOOL => Some(DescKey::Bool),
            names::LIST => Some(list_key(cg, spelled, prototype(cg, ty))),
            names::MAP => Some(DescKey::Labelled(MAP_LABEL, spelled)),
            union if cg.union_variants(union).is_some() => Some(union_key(cg, ty, args, spelled)),
            _ => None,
        },
        _ => None,
    }
}

fn list_key(cg: &mut Codegen, spelled: String, proto: Value) -> DescKey {
    let _ = cg.anys.typed.insert(spelled.clone(), proto);
    DescKey::Typed(spelled)
}

/// A union with no type parameters is named by its owner alone; an
/// instantiation of a generic one also by its type arguments.
fn union_key(cg: &mut Codegen, ty: &Type, args: &[Type], spelled: String) -> DescKey {
    let Type::Con { name, .. } = ty else {
        return DescKey::Opaque(FN_LABEL);
    };
    if args.is_empty() {
        return DescKey::Union(name.clone(), None);
    }
    let _ = cg.anys.union_types.insert(spelled.clone(), ty.clone());
    DescKey::Union(name.clone(), Some(spelled))
}

/// The descriptor of the handle `v` when its exact type is known here.
pub(super) fn key_of_handle(cg: &mut Codegen, v: &Value) -> Option<DescKey> {
    let owner = v.osp_ty.as_deref().unwrap_or_default();
    if let Some(ty) = exact_type(cg, v, owner) {
        return key_of_type(cg, &ty);
    }
    if owner == LIST_OWNER {
        let open = Value::handle("", LIST_OWNER);
        return Some(list_key(cg, OPEN_LIST.to_string(), open));
    }
    None
}

/// The complete type `v` carries: the checker's or the one its construction
/// worked out, when it names the family the value's owner tag puts it in,
/// else the one a scalar element tag spells. A
/// value on its way into an `any` slot can already carry the slot's type, and
/// that type names no descriptor.
fn exact_type(cg: &Codegen, v: &Value, owner: &str) -> Option<Type> {
    let inferred = v.inferred_type.clone().filter(|ty| !has_type_var(ty));
    let known = inferred.into_iter().chain(v.reified.clone());
    let checked = known.map(|ty| cg.prog.canonical_type(ty));
    let mut candidates = checked.chain(tagged_list_type(v));
    candidates.find(|ty| agrees(cg, ty, owner))
}

fn tagged_list_type(v: &Value) -> Option<Type> {
    let elem = v.osp_ty.as_deref()?.strip_prefix(LIST_TAG)?;
    let name = match elem {
        "i64" => names::INT,
        "double" => names::FLOAT,
        "i8*" => names::STRING,
        "i1" => names::BOOL,
        _ => return None,
    };
    Some(Type::con(names::LIST, vec![Type::con(name, vec![])]))
}

/// Whether the type's head is the family the value's owner tag puts it in,
/// so a type that drifted from its value never names its descriptor.
fn agrees(cg: &Codegen, ty: &Type, owner: &str) -> bool {
    match ty {
        Type::Fun { .. } => owner.is_empty(),
        Type::Con { name, .. } if name == names::LIST => crate::collections::is_list_owner(owner),
        Type::Con { name, .. } if name == names::MAP => crate::collections::is_map_owner(owner),
        Type::Con { name, .. } => name == owner && cg.union_variants(owner).is_some(),
        _ => false,
    }
}

/// The value a payload word of type `ty` restores to, without its operand.
pub(crate) fn prototype(cg: &Codegen, ty: &Type) -> Value {
    let mut proto = Value::new("", crate::types::ltype_of(ty))
        .with_owner(crate::types::owner_name(&cg.prog, ty));
    proto.inferred_type = Some(ty.clone());
    proto
}

/// The descriptor a value of `ty`'s family carries when its type arguments
/// were not known where it was erased, with the runtime fact that still
/// proves it is a `ty`.
pub(crate) enum Open {
    /// An empty collection is a collection of every element type; `.1` is
    /// the runtime function that reads its length.
    Empty(DescKey, &'static str),
    /// A variant whose fields mention no type parameter belongs to every
    /// instantiation of its union; `.1` holds those variants' tags.
    Variants(DescKey, Vec<i64>),
}

/// The open descriptor of `ty`'s family, if it has one.
pub(crate) fn open_key(cg: &mut Codegen, ty: &Type) -> Option<Open> {
    let Type::Con { name, args } = ty else {
        return None;
    };
    match name.as_str() {
        names::LIST => {
            let open = Value::handle("", LIST_OWNER);
            let key = list_key(cg, OPEN_LIST.to_string(), open);
            Some(Open::Empty(key, "osprey_list_length"))
        }
        names::MAP => Some(Open::Empty(DescKey::Opaque(MAP_LABEL), "osprey_map_length")),
        union if !args.is_empty() => {
            let tags = closed_variants(cg, union);
            let key = DescKey::Union(union.to_string(), None);
            (!tags.is_empty()).then_some(Open::Variants(key, tags))
        }
        _ => None,
    }
}

/// The tags of `owner`'s variants whose fields mention no type parameter.
fn closed_variants(cg: &Codegen, owner: &str) -> Vec<i64> {
    let closed = |variant: &String| {
        let layout = cg.prog.ctors.get(variant);
        layout.is_some_and(|layout| !layout.fields.iter().any(|(_, ty)| has_type_var(ty)))
    };
    let variants = cg.union_variants(owner).unwrap_or(&[]);
    let tags = variants.iter().enumerate().filter(|(_, v)| closed(v));
    tags.filter_map(|(tag, _)| i64::try_from(tag).ok())
        .collect()
}

/// The payload type of a scalar descriptor.
pub(crate) fn scalar_ltype(key: &DescKey) -> Option<LType> {
    match key {
        DescKey::Int => Some(LType::I64),
        DescKey::Float => Some(LType::F64),
        DescKey::Str => Some(LType::Str),
        DescKey::Bool => Some(LType::I1),
        _ => None,
    }
}

/// The canonical spelling of a complete type: one string per type, naming
/// every declared record so two records with the same fields stay apart.
fn spelling(ty: &Type) -> Option<String> {
    let all = |types: &[Type]| -> Option<Vec<String>> { types.iter().map(spelling).collect() };
    Some(match ty {
        Type::Var(_) => return None,
        Type::Con { name, args } if args.is_empty() => name.clone(),
        Type::Con { name, args } => format!("{name}<{}>", all(args)?.join(", ")),
        Type::Fun { params, ret } => format!("({}) -> {}", all(params)?.join(", "), spelling(ret)?),
        Type::Record { name, fields } => {
            let slots: Option<Vec<String>> = fields
                .iter()
                .map(|(field, ty)| Some(format!("{field}: {}", spelling(ty)?)))
                .collect();
            format!("{name}{{{}}}", slots?.join(", "))
        }
        Type::Union { name, variants } => format!("{name}[{}]", all(variants)?.join(" | ")),
    })
}
