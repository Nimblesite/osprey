//! What a call through a row-declared field answers ([EFFECTS-FIELD-ROWS]).
//!
//! The declaration writes the field's result type beside its row. When that
//! type is itself a declared record, the answer's own row-declared fields are
//! bounded by their rows whichever function the field held, so a chain of such
//! calls (`res.status(404).send(text)`) is proven link by link.
use super::field_rows::FieldInstance;
use super::{HashMap, Index, Shared, Value};
use crate::ty::Type;

impl Index<'_> {
    /// The answer of the function `field` of `owner` declares: a value of
    /// unknown contents that belongs to the declared record it names. `None`
    /// when the field answers anything else, or a generic record, whose
    /// instance the written type alone does not fix.
    pub(super) fn row_return(&self, owner: &FieldInstance, field: &str) -> Option<Shared<Value>> {
        let declared = self.field_rows.declared(&owner.name, field)?;
        let Type::Fun { ret, .. } =
            crate::convert::type_name_to_type(&declared.ty, &HashMap::new())
        else {
            return None;
        };
        let Type::Con { name, args } = *ret else {
            return None;
        };
        let plain = args.is_empty() && self.field_rows.parameters.get(&name)?.is_empty();
        plain.then(|| {
            Shared::new(Value {
                field_owner: Some(FieldInstance {
                    name,
                    arguments: Vec::new(),
                }),
                ..Value::unknown_value()
            })
        })
    }
}
