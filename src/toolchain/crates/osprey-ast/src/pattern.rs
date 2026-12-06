//! Match and select patterns.

use crate::Pattern;
impl Pattern {
    /// The name a slot binds directly: a binding's name, or `""` for `_` or a
    /// pattern that tests its value ([PATTERN-NESTED]). A capitalised bare
    /// name is a payload-free variant, so it tests rather than binds.
    #[must_use]
    pub fn slot_binder(&self) -> &str {
        match self {
            Self::Binding(name) if !names_variant(name) => name,
            Self::TypeAnnotated { name, .. } => name,
            _ => "",
        }
    }

    /// Whether the pattern matches every value: a binding or `_`.
    #[must_use]
    pub fn is_irrefutable(&self) -> bool {
        matches!(self, Self::Wildcard) || !self.slot_binder().is_empty()
    }
}

fn names_variant(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_uppercase)
}

/// A row's `(field, binder)` pairs, each slot's direct binder or `""`.
#[must_use]
pub fn row_binders(fields: &[(String, Pattern)]) -> Vec<(String, String)> {
    fields
        .iter()
        .map(|(field, slot)| (field.clone(), slot.slot_binder().to_owned()))
        .collect()
}
