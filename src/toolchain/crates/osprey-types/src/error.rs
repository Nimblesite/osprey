//! Type errors as plain located messages — the CLI prints `file:line:col:
//! message`, identical to the syntax-error path.

use crate::ty::{names, Type};
use osprey_ast::Position;

/// How a call on a value that is not a function reads, after the value's type.
/// The effect checker reads it back to learn such a call was refused.
pub(crate) const NOT_CALLABLE: &str = " is not a function, so it cannot be called.";

/// A single type error with an optional source position.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeError {
    /// Human-readable description of what went wrong.
    pub message: String,
    /// Source location the error refers to, when known.
    pub position: Option<Position>,
}

impl TypeError {
    /// Create an error with a message but no associated position.
    pub(crate) fn new(message: impl Into<String>) -> TypeError {
        TypeError {
            message: readable(message),
            position: None,
        }
    }

    /// Create an error with a message anchored to a source position.
    pub fn at(message: impl Into<String>, position: Position) -> TypeError {
        TypeError {
            message: readable(message),
            position: Some(osprey_ast::written_position(position)),
        }
    }

    /// Attach a position if one is known and none is set yet.
    #[must_use]
    pub(crate) fn with_pos(mut self, position: Option<Position>) -> TypeError {
        if self.position.is_none() {
            self.position = position.map(osprey_ast::written_position);
        }
        self
    }

    /// Build an error for two types that fail to unify. A `Result` or an
    /// `Option` met where its own payload was expected, as programs written
    /// against the HTTP externs' old `int` returns or a Dart `T?` read as `T`
    /// do, names how to decode it ([FAILURE-EXPLICIT]).
    #[must_use]
    pub(crate) fn mismatch(a: &Type, b: &Type) -> TypeError {
        TypeError::mismatch_with(
            a,
            b,
            &match payload_of(b, a) {
                Some((names::RESULT, payload)) => format!(
                    "Decode the `Result` with `match` or `?:` before using it as `{payload}`."
                ),
                Some((wrapper, payload)) => {
                    format!("Decode the `{wrapper}` with `match` before using it as `{payload}`.")
                }
                None => "Change one side so both have the same type.".to_owned(),
            },
        )
    }

    /// A constructor `name` no type declares, and what `follows` from that
    /// where it was written.
    #[must_use]
    pub(crate) fn unknown_constructor(name: &str, follows: &str) -> TypeError {
        TypeError::new(format!(
            "`{name}` is not a known constructor{follows}. Check its spelling, or declare a type with the variant `{name}`."
        ))
    }

    /// Two types that fail to unify, with the fix that suits this mismatch.
    #[must_use]
    pub(crate) fn mismatch_with(a: &Type, b: &Type, remedy: &str) -> TypeError {
        TypeError::new(format!("The types `{a}` and `{b}` do not match. {remedy}"))
    }

    /// An anonymous record met the declared record `name` with its fields
    /// [TYPE-RECORD-ANON]; the declared side reads as its name (#405, #503).
    #[must_use]
    pub(crate) fn anonymous_record(a: &Type, b: &Type, name: &str) -> TypeError {
        let shown = |t: &Type| match t {
            Type::Record { name: declared, .. } if declared == name => Type::prim(name),
            _ => t.clone(),
        };
        TypeError::mismatch_with(&shown(a), &shown(b), &format!(
            "A record literal without a type stays anonymous, so write `{name} {{ ... }}` or annotate the binding `: {name}`. [TYPE-RECORD-ANON]"
        ))
    }

    /// A generic `kind` (function, type, constructor, effect) written with the
    /// wrong number of type arguments.
    #[must_use]
    pub(crate) fn type_arguments(kind: &str, name: &str, expected: usize, got: usize) -> TypeError {
        let given = if got == 1 { "was" } else { "were" };
        TypeError::new(format!(
            "The {kind} `{name}` takes {}, but {got} {given} given. Pass exactly {expected}.",
            counted(expected, "type argument")
        ))
    }

    /// Build an error for a call whose argument count differs from the function's.
    #[must_use]
    pub(crate) fn arity(expected: usize, got: usize) -> TypeError {
        TypeError::new(format!(
            "This call passes {}, but the function takes {expected}. Pass exactly {expected}.",
            counted(got, "argument")
        ))
    }

    /// A call that names a parameter which `function` does not have.
    #[must_use]
    pub(crate) fn unknown_argument(
        function: &str,
        argument: &str,
        parameters: &[String],
    ) -> TypeError {
        let known = parameters.iter().map(|name| format!("`{name}`"));
        let known = known.collect::<Vec<_>>().join(", ");
        TypeError::new(match parameters {
            [] => format!(
                "`{function}` takes no arguments, but this call passes `{argument}`. Remove it."
            ),
            [_] => format!("`{function}` has no parameter `{argument}`. Its parameter is {known}."),
            _ => format!("`{function}` has no parameter `{argument}`. Its parameters are {known}."),
        })
    }

    /// A call that names some of its arguments and not the others.
    #[must_use]
    pub(crate) fn partly_named() -> TypeError {
        TypeError::new("This call names only some of its arguments. Name all of them, or none.")
    }

    /// A call that gives one parameter of `function` two values.
    #[must_use]
    pub(crate) fn repeated_argument(function: &str, argument: &str) -> TypeError {
        TypeError::new(format!(
            "This call passes `{argument}` to `{function}` twice. Pass it once."
        ))
    }

    /// Build an error for a type that recursively contains itself (occurs check).
    #[must_use]
    pub(crate) fn recursive(whole: &Type) -> TypeError {
        TypeError::new(format!(
            "This value's type would have to contain itself, inside `{whole}`. Give the recursive value a named type."
        ))
    }
}

/// `wanted` when `result` is a `Result` whose success type is exactly it.
fn payload_of<'t>(found: &Type, wanted: &'t Type) -> Option<(&'static str, &'t Type)> {
    let Type::Con { name, args } = found else {
        return None;
    };
    let wrapper = [names::RESULT, names::OPTION]
        .into_iter()
        .find(|wrapper| name == wrapper)?;
    (args.first() == Some(wanted)).then_some((wrapper, wanted))
}

/// Restore source names in a message before it is stored.
///
/// A declaration inside a namespace reaches the checker under the flat linkage
/// name project assembly gave it, so a diagnostic naming a function would
/// otherwise read `__osp_4x62616e6b_5x7365727665` instead of `bank::serve`.
/// Doing this once at construction covers every consumer — CLI, LSP, tests.
fn readable(message: impl Into<String>) -> String {
    match osprey_ast::symbol::demangle_message(&message.into()) {
        std::borrow::Cow::Borrowed(text) => text.to_owned(),
        std::borrow::Cow::Owned(text) => text,
    }
}

/// `count` followed by `noun`, pluralised in plain English: "1 argument", "2 arguments".
fn counted(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_anchors_to_a_position_and_with_pos_keeps_first() {
        let pos = Position { line: 3, column: 7 };
        let e = TypeError::at("boom", pos);
        assert_eq!(e.message, "boom");
        assert_eq!(e.position, Some(pos));
        // `with_pos` is a no-op once a position is set.
        let other = Position { line: 9, column: 1 };
        let e = e.with_pos(Some(other));
        assert_eq!(e.position, Some(pos));
        // `new` has no position; `with_pos` then fills it.
        let filled = TypeError::new("x").with_pos(Some(other));
        assert_eq!(filled.position, Some(other));
    }
}
