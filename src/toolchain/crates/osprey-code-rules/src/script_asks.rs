//! [CI-CODE-RULES] What the assertions of TypeScript's libraries ask.

use crate::flow::{Claim, Step};
use crate::script::{field, kind, Script};
use crate::term::{differ, holds, same, Term};
use crate::tree::Dialect;
use serde_json::Value;

/// What `assert.name(…)` asks.
pub(super) fn asserted(name: &str, terms: &[Term]) -> Step {
    match (name, terms) {
        ("fail", _) => Step::Throw,
        ("ok" | "assert" | "isTrue", [first, ..]) if truthy(first) => Step::Hollow,
        ("ok" | "assert" | "isTrue", [first, ..]) => holds(first),
        ("closeTo" | "approximately", [a, b, off, ..]) => {
            Step::Asks(Claim::of(&[a, b, off], true).within(a, true, off))
        }
        (name, [a, b, ..]) if name.starts_with("not") => differ(a, b),
        (_, [a, b, ..]) => same(a, b),
        _ => Step::Asks(Claim::of(&terms.iter().collect::<Vec<_>>(), false)),
    }
}

fn truthy(term: &Term) -> bool {
    matches!(term, Term::Literal(text) if !matches!(text.as_str(), "" | "0" | "null"))
}

/// The value inside `expect(value).not.toBe(…)`; none for `expect(value)` alone, which asks nothing.
pub(super) fn expected_of(node: &Value) -> Option<&Value> {
    let mut object = field(field(node, "callee"), "object");
    while kind(object) == "MemberExpression" {
        object = field(object, "object");
    }
    let (path, args) = Script.call(object)?;
    let expects = path.first().is_some_and(|name| name.starts_with("expect"));
    if expects {
        args.first().copied()
    } else {
        expected_of(object)
    }
}

/// The operator that a matcher stands for.
fn compared(matcher: &str) -> Option<&'static str> {
    match matcher {
        "toBeLessThan" => Some("<"),
        "toBeLessThanOrEqual" => Some("<="),
        "toBeGreaterThan" => Some(">"),
        "toBeGreaterThanOrEqual" => Some(">="),
        _ => None,
    }
}

/// What `expect(actual).matcher(wanted)` asks.
pub(super) fn matched(matcher: &str, negated: bool, actual: &Term, wanted: Option<&Term>) -> Step {
    match wanted {
        Some(wanted) if negated => differ(actual, wanted),
        Some(wanted) if matches!(matcher, "toBe" | "toEqual" | "toStrictEqual") => {
            same(actual, wanted)
        }
        _ if actual.is_closed() || actual.holds() => Step::Hollow,
        Some(wanted) if compared(matcher).is_some() => {
            let sides = (actual.clone(), wanted.clone());
            let term = compared(matcher).and_then(|op| Term::between(op, sides.0, sides.1));
            holds(&term.unwrap_or(Term::Bool(false)))
        }
        _ => {
            let matcher = Term::Literal(matcher.to_owned());
            let all: Vec<&Term> = [actual, &matcher].into_iter().chain(wanted).collect();
            Step::Asks(Claim::of(&all, false))
        }
    }
}
