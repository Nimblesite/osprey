# osprey: flavor=python
# osprey: namespace=ir_lean
# osprey: module=Floats
"""An MLIR `f64` literal as the signed 64-bit word of its IEEE-754 bits
([IR-LEAN-TRANSLATE]).

Only a literal whose value is a whole number below 2^53 in
magnitude is read, so its bits are exact; any other literal is an `Error`.
"""

from xdsl import Ir

__all__ = ["whole_bits", "is_f64_type", "constant_bits"]

NOT_WHOLE = "a constant that is not an integer"
"""Why a literal is refused."""

F64_EXACT = 9007199254740991
"""2^53 - 1: every whole number up to it is an exact `f64` with a 52-bit mantissa."""

MANTISSA_UNIT = 4503599627370496
"""2^52: the implicit leading bit of a normal `f64` mantissa."""

SIGN_BIT = -9223372036854775808
"""The sign bit, as a signed word."""

MAX_DIGITS = 16
"""More digits than this could pass 2^53."""

MIN_EXPONENT = -16
"""A smaller decimal exponent leaves no whole number within 2^53."""


def zeros(n, acc):
    """`acc` followed by `n` zero digits."""
    return acc if n <= 0 else zeros(wrapSub(n, 1), acc + "0")


def top_bit(n, e, p):
    """The index of `n`'s highest set bit, `p` being 2^`e`."""
    return e if wrapMul(p, 2) > n else top_bit(n, wrapAdd(e, 1), wrapMul(p, 2))


def doubled(n, times):
    """`n` doubled `times` times."""
    return n if times <= 0 else doubled(wrapMul(n, 2), wrapSub(times, 1))


def magnitude_bits(n):
    """The bits of the positive whole number `n` (below 2^53) as an `f64`."""
    e = top_bit(n, 0, 1)
    shifted = doubled(n, wrapSub(52, e))
    return wrapAdd(wrapMul(wrapAdd(1023, e), MANTISSA_UNIT), wrapSub(shifted, MANTISSA_UNIT))


def all_zero(text):
    """Whether every character of `text` is `0`."""
    return text == "" or (take(text, 1) == "0" and all_zero(drop(text, 1)))


def whole_digits(digits, scale):
    """`digits` scaled by 10^`scale` as a digit string, when that is whole."""
    kept = wrapAdd(len(digits), scale)
    if scale >= 0:
        return Success(value=zeros(scale, digits))
    elif kept > 0 and all_zero(drop(digits, kept)):
        return Success(value=take(digits, kept))
    else:
        return Error(message=NOT_WHOLE)


def in_range(digits):
    """The whole number `digits` names, when it is below 2^53."""
    if len(digits) > MAX_DIGITS:
        return Error(message=NOT_WHOLE)
    else:
        match parseInt(digits):
            case Success(value=n):
                return Success(value=n) if n >= 0 and n <= F64_EXACT else Error(message=NOT_WHOLE)
            case Error:
                return Error(message=NOT_WHOLE)


def scaled(digits, frac, exp):
    """The whole number `digits` with `frac` fraction digits times 10^`exp`."""
    if exp > MIN_EXPONENT and exp < MAX_DIGITS:
        return andThen(whole_digits(digits, wrapSub(exp, len(frac))), in_range)
    else:
        return Error(message=NOT_WHOLE)


def magnitude(text):
    """The whole number an unsigned literal such as `5.000000e+00` names."""
    parts = unwrap_or(split(text, "e"), [text])
    mantissa = unwrap_or(listGet(parts, 0), "")
    exponent = unwrap_or(replace(unwrap_or(listGet(parts, 1), "0"), "+", ""), "0")
    halves = unwrap_or(split(mantissa, "."), [mantissa])
    whole = unwrap_or(listGet(halves, 0), "")
    frac = unwrap_or(listGet(halves, 1), "")
    match parseInt(exponent):
        case Success(value=exp):
            return scaled(whole + frac, frac, exp)
        case Error:
            return Error(message=NOT_WHOLE)


def whole_bits(text):
    """The bits of a whole-number `f64` literal as a signed 64-bit word.

    # Examples
    ```osprey
    from ir_lean import Floats

    print(f"{unwrap_or(Floats.whole_bits(\"5.000000e+00\"), 0)} {unwrap_or(Floats.whole_bits(\"- 0.000000e+00\"), 0)} {unwrap_or(Floats.whole_bits(\"1.500000e+00\"), 7)}")
    ```
    ```output
    4617315517961601024 -9223372036854775808 7
    ```
    """
    negative = startsWith(text, "-")
    signless = drop(text, 1) if negative else text
    unsigned = unwrap_or(replace(signless, " ", ""), signless)
    match magnitude(unsigned):
        case Success(value=n):
            bits = 0 if n == 0 else magnitude_bits(n)
            return Success(value=wrapAdd(bits, SIGN_BIT) if negative else bits)
        case Error(message=m):
            return Error(message=m)


def is_f64_type(attr):
    """Whether `attr` is the IEEE-754 binary64 type `f64`.

    # Examples
    ```osprey
    from ir_lean import Floats
    from xdsl import Ir

    print(f"{Floats.is_f64_type(Ir.UnregisteredAttr(text='f64'))} {Floats.is_f64_type(Ir.IntegerType(width=64))}")
    ```
    ```output
    true false
    ```
    """
    match attr:
        case Ir.UnregisteredAttr(text=text):
            return text == "f64"
        case _:
            return False


def constant_bits(op) -> Result[int, str]:
    """A whole-number `f64` constant as the signed 64-bit word of its bits.

    # Examples
    ```osprey
    from ir_lean import Floats
    from xdsl import Ir

    two = Ir.Operation(name="llvm.mlir.constant", results=["%0"], operands=[], successors=[], properties=[Ir.NamedAttr(name="value", value=Ir.UnregisteredAttr(text="2.000000e+00"))], attributes=[], regions=[], operand_types=[], result_types=[Ir.UnregisteredAttr(text="f64")], line=1)
    print(Floats.constant_bits(two))
    ```
    ```output
    Success(4611686018427387904)
    ```
    """
    if not is_f64_type(unwrap_or(listGet(op.result_types, 0), Ir.UnitAttr())):
        return Error(message=NOT_WHOLE)
    else:
        match Ir.get_attr(op.properties, "value"):
            case Success(value=Ir.UnregisteredAttr(text=text)):
                return whole_bits(text)
            case Success(value=_):
                return Error(message=NOT_WHOLE)
            case Error(message=_):
                return Error(message=NOT_WHOLE)
