//! [CI-CODE-RULES] Conditions, as far as it takes to see that one holds whatever the code does.

use super::flow::Step;

/// A condition or a value in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Term {
    /// `true` or `false`.
    Bool(bool),
    /// Any other literal.
    Literal(String),
    /// A negation.
    Not(Box<Self>),
    /// A comparison that holds for equal sides: `==`, `<=`, `>=`.
    Same(Box<Self>, Box<Self>),
    /// A comparison that fails for equal sides: `!=`, `<`, `>`.
    Differ(Box<Self>, Box<Self>),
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
        let (left, right) = (Box::new(left), Box::new(right));
        match op {
            "==" | "===" | "<=" | ">=" => Some(Self::Same(left, right)),
            "!=" | "!==" | "<" | ">" => Some(Self::Differ(left, right)),
            "&&" | "and" => Some(Self::And(left, right)),
            "||" | "or" => Some(Self::Or(left, right)),
            _ => None,
        }
    }

    /// Whether nothing the code does decides this.
    #[must_use]
    pub(crate) fn is_literal(&self) -> bool {
        match self {
            Self::Bool(_) | Self::Literal(_) => true,
            Self::Not(inner) => inner.is_literal(),
            Self::Same(a, b) | Self::Differ(a, b) | Self::And(a, b) | Self::Or(a, b) => {
                a.is_literal() && b.is_literal()
            }
            Self::Text(_) => false,
        }
    }

    /// Whether it always holds.
    #[must_use]
    pub(crate) fn holds(&self) -> bool {
        match self {
            Self::Bool(value) => *value,
            Self::Not(inner) => inner.never(),
            Self::Same(a, b) => a == b,
            Self::And(a, b) => a.holds() && b.holds(),
            Self::Or(a, b) => a.holds() || b.holds() || opposite(a, b),
            Self::Differ(a, b) => a != b && a.is_literal() && b.is_literal(),
            Self::Literal(_) | Self::Text(_) => false,
        }
    }

    fn never(&self) -> bool {
        match self {
            Self::Bool(value) => !value,
            Self::Not(inner) => inner.holds(),
            Self::Differ(a, b) => a == b,
            Self::Or(a, b) => a.never() && b.never(),
            Self::And(a, b) => a.never() || b.never() || opposite(a, b),
            Self::Same(a, b) => a != b && a.is_literal() && b.is_literal(),
            Self::Literal(_) | Self::Text(_) => false,
        }
    }
}

/// What asserting `term` amounts to: a question, none, or a failure in any case (`assert!(false)`).
#[must_use]
pub(crate) fn holds(term: &Term) -> Step {
    settled(term.holds(), term.never())
}

/// What asserting that both are equal amounts to. It is no question when they are one expression, or when no code
/// stands in either.
#[must_use]
pub(crate) fn same(a: &Term, b: &Term) -> Step {
    settled(a == b, a.is_literal() && b.is_literal())
}

/// What asserting that both differ amounts to.
#[must_use]
pub(crate) fn differ(a: &Term, b: &Term) -> Step {
    settled(a != b && a.is_literal() && b.is_literal(), a == b)
}

const fn settled(always: bool, never: bool) -> Step {
    match (always, never) {
        (true, _) => Step::Assert(false),
        (false, true) => Step::Throw,
        (false, false) => Step::Assert(true),
    }
}

fn opposite(a: &Term, b: &Term) -> bool {
    let negates = |one: &Term, other: &Term| matches!(one, Term::Not(inner) if **inner == *other);
    let reversed = matches!((a, b), (Term::Same(a, b), Term::Differ(c, d)) | (Term::Differ(a, b), Term::Same(c, d)) if a == c && b == d);
    negates(a, b) || negates(b, a) || reversed
}
