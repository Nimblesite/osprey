//! [CI-CODE-RULES] Conditions, as far as it takes to see that one holds whatever the code does.

use crate::flow::{Claim, Names, Step};
use crate::limits::number;
use std::collections::HashMap;

/// A condition or a value in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Term {
    /// `true` or `false`.
    Bool(bool),
    /// Any other literal.
    Literal(String),
    /// Worked out from literals and the standard library alone: `String::new().len()`.
    Closed(String),
    /// The length of something, which is never below zero.
    Size(String),
    /// A negation.
    Not(Box<Self>),
    /// `==`
    Same(Box<Self>, Box<Self>),
    /// `!=`
    Differ(Box<Self>, Box<Self>),
    /// `<=`, and `>=` the other way round.
    AtMost(Box<Self>, Box<Self>),
    /// `<`, and `>` the other way round.
    Less(Box<Self>, Box<Self>),
    /// Both.
    And(Box<Self>, Box<Self>),
    /// Either.
    Or(Box<Self>, Box<Self>),
    /// Everything else, as its text.
    Text(String),
}

impl Term {
    /// The operator `op` between two terms, or none of the known ones.
    #[must_use]
    pub(crate) fn between(op: &str, left: Self, right: Self) -> Option<Self> {
        if let Some(sum) = Self::worked_out(op, &left, &right) {
            return Some(sum);
        }
        let (left, right) = (Box::new(left), Box::new(right));
        match op {
            "==" | "===" => Some(Self::Same(left, right)),
            "!=" | "!==" => Some(Self::Differ(left, right)),
            "<=" => Some(Self::AtMost(left, right)),
            ">=" => Some(Self::AtMost(right, left)),
            "<" => Some(Self::Less(left, right)),
            ">" => Some(Self::Less(right, left)),
            "&&" | "and" => Some(Self::And(left, right)),
            "||" | "or" => Some(Self::Or(left, right)),
            _ => None,
        }
    }

    /// The sum whose answer no code can change: `x - x`, `x / x` and `x * 0`.
    fn worked_out(op: &str, left: &Self, right: &Self) -> Option<Self> {
        let answer = match op {
            "-" if left == right => "0",
            "/" if left == right => "1",
            "*" if left.is_zero() || right.is_zero() => "0",
            _ => return None,
        };
        Some(Self::Literal(answer.to_owned()))
    }

    /// How far a term is from zero, where it is zero or one itself.
    pub(crate) fn size(self) -> Option<Self> {
        let plain = |text: &str| number(text).is_some_and(|number| number >= 0.0);
        matches!(&self, Self::Literal(text) if plain(text)).then_some(self)
    }

    /// The term `not condition`.
    #[must_use]
    pub(crate) fn negated(self) -> Self {
        Self::Not(Box::new(self))
    }

    /// Whether every part of it passes `test`.
    fn all(&self, test: impl Fn(&Self) -> bool + Copy) -> bool {
        match self {
            Self::Not(inner) => inner.all(test),
            Self::Same(a, b)
            | Self::Differ(a, b)
            | Self::AtMost(a, b)
            | Self::Less(a, b)
            | Self::And(a, b)
            | Self::Or(a, b) => a.all(test) && b.all(test),
            leaf => test(leaf),
        }
    }

    /// Whether it is written out in full.
    #[must_use]
    pub(crate) fn is_literal(&self) -> bool {
        self.all(|leaf| matches!(leaf, Self::Bool(_) | Self::Literal(_)))
    }

    /// Whether none of our code has a part in it.
    #[must_use]
    pub(crate) fn is_closed(&self) -> bool {
        self.all(|leaf| matches!(leaf, Self::Bool(_) | Self::Literal(_) | Self::Closed(_)))
    }

    /// The term, as text that no other term has.
    pub(crate) fn shown(&self) -> String {
        format!("{self:?}")
    }

    fn is_zero(&self) -> bool {
        matches!(self, Self::Literal(text) if number(text) == Some(0.0))
    }

    /// Whether it always holds.
    #[must_use]
    pub(crate) fn holds(&self) -> bool {
        match self {
            Self::Bool(value) => *value,
            Self::Not(inner) => inner.never(),
            Self::Same(a, b) => a == b,
            Self::AtMost(a, b) => {
                a == b || a.is_zero() && matches!(**b, Self::Size(_)) || written_out(a, b)
            }
            Self::Less(a, b) => written_out(a, b),
            Self::And(a, b) => a.holds() && b.holds(),
            Self::Or(a, b) => a.holds() || b.holds() || opposite(a, b),
            Self::Differ(a, b) => a != b && written_out(a, b),
            Self::Literal(_) | Self::Closed(_) | Self::Size(_) | Self::Text(_) => false,
        }
    }

    fn never(&self) -> bool {
        match self {
            Self::Bool(value) => !value,
            Self::Not(inner) => inner.holds(),
            Self::Differ(a, b) => a == b,
            Self::Less(a, b) => a == b || b.is_zero() && matches!(**a, Self::Size(_)),
            Self::Or(a, b) => a.never() && b.never(),
            Self::And(a, b) => a.never() || b.never() || opposite(a, b),
            Self::Same(a, b) => a != b && written_out(a, b),
            _ => false,
        }
    }

    /// Whether a value is pinned down when this condition is `held`: `(f(4) > 0) == true` leaves many.
    fn says(&self, held: bool) -> bool {
        if held {
            self.is_exact()
        } else {
            matches!(self, Self::Differ(..))
        }
    }

    /// Whether it pins a value down instead of ruling some out.
    fn is_exact(&self) -> bool {
        match self {
            Self::Same(..) => true,
            Self::And(a, b) => a.is_exact() || b.is_exact(),
            Self::Not(inner) => matches!(**inner, Self::Differ(..)),
            _ => false,
        }
    }
}

fn written_out(a: &Term, b: &Term) -> bool {
    a.is_literal() && b.is_literal()
}

/// What asserting `term` amounts to: a question, none, or a failure in any case (`assert!(false)`).
#[must_use]
pub(crate) fn holds(term: &Term) -> Step {
    let claim = Claim::of(&[term], term.is_exact());
    settled(term.holds(), term.never(), &[term], claim)
}

/// What asserting that both are equal amounts to. It is no question when they are one expression, or when no code
/// stands in either.
#[must_use]
pub(crate) fn same(a: &Term, b: &Term) -> Step {
    let exact = match (a, b) {
        (Term::Bool(held), asked) | (asked, Term::Bool(held)) => asked.says(*held),
        _ => true,
    };
    settled(
        a == b,
        written_out(a, b),
        &[a, b],
        Claim::of(&[a, b], exact),
    )
}

/// What asserting that both differ amounts to.
#[must_use]
pub(crate) fn differ(a: &Term, b: &Term) -> Step {
    let claim = Claim::of(&[a, b], false);
    settled(a != b && written_out(a, b), a == b, &[a, b], claim)
}

fn settled(always: bool, never: bool, terms: &[&Term], claim: Claim) -> Step {
    let closed = terms.iter().all(|term| term.is_closed());
    match (always || (closed && !never), never) {
        (true, _) => Step::Hollow,
        (false, true) => Step::Throw,
        (false, false) => Step::Asks(claim),
    }
}

fn opposite(a: &Term, b: &Term) -> bool {
    let negates = |one: &Term, other: &Term| matches!(one, Term::Not(inner) if **inner == *other);
    let reversed = match (a, b) {
        (Term::Same(a, b), Term::Differ(c, d)) | (Term::Differ(a, b), Term::Same(c, d)) => {
            a == c && b == d
        }
        (Term::Less(a, b), Term::AtMost(c, d)) | (Term::AtMost(a, b), Term::Less(c, d)) => {
            a == d && b == c
        }
        _ => false,
    };
    negates(a, b) || negates(b, a) || reversed
}

/// Immutable bindings tracked across statements of a test, invalidating call-derived entries on side effects.
#[derive(Debug, Default)]
pub(crate) struct KnownTerms(HashMap<String, (Term, bool)>);

impl KnownTerms {
    pub(crate) fn act(&mut self) {
        self.0.retain(|_, (_, called)| !*called);
    }

    pub(crate) fn forget(&mut self, names: &Names) {
        self.0.retain(|name, _| !names.contains(name));
    }

    pub(crate) fn note_run(&mut self, term: &Term, called: bool) -> bool {
        if called && !self.0.values().any(|(other, _)| other == term) {
            self.act();
        }
        called
    }

    pub(crate) fn insert(&mut self, name: String, term: Term, called: bool) {
        drop(self.0.insert(name, (term, called)));
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Term> {
        self.0.get(name).map(|(term, _)| term)
    }
}
