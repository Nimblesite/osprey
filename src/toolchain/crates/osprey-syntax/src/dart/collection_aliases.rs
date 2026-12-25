//! [FLAVOR-DART-COLLECTION-ALIASES] A Dart collection is one object, whatever
//! names it has: `void fill(List<int> xs) { xs.add(1); }` changes the caller's
//! list. Here a collection is a value ([FLAVOR-DART-COLLECTION-WRITES]), so a
//! change made through one name never reaches another. A program that needs it
//! to is refused: a wrong answer nobody is told of is worse.
//!
//! This module says which names share a collection. A name starts to when it is
//! a parameter, is given a collection that has a name already, or is stored
//! somewhere (`out.add(row)`), and stops when it is given a new one (`row = []`).
//! What a call answers counts as new. `alias_scan` follows a body with it.
use super::ast::{DartArg, DartExpr};
use super::collection_writes::named;
use osprey_ast::Position;
use std::collections::BTreeMap;

/// Who else holds what a name holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shared {
    /// The caller, for a parameter.
    Caller,
    /// Another variable, field or collection.
    Name,
    /// Another collection holds the same items: `[...rows]`, `rows.toList()`.
    Items,
}

impl Shared {
    /// Why changing what `name` holds is refused.
    fn refusal(self, name: &str) -> String {
        match self {
            Self::Caller => format!(
                "changing `{name}` here would not change the caller's collection, as it does in \
                 Dart. Return the new collection, or change a copy, such as `[...{name}]`"
            ),
            Self::Name => format!(
                "changing `{name}` here would not change the other variable, field or collection \
                 that holds it, as it does in Dart. Use one name for it, or change a copy, such \
                 as `[...{name}]`"
            ),
            Self::Items => format!(
                "changing an item of `{name}` here would not change the other collection that \
                 holds the item, as it does in Dart. Change a copy of the item"
            ),
        }
    }
}

/// Messages by the line and column they are about.
type Notes = BTreeMap<(u32, u32), String>;

/// What a file does that some other name for the same collection would miss.
#[derive(Default)]
pub(super) struct Refused {
    /// Changes, each refused if what it changes proves to be a collection.
    pub(super) changes: Notes,
    /// Calls that give a collection to a function that changes it, each refused
    /// if the method is not a collection's own.
    pub(super) calls: Notes,
    /// What is refused whatever the types are.
    pub(super) always: Notes,
    /// The locals a `try` writes that something reads once it has thrown.
    pub(super) read_after: super::lost_writes::ReadAfter,
}

impl Refused {
    pub(super) fn change(&mut self, name: &str, how: Shared, pos: Position) {
        note(&mut self.changes, how.refusal(name), pos);
    }
}

pub(super) fn note(notes: &mut Notes, message: String, pos: Position) {
    drop(notes.insert((pos.line, pos.column), message));
}

pub(super) type Names = BTreeMap<String, Shared>;

/// Methods that keep an argument itself, not a copy of its items.
pub(super) const KEEPS: [&str; 3] = ["add", "insert", "fillRange"];
/// Methods that answer an item of their receiver.
const ITEM_OF: [&str; 6] = [
    "elementAt",
    "firstWhere",
    "lastWhere",
    "putIfAbsent",
    "reduce",
    "singleWhere",
];
/// Methods whose answer has the items of their receiver.
const SAME_ITEMS: [&str; 11] = [
    "cast",
    "followedBy",
    "skip",
    "skipWhile",
    "sublist",
    "take",
    "takeWhile",
    "toList",
    "toSet",
    "where",
    "whereType",
];

/// A name a scope binds, and who else holds what it does.
pub(super) type Bound = (String, Option<Shared>);

/// The names that share their collection here, and whether code gets here.
#[derive(Clone)]
pub(super) struct Point {
    pub(super) names: Names,
    pub(super) reached: bool,
}

impl Point {
    pub(super) fn start() -> Self {
        Self {
            names: Names::new(),
            reached: true,
        }
    }

    pub(super) fn join(&mut self, other: Self) {
        if !other.reached {
            return;
        }
        if !self.reached {
            *self = other;
            return;
        }
        merge(&mut self.names, other.names);
    }

    pub(super) fn share(&mut self, name: &str, how: Shared) {
        let _known = self.names.entry(name.to_owned()).or_insert(how);
    }

    /// `name = value` or `name ??= value`.
    pub(super) fn given(&mut self, name: &str, op: Option<&str>, value: &DartExpr) {
        let how = shares(value);
        if op.is_none() {
            self.set(name, how);
        } else if let Some(how) = how {
            self.share(name, how);
        }
        for part in answers(value) {
            let copied = copied_by(part)
                .into_iter()
                .map(|from| (from, Shared::Items));
            let sources = [(part, Shared::Name)].into_iter().chain(copied);
            let others = sources.filter_map(|(from, how)| Some((named(from)?, how)));
            for (source, how) in others.filter(|(source, _)| *source != name) {
                self.share(source, how);
            }
        }
    }

    pub(super) fn set(&mut self, name: &str, how: Option<Shared>) {
        let _before = match how {
            Some(how) => self.names.insert(name.to_owned(), how),
            None => self.names.remove(name),
        };
    }
}

pub(super) fn merge(names: &mut Names, more: Names) {
    for (name, how) in more {
        let _known = names.entry(name).or_insert(how);
    }
}

/// The names in `value`, which something keeps, share what they hold.
pub(super) fn kept(value: &DartExpr, at: &mut Point) {
    if shares(value) == Some(Shared::Name) {
        let names = answers(value).into_iter().filter_map(named);
        names.for_each(|name| at.share(name, Shared::Name));
    }
}

/// Whether the value of `expr` holds the values of its operands.
pub(super) fn holds_its_parts(expr: &DartExpr) -> bool {
    matches!(
        expr,
        DartExpr::List(..)
            | DartExpr::Map(..)
            | DartExpr::MapEntry { .. }
            | DartExpr::Record(..)
            | DartExpr::NamedRecord(..)
            | DartExpr::CollectionIf { .. }
    )
}

pub(super) fn bound_by(pattern: &super::ast::DartPattern) -> Vec<Bound> {
    let mut names = std::collections::BTreeSet::new();
    super::static_cells::collect_pattern_names(pattern, &mut names);
    names
        .into_iter()
        .map(|name| (name, Some(Shared::Name)))
        .collect()
}

/// The variable a write to `place` goes through, and whether it writes an item
/// of what that holds (`inside`).
pub(super) fn base_of(place: &DartExpr, inside: bool) -> (&DartExpr, bool) {
    match place {
        DartExpr::NullCheck(target, _) | DartExpr::Assign { target, .. } => base_of(target, inside),
        DartExpr::Index { target, .. } => base_of(target, true),
        DartExpr::Field { target, field } if field == "first" || field == "last" => {
            base_of(target, true)
        }
        DartExpr::Call { callee, .. } => match callee.as_ref() {
            DartExpr::Field { target, field } if field == "putIfAbsent" => base_of(target, true),
            _ => (place, inside),
        },
        _ => (place, inside),
    }
}

/// The parts of `value` one of which is its answer: `a` and `b` in `c ? a : b`.
pub(super) fn answers(value: &DartExpr) -> Vec<&DartExpr> {
    let parts: Vec<&DartExpr> = match value {
        DartExpr::NullCheck(inner, _)
        | DartExpr::Cast { expr: inner, .. }
        | DartExpr::Cascade { target: inner, .. }
        | DartExpr::Assign { value: inner, .. } => vec![inner],
        DartExpr::Ternary {
            then_expr,
            else_expr,
            ..
        } => vec![then_expr, else_expr],
        DartExpr::Binary {
            op, left, right, ..
        } if op == "??" => vec![left, right],
        DartExpr::SwitchExpr { arms, .. } => arms.iter().map(|arm| &arm.body).collect(),
        _ => return vec![value],
    };
    parts.into_iter().flat_map(answers).collect()
}

/// The collections whose items `value`, a new collection, has too.
pub(super) fn copied_by(value: &DartExpr) -> Vec<&DartExpr> {
    match value {
        DartExpr::Call { callee, args, .. } => copied(callee, args).into_iter().collect(),
        DartExpr::List(items, ..) | DartExpr::MapElements(items, _) => {
            let spread = items.iter().filter_map(|item| match item {
                DartExpr::Spread { value, .. } => Some(value.as_ref()),
                _ => None,
            });
            spread.collect()
        }
        _ => Vec::new(),
    }
}

/// Who else holds what `value` answers; `None` for a new collection.
pub(super) fn shares(value: &DartExpr) -> Option<Shared> {
    match value {
        DartExpr::Ident(_) | DartExpr::Field { .. } | DartExpr::Index { .. } => Some(Shared::Name),
        DartExpr::Call { callee, .. } if answers_item(callee) => Some(Shared::Name),
        DartExpr::Call { .. } | DartExpr::List(..) | DartExpr::MapElements(..) => {
            let shared = copied_by(value)
                .into_iter()
                .any(|from| shares(from).is_some());
            shared.then_some(Shared::Items)
        }
        _ => {
            let parts = answers(value);
            let own = |part: &&DartExpr| !std::ptr::eq(*part, value);
            parts.into_iter().filter(own).find_map(shares)
        }
    }
}

fn answers_item(callee: &DartExpr) -> bool {
    matches!(callee, DartExpr::Field { field, .. } if ITEM_OF.contains(&field.as_str()))
}

/// The collection whose items a call copies one by one.
fn copied<'e>(callee: &'e DartExpr, args: &'e [DartArg]) -> Option<&'e DartExpr> {
    let DartExpr::Field { target, field } = callee else {
        return None;
    };
    let literal = matches!(named(target), Some("List" | "Set" | "Map"));
    match (literal, field.as_str(), args) {
        (true, "of" | "from", [source, ..]) => Some(&source.value),
        (true, "filled", [_, item, ..]) => Some(&item.value),
        (false, method, _) if SAME_ITEMS.contains(&method) => Some(target),
        _ => None,
    }
}
