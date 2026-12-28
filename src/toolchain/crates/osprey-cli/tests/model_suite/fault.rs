//! The three ways integer arithmetic fails. [ERR-MODEL-SEVEN]

/// Why an operator has no answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Fault {
    Overflow,
    DivideByZero,
    RemainderByZero,
}

impl Fault {
    pub(crate) fn letter(self) -> &'static str {
        match self {
            Self::Overflow => "O",
            Self::DivideByZero => "D",
            Self::RemainderByZero => "R",
        }
    }
}
