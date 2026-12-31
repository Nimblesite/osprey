//! [CI-CODE-RULES] The steps that calls and assertions of a JSON syntax tree stand for.

use crate::flow::{Names, Step};
use crate::probes::{is_code, SEARCHES};
use crate::term::Term;
use crate::tree::{children, names, Dialect};
use serde_json::Value;

/// How often `node` searches a text for code, functions inside it included.
pub(super) fn probes(dialect: &impl Dialect, node: &Value) -> u64 {
    let own = dialect.call(node).map_or(0, |(path, args)| {
        let searches = path
            .last()
            .is_some_and(|name| SEARCHES.contains(&name.as_str()));
        let pieces = args.iter().filter(|arg| is_piece(dialect, arg)).count();
        if searches {
            u64::try_from(pieces).unwrap_or(u64::MAX)
        } else {
            0
        }
    });
    children(node)
        .map(|child| probes(dialect, child))
        .fold(own, u64::saturating_add)
}

fn is_piece(dialect: &impl Dialect, arg: &Value) -> bool {
    let quoted = matches!(dialect.literal(arg), Some(Term::Literal(text)) if is_code(&text));
    quoted
        || arg
            .pointer("/regex/pattern")
            .and_then(Value::as_str)
            .is_some_and(is_code)
}

/// The steps of each child of `node`, by `lower`.
pub(super) fn all<'v>(
    nodes: impl Iterator<Item = &'v Value>,
    lower: impl FnMut(&'v Value) -> Vec<Step>,
) -> Vec<Step> {
    nodes.flat_map(lower).collect()
}

/// The step that gives the names in `to` a value made of the ones in `from`.
pub(super) fn sets(dialect: &impl Dialect, to: &Value, from: &Value) -> Step {
    Step::Sets(names(dialect, to), names(dialect, from))
}

/// The names in all of `nodes`.
pub(super) fn all_names<'v>(
    dialect: &impl Dialect,
    nodes: impl IntoIterator<Item = &'v Value>,
) -> Names {
    let nodes = nodes.into_iter();
    nodes.flat_map(|node| names(dialect, node)).collect()
}

/// The steps of what a call is given, where a function in it is only handed on.
pub(super) fn handed(steps: Vec<Step>) -> Vec<Step> {
    let one = |step| match step {
        Step::Closure(inner) => Step::Handed(inner),
        other => other,
    };
    steps.into_iter().map(one).collect()
}
