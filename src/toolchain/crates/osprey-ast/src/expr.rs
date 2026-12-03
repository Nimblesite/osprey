//! Expressions, call arguments, match and handler arms.

use crate::{Expr, SelectOperation};
/// Every expression a `select` arm's operation evaluates on entry, in written
/// order. Shared by the reading and the rewriting accessor, which differ only
/// in the borrow they hold, so the two can never drift apart.
macro_rules! select_operands {
    ($operation:expr_2021) => {
        match $operation {
            Self::Recv(operand) | Self::Timeout(operand) => vec![operand],
            Self::Send { channel, value } => vec![channel, value],
            Self::Default => Vec::new(),
        }
    };
}

impl SelectOperation {
    /// The expressions evaluated on entry to the `select`.
    #[must_use]
    pub fn operands(&self) -> Vec<&Expr> {
        select_operands!(self)
    }

    /// The expressions evaluated on entry to the `select`, for rewriting.
    pub fn operands_mut(&mut self) -> Vec<&mut Expr> {
        select_operands!(self)
    }
}

impl Expr {
    /// Build `function(arguments)`: a call with no named arguments.
    #[must_use]
    pub fn call(function: Self, arguments: Vec<Self>) -> Self {
        Self::Call {
            function: Box::new(function),
            arguments,
            named_arguments: Vec::new(),
        }
    }

    /// Build `-operand`, folding a negated numeric **literal** into the literal
    /// itself so it keeps the plain `int`/`float` type.
    ///
    /// A runtime negation is fallible (`-i64::MIN` overflows) and performs
    /// `Arith.overflow` under [ARITH-CHECKED]. A *literal*
    /// negation is a compile-time constant: the lexer already rejects every
    /// magnitude above `i64::MAX`, so the fold below cannot lose a value. Not
    /// folding used to make `-1` a `Result` and therefore unusable anywhere
    /// an `int` was required — `let x: int = -1` failed to typecheck.
    ///
    /// `checked_neg` keeps the one genuinely-overflowing case (`-(i64::MIN)`,
    /// reachable only by double negation) as a checked `Unary`, so this is
    /// total: it never panics and never silently wraps.
    /// Implements [ARITH-NEG-LITERAL].
    #[must_use]
    pub fn negated(operand: Self) -> Self {
        match operand {
            Self::Integer(value) => match value.checked_neg() {
                Some(negated) => Self::Integer(negated),
                None => Self::unary_minus(Self::Integer(value)),
            },
            Self::Float(value) => Self::Float(-value),
            other => Self::unary_minus(other),
        }
    }

    /// The unfolded `-operand` node.
    fn unary_minus(operand: Self) -> Self {
        Self::Unary {
            op: String::from("-"),
            operand: Box::new(operand),
        }
    }
}
