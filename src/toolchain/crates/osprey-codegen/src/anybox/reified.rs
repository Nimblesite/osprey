//! Reified types ([TYPE-ANY-REIFIED]). A value converted to `any` takes a
//! descriptor keyed by the canonical spelling of its exact type, so an arm
//! `x: T` over `any` is one pointer comparison against `T`'s descriptor. The
//! descriptors are constants, and a value that is never erased never meets
//! one ([TYPE-ANY-ZERO-COST]).

use super::DescKey;
use crate::builder::Codegen;
use crate::collections::{LIST_OWNER, LIST_TAG};
use crate::error::{CodegenError, Result};
use crate::iter::RANGE_OWNER;
use crate::llty::{LType, Value};
use osprey_types::numeric::Numeric;
use osprey_types::{has_type_var, names, Type};

/// The key of a list whose element type is not known where it is erased. Only
/// an empty list is ever in that state, and an empty list is a list of every
/// element type.
const OPEN_LIST: &str = "List<_>";
/// The label an erased map and an erased function render as.
pub(super) const MAP_LABEL: &str = "<map>";
const FN_LABEL: &str = "<handle>";
/// The handle types a value with no owner tag can be.
const HANDLES: [&str; 3] = [names::FIBER, names::CHANNEL, names::PTR];

/// The descriptor a value of the complete type `ty` is erased under, or
/// `None` when no descriptor names `ty`.
pub(crate) fn key_of_type(cg: &mut Codegen, ty: &Type) -> Option<DescKey> {
    let spelled = spelled(ty, None)?;
    match ty {
        Type::Fun { .. } => Some(DescKey::Labelled(FN_LABEL, spelled)),
        Type::Con { name, args } => match name.as_str() {
            names::INT => Some(DescKey::Int),
            names::FLOAT => Some(DescKey::Float),
            names::STRING => Some(DescKey::Str),
            names::BOOL => Some(DescKey::Bool),
            sized if args.is_empty() && Numeric::of_name(sized).is_some() => {
                Numeric::of_name(sized).map(DescKey::Sized)
            }
            names::LIST | names::RESULT => Some(whole_key(cg, spelled, prototype(cg, ty))),
            names::MAP => Some(DescKey::Labelled(MAP_LABEL, spelled)),
            names::ITERATOR => Some(DescKey::Labelled(FN_LABEL, spelled)),
            names::GPU_BUFFER => Some(DescKey::Labelled(super::GPU_LABEL, spelled)),
            handle if HANDLES.contains(&handle) => Some(DescKey::Labelled(FN_LABEL, spelled)),
            union if cg.union_variants(union).is_some() => Some(union_key(cg, ty, args, spelled)),
            _ => None,
        },
        _ => None,
    }
}

/// The key of a value kept whole under its type's spelling, restored to
/// `proto`.
pub(super) fn whole_key(cg: &mut Codegen, spelled: String, proto: Value) -> DescKey {
    drop(cg.anys.typed.insert(spelled.clone(), proto));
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
    drop(cg.anys.union_types.insert(spelled.clone(), ty.clone()));
    DescKey::Union(name.clone(), Some(spelled))
}

/// The descriptor of the handle `v` when its exact type is known here.
pub(super) fn key_of_handle(cg: &mut Codegen, v: &Value) -> Option<DescKey> {
    let owner = v.osp_ty.as_deref().unwrap_or_default();
    // The only iterator that is a value is an integer range: a `map` or
    // `filter` pipeline never leaves the function that built it.
    if owner == RANGE_OWNER {
        let range = Type::con(names::ITERATOR, vec![Type::con(names::INT, Vec::new())]);
        return key_of_type(cg, &range);
    }
    if let Some(ty) = exact_type(cg, v, owner) {
        return key_of_type(cg, &ty);
    }
    // A type argument that is unknown leaves a hole no value fills: the value
    // is erased under its type with the hole left open.
    let partial = v.partly_known(|ty| Some(ty.clone()));
    // A list whose element type is unknown is empty: the open list.
    let unknown_element = crate::collections::is_list_owner(owner) && partial.is_some();
    if let Some(ty) = partial.filter(|ty| super::holed::is_partial(cg, ty)) {
        let ty = cg.prog.canonical_type(ty);
        return super::holed::key(cg, &ty);
    }
    if owner == LIST_OWNER || unknown_element {
        let open = Value::handle("", LIST_OWNER);
        return Some(whole_key(cg, OPEN_LIST.to_string(), open));
    }
    None
}

/// The descriptor of a `Result` whose exact type is known here, with the
/// value its block holds at that type. `None` leaves the Result to be erased
/// with its payload.
pub(super) fn key_of_result(cg: &mut Codegen, v: &Value) -> Option<DescKey> {
    let known = v.inferred_type.clone().filter(|ty| !has_type_var(ty))?;
    let ty = cg.prog.canonical_type(known);
    let inner = crate::types::ltype_of(&ty);
    // An `Error` built in place holds no success payload, so its block fits
    // every success type.
    let same_block = v.result_inner == Some(inner) || v.result_inner_is_placeholder;
    let fits = ty.is_named(names::RESULT) && same_block;
    fits.then(|| key_of_type(cg, &ty)).flatten()
}

/// An `Error` whose payload is not a string and whose `Result` type is not
/// known here would be selected by no `Result<T, E>` arm: nothing in it
/// names `E`. Converting it is an error ([TYPE-ANY-REIFIED]).
pub(super) fn reject_untyped_error(v: &Value) -> Result<()> {
    let Some(ty) = v.half_known().filter(|ty| unnamed_error(ty)) else {
        return Ok(());
    };
    Err(CodegenError::invalid(format!(
        "cannot convert a value of type `{}` to `any`: its type arguments are not all known here; bind it to a name with its type first",
        osprey_types::render_with_holes(ty)
    )))
}

/// Whether `ty` is that of an `Error` built in place around something other than
/// a string.
fn unnamed_error(ty: &Type) -> bool {
    match ty {
        Type::Con { name, args } if name == names::RESULT => {
            matches!(args.as_slice(), [Type::Var(_), error] if !error.is_named(names::STRING))
        }
        _ => false,
    }
}

/// The complete type `v` carries: the checker's or the one its construction
/// worked out, when it names the family the value's owner tag puts it in,
/// else the one a scalar element tag spells. A
/// value on its way into an `any` slot can already carry the slot's type, and
/// that type names no descriptor.
fn exact_type(cg: &Codegen, v: &Value, owner: &str) -> Option<Type> {
    let inferred = v.inferred_type.clone().filter(|ty| !has_type_var(ty));
    let known = inferred.into_iter().chain(v.exact().cloned());
    let checked = known.map(|ty| cg.prog.canonical_type(ty));
    // An element tag on a half-known list is a placeholder, not its type.
    let tagged = tagged_list_type(v).filter(|_| v.half_known().is_none());
    let mut candidates = checked.chain(tagged);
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
        Type::Con { name, .. } if HANDLES.contains(&name.as_str()) => owner.is_empty(),
        Type::Con { name, .. } if name == names::GPU_BUFFER => {
            crate::types::owner_name(&cg.prog, ty).as_deref() == Some(owner)
        }
        Type::Con { name, .. } if name == names::LIST => crate::collections::is_list_owner(owner),
        Type::Con { name, .. } if name == names::MAP => crate::collections::is_map_owner(owner),
        Type::Con { name, .. } => name == owner && cg.union_variants(owner).is_some(),
        _ => false,
    }
}

/// The value a payload word of type `ty` restores to, without its operand.
pub(crate) fn prototype(cg: &Codegen, ty: &Type) -> Value {
    if ty.is_named(names::RESULT) {
        return crate::result::typed_result(cg, String::new(), ty);
    }
    let range = ty
        .is_named(names::ITERATOR)
        .then(|| RANGE_OWNER.to_string());
    let owner = range.or_else(|| crate::types::owner_name(&cg.prog, ty));
    let mut proto = Value::new("", crate::types::ltype_of(ty)).with_owner(owner);
    proto.inferred_type = Some(ty.clone());
    // A fiber or a channel carries its element's layout on the value.
    match crate::builder::FiberSig::of(&cg.prog, ty) {
        Some(sig) => sig.restore(proto),
        None => proto,
    }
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
            let key = whole_key(cg, OPEN_LIST.to_string(), open);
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
        DescKey::Sized(numeric) => Some(LType::Num(*numeric)),
        _ => None,
    }
}

/// The canonical spelling of a type: one string per type, naming every
/// declared record so two records with the same fields stay apart. A type
/// variable is spelled `hole`; without one only a complete type has a
/// spelling.
pub(super) fn spelled(ty: &Type, hole: Option<&str>) -> Option<String> {
    let spelling = |ty: &Type| spelled(ty, hole);
    let all = |types: &[Type]| -> Option<Vec<String>> { types.iter().map(spelling).collect() };
    Some(match ty {
        Type::Var(_) => return hole.map(str::to_string),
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
