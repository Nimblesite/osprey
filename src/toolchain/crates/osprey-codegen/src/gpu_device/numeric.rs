//! Native binary32 expressions, conversions and word boundaries
//! [GPU-DEVICE-NATIVE]. Sized integers compute at their own width through the
//! checked helpers of `gpu_device_lib.metal`; `float16` computes in binary32
//! and narrows once at the store boundary.
use super::emit::{Emitted, Emitter};
use super::Ty;
use osprey_ast::Expr;
use osprey_types::numeric::Numeric;

/// A `float` narrowed to binary32: a literal's rounding happens here, once, so
/// a kernel does not repeat the software narrowing per thread; any other value
/// narrows on the device.
fn narrowed(value: &str) -> String {
    let word = value
        .strip_prefix("0x")
        .and_then(|hex| hex.strip_suffix("ul"))
        .and_then(|hex| u64::from_str_radix(hex, 16).ok())
        .and_then(|bits| num_traits::ToPrimitive::to_f32(&f64::from_bits(bits)));
    match word {
        Some(value) => format!("gpu_float32_from_bits(0x{:08x}u)", value.to_bits()),
        None => format!("gpu_float32_from_bits(narrow32({value}))"),
    }
}

/// A float literal travels at the target's compute width.
pub(super) fn fit_literal(expr: &Expr, ty: Ty, value: String, target: Ty) -> (Ty, String) {
    if ty == Ty::FLOAT && target == Ty::FLOAT32 && super::dialect::is_literal(expr) {
        (target, narrowed(&value))
    } else {
        (ty, value)
    }
}

/// The checked-helper suffix of an integer type: `_i8`, `_u16`, empty for `int`.
pub(super) fn suffix(n: Numeric) -> &'static str {
    match (n.is_signed(), n.bits) {
        (true, 8) => "_i8",
        (true, 16) => "_i16",
        (true, 32) => "_i32",
        (true, _) => "",
        (false, 8) => "_u8",
        (false, 16) => "_u16",
        (false, _) => "_u32",
    }
}

pub(super) fn uniform_value(ty: Ty, word: &str) -> String {
    match ty {
        Ty::FLOAT32 => format!("gpu_float32_from_bits((uint)({word}))"),
        Ty::Num(n) if n.is_float() && n.bits == 16 => {
            format!("gpu_f16_to_f32((ushort)({word}))")
        }
        _ => ty.value_of(word),
    }
}

pub(super) fn state_word(ty: Ty, value: &str) -> String {
    match ty {
        Ty::FLOAT32 => format!("(ulong)gpu_float32_bits({value})"),
        Ty::Num(n) if n.is_float() && n.bits == 16 => {
            format!("(ulong)gpu_f32_to_f16({value})")
        }
        _ => ty.word_of(value),
    }
}

/// One kernel conversion [BUILTIN-CONVERT-FLOAT] [BUILTIN-CONVERT-INT]:
/// `toFloat32` of a `float` is `narrow32`, `toFloat` of a `float32` its
/// `widen32`; integer narrowing records overflow before the device cast.
/// A `float16` target rounds once from the source width, then widens exactly
/// to its binary32 compute type ([GPU-DEVICE-NATIVE]).
pub(super) fn convert(
    emitter: &mut Emitter<'_>,
    target: Ty,
    source: Ty,
    value: &str,
) -> Option<(Ty, String)> {
    let Ty::Num(t) = target else { return None };
    let Ty::Num(s) = source else { return None };
    let compute = target.compute();
    let text = if t == s {
        value.to_owned()
    } else {
        match (t, s) {
            (Numeric::FLOAT32, Numeric::FLOAT) => narrowed(value),
            (Numeric::FLOAT, Numeric::FLOAT32) => format!("widen32(gpu_float32_bits({value}))"),
            (Numeric::FLOAT16, Numeric::FLOAT32) => format!("gpu_f32_narrow16({value})"),
            (Numeric::FLOAT16, Numeric::FLOAT) => {
                format!("gpu_f16_to_f32(gpu_f64_to_f16({value}))")
            }
            (Numeric::FLOAT16, _) if s.is_integer() => {
                format!("gpu_f16_to_f32(gpu_f64_to_f16(from_long((long)({value}))))")
            }
            (Numeric::FLOAT, _) if s.is_integer() => format!("from_long((long)({value}))"),
            (Numeric::FLOAT32, _) if s.is_integer() => format!("((float)({value}))"),
            (_, _) if t.is_integer() && s.is_integer() => {
                return Some(emitter.checked(
                    compute,
                    &format!("osprey_convert{}((long)({value}), fault)", suffix(t)),
                ));
            }
            _ => return None,
        }
    };
    Some((compute, text))
}

/// A conversion named for a numeric type, usable as a kernel by name.
fn conversion(name: &str) -> Option<Numeric> {
    Numeric::conversion_target(name)
}

/// Unary builtins whose device form exists for every scalar type: the named
/// conversions and the binary32 math entries.
fn builtin(emitter: &mut Emitter<'_>, name: &str, values: &[(Ty, String)]) -> Option<Emitted> {
    let [(ty, value)] = values else { return None };
    if let Some(target) = conversion(name) {
        return convert(emitter, Ty::Num(target), *ty, value).map(Ok);
    }
    if matches!(*ty, Ty::Num(Numeric::FLOAT32))
        && matches!(name, "sqrt" | "exp" | "ln" | "tanh" | "abs")
    {
        return Some(Ok((*ty, format!("gpu32_{name}({value})"))));
    }
    None
}

impl Emitter<'_> {
    pub(super) fn with_float_context(
        &mut self,
        target: Ty,
        work: impl FnOnce(&mut Self) -> Emitted,
    ) -> Emitted {
        let previous = std::mem::replace(&mut self.default_float, target);
        let result = work(self);
        self.default_float = previous;
        result
    }

    pub(super) fn builtin(&mut self, name: &str, arguments: &[Expr]) -> Emitted {
        let values = arguments
            .iter()
            .map(|argument| self.expression(argument))
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(result) = builtin(self, name, &values) {
            return result;
        }
        let unary = |ty: Ty, text: String| Ok((ty, text));
        match (name, values.as_slice()) {
            ("intDiv", [(Ty::Num(n), a), (Ty::Num(m), b)]) if n == m && n.is_integer() => Ok(self
                .checked(
                    Ty::Num(*n),
                    &format!("osprey_div{}({a}, {b}, fault)", suffix(*n)),
                )),
            ("sqrt" | "exp" | "ln" | "tanh", [(Ty::FLOAT, a)]) => {
                unary(Ty::FLOAT, format!("{name}64({a})"))
            }
            // The unary float functions of [BUILTIN-MATH] and its sections:
            // one call into the device math library, total and pure.
            (
                "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "sinh" | "cosh" | "asinh"
                | "acosh" | "atanh" | "log2" | "log10" | "log1p" | "expm1" | "erf" | "erfc"
                | "floor" | "ceil" | "trunc" | "round",
                [(Ty::FLOAT, a)],
            ) => unary(Ty::FLOAT, format!("{name}64({a})")),
            // Binary float functions [BUILTIN-MATH-TRIG] [BUILTIN-MATH-LOG]
            // [BUILTIN-MATH-ROUNDING].
            ("pow" | "atan2" | "hypot" | "fmod" | "copysign", [(Ty::FLOAT, a), (Ty::FLOAT, b)]) => {
                unary(Ty::FLOAT, format!("{name}64({a}, {b})"))
            }
            // [BUILTIN-MATH-FLOATDIV] The IEEE quotient with no fault word:
            // binary64 through the software divide, binary32 (and binary16,
            // which computes as binary32) as the device's own division, which
            // the safe math mode keeps IEEE.
            ("floatDiv", [(Ty::FLOAT, a), (Ty::FLOAT, b)]) => {
                unary(Ty::FLOAT, format!("divide64({a}, {b})"))
            }
            ("floatDiv", [(Ty::Num(n), a), (Ty::Num(m), b)]) if n == m && n.is_float() => {
                unary(Ty::Num(*n), format!("((float)(({a}) / ({b})))"))
            }
            // [BUILTIN-FLOAT-BITS] the bit-level views. A device float IS its
            // binary64 word, so floatBits is the identity and floatFromBits a
            // cast of the word.
            ("floatBits", [(Ty::FLOAT, a)]) => unary(Ty::INT, a.clone()),
            ("floatFromBits", [(Ty::INT, a)]) => unary(Ty::FLOAT, a.clone()),
            // The sized views go through the library's exact bit casts. A
            // `float16` value computes as binary32 in a kernel, so its bits
            // widen on the way in and narrow on the way out, exactly, the
            // value being a binary16; the host type checker has already
            // fixed which width `float16Bits` was applied to.
            ("float32Bits", [(Ty::FLOAT32, a)]) => unary(
                Ty::Num(Numeric::INT32),
                format!("((int)gpu_float32_bits({a}))"),
            ),
            ("float32FromBits", [(Ty::Num(Numeric::INT32), a)]) => {
                unary(Ty::FLOAT32, format!("gpu_float32_from_bits((uint)({a}))"))
            }
            ("float16Bits", [(Ty::FLOAT32, a)]) => unary(
                Ty::Num(Numeric::INT16),
                format!("((short)gpu_f32_to_f16({a}))"),
            ),
            ("float16FromBits", [(Ty::Num(Numeric::INT16), a)]) => {
                unary(Ty::FLOAT32, format!("gpu_f16_to_f32((ushort)({a}))"))
            }
            ("abs", [(Ty::Num(n), a)]) if n.is_integer() => Ok(self.checked(
                Ty::Num(*n),
                &format!("osprey_abs{}({a}, fault)", suffix(*n)),
            )),
            ("abs", [(Ty::FLOAT, a)]) => unary(Ty::FLOAT, format!("abs64({a})")),
            // [BUILTIN-BITWISE] the word operations; the shifts are total on
            // the device exactly as on the host.
            ("bitAnd", [(Ty::INT, a), (Ty::INT, b)]) => unary(Ty::INT, format!("(({a}) & ({b}))")),
            ("bitOr", [(Ty::INT, a), (Ty::INT, b)]) => unary(Ty::INT, format!("(({a}) | ({b}))")),
            ("bitXor", [(Ty::INT, a), (Ty::INT, b)]) => unary(Ty::INT, format!("(({a}) ^ ({b}))")),
            ("bitNot", [(Ty::INT, a)]) => unary(Ty::INT, format!("(~({a}))")),
            ("shiftLeft", [(Ty::INT, a), (Ty::INT, b)]) => {
                unary(Ty::INT, format!("shl64({a}, {b})"))
            }
            ("shiftRight", [(Ty::INT, a), (Ty::INT, b)]) => {
                unary(Ty::INT, format!("shr64({a}, {b})"))
            }
            ("shiftRightLogical", [(Ty::INT, a), (Ty::INT, b)]) => {
                unary(Ty::INT, format!("shru64({a}, {b})"))
            }
            ("wrapAdd", [(Ty::INT, a), (Ty::INT, b)]) => {
                unary(Ty::INT, format!("(long)((ulong)({a}) + (ulong)({b}))"))
            }
            ("wrapSub", [(Ty::INT, a), (Ty::INT, b)]) => {
                unary(Ty::INT, format!("(long)((ulong)({a}) - (ulong)({b}))"))
            }
            ("wrapMul", [(Ty::INT, a), (Ty::INT, b)]) => {
                unary(Ty::INT, format!("(long)((ulong)({a}) * (ulong)({b}))"))
            }
            _ => Err(format!("`{name}` has no device form")),
        }
    }
}
