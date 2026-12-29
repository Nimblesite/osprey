//! [CI-CODE-RULES] The steps that calls and assertions of a JSON syntax tree stand for.

use crate::flow::Step;
use crate::probes::{is_code, SEARCHES};
use crate::term::Term;
use crate::tree::{children, Dialect};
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
