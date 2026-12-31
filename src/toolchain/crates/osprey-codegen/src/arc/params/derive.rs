//! New versions of a collection made out of a binding [MEM-OWNERSHIP-STATIC-SHARING].
use super::named_callee;
use osprey_ast::{AstNode, Expr};

/// The collection builtins whose first argument is the source of a new version
/// [MEM-OWNERSHIP-STATIC-SHARING].
const DERIVING: [&str; 11] = [
    "listAppend",
    "listDrop",
    "listTake",
    "listSlice",
    "listPrepend",
    "listReverse",
    "listSort",
    "listConcat",
    "mapSet",
    "mapRemove",
    "mapMerge",
];

/// The builtins a loop reads a kept list or text with, through a cursor.
const READING: [&str; 2] = ["listGet", "byteAt"];

/// Whether `body` makes a new version out of the binding `name` and never reads
/// it by position. A loop that passes such an owned parameter on moves it from
/// round to round, so that the last round can write into it in place. One that
/// is read by position stays where it is, for the reads' cursor.
pub(crate) fn only_derived_from(body: &Expr, name: &str) -> bool {
    given_first_to(AstNode::Expression(body), name, &DERIVING)
        && !given_first_to(AstNode::Expression(body), name, &READING)
}

/// Whether a call under `node` gives the binding `name` first to one of `builtins`.
fn given_first_to(node: AstNode<'_>, name: &str, builtins: &[&str]) -> bool {
    let here = match node {
        AstNode::Expression(Expr::Call {
            function,
            arguments,
            ..
        }) => {
            matches!(named_callee(function), Some(Expr::Identifier(callee)) if builtins.contains(&callee.as_str()))
                && arguments.first().is_some_and(|first| is_named(first, name))
        }
        _ => false,
    };
    let mut found = here;
    node.for_each_child(|child| found = found || given_first_to(child, name, builtins));
    found
}

/// Whether `e` is the binding `name` itself.
pub(super) fn is_named(e: &Expr, name: &str) -> bool {
    matches!(e, Expr::Identifier(found) if found == name)
}

/// Whether a call of `function` derives a collection that keeps `name`, one of
/// its `arguments`.
pub(super) fn derives(function: &Expr, arguments: &[Expr], name: &str) -> bool {
    // Every argument is kept by the new version but a removed key.
    let kept = match named_callee(function) {
        Some(Expr::Identifier(callee)) if callee == "mapRemove" => 1,
        Some(Expr::Identifier(callee)) if DERIVING.contains(&callee.as_str()) => arguments.len(),
        _ => 0,
    };
    let mut kept = arguments.iter().take(kept);
    kept.any(|argument| is_named(argument, name))
}
