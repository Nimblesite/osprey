//! What an integer operator must answer, worked out in 128 bits.
//! [ARITH-EFFECT-OPS]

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

/// How the programs print a fault's kind.
pub(crate) const LETTER: &str =
    "fn letter(f) = match f.kind {\n Overflow => \"O\"\n DivideByZero => \"D\"\n RemainderByZero => \"R\"\n}\n";

/// An integer type and the least and the greatest number it holds.
#[derive(Clone, Copy)]
pub(crate) struct Width {
    pub(crate) name: &'static str,
    pub(crate) least: i128,
    pub(crate) most: i128,
}

impl Width {
    const fn signed(name: &'static str, bits: u32) -> Self {
        Self {
            name,
            least: -(1 << (bits - 1)),
            most: (1 << (bits - 1)) - 1,
        }
    }

    const fn unsigned(name: &'static str, bits: u32) -> Self {
        Self {
            name,
            least: 0,
            most: (1 << bits) - 1,
        }
    }

    pub(crate) fn fitted(self, exact: i128) -> Result<i128, Fault> {
        if (self.least..=self.most).contains(&exact) {
            Ok(exact)
        } else {
            Err(Fault::Overflow)
        }
    }
}

pub(crate) const INT: Width = Width::signed("int", 64);
pub(crate) const WIDTHS: &[Width] = &[
    INT,
    Width::signed("int8", 8),
    Width::signed("int16", 16),
    Width::signed("int32", 32),
    Width::unsigned("uint8", 8),
    Width::unsigned("uint16", 16),
    Width::unsigned("uint32", 32),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Operator {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}

pub(crate) const OPERATORS: &[Operator] = &[
    Operator::Add,
    Operator::Subtract,
    Operator::Multiply,
    Operator::Divide,
    Operator::Remainder,
];

impl Operator {
    pub(crate) fn answer(self, width: Width, left: i128, right: i128) -> Result<i128, Fault> {
        match self {
            Self::Add => width.fitted(left + right),
            Self::Subtract => width.fitted(left - right),
            Self::Multiply => width.fitted(left * right),
            // Both round toward zero, as Rust does.
            Self::Divide if right == 0 => Err(Fault::DivideByZero),
            Self::Divide => width.fitted(left / right),
            Self::Remainder if right == 0 => Err(Fault::RemainderByZero),
            Self::Remainder => Ok(left % right),
        }
    }

    pub(crate) fn written(self, left: &str, right: &str) -> String {
        match self {
            Self::Add => format!("({left} + {right})"),
            Self::Subtract => format!("({left} - {right})"),
            Self::Multiply => format!("({left} * {right})"),
            Self::Divide => format!("intDiv({left}, {right})"),
            Self::Remainder => format!("({left} % {right})"),
        }
    }
}
