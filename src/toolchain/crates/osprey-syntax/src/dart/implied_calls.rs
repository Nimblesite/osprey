//! The calls that Dart makes where the program writes none
//! ([FLAVOR-DART-OPERATOR-CALLS]): an operator is a method of the object on its
//! left, and a text asks each object in it for its `toString()`. Whatever
//! follows calls asks here for these.
use super::ast::{DartArg, DartExpr, DartInterpPart, DartStmt};
use super::collection_ops::Kind;
use super::operators::{INDEX_GET, INDEX_SET};

pub(super) const GET: &str = "operator []";
pub(super) const SET: &str = "operator []=";
pub(super) const TEXT: &str = "toString";
pub(super) const EQUAL: &str = "operator ==";
/// What the library asks of two values to tell whether they are the same.
pub(super) const SAME: [&str; 2] = [EQUAL, "hashCode"];
const ORDER: [&str; 1] = ["compareTo"];

/// Members of the library's own classes that ask what is in their receiver for
/// a text, and those that ask what they are given.
const SHOW_ITEMS: [&str; 2] = ["join", TEXT];
const SHOW_GIVEN: [&str; 3] = ["write", "writeAll", "writeln"];
/// Those that look for one value among others.
const LOOK_FOR: [&str; 16] = [
    "add",
    "addAll",
    "contains",
    "containsAll",
    "containsKey",
    "containsValue",
    "difference",
    "indexOf",
    "intersection",
    "lastIndexOf",
    "remove",
    "removeAll",
    "retainAll",
    "toSet",
    "union",
    "update",
];

/// A call that the program does not write.
pub(super) struct Implied<'e> {
    /// The object it is made on, or a collection with that object in it. A plain
    /// name that an assignment is to stands in no expression.
    pub(super) on: Option<&'e DartExpr>,
    /// The method, as Dart spells it.
    pub(super) method: String,
}

/// How Dart spells the method that a class declares as `name`.
pub(super) fn dart_name(name: &str) -> &str {
    match name {
        INDEX_GET => GET,
        INDEX_SET => SET,
        _ => name,
    }
}

/// The method that `left op right` calls, for an operator that a class can have.
pub(super) fn operator(op: &str) -> Option<String> {
    match op {
        "!=" => Some(EQUAL.to_owned()),
        "&&" | "||" | "??" | "===" | "!==" => None,
        _ => Some(format!("operator {op}")),
    }
}

/// The method that `op operand` calls.
pub(super) fn unary(op: &str) -> Option<&'static str> {
    match op {
        "-" => Some("operator unary-"),
        "~" => Some("operator ~"),
        _ => None,
    }
}

/// What the member of a library class asks of the objects it goes over.
pub(super) struct Asked {
    pub(super) methods: &'static [&'static str],
    /// Whether it asks those in its receiver, and those it is given.
    pub(super) receiver: bool,
    pub(super) given: bool,
}

/// What the member `name` of the library asks.
pub(super) fn by_library(name: &str, args: &[DartArg]) -> Option<Asked> {
    let (methods, receiver, given): (&[&str], _, _) = match name {
        "sort" if args.is_empty() => (&ORDER, true, false),
        _ if SHOW_ITEMS.contains(&name) => (&[TEXT], true, false),
        _ if SHOW_GIVEN.contains(&name) => (&[TEXT], false, true),
        _ if LOOK_FOR.contains(&name) => (&SAME, true, true),
        _ => return None,
    };
    Some(Asked {
        methods,
        receiver,
        given,
    })
}

/// Whether the function `name` of the library shows what it is given.
pub(super) fn is_shown_by(name: &str) -> bool {
    matches!(name, "print" | "StringBuffer")
}

/// The calls that running `expr` makes itself, without those of what is in it.
pub(super) fn implied(expr: &DartExpr) -> Vec<Implied<'_>> {
    match expr {
        DartExpr::Binary {
            op, left, right, ..
        } if !is_null(right) => operator(op).map(|op| on(left, &op)).into_iter().collect(),
        DartExpr::Unary { op, operand } => {
            unary(op).map(|op| on(operand, op)).into_iter().collect()
        }
        DartExpr::Index { target, .. } => vec![on(target, GET)],
        DartExpr::Assign { target, op, .. } => written(target, op.as_deref()),
        DartExpr::Interpolated(parts) => {
            let shown = parts.iter().filter_map(shown);
            shown.map(|shown| on(shown, TEXT)).collect()
        }
        DartExpr::Call { callee, args, .. } => called(callee, args),
        _ => told_apart(expr),
    }
}

/// What the new set or map `expr` asks of its items or keys.
fn told_apart(expr: &DartExpr) -> Vec<Implied<'_>> {
    match expr {
        DartExpr::List(items, _, Some(ty)) if Kind::of(ty) == Some(Kind::Set) => {
            items.iter().flat_map(same).collect()
        }
        DartExpr::Map(entries, ..) => entries.iter().flat_map(|(key, _)| same(key)).collect(),
        _ => Vec::new(),
    }
}

/// The same for a statement, without its expressions.
pub(super) fn implied_by(stmt: &DartStmt) -> Vec<Implied<'_>> {
    match stmt {
        DartStmt::MemberAssign { target, op, .. } => written(target, op.as_deref()),
        DartStmt::Assign { op, .. } => {
            let method = op.as_deref().and_then(operator);
            let call = method.map(|method| Implied { on: None, method });
            call.into_iter().collect()
        }
        _ => Vec::new(),
    }
}

fn on<'e>(on: &'e DartExpr, method: &str) -> Implied<'e> {
    Implied {
        on: Some(on),
        method: method.to_owned(),
    }
}

/// What asks whether `value` is there already.
fn same(value: &DartExpr) -> [Implied<'_>; 2] {
    SAME.map(|method| on(value, method))
}

/// What `target op= value` calls.
fn written<'e>(target: &'e DartExpr, op: Option<&str>) -> Vec<Implied<'e>> {
    let operator = op.and_then(operator);
    let mut calls: Vec<_> = operator.map(|op| on(target, &op)).into_iter().collect();
    if let DartExpr::Index { target, .. } = target {
        let both = op.map(|_| GET).into_iter().chain([SET]);
        calls.extend(both.map(|method| on(target, method)));
    }
    calls
}

fn called<'e>(callee: &'e DartExpr, args: &'e [DartArg]) -> Vec<Implied<'e>> {
    let (receiver, asked) = match callee {
        DartExpr::Ident(name) if is_shown_by(name) => (None, by_library("write", args)),
        DartExpr::Field { target, field } => (Some(target.as_ref()), by_library(field, args)),
        _ => return Vec::new(),
    };
    let Some(asked) = asked else {
        return Vec::new();
    };
    let receiver = receiver.filter(|_| asked.receiver);
    let given = args.iter().filter(|_| asked.given).map(|arg| &arg.value);
    let values = receiver.into_iter().chain(given);
    values
        .flat_map(|value| asked.methods.iter().map(move |method| on(value, method)))
        .collect()
}

fn shown(part: &DartInterpPart) -> Option<&DartExpr> {
    match part {
        DartInterpPart::Expr(shown) => Some(shown),
        DartInterpPart::Text(_) => None,
    }
}

/// Whether `expr` is null, which nothing is asked to compare itself with.
const fn is_null(expr: &DartExpr) -> bool {
    matches!(expr, DartExpr::Null)
}

/// Whether `expr` is written out as a number, a text or the like, whose methods
/// are not the program's.
pub(super) const fn is_written_out(expr: &DartExpr) -> bool {
    matches!(
        expr,
        DartExpr::Int(_)
            | DartExpr::Float(_)
            | DartExpr::Bool(_)
            | DartExpr::Str(_)
            | DartExpr::Interpolated(_)
            | DartExpr::Null
            | DartExpr::Lambda { .. }
            | DartExpr::Is { .. }
    )
}
