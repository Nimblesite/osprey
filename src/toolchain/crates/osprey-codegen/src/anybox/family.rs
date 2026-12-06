//! Type families ([TYPE-ANY-FAMILY]). Every descriptor's kind word names the
//! family its type belongs to: every list shares one kind, every map another,
//! every `Result` a third, and each declared union has its own. An arm that
//! names a generic type without its arguments tests that word, so it selects
//! every instantiation and leaves the value erased.

use super::DESC_TY;
use crate::builder::Codegen;
use crate::llty::LType;
use osprey_types::{names, Type};
use std::collections::BTreeSet;

pub(super) const LIST: i64 = 9;
pub(super) const MAP: i64 = 10;
pub(super) const FUNCTION: i64 = 11;
/// The kind of the first declared union; the others follow in name order.
const FIRST_UNION: i64 = 16;

/// What a family arm compares.
pub(crate) enum Family {
    /// The descriptor's kind word.
    Kind(i64),
    /// A generic record: its row, which is the same for every instantiation.
    Row(Vec<String>),
}

/// The family an arm type names, when it is a generic type written without
/// its type arguments.
pub(crate) fn family_of(cg: &Codegen, ty: &Type) -> Option<Family> {
    let Type::Con { name, args } = ty else {
        return None;
    };
    if !args.is_empty() {
        return None;
    }
    match name.as_str() {
        names::LIST => Some(Family::Kind(LIST)),
        names::MAP => Some(Family::Kind(MAP)),
        names::RESULT => Some(Family::Kind(super::KIND_RESULT)),
        names::FUNCTION if cg.prog.ctors.values().all(|c| c.owner != *name) => {
            Some(Family::Kind(FUNCTION))
        }
        owner if !is_generic(cg, owner) => None,
        owner if cg.union_variants(owner).is_some() => Some(Family::Kind(union_kind(cg, owner))),
        owner => {
            let (_, fields) = cg.record_layout(owner)?;
            Some(Family::Row(fields.iter().map(|(f, _)| f.clone()).collect()))
        }
    }
}

/// Whether `owner` is declared with type parameters.
pub(super) fn is_generic(cg: &Codegen, owner: &str) -> bool {
    let mut ctors = cg.prog.ctors.values();
    ctors.any(|ctor| ctor.owner == owner && !ctor.type_params.is_empty())
}

/// The kind word of every descriptor of the union `owner`.
pub(super) fn union_kind(cg: &Codegen, owner: &str) -> i64 {
    let owners: BTreeSet<&str> = cg.prog.ctors.values().map(|c| c.owner.as_str()).collect();
    let place = owners.iter().position(|name| *name == owner);
    let offset = place.and_then(|place| i64::try_from(place).ok());
    offset.map_or(super::KIND_UNION, |offset| FIRST_UNION + offset)
}

/// The kind of a descriptor that keeps a whole value: a list's, a `Result`'s,
/// or an opaque one.
pub(super) fn typed_kind(cg: &Codegen, key: &str) -> i64 {
    let proto = cg.anys.typed.get(key);
    let owner = proto
        .and_then(|proto| proto.osp_ty.as_deref())
        .unwrap_or_default();
    if crate::collections::is_list_owner(owner) {
        LIST
    } else if proto.is_some_and(|proto| proto.result_inner.is_some()) {
        super::KIND_RESULT
    } else {
        super::KIND_OPAQUE
    }
}

/// The kind of a descriptor that renders as a label.
pub(super) fn label_kind(label: &str) -> i64 {
    match label {
        super::reified::MAP_LABEL => MAP,
        super::LIST_LABEL => LIST,
        _ => super::KIND_OPAQUE,
    }
}

/// The kind of a descriptor keyed by its type's spelling: a function type
/// is spelled from its parameter list.
pub(super) fn labelled_kind(label: &str, spelled: &str) -> i64 {
    if spelled.starts_with('(') {
        FUNCTION
    } else {
        label_kind(label)
    }
}

/// The kind word of the descriptor `desc_ptr` points at.
pub(crate) fn load_kind(cg: &mut Codegen, desc_ptr: &str) -> String {
    let typed = cg.emit_reg(format!("bitcast i8* {desc_ptr} to {DESC_TY}*"));
    crate::aggregate::load_field(cg, DESC_TY, &typed, 0, LType::I64)
}
