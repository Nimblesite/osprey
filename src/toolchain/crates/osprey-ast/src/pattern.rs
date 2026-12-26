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

    /// Every name the pattern binds, anywhere in it. A constructor's field names
    /// bind only in its shorthand form (`Point { x, y }`); with sub-patterns the
    /// fields name slots (`Box { spin: 0 }` binds nothing).
    #[must_use]
    pub fn bound_names(&self) -> Vec<String> {
        match self {
            Self::Constructor {
                fields,
                sub_patterns,
                ..
            } if sub_patterns.is_empty() => fields.clone(),
            Self::Constructor { sub_patterns, .. } => {
                sub_patterns.iter().flat_map(Self::bound_names).collect()
            }
            Self::Structural { fields, .. } => fields
                .iter()
                .flat_map(|(_, slot)| slot.bound_names())
                .collect(),
            Self::List { elements, rest } => elements
                .iter()
                .flat_map(Self::bound_names)
                .chain(tail_binder(rest.as_deref()).map(str::to_owned))
                .collect(),
            Self::Or(alternatives) => alternatives.iter().flat_map(Self::bound_names).collect(),
            other => [other.slot_binder()]
                .into_iter()
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect(),
        }
    }

    /// Whether the pattern matches every value: a binding or `_`.
    #[must_use]
    pub fn is_irrefutable(&self) -> bool {
        matches!(self, Self::Wildcard) || !self.slot_binder().is_empty()
    }
}

/// The name `...rest` binds: none for `..._`, which only says that more may follow.
#[must_use]
pub fn tail_binder(rest: Option<&str>) -> Option<&str> {
    rest.filter(|name| *name != "_")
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
