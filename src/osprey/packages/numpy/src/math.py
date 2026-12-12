# osprey: flavor=python
# osprey: namespace=numpy
# osprey: module=Math
"""Pure float helpers the flavor does not expose as builtins yet.

`Array` reuses numpy's names `exp`, `sqrt` and `tanh`, which shadow the
flavor's builtins of the same name throughout that module; the wrappers here
capture the builtins under distinct names. `ceil_int`, `floor_int` and
`trunc_int` build float->int conversion out of `toString`/`parseInt` because
the flavor has no floatToInt/ceil/floor builtin yet (the compiler pi is adding
them; this port works around the gap). Implements [BUILTIN-MATH],
[BUILTIN-MATH-ROUNDING].
"""

__all__ = [
    "exp_of", "sqrt_of", "tanh_of", "ln_of", "pow10", "trunc_int", "ceil_int",
    "floor_int",
    "variance",
]

NAN_WORD = 9221120237041090560
INFINITY_WORD = 9218868437227405312


def exp_of(x):
    """The flavor's `exp`, renamed so `Array.exp` keeps numpy's name.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{exp_of(0.0)} {exp_of(1.0)} {exp_of(-1.0)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    1.0 2.718281828459045 0.36787944117144233
    Success(0)
    ```
    """
    return exp(x)


def sqrt_of(x):
    """The flavor's `sqrt`, renamed so `Array.sqrt` keeps numpy's name.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{sqrt_of(0.0)} {sqrt_of(4.0)} {sqrt_of(2.0)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    0.0 2.0 1.4142135623730951
    Success(0)
    ```
    """
    return sqrt(x)


def tanh_of(x):
    """The flavor's `tanh`, renamed so `Array.tanh` keeps numpy's name.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{tanh_of(0.0)} {tanh_of(1.0)} {tanh_of(-1.0)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    0.0 0.7615941559557649 -0.7615941559557649
    Success(0)
    ```
    """
    return tanh(x)


def ln_of(x):
    """The flavor's `ln` (natural log), which numpy calls `log`.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{ln_of(1.0)} {ln_of(2.718281828459045)} {ln_of(0.5)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    0.0 1.0 -0.6931471805599453
    Success(0)
    ```
    """
    return ln(x)


def pow10(n):
    """10 raised to a non-negative integer power, by repeated multiplication.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{pow10(0)} {pow10(3)} {pow10(6)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    1 1000 1000000
    Success(0)
    ```
    """
    return fold(range(n), 1, lambda acc, _: acc * 10)


def trunc_int(x):
    """Float -> int truncation toward zero, parsed from `toString` because the
    flavor has no floatToInt builtin yet. Handles the repr's optional sign,
    decimal point and `e` exponent.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{trunc_int(2.7)} {trunc_int(-2.7)} {trunc_int(123456.789)} {trunc_int(0.000001)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    2 -2 123456 0
    Success(0)
    ```
    """
    s = toString(x)
    neg = startsWith(s, "-")
    body = unwrap_or(substring(s, 1, length(s)), "0") if neg else s
    pieces = unwrap_or(split(body, "e"), [body, "0"])
    mantissa = unwrap_or(listGet(pieces, 0), "0")
    exp = unwrap_or(parseInt(unwrap_or(listGet(pieces, 1), "0")), 0)
    mparts = unwrap_or(split(mantissa, "."), [mantissa, ""])
    whole = unwrap_or(listGet(mparts, 0), "0")
    frac = unwrap_or(listGet(mparts, 1), "")
    base = unwrap_or(parseInt(whole + frac), 0)
    shift = exp - length(frac)
    mag = base * pow10(shift) if shift >= 0 else intDiv(base, pow10(0 - shift))
    return 0 - mag if neg else mag


def ceil_int(x):
    """Smallest integer >= x, via truncation (no ceil builtin yet).

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{ceil_int(2.1)} {ceil_int(-2.9)} {ceil_int(3.0)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    3 -2 3
    Success(0)
    ```
    """
    t = trunc_int(x)
    return t + (1 if x > toFloat(t) else 0)


def floor_int(x):
    """Largest integer <= x, via truncation (no floor builtin yet).

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{floor_int(2.9)} {floor_int(-2.1)} {floor_int(3.0)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    2 -3 3
    Success(0)
    ```
    """
    t = trunc_int(x)
    return t - (1 if x < toFloat(t) else 0)


def variance(total, count, ddof):
    """NumPy clamps nonpositive variance degrees of freedom to zero.

    # Examples
    ```osprey native
    from numpy import Errors

    def work():
        print(f"{variance(8.0, 4, 1)} {variance(6.0, 3, 0)} {variance(1.0, 1, 1)} {variance(0.0, 1, 1)}")

    match attempt(lambda: print(Errors.checked(work))):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    2.6666666666666665 2.0 inf nan
    Success(0)
    ```
    """
    if count <= ddof:
        return floatFromBits(NAN_WORD) if total == 0.0 or total != total else floatFromBits(INFINITY_WORD)
    else:
        return total / toFloat(count - ddof)
