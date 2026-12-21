//! Arithmetic, comparisons and conversions. An integer narrower than 32 bits
//! is kept zero-extended in an `i32`, and sign-extended only where an
//! operation reads its sign.

use crate::body::{Body, Emit, Ins};
use crate::ir::{Instr, Ty, Typed, Val};
use wasm_encoder::ValType;

/// The bit width of an integer or pointer type.
fn bits(ty: &Ty) -> u32 {
    match ty {
        Ty::Int(bits) => *bits,
        Ty::Half => 16,
        _ => 32,
    }
}

impl Body<'_, '_> {
    pub(crate) fn width(&self, ty: &Ty) -> u32 {
        bits(self.cx.layout.resolve(ty))
    }

    /// Clear the bits above a narrow integer's width.
    pub(crate) fn mask(&mut self, width: u32) {
        if width < 32 {
            self.ins(Ins::I32Const(((1_u32 << width) - 1).cast_signed()));
            self.ins(Ins::I32And);
        }
    }

    /// Sign-extend a narrow integer to the whole `i32`.
    pub(crate) fn sign(&mut self, width: u32) {
        if width < 32 {
            let shift = (32 - width).cast_signed();
            self.ins(Ins::I32Const(shift));
            self.ins(Ins::I32Shl);
            self.ins(Ins::I32Const(shift));
            self.ins(Ins::I32ShrS);
        }
    }

    fn push_signed(&mut self, val: &Val, ty: &Ty) -> Emit {
        self.push(val, ty)?;
        self.sign(self.width(ty));
        Ok(())
    }

    pub(crate) fn compute(&mut self, instr: &Instr) -> Emit {
        match instr {
            Instr::Cast { dst, op, value, to } => {
                self.cast(op, value, to)?;
                self.set(dst)
            }
            Instr::Binary {
                dst,
                op,
                ty,
                left,
                right,
            } => {
                self.binary(op, ty, left, right)?;
                self.set(dst)
            }
            Instr::Compare {
                dst,
                float,
                pred,
                ty,
                left,
                right,
            } => {
                if *float {
                    self.float_compare(pred, ty, left, right)?;
                } else {
                    self.int_compare(pred, ty, left, right)?;
                }
                self.set(dst)
            }
            Instr::Select {
                dst,
                cond,
                ty,
                then,
                otherwise,
            } => {
                self.push(then, ty)?;
                self.push(otherwise, ty)?;
                self.push(cond, &Ty::Int(1))?;
                self.ins(Ins::Select);
                self.set(dst)
            }
            Instr::Negate { dst, value } => {
                self.push(&value.val, &value.ty)?;
                let wide = self.val_type(&value.ty)? == ValType::F64;
                self.ins(if wide { Ins::F64Neg } else { Ins::F32Neg });
                self.set(dst)
            }
            other => Err(format!("no lowering for {other:?}")),
        }
    }

    fn cast(&mut self, op: &str, value: &Typed, to: &Ty) -> Emit {
        if let Some(helper) = half_helper(op, &value.ty, to) {
            self.push(&value.val, &value.ty)?;
            let index = self.cx.function(helper)?.index;
            self.ins(Ins::Call(index));
            if *to == Ty::F64 {
                self.ins(Ins::F64PromoteF32);
            }
            return Ok(());
        }
        let (from, into) = (self.val_type(&value.ty)?, self.val_type(to)?);
        let (from_bits, to_bits) = (self.width(&value.ty), self.width(to));
        if op == "sext" {
            self.push_signed(&value.val, &value.ty)?;
        } else {
            self.push(&value.val, &value.ty)?;
        }
        match (op, from, into) {
            ("zext" | "ptrtoint" | "inttoptr" | "bitcast", ValType::I32, ValType::I64) => {
                self.ins(Ins::I64ExtendI32U);
            }
            ("sext", ValType::I32, ValType::I64) => self.ins(Ins::I64ExtendI32S),
            ("trunc" | "inttoptr" | "ptrtoint", ValType::I64, ValType::I32) => {
                self.ins(Ins::I32WrapI64);
                self.mask(to_bits);
            }
            ("sext" | "trunc", ValType::I32, ValType::I32) => self.mask(to_bits),
            ("bitcast", ValType::I64, ValType::F64) => self.ins(Ins::F64ReinterpretI64),
            ("bitcast", ValType::F64, ValType::I64) => self.ins(Ins::I64ReinterpretF64),
            ("bitcast", ValType::I32, ValType::F32) => self.ins(Ins::F32ReinterpretI32),
            ("bitcast", ValType::F32, ValType::I32) => self.ins(Ins::I32ReinterpretF32),
            ("fpext", ValType::F32, ValType::F64) => self.ins(Ins::F64PromoteF32),
            ("fptrunc", ValType::F64, ValType::F32) => self.ins(Ins::F32DemoteF64),
            ("sitofp" | "uitofp", _, _) => self.int_to_float(op == "sitofp", from, from_bits, into),
            ("fptosi" | "fptoui", _, _) => {
                self.ins(float_to_int(op == "fptosi", from, into));
                self.mask(to_bits);
            }
            (_, same, also) if same == also => {}
            _ => {
                return Err(format!(
                    "no conversion `{op}` from {:?} to {to:?}",
                    value.ty
                ))
            }
        }
        Ok(())
    }

    fn int_to_float(&mut self, signed: bool, from: ValType, width: u32, into: ValType) {
        if signed {
            self.sign(width);
        }
        self.ins(match (from, into, signed) {
            (ValType::I64, ValType::F64, true) => Ins::F64ConvertI64S,
            (ValType::I64, ValType::F64, false) => Ins::F64ConvertI64U,
            (ValType::I64, _, true) => Ins::F32ConvertI64S,
            (ValType::I64, _, false) => Ins::F32ConvertI64U,
            (_, ValType::F64, true) => Ins::F64ConvertI32S,
            (_, ValType::F64, false) => Ins::F64ConvertI32U,
            (_, _, true) => Ins::F32ConvertI32S,
            (_, _, false) => Ins::F32ConvertI32U,
        });
    }

    fn binary(&mut self, op: &str, ty: &Ty, left: &Val, right: &Val) -> Emit {
        let wasm = self.val_type(ty)?;
        if matches!(wasm, ValType::F32 | ValType::F64) {
            return self.float_binary(op, ty, left, right, wasm == ValType::F64);
        }
        let width = self.width(ty);
        if let (ValType::I64, Some(shift)) = (wasm, power_of_two(op, right)) {
            return self.divide_by_power(op, left, ty, shift);
        }
        if matches!(op, "sdiv" | "srem" | "ashr") {
            self.push_signed(left, ty)?;
            self.push_signed(right, ty)?;
        } else {
            self.push(left, ty)?;
            self.push(right, ty)?;
        }
        self.ins(int_op(op, wasm == ValType::I64).ok_or_else(|| format!("no integer `{op}`"))?);
        self.mask(width);
        Ok(())
    }

    /// Signed `i64` division or remainder by `2^shift` without a divide: the
    /// dividend is biased by `2^shift - 1` when negative, so the shift rounds
    /// toward zero.
    fn divide_by_power(&mut self, op: &str, left: &Val, ty: &Ty, shift: i64) -> Emit {
        let biased = [
            Ins::I64Const(63),
            Ins::I64ShrS,
            Ins::I64Const(64 - shift),
            Ins::I64ShrU,
            Ins::I64Add,
        ];
        if op == "srem" {
            self.push(left, ty)?;
        }
        self.push(left, ty)?;
        self.push(left, ty)?;
        for instruction in biased {
            self.ins(instruction);
        }
        let tail: &[Ins] = if op == "srem" {
            &[Ins::I64Const(-(1_i64 << shift)), Ins::I64And, Ins::I64Sub]
        } else {
            &[Ins::I64Const(shift), Ins::I64ShrS]
        };
        for instruction in tail {
            self.ins(instruction.clone());
        }
        Ok(())
    }

    fn float_binary(&mut self, op: &str, ty: &Ty, left: &Val, right: &Val, wide: bool) -> Emit {
        self.push(left, ty)?;
        self.push(right, ty)?;
        let instruction = match (op, wide) {
            ("fadd", true) => Ins::F64Add,
            ("fsub", true) => Ins::F64Sub,
            ("fmul", true) => Ins::F64Mul,
            ("fdiv", true) => Ins::F64Div,
            ("fadd", false) => Ins::F32Add,
            ("fsub", false) => Ins::F32Sub,
            ("fmul", false) => Ins::F32Mul,
            ("fdiv", false) => Ins::F32Div,
            ("frem", _) => {
                let name = if wide { "fmod" } else { "fmodf" };
                Ins::Call(self.cx.function(name)?.index)
            }
            _ => return Err(format!("no float `{op}`")),
        };
        self.ins(instruction);
        Ok(())
    }

    pub(crate) fn int_compare(&mut self, pred: &str, ty: &Ty, left: &Val, right: &Val) -> Emit {
        let wide = self.val_type(ty)? == ValType::I64;
        if pred.starts_with('s') {
            self.push_signed(left, ty)?;
            self.push_signed(right, ty)?;
        } else {
            self.push(left, ty)?;
            self.push(right, ty)?;
        }
        self.ins(compare_op(pred, wide).ok_or_else(|| format!("no comparison `{pred}`"))?);
        Ok(())
    }

    /// An unordered predicate is the negation of the ordered opposite.
    fn float_compare(&mut self, pred: &str, ty: &Ty, left: &Val, right: &Val) -> Emit {
        let wide = self.val_type(ty)? == ValType::F64;
        let (ordered, negate) = match pred {
            "oeq" | "ogt" | "oge" | "olt" | "ole" | "une" => (pred, false),
            "ueq" => {
                self.float_order("one", ty, left, right, wide)?;
                self.ins(Ins::I32Eqz);
                return Ok(());
            }
            "ugt" => ("ole", true),
            "uge" => ("olt", true),
            "ult" => ("oge", true),
            "ule" => ("ogt", true),
            "one" | "ord" | "uno" => return self.float_order(pred, ty, left, right, wide),
            _ => return Err(format!("no float comparison `{pred}`")),
        };
        self.push(left, ty)?;
        self.push(right, ty)?;
        self.ins(float_compare_op(ordered, wide));
        if negate {
            self.ins(Ins::I32Eqz);
        }
        Ok(())
    }

    /// `one` is less-or-greater; `ord` is both-equal-to-themselves; `uno` is its negation.
    fn float_order(&mut self, pred: &str, ty: &Ty, left: &Val, right: &Val, wide: bool) -> Emit {
        let (first, second) = if pred == "one" {
            ("olt", "ogt")
        } else {
            ("oeq", "oeq")
        };
        let pairs = if pred == "one" {
            [(left, right), (left, right)]
        } else {
            [(left, left), (right, right)]
        };
        for ((a, b), op) in pairs.into_iter().zip([first, second]) {
            self.push(a, ty)?;
            self.push(b, ty)?;
            self.ins(float_compare_op(op, wide));
        }
        self.ins(if pred == "one" {
            Ins::I32Or
        } else {
            Ins::I32And
        });
        if pred == "uno" {
            self.ins(Ins::I32Eqz);
        }
        Ok(())
    }
}

/// The runtime function that widens or narrows a binary16 value through
/// binary32; `bitcast` to and from `i16` keeps the bits and needs none.
pub(crate) fn half_helper(op: &str, from: &Ty, to: &Ty) -> Option<&'static str> {
    match (op, from, to) {
        ("fpext", Ty::Half, Ty::F32 | Ty::F64) => Some("__extendhfsf2"),
        ("fptrunc", Ty::F32, Ty::Half) => Some("__truncsfhf2"),
        _ => None,
    }
}

fn float_to_int(signed: bool, from: ValType, into: ValType) -> Ins {
    match (from, into, signed) {
        (ValType::F64, ValType::I64, true) => Ins::I64TruncSatF64S,
        (ValType::F64, ValType::I64, false) => Ins::I64TruncSatF64U,
        (ValType::F64, _, true) => Ins::I32TruncSatF64S,
        (ValType::F64, _, false) => Ins::I32TruncSatF64U,
        (_, ValType::I64, true) => Ins::I64TruncSatF32S,
        (_, ValType::I64, false) => Ins::I64TruncSatF32U,
        (_, _, true) => Ins::I32TruncSatF32S,
        (_, _, false) => Ins::I32TruncSatF32U,
    }
}

/// The exponent when `op` divides by a constant power of two above one.
fn power_of_two(op: &str, right: &Val) -> Option<i64> {
    let Val::Int(divisor @ 2..=0x4000_0000_0000_0000) = right else {
        return None;
    };
    (matches!(op, "sdiv" | "srem") && divisor.count_ones() == 1)
        .then(|| i64::from(divisor.trailing_zeros()))
}

fn int_op(op: &str, wide: bool) -> Option<Ins> {
    Some(match (op, wide) {
        ("add", true) => Ins::I64Add,
        ("sub", true) => Ins::I64Sub,
        ("mul", true) => Ins::I64Mul,
        ("sdiv", true) => Ins::I64DivS,
        ("udiv", true) => Ins::I64DivU,
        ("srem", true) => Ins::I64RemS,
        ("urem", true) => Ins::I64RemU,
        ("and", true) => Ins::I64And,
        ("or", true) => Ins::I64Or,
        ("xor", true) => Ins::I64Xor,
        ("shl", true) => Ins::I64Shl,
        ("lshr", true) => Ins::I64ShrU,
        ("ashr", true) => Ins::I64ShrS,
        ("add", false) => Ins::I32Add,
        ("sub", false) => Ins::I32Sub,
        ("mul", false) => Ins::I32Mul,
        ("sdiv", false) => Ins::I32DivS,
        ("udiv", false) => Ins::I32DivU,
        ("srem", false) => Ins::I32RemS,
        ("urem", false) => Ins::I32RemU,
        ("and", false) => Ins::I32And,
        ("or", false) => Ins::I32Or,
        ("xor", false) => Ins::I32Xor,
        ("shl", false) => Ins::I32Shl,
        ("lshr", false) => Ins::I32ShrU,
        ("ashr", false) => Ins::I32ShrS,
        _ => return None,
    })
}

fn compare_op(pred: &str, wide: bool) -> Option<Ins> {
    Some(match (pred, wide) {
        ("eq", true) => Ins::I64Eq,
        ("ne", true) => Ins::I64Ne,
        ("slt", true) => Ins::I64LtS,
        ("sle", true) => Ins::I64LeS,
        ("sgt", true) => Ins::I64GtS,
        ("sge", true) => Ins::I64GeS,
        ("ult", true) => Ins::I64LtU,
        ("ule", true) => Ins::I64LeU,
        ("ugt", true) => Ins::I64GtU,
        ("uge", true) => Ins::I64GeU,
        ("eq", false) => Ins::I32Eq,
        ("ne", false) => Ins::I32Ne,
        ("slt", false) => Ins::I32LtS,
        ("sle", false) => Ins::I32LeS,
        ("sgt", false) => Ins::I32GtS,
        ("sge", false) => Ins::I32GeS,
        ("ult", false) => Ins::I32LtU,
        ("ule", false) => Ins::I32LeU,
        ("ugt", false) => Ins::I32GtU,
        ("uge", false) => Ins::I32GeU,
        _ => return None,
    })
}

fn float_compare_op(pred: &str, wide: bool) -> Ins {
    match (pred, wide) {
        ("oeq", true) => Ins::F64Eq,
        ("une", true) => Ins::F64Ne,
        ("olt", true) => Ins::F64Lt,
        ("ole", true) => Ins::F64Le,
        ("ogt", true) => Ins::F64Gt,
        ("oeq", false) => Ins::F32Eq,
        ("une", false) => Ins::F32Ne,
        ("olt", false) => Ins::F32Lt,
        ("ole", false) => Ins::F32Le,
        ("ogt", false) => Ins::F32Gt,
        (_, false) => Ins::F32Ge,
        (_, true) => Ins::F64Ge,
    }
}
