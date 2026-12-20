//! [FLAVOR-DART-LATE-FIELDS] A mutable class's `late` field (#704). Dart
//! accepts a non-nullable field that neither its initializer nor any
//! constructor sets only when it is `late`, so such a field is one. Its store
//! slot holds `T?`: `None` until the first write, which stores `Some`. Its
//! getter unwraps the slot, raising Dart's `LateInitializationError` on a
//! read before that write, so the field still reads as `T`.
use super::ast::{DartClass, DartField, DartType};
use super::nullable;
use osprey_ast::Expr;

const LATE: &str = "__dart#late";

/// Whether `field` of `class` is a `late` slot.
pub(super) fn is_late_slot(class: &DartClass, field: &DartField) -> bool {
    field.init.is_none()
        && !field.is_static
        && matches!(&field.ty, Some(ty) if !matches!(ty, DartType::Nullable(_)))
        && !class
            .constructors
            .iter()
            .any(|ctor| sets(ctor, &field.name))
}

/// Whether `ctor` sets `field` by a `this.field` parameter or an initializer.
fn sets(ctor: &super::ast::DartCtor, field: &str) -> bool {
    ctor.params.iter().any(|param| param.name == field)
        || ctor
            .initializers
            .iter()
            .filter_map(super::lower_init::field_initializer)
            .any(|(name, _)| name == field)
}

/// The type a slot holds: `T?` for a late field, else the field's own type.
pub(super) fn slot_type(late: bool, ty: Option<DartType>) -> Option<DartType> {
    match ty {
        Some(ty) if late => Some(DartType::Nullable(Box::new(ty))),
        ty => ty,
    }
}

/// A slot read: a late slot's value, or Dart's `LateInitializationError`.
pub(super) fn read(late: bool, slot: Expr, field: &str) -> Expr {
    if !late {
        return slot;
    }
    let message = format!("LateInitializationError: Field '{field}' has not been initialized.");
    nullable::match_some(
        slot,
        LATE,
        Expr::Identifier(LATE.to_owned()),
        nullable::raise_error(&message),
    )
}

/// A slot write: a late slot stores `Some(value)`.
pub(super) fn write(late: bool, value: Expr) -> Expr {
    if late {
        nullable::some_expr(value)
    } else {
        value
    }
}

/// The slot after `dartAdd(item)`: the current list (`__cur.field`) with
/// `item` appended.
pub(super) fn appended(late: bool, field: &str) -> Expr {
    let current = Expr::FieldAccess {
        target: Box::new(Expr::Identifier("__cur".to_owned())),
        field: field.to_owned(),
    };
    let items = vec![
        read(late, current, field),
        Expr::Identifier("item".to_owned()),
    ];
    write(
        late,
        super::lower_forms::positional_call("listAppend", items),
    )
}
