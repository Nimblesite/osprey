//! How the body of a loop spells the key or the item it is at
//! ([FLAVOR-DART-CHANGED-WHILE-LOOPING]).
use super::ast::{DartArg, DartExpr, DartForIn, DartParam};

/// Views that show the keys of a map they are made of, each by its own name.
const SOME: [&str; 5] = ["reversed", "skip", "skipWhile", "take", "where"];

/// How a loop's body spells a key that the map has, or the index of the item it is at.
pub(super) enum Key {
    /// `k`, in `for (final k in m.keys)`.
    Name(String),
    /// `e.key`, in `for (final e in m.entries)`.
    Entry(String),
}

impl Key {
    pub(super) fn of_each(each: &DartForIn) -> Option<Self> {
        match &each.index {
            Some(index) => Some(Self::Name(index.name.clone())),
            None => Self::of_item(&each.variable, &each.iterable),
        }
    }

    /// The same where `variable` is each item of `iterable`.
    pub(super) fn of_item(variable: &DartParam, iterable: &DartExpr) -> Option<Self> {
        let name = variable.name.clone();
        match shown(iterable)? {
            "keys" => Some(Self::Name(name)),
            "entries" => Some(Self::Entry(name)),
            _ => None,
        }
    }

    /// The first parameter of what `forEach` of a map calls. Those of `reduce` and `sort` are items.
    pub(super) fn of_callback(name: &str, args: &[DartArg]) -> Option<Self> {
        match args {
            _ if matches!(name, "reduce" | "sort") => None,
            [DartArg {
                value: DartExpr::Lambda { params, .. },
                ..
            }] if params.len() == 2 => params.first().map(|key| Self::Name(key.name.clone())),
            _ => None,
        }
    }

    /// The variable that `index` reads, if that spells this key.
    pub(super) fn spelled_by<'e>(&self, index: &'e DartExpr) -> Option<&'e str> {
        match (self, index) {
            (Self::Name(name), DartExpr::Ident(own)) => (own == name).then_some(own),
            (Self::Entry(name), DartExpr::Field { target, field }) if field == "key" => {
                match &**target {
                    DartExpr::Ident(own) => (own == name).then_some(own),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// The member of a map that `iterable` shows, all of it or some.
fn shown(iterable: &DartExpr) -> Option<&str> {
    match iterable {
        DartExpr::Field { target, field } if SOME.contains(&field.as_str()) => shown(target),
        DartExpr::Field { field, .. } => Some(field),
        DartExpr::Call { callee, .. } => match &**callee {
            DartExpr::Field { target, field } if SOME.contains(&field.as_str()) => shown(target),
            _ => None,
        },
        _ => None,
    }
}

/// Whether a loop over `iterable` goes over the keys of a map.
pub(super) fn goes_by_keys(iterable: &DartExpr) -> bool {
    shown(iterable) == Some("keys")
}
