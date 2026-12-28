//! What the reader builds and the emitter writes, plus the tables that say
//! which Lean operation is which Osprey operation ([MATH-CODE-MEANING]).

/// A type of the fragment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ty {
    /// IEEE-754 binary64 on both sides.
    Float,
    /// Two values on both sides.
    Bool,
    /// Signed 64-bit two's-complement integer with Lean wrapping arithmetic.
    Int64,
    /// Unsigned 64-bit integer with Lean wrapping arithmetic. The Rust target
    /// only ([MATH-CODE-RUST]): Osprey has no unsigned word.
    UInt64,
    /// The record of this place in `Module::records`. The C target only
    /// ([MATH-CODE-RECORD]).
    Record(usize),
    /// A row of words read by number: Lean's `Int64 → Int64`, C's pointer.
    /// The C target only ([MATH-CODE-CELLS]).
    Cells,
}

impl Ty {
    /// Whether this is one of the two 64-bit integer types.
    pub(crate) const fn is_integer(self) -> bool {
        matches!(self, Self::Int64 | Self::UInt64)
    }

    /// The Lean spelling, for refusals.
    pub(crate) fn lean(self) -> &'static str {
        match self {
            Self::Float => "Float",
            Self::Bool => "Bool",
            Self::Int64 => "Int64",
            Self::UInt64 => "UInt64",
            Self::Record(_) => "structure",
            Self::Cells => "Int64 → Int64",
        }
    }

    /// The Osprey spelling, for signatures.
    pub(crate) fn osprey(self) -> &'static str {
        match self {
            Self::Float => "float",
            Self::Bool => "bool",
            Self::Int64 | Self::UInt64 => "int",
            Self::Record(_) => "record",
            Self::Cells => "cells",
        }
    }
}

/// A binary operator, in Osprey's spelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Or,
    And,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    Add,
    Sub,
    Mul,
    Div,
}

impl Op {
    /// The operator's text and how tightly it binds when written.
    pub(crate) fn written(self) -> (&'static str, u8) {
        match self {
            Self::Or => ("||", 1),
            Self::And => ("&&", 2),
            Self::Lt => ("<", 3),
            Self::Le => ("<=", 3),
            Self::Gt => (">", 3),
            Self::Ge => (">=", 3),
            Self::Eq => ("==", 3),
            Self::Ne => ("!=", 3),
            Self::Add => ("+", 4),
            Self::Sub => ("-", 4),
            Self::Mul => ("*", 5),
            Self::Div => ("/", 5),
        }
    }
}

/// A term that is one value: it may stand as an operand or an argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Expr {
    /// A decimal literal as Osprey reads it, with a leading `-` when negative.
    Num(String),
    /// A signed 64-bit integer literal.
    Int(i64),
    /// `true` or `false`.
    Bool(bool),
    /// A parameter or a `let` name.
    Name(String),
    /// An Osprey function and its arguments; no arguments is a constant.
    Call(String, Vec<Expr>),
    /// Boolean negation.
    Not(Box<Expr>),
    /// A binary operation.
    Binary(Op, Box<Expr>, Box<Expr>),
    /// One field of a record.
    Field(Box<Expr>, String),
    /// A record of this place in `Module::records`: every field, in order.
    Record(usize, Vec<(String, Expr)>),
    /// One cell: the cells, then its number.
    Read(Box<Expr>, Box<Expr>),
    /// Cells with one changed: the cells, the cell's number, its new value.
    Store(Box<Expr>, Box<Expr>, Box<Expr>),
}

/// A term that may also branch or bind: a body, a branch or a `let` value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Tail {
    /// A single value.
    Expr(Expr),
    /// `if test then yes else no`.
    If(Expr, Box<Tail>, Box<Tail>),
    /// `let name := value` followed by a body.
    Let(String, Box<Tail>, Box<Tail>),
}

impl Expr {
    /// The terms that stand directly in this one.
    pub(crate) fn parts(&self) -> Vec<&Self> {
        match self {
            Self::Num(_) | Self::Int(_) | Self::Bool(_) | Self::Name(_) => Vec::new(),
            Self::Call(_, arguments) => arguments.iter().collect(),
            Self::Not(inner) | Self::Field(inner, _) => vec![inner],
            Self::Binary(_, left, right) | Self::Read(left, right) => vec![left, right],
            Self::Record(_, fields) => fields.iter().map(|(_, value)| value).collect(),
            Self::Store(cells, slot, value) => vec![cells, slot, value],
        }
    }

    /// Whether this term, or one at any depth in it, is `wanted`.
    pub(crate) fn any(&self, wanted: &dyn Fn(&Self) -> bool) -> bool {
        wanted(self) || self.parts().into_iter().any(|part| part.any(wanted))
    }
}

impl Tail {
    /// Whether some term in it, at any depth, is `wanted`.
    pub(crate) fn any(&self, wanted: &dyn Fn(&Expr) -> bool) -> bool {
        match self {
            Self::Expr(expr) => expr.any(wanted),
            Self::If(test, yes, no) => test.any(wanted) || yes.any(wanted) || no.any(wanted),
            Self::Let(_, value, body) => value.any(wanted) || body.any(wanted),
        }
    }
}

/// A `structure`: its fields in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Record {
    pub(crate) name: String,
    pub(crate) doc: Option<String>,
    pub(crate) fields: Vec<(String, Ty)>,
}

/// One generated function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Def {
    pub(crate) name: String,
    pub(crate) doc: Option<String>,
    pub(crate) public: bool,
    pub(crate) params: Vec<(String, Ty)>,
    pub(crate) result: Ty,
    pub(crate) body: Tail,
}

/// One generated module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Module {
    pub(crate) namespace: Option<String>,
    pub(crate) name: String,
    pub(crate) records: Vec<Record>,
    pub(crate) defs: Vec<Def>,
}

/// Lean's `Float.<name>`, its Osprey callee (builtin or generated parity
/// helper), argument count, and result type.
const FUNCTIONS: &[(&str, &str, usize, Ty)] = &[
    ("sqrt", "sqrt", 1, Ty::Float),
    ("exp", "exp", 1, Ty::Float),
    ("log", "ln", 1, Ty::Float),
    ("log2", "log2", 1, Ty::Float),
    ("log10", "log10", 1, Ty::Float),
    ("sin", "sin", 1, Ty::Float),
    ("cos", "cos", 1, Ty::Float),
    ("tan", "tan", 1, Ty::Float),
    ("asin", "asin", 1, Ty::Float),
    ("acos", "acos", 1, Ty::Float),
    ("atan", "atan", 1, Ty::Float),
    ("atan2", "atan2", 2, Ty::Float),
    ("sinh", "sinh", 1, Ty::Float),
    ("cosh", "cosh", 1, Ty::Float),
    ("tanh", "tanh", 1, Ty::Float),
    ("asinh", "asinh", 1, Ty::Float),
    ("acosh", "acosh", 1, Ty::Float),
    ("atanh", "atanh", 1, Ty::Float),
    ("pow", "pow", 2, Ty::Float),
    ("floor", "floor", 1, Ty::Float),
    ("ceil", "ceil", 1, Ty::Float),
    ("abs", "abs", 1, Ty::Float),
    ("round", "leanRound", 1, Ty::Float),
    ("toInt64", "leanFloatToInt64", 1, Ty::Int64),
];

/// Lean's `Int64.<name>`, its Osprey callee, argument count, and result type.
const INT64_FUNCTIONS: &[(&str, &str, usize, Ty)] = &[("toFloat", "toFloat", 1, Ty::Float)];

/// The Osprey callee, argument count, and result type for Lean's `Float.<name>`.
pub(crate) fn function(name: &str) -> Option<(&'static str, usize, Ty)> {
    FUNCTIONS
        .iter()
        .find(|(lean, _, _, _)| *lean == name)
        .map(|(_, osprey, arity, result)| (*osprey, *arity, *result))
}

/// The Osprey callee, argument count, and result type for Lean's `Int64.<name>`.
pub(crate) fn int64_function(name: &str) -> Option<(&'static str, usize, Ty)> {
    INT64_FUNCTIONS
        .iter()
        .find(|(lean, _, _, _)| *lean == name)
        .map(|(_, osprey, arity, result)| (*osprey, *arity, *result))
}

/// ML-flavor keywords, `floatDiv`, and the private parity helpers the emitter
/// generates on demand (`leanMin`, `leanMax`, `leanRound`, `leanFloatToInt64`,
/// `leanInt64Div`, `leanShiftLeft`, `leanShiftRight`).
const KEYWORDS: &[&str] = &[
    "mut",
    "true",
    "false",
    "match",
    "type",
    "extern",
    "spawn",
    "effect",
    "perform",
    "handle",
    "handler",
    "resume",
    "mask",
    "instance",
    "in",
    "await",
    "yield",
    "send",
    "recv",
    "select",
    "import",
    "namespace",
    "module",
    "signature",
    "export",
    "opaque",
    "state",
    "as",
    "floatDiv",
    "leanMin",
    "leanMax",
    "leanRound",
    "leanFloatToInt64",
    "leanInt64Div",
    "leanShiftLeft",
    "leanShiftRight",
];

/// Whether `name` is a word of the ML flavor, which no generated name may be.
pub(crate) fn keyword(name: &str) -> bool {
    KEYWORDS.contains(&name)
}

/// The builtins a generated body calls that no `Float` or `Int64` function
/// of the tables above names: operators, the least `int` and the helpers' own calls.
const WRITTEN: &[&str] = &[
    "wrapAdd",
    "wrapSub",
    "wrapMul",
    "intDiv",
    "satSub",
    "floatToInt",
    "bitOr",
    "bitXor",
    "bitAnd",
    "shiftLeft",
    "shiftRight",
    "min",
    "max",
];

/// Whether `name` is taken by Osprey itself: a keyword, or a builtin a
/// generated body may call. A parameter or a `let` of such a name would
/// capture the call (#948).
pub(crate) fn reserved(name: &str) -> bool {
    keyword(name)
        || WRITTEN.contains(&name)
        || FUNCTIONS.iter().any(|(_, osprey, _, _)| *osprey == name)
        || INT64_FUNCTIONS
            .iter()
            .any(|(_, osprey, _, _)| *osprey == name)
}
