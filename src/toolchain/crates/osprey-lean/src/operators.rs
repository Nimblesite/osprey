//! Lean's infix operators in the term grammar: how tightly each binds, and
//! what the two operands it joins become ([MATH-CODE-FRAGMENT]).

use crate::lex::Tok;
use crate::model::{Expr, Op, Ty};
use crate::names::{helper_builtins, PolyOp};
use crate::reader::Reader;
use crate::refusal::{Code, Refusal};
use crate::term::{mismatch, require, Val};

/// Lean's binary operators, as `Init/Notation.lean` declares them: the
/// fragment's operator, how tightly it binds and the least binding its right
/// operand may have. `||` and `&&` are left-associative, `∨`, `∧` and `^`
/// right-associative, and comparisons neither.
const INFIX: &[(&str, Infix, u8, u8)] = &[
    ("||", Infix::Op(Op::Or), 30, 31),
    ("∨", Infix::Op(Op::Or), 30, 30),
    ("&&", Infix::Op(Op::And), 35, 36),
    ("∧", Infix::Op(Op::And), 35, 35),
    ("<", Infix::Op(Op::Lt), 50, 51),
    ("<=", Infix::Op(Op::Le), 50, 51),
    ("≤", Infix::Op(Op::Le), 50, 51),
    (">", Infix::Op(Op::Gt), 50, 51),
    (">=", Infix::Op(Op::Ge), 50, 51),
    ("≥", Infix::Op(Op::Ge), 50, 51),
    ("==", Infix::Op(Op::Eq), 50, 51),
    ("!=", Infix::Op(Op::Ne), 50, 51),
    ("≠", Infix::Unequal, 50, 51),
    ("+", Infix::Op(Op::Add), 65, 66),
    ("-", Infix::Op(Op::Sub), 65, 66),
    ("*", Infix::Op(Op::Mul), 70, 71),
    ("/", Infix::Op(Op::Div), 70, 71),
    ("|||", Infix::Bits(Bits::Or), 55, 56),
    ("^^^", Infix::Bits(Bits::Xor), 58, 59),
    ("&&&", Infix::Bits(Bits::And), 60, 61),
    ("<<<", Infix::Bits(Bits::Left), 75, 76),
    (">>>", Infix::Bits(Bits::Right), 75, 76),
    ("^", Infix::Pow, 80, 80),
];

/// The binding a comparison's operands need: comparisons are `infix:50`.
pub(crate) const COMPARED: u8 = 51;

/// The operators on the bits of a word. A shift's count is taken modulo the word's 64 bits.
#[derive(Clone, Copy)]
pub(crate) enum Bits {
    Or,
    Xor,
    And,
    Left,
    Right,
}

impl Bits {
    /// The Osprey builtin or parity helper that says the same.
    const fn callee(self) -> &'static str {
        match self {
            Self::Or => "bitOr",
            Self::Xor => "bitXor",
            Self::And => "bitAnd",
            Self::Left => "leanShiftLeft",
            Self::Right => "leanShiftRight",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Infix {
    Op(Op),
    Pow,
    Bits(Bits),
    /// `≠` states a proposition, which Lean decides for `Bool` and not for `Float`.
    Unequal,
}

/// Coerce a bare decimal integer literal `(expr, Float, Some(n))` to the
/// integer type of its peer (e.g. `0 <= n` or `min 0 n`). An unsigned peer
/// takes no negative literal.
fn coerce_int((expr, ty, int_lit): Val, peer: Ty) -> (Expr, Ty) {
    match (ty, int_lit) {
        (Ty::Float, Some(value)) if peer == Ty::Int64 || (peer == Ty::UInt64 && value >= 0) => {
            (Expr::Int(value), peer)
        }
        _ => (expr, ty),
    }
}

impl Reader<'_> {
    /// The operator that stands here, when it binds as tightly as `floor`, and the least its right operand may bind.
    pub(crate) fn infix(&self, floor: u8) -> Option<(Infix, u8)> {
        let Some(Tok::Sym(symbol)) = self.peek().map(|token| &token.tok) else {
            return None;
        };
        INFIX
            .iter()
            .find(|(text, _, bind, _)| text == symbol && *bind >= floor)
            .map(|(_, infix, _, next)| (*infix, *next))
    }

    pub(crate) fn combine(
        &mut self,
        place: (usize, usize),
        infix: Infix,
        left: Val,
        right: Val,
    ) -> Result<Val, Refusal> {
        let (left, right) = if right.1.is_integer() {
            (coerce_int(left, right.1), (right.0, right.1))
        } else {
            ((left.0, left.1), (right.0, right.1))
        };
        let ((left, left_ty), (right, right_ty)) = (left, right);
        if matches!(left_ty, Ty::Record(_) | Ty::Cells) {
            let fix = "compare the fields of a record or single cells, not the whole";
            return Err(Refusal::at(Code::TypeMismatch, place, fix));
        }
        let op = match infix {
            Infix::Op(op) => op,
            Infix::Bits(bits) => {
                let what = "an operand of a bit operator";
                if !left_ty.is_integer() {
                    return Err(mismatch(place, left_ty, Ty::Int64, what));
                }
                require(place, right_ty, left_ty, what)?;
                return self.word_call(place, bits.callee(), left_ty, vec![left, right]);
            }
            Infix::Unequal if left_ty != Ty::Float => Op::Ne,
            Infix::Unequal => {
                let fix = "Lean cannot decide `≠` between `Float` values; compare them with `!=`";
                return Err(Refusal::at(Code::UnsupportedTerm, place, fix));
            }
            Infix::Pow => {
                self.uses_builtin(place, "pow")?;
                require(place, left_ty, Ty::Float, "the base of `^`")?;
                require(place, right_ty, Ty::Float, "the exponent of `^`")?;
                return Ok((
                    Expr::Call("pow".to_owned(), vec![left, right]),
                    Ty::Float,
                    None,
                ));
            }
        };
        if left_ty.is_integer() && matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div) {
            require(
                place,
                right_ty,
                left_ty,
                &format!("an operand of `{}`", op.written().0),
            )?;
            return self.combine_int64(place, op, left_ty, left, right);
        }
        let (operand, result) = match op {
            Op::Or | Op::And => (Ty::Bool, Ty::Bool),
            Op::Eq | Op::Ne => (left_ty, Ty::Bool),
            Op::Lt | Op::Le | Op::Gt | Op::Ge if left_ty.is_integer() => (left_ty, Ty::Bool),
            Op::Lt | Op::Le | Op::Gt | Op::Ge => (Ty::Float, Ty::Bool),
            Op::Add | Op::Sub | Op::Mul | Op::Div => (Ty::Float, Ty::Float),
        };
        let what = format!("an operand of `{}`", op.written().0);
        require(place, left_ty, operand, &what)?;
        require(place, right_ty, operand, &what)?;
        Ok((
            Expr::Binary(op, Box::new(left), Box::new(right)),
            result,
            None,
        ))
    }

    fn combine_int64(
        &mut self,
        place: (usize, usize),
        op: Op,
        ty: Ty,
        left: Expr,
        right: Expr,
    ) -> Result<Val, Refusal> {
        let callee = match op {
            Op::Add => "wrapAdd",
            Op::Sub => "wrapSub",
            Op::Mul => "wrapMul",
            _ => "leanInt64Div",
        };
        self.word_call(place, callee, ty, vec![left, right])
    }

    /// A call of `callee`, noting it and every builtin its helper calls.
    fn word_call(
        &mut self,
        place: (usize, usize),
        callee: &str,
        ty: Ty,
        operands: Vec<Expr>,
    ) -> Result<Val, Refusal> {
        self.uses_builtin(place, callee)?;
        for builtin in helper_builtins(callee) {
            self.uses_builtin(place, builtin)?;
        }
        Ok((Expr::Call(callee.to_owned(), operands), ty, None))
    }
}

/// The type the right operand is read with, from the operator and the left one.
pub(crate) fn right_hint(infix: Infix, left_ty: Ty) -> Option<Ty> {
    match infix {
        Infix::Pow => Some(Ty::Float),
        Infix::Op(Op::Div) if left_ty == Ty::Float => Some(Ty::Float),
        Infix::Op(Op::And | Op::Or) => Some(Ty::Bool),
        _ => left_ty.is_integer().then_some(left_ty),
    }
}

/// The two arguments of `min` or `max` at the one type they share.
pub(crate) fn resolve_poly_pair(
    first_at: (usize, usize),
    second_at: (usize, usize),
    op: PolyOp,
    first: Val,
    second: Val,
) -> Result<(Expr, Expr, Ty), Refusal> {
    let (a, a_ty) = if second.1.is_integer() {
        coerce_int(first, second.1)
    } else {
        (first.0, first.1)
    };
    let (b, b_ty) = if a_ty.is_integer() {
        coerce_int(second, a_ty)
    } else {
        (second.0, second.1)
    };
    if matches!(a_ty, Ty::Bool | Ty::Record(_) | Ty::Cells) {
        return Err(Refusal::at(
            Code::TypeMismatch,
            first_at,
            format!(
                "`{}` takes `Float` or `Int64`, found `{}`",
                op.name(),
                a_ty.lean()
            ),
        ));
    }
    require(
        second_at,
        b_ty,
        a_ty,
        &format!("the second argument of `{}`", op.name()),
    )?;
    Ok((a, b, a_ty))
}
