//! The overflow-checked and saturating integer intrinsics at every width the
//! compiler prints: `llvm.{s,u}{add,sub,mul}.with.overflow.iN` and
//! `llvm.{s,u}{add,sub}.sat.iN` [WASM-TARGET-DIRECT-EMIT]. Below 64 bits the
//! operation runs exactly in `i64` and is compared with the type's range; at
//! 64 bits the overflow is read from the wrapped result.

use crate::body::{field_name, Body, Emit, Ins};
use crate::ir::{Call, Typed};
use wasm_encoder::{BlockType, ValType};

/// What an intrinsic's name says about it.
#[derive(Clone, Copy)]
struct Shape<'a> {
    signed: bool,
    op: &'a str,
    saturating: bool,
}

fn shape(name: &str) -> Option<Shape<'_>> {
    let mut parts = name.split('.');
    let base = parts.next()?;
    let (sign, op) = base.split_at(1);
    let saturating = parts.next()? == "sat";
    Some(Shape {
        signed: sign == "s",
        op,
        saturating,
    })
}

fn op(op: &str) -> Ins {
    match op {
        "add" => Ins::I64Add,
        "sub" => Ins::I64Sub,
        _ => Ins::I64Mul,
    }
}

impl Body<'_, '_> {
    pub(crate) fn checked(&mut self, name: &str, dst: Option<&str>, call: &Call) -> Emit {
        let dst = dst.ok_or("an overflow check must bind its result")?;
        let shape =
            shape(name).ok_or_else(|| format!("`llvm.{name}` is not an arithmetic intrinsic"))?;
        let (Some(left), Some(right)) = (call.args.first(), call.args.get(1)) else {
            return Err("an overflow check takes two operands".to_string());
        };
        let width = self.width(&left.ty);
        let (a, b) = (
            self.operand(left, shape.signed)?,
            self.operand(right, shape.signed)?,
        );
        let result = self.fresh(ValType::I64);
        self.ins(Ins::LocalGet(a));
        self.ins(Ins::LocalGet(b));
        self.ins(op(shape.op));
        self.ins(Ins::LocalSet(result));
        let overflowed = self.fresh(ValType::I32);
        if width < 64 {
            self.out_of_range(result, width, shape.signed);
        } else {
            self.wrapped_overflow(shape, [a, b, result]);
        }
        self.ins(Ins::LocalSet(overflowed));
        if shape.saturating {
            self.saturate(shape, width, [a, result, overflowed]);
            return self.narrowed(dst, width, &left.ty);
        }
        self.ins(Ins::LocalGet(result));
        self.narrowed(&field_name(dst, 0), width, &left.ty)?;
        self.ins(Ins::LocalGet(overflowed));
        self.set(&field_name(dst, 1))
    }

    /// The operand as an exact `i64` local.
    fn operand(&mut self, value: &Typed, signed: bool) -> Emit<u32> {
        let width = self.width(&value.ty);
        self.push(&value.val, &value.ty)?;
        if width < 64 {
            if signed {
                self.sign(width);
            }
            self.ins(if signed {
                Ins::I64ExtendI32S
            } else {
                Ins::I64ExtendI32U
            });
        }
        let local = self.fresh(ValType::I64);
        self.ins(Ins::LocalSet(local));
        Ok(local)
    }

    /// The `i64` on the stack, stored into `dst` at the integer's own width.
    fn narrowed(&mut self, dst: &str, width: u32, ty: &crate::ir::Ty) -> Emit {
        if self.val_type(ty)? == ValType::I32 {
            self.ins(Ins::I32WrapI64);
            self.mask(width);
        }
        self.set(dst)
    }

    /// Push whether the exact result in `result` is outside `width` bits.
    fn out_of_range(&mut self, result: u32, width: u32, signed: bool) {
        let (low, high) = bounds(width, signed);
        self.ins(Ins::LocalGet(result));
        self.ins(Ins::I64Const(low));
        self.ins(Ins::I64LtS);
        self.ins(Ins::LocalGet(result));
        self.ins(Ins::I64Const(high));
        self.ins(Ins::I64GtS);
        self.ins(Ins::I32Or);
    }

    /// Push whether a 64-bit operation wrapped.
    fn wrapped_overflow(&mut self, shape: Shape<'_>, [a, b, result]: [u32; 3]) {
        match (shape.signed, shape.op) {
            // Both operands' signs differ from the result's.
            (true, "add") => self.sign_pair_overflow(a, result, b, result),
            (true, "sub") => self.sign_pair_overflow(a, b, a, result),
            (false, "add") => self.unsigned_lt(result, a),
            (false, "sub") => self.unsigned_lt(a, b),
            (signed, _) => self.product_overflow(signed, [a, b, result]),
        }
    }

    fn sign_pair_overflow(&mut self, x1: u32, y1: u32, x2: u32, y2: u32) {
        for instruction in [
            Ins::LocalGet(x1),
            Ins::LocalGet(y1),
            Ins::I64Xor,
            Ins::LocalGet(x2),
            Ins::LocalGet(y2),
            Ins::I64Xor,
            Ins::I64And,
            Ins::I64Const(0),
            Ins::I64LtS,
        ] {
            self.ins(instruction);
        }
    }

    fn unsigned_lt(&mut self, left: u32, right: u32) {
        self.ins(Ins::LocalGet(left));
        self.ins(Ins::LocalGet(right));
        self.ins(Ins::I64LtU);
    }

    /// `a * b` overflowed unless `a` is zero or dividing the product by `a`
    /// gives `b` back; `a == -1` is apart, since that division traps on the
    /// minimum integer.
    fn product_overflow(&mut self, signed: bool, [a, b, result]: [u32; 3]) {
        self.ins(Ins::LocalGet(a));
        self.ins(Ins::I64Eqz);
        self.ins(Ins::If(BlockType::Result(ValType::I32)));
        self.ins(Ins::I32Const(0));
        self.ins(Ins::Else);
        if signed {
            self.ins(Ins::LocalGet(a));
            self.ins(Ins::I64Const(-1));
            self.ins(Ins::I64Eq);
            self.ins(Ins::If(BlockType::Result(ValType::I32)));
            self.ins(Ins::LocalGet(b));
            self.ins(Ins::I64Const(i64::MIN));
            self.ins(Ins::I64Eq);
            self.ins(Ins::Else);
        }
        self.ins(Ins::LocalGet(result));
        self.ins(Ins::LocalGet(a));
        self.ins(if signed { Ins::I64DivS } else { Ins::I64DivU });
        self.ins(Ins::LocalGet(b));
        self.ins(Ins::I64Ne);
        if signed {
            self.ins(Ins::End);
        }
        self.ins(Ins::End);
    }

    /// Push the saturated result: the exact one, or on overflow the bound
    /// the true result lies beyond.
    fn saturate(&mut self, shape: Shape<'_>, width: u32, [a, result, overflowed]: [u32; 3]) {
        let (low, high) = bounds(width, shape.signed);
        if width < 64 || shape.signed {
            // Below 64 bits the exact result's sign says which bound it
            // passed; at 64 bits an overflowing sum or difference has `a`'s.
            self.ins(Ins::LocalGet(if width < 64 { result } else { a }));
            self.ins(Ins::I64Const(0));
            self.ins(Ins::I64LtS);
        } else {
            self.ins(Ins::I32Const(i32::from(shape.op == "sub")));
        }
        self.ins(Ins::If(BlockType::Result(ValType::I64)));
        self.ins(Ins::I64Const(low));
        self.ins(Ins::Else);
        self.ins(Ins::I64Const(high));
        self.ins(Ins::End);
        self.ins(Ins::LocalGet(result));
        self.ins(Ins::LocalGet(overflowed));
        self.ins(Ins::Select);
    }
}

/// The range of a `width`-bit integer, as the `i64` values the operation runs
/// in. The unsigned 64-bit maximum is all ones.
fn bounds(width: u32, signed: bool) -> (i64, i64) {
    match (signed, width) {
        (true, 64) => (i64::MIN, i64::MAX),
        (false, 64) => (0, -1),
        (true, _) => (-(1_i64 << (width - 1)), (1_i64 << (width - 1)) - 1),
        (false, _) => (0, (1_i64 << width) - 1),
    }
}
