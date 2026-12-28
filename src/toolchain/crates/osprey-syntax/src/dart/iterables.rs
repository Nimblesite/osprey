//! [FLAVOR-DART-SHOW] The lazy iterables that lists, sets and maps give, such
//! as `m.values` and `l.map(f)`: their types, and their text `(a, b)`, which
//! is not a list's.
use super::ast::{DartArg, DartExpr, DartType};
use super::lower::Lowerer;
use super::lower_context::named_dart_type;
use super::lower_forms::positional_call;
use super::stdlib_methods::list_element_of;
use osprey_ast::{Expr, Position};

pub(super) const LONG: &str =
    "UnimplementedError: the text of an iterable of 80 characters or more, which Dart shortens";
const UNKNOWN: &str = "The text of this `Iterable` depends on what made it, which is not known here. Call `toList()` on it first";

pub(super) fn iterable_of(element: DartType) -> DartType {
    DartType::Named {
        name: "Iterable".to_owned(),
        args: vec![element],
        pos: Position::default(),
    }
}

/// Whether `ty` is an `Iterable` that no one wrote, so what it types is lazy. A
/// written one also types a list.
fn is_known_lazy(ty: &DartType) -> bool {
    matches!(ty, DartType::Named { name, pos, .. } if name == "Iterable" && *pos == Position::default())
}

/// Whether a text of a `ty` shows an iterable that may be a list.
fn may_hold_list(ty: &DartType) -> bool {
    match ty.non_nullable() {
        DartType::Named { name, args, .. } => match name.as_str() {
            "Iterable" if !is_known_lazy(ty.non_nullable()) => true,
            "Iterable" | "List" | "Set" | "Map" => args.iter().any(may_hold_list),
            _ => false,
        },
        _ => false,
    }
}

/// `ty`, the type of the first of several values, as the type of them all:
/// where one is lazy, another may be a list.
pub(super) fn among(ty: DartType, others: impl IntoIterator<Item = Option<DartType>>) -> DartType {
    let lazy = |other: Option<DartType>| other.as_ref().is_some_and(is_known_lazy);
    if !is_known_lazy(&ty) || others.into_iter().all(lazy) {
        return ty;
    }
    let DartType::Named { name, args, .. } = ty else {
        return ty;
    };
    let pos = Position { line: 1, column: 0 };
    DartType::Named { name, args, pos }
}

/// Members of a list or a set that give a lazy iterable of its own elements.
fn is_view_of_elements(member: &str) -> bool {
    matches!(
        member,
        "reversed" | "take" | "skip" | "takeWhile" | "skipWhile" | "followedBy" | "where"
    )
}

/// Whether `expr` asks for a lazy iterable, so that its text is `(a, b)`.
pub(super) fn is_lazy(expr: &DartExpr) -> bool {
    match expr {
        DartExpr::Field { field, .. } => {
            matches!(field.as_str(), "keys" | "values" | "entries" | "reversed")
        }
        DartExpr::Call { callee, .. } => matches!(callee.as_ref(), DartExpr::Field { field, .. }
            if is_view_of_elements(field) || matches!(field.as_str(), "map" | "expand" | "whereType")),
        _ => false,
    }
}

impl Lowerer<'_> {
    /// The type of `owner.member` where it is a lazy iterable of the elements
    /// of `owner`.
    pub(super) fn view_type(owner: &DartType, member: &str) -> Option<DartType> {
        let element = list_element_of(owner)?;
        is_view_of_elements(member).then(|| iterable_of(element.clone()))
    }

    /// The type of what a call makes with a function it is given.
    pub(super) fn made_with_function(
        &self,
        callee: &DartExpr,
        type_args: &[DartType],
        args: &[DartArg],
    ) -> Option<DartType> {
        if matches!(callee, DartExpr::Lambda { .. }) {
            return self.answer_type(callee, &[]);
        }
        let DartExpr::Field { target, field } = callee else {
            return None;
        };
        let written = type_args.first().cloned();
        if matches!(target.as_ref(), DartExpr::Ident(name) if name == "List") {
            let element = written.or_else(|| match field.as_str() {
                "generate" => {
                    let index = named_dart_type("int", Position::default());
                    self.answer_type(&args.last()?.value, &[index])
                }
                "filled" => self.expression_type_hint(&args.get(1)?.value),
                _ => None,
            })?;
            return matches!(field.as_str(), "generate" | "filled")
                .then(|| super::built::list_of(element));
        }
        let owner = self.expression_type_hint(target)?;
        let given = list_element_of(&owner)?.clone();
        let answer = || self.answer_type(&args.last()?.value, &[given]);
        let element = match field.as_str() {
            "map" => written.or_else(answer),
            "expand" => written.or_else(|| list_element_of(&answer()?).cloned()),
            _ => None,
        };
        element.map(iterable_of)
    }

    /// Refuses the text of a collection that holds an iterable which may be a
    /// list, where the program shows it.
    pub(super) fn refuse_unknown_iterable(&mut self, ty: &DartType) -> Option<Expr> {
        may_hold_list(ty).then(|| self.refuse(UNKNOWN, self.statement_position()))
    }

    /// The text of `expr`, an iterable.
    pub(super) fn show_iterable(&mut self, expr: &DartExpr, ty: &DartType) -> Option<Expr> {
        let element = list_element_of(ty)?;
        let text = self.show_items(expr, element, ("(", ")"), Position::default());
        self.raises_null_check = true;
        let short = positional_call("dartShortText", vec![text]);
        Some(super::nullable::checked_result(short, LONG, None))
    }
}
