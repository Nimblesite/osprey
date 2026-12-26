//! What `dart:core`, `dart:async`, `dart:collection` and `dart:convert` do
//! that Osprey has no answer for yet ([FLAVOR-DART-CORE]). Each is refused
//! where a program asks for it, with what to write instead: an answer that is
//! made up would be a wrong one.
use super::lower::Lowerer;
use osprey_ast::{Expr, Position};

/// The types nothing can be asked of, or only what is not listed: the types,
/// the members refused (none listed: all of them) and what to write instead.
type Unsupported = (
    &'static [&'static str],
    &'static [&'static str],
    &'static str,
);

const MEMBERS: [Unsupported; 5] = [
    (
        &["RegExp", "RegExpMatch"],
        &[],
        "Look for text with `contains`, `indexOf` or `split` instead",
    ),
    (
        &["Stream", "StreamController", "StreamSubscription"],
        &[],
        "Keep the values in a `List` and read them with a `for` loop",
    ),
    (
        &["Completer"],
        &["complete", "completeError", "future"],
        "Return the value from an `async` function instead",
    ),
    (
        &["Future"],
        &["catchError", "onError", "whenComplete", "timeout"],
        "Put the `await` in a `try` instead",
    ),
    (
        &["Iterator"],
        &["moveNext"],
        "Read the values with a `for` loop instead",
    ),
];

/// The classes no object can be made of, with what to write instead.
const CLASSES: [(&str, &str); 2] = [
    ("Expando", "Keep the values in a field or a `Map` instead"),
    (
        "SplayTreeMap",
        "Use a `Map` and read its keys from a sorted `List`",
    ),
];

/// Whether an object made by `class(…)` has members refused here, so that its
/// type has to be known.
pub(super) fn is_known_class(class: &str) -> bool {
    MEMBERS.iter().any(|(owners, ..)| owners.contains(&class))
}

impl Lowerer<'_> {
    /// Refuses `member` of a value of the core type `owner` when nothing here
    /// can do what Dart does.
    pub(super) fn refuse_unsupported(
        &mut self,
        owner: &str,
        member: &str,
        pos: Position,
    ) -> Option<Expr> {
        let refused = |(owners, members, _): &&Unsupported| {
            owners.contains(&owner) && (members.is_empty() || members.contains(&member))
        };
        let (.., instead) = MEMBERS.iter().find(refused)?;
        let problem = format!("`{owner}.{member}` is not supported yet. {instead}");
        Some(self.refuse(&problem, pos))
    }

    /// Refuses to make an object of the core class `class` when nothing here
    /// can do what it does.
    pub(super) fn refuse_unsupported_class(&mut self, class: &str, pos: Position) -> Option<Expr> {
        let (_, instead) = CLASSES.iter().find(|(name, _)| *name == class)?;
        let problem = format!("`{class}` is not supported yet. {instead}");
        Some(self.refuse(&problem, pos))
    }
}
