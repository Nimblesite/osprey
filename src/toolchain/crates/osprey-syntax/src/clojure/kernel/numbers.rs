//! Arithmetic on whole numbers and doubles, and the order `compare` gives.
//! Implements [FLAVOR-CLOJURE-VALUES].

pub(super) const SOURCE: &str = r#"// Numbers

fn clj_overflow() -> any = clj_fail("ArithmeticException", "long overflow")
fn clj_whole(result: Result<int, ArithFault>) -> any = match result {
    Success { value } => value
    Error { message: _ } => clj_overflow()
}
fn clj_real(value: any) -> float = match value {
    n: int => toFloat(n)
    n: float => n
    _ => {
        let _ = clj_notNumber(value)
        0.0
    }
}
fn clj_add(a: any, b: any) -> any = match a {
    x: int => match b {
        y: int => clj_whole(try (x + y))
        _ => clj_real(a) + clj_real(b)
    }
    _ => clj_real(a) + clj_real(b)
}
fn clj_sub(a: any, b: any) -> any = match a {
    x: int => match b {
        y: int => clj_whole(try (x - y))
        _ => clj_real(a) - clj_real(b)
    }
    _ => clj_real(a) - clj_real(b)
}
fn clj_mul(a: any, b: any) -> any = match a {
    x: int => match b {
        y: int => clj_whole(try (x * y))
        _ => clj_real(a) * clj_real(b)
    }
    _ => clj_real(a) * clj_real(b)
}
fn clj_less(a: any, b: any) -> bool = match a {
    x: int => match b {
        y: int => x < y
        _ => clj_real(a) < clj_real(b)
    }
    _ => clj_real(a) < clj_real(b)
}
fn clj_div(a: any, b: any) -> any = match a {
    x: int => match b {
        y: int => clj_divided(x, y)
        _ => floatDiv(clj_real(a), clj_real(b))
    }
    _ => match b {
        0 => clj_divideByZero()
        _ => floatDiv(clj_real(a), clj_real(b))
    }
}
fn clj_divideByZero() -> any = clj_fail("ArithmeticException", "Divide by zero")
fn clj_divided(x: int, y: int) -> any = match y {
    0 => clj_divideByZero()
    _ => match try intDiv(x, y) {
        Success { value } => match wrapMul(value, y) == x {
            true => value
            false => clj_fail("ArithmeticException", "${toString(x)}/${toString(y)} is a ratio, which Osprey's Clojure flavor does not have. Divide by a double, or use quot")
        }
        Error { message: _ } => clj_overflow()
    }
}
fn clj_quotient(a: any, b: any) -> any = match a {
    x: int => match b {
        0 => clj_divideByZero()
        y: int => match try intDiv(x, y) {
            Success { value } => value
            Error { message: _ } => clj_overflow()
        }
        _ => clj_realQuotient(clj_real(a), clj_real(b))
    }
    _ => clj_realQuotient(clj_real(a), clj_real(b))
}
fn clj_realQuotient(x: float, y: float) -> any = match y == 0.0 {
    true => clj_divideByZero()
    false => trunc(floatDiv(x, y))
}
fn clj_remainder(a: any, b: any) -> any = match a {
    x: int => match b {
        0 => clj_divideByZero()
        y: int => wrapSub(x, wrapMul(try intDiv(x, y) ?: x, y))
        _ => clj_realRemainder(clj_real(a), clj_real(b))
    }
    _ => clj_realRemainder(clj_real(a), clj_real(b))
}
fn clj_realRemainder(x: float, y: float) -> any = match y == 0.0 {
    true => clj_divideByZero()
    false => x - trunc(floatDiv(x, y)) * y
}
fn clj_atMost(a: any, b: any) -> bool = match a {
    x: int => match b {
        y: int => x <= y
        _ => clj_real(a) <= clj_real(b)
    }
    _ => clj_real(a) <= clj_real(b)
}
// `==`, and `zero?` against 0: an integer and a double of one value are the same number.
fn clj_same(a: any, b: any) -> bool = match a {
    x: int => match b {
        y: int => x == y
        _ => clj_real(a) == clj_real(b)
    }
    _ => clj_real(a) == clj_real(b)
}
fn clj_toDouble(value: any) -> any = clj_real(value)
fn clj_toLong(value: any) -> any = match value {
    _v: int => value
    x: float => match floatToInt(x) {
        Success { value: n } => n
        Error { message: _ } => clj_fail("IllegalArgumentException", "Value out of range for long: ${clj_floatText(x)}")
    }
    c: CljChar => codePointAt(c.text, 0) ?: 0
    _ => clj_notNumber(value)
}
fn clj_toChar(value: any) -> any = match value {
    _v: CljChar => value
    n: int => match fromCodePoint(n) {
        Success { value: text } => clj_character(text)
        Error { message: _ } => clj_fail("IllegalArgumentException", "Value out of range for char: ${toString(n)}")
    }
    _ => clj_notNumber(value)
}
fn clj_parseLong(text: any) -> any = match text {
    s: string => match parseInt(match startsWith(s, "+") {
        true => clj_tail(s, 1)
        false => s
    }) {
        Success { value } => value
        Error { message: _ } => clj_nil()
    }
    _ => clj_notA("a string", text)
}
fn clj_parseDouble(text: any) -> any = match text {
    s: string => match parseFloat(trim(s)) {
        Success { value } => value
        Error { message: _ } => clj_nil()
    }
    _ => clj_notA("a string", text)
}

// Order, as `compare` gives it

fn clj_sign(less: bool, same: bool) -> int = match same {
    true => 0
    false => match less {
        true => -1
        false => 1
    }
}
fn clj_order(a: any, b: any) -> any = clj_compared(a, b)
fn clj_compared(a: any, b: any) -> int = match a {
    _v: CljNil => match b {
        _w: CljNil => 0
        _ => -1
    }
    x: string => match b {
        y: string => clj_textOrder(x, y)
        _ => clj_unordered(a, b)
    }
    x: CljKeyword => match b {
        y: CljKeyword => clj_textOrder(x.name, y.name)
        _ => clj_unordered(a, b)
    }
    x: CljSymbol => match b {
        y: CljSymbol => clj_textOrder(x.label, y.label)
        _ => clj_unordered(a, b)
    }
    x: CljChar => match b {
        y: CljChar => wrapSub(codePointAt(x.text, 0) ?: 0, codePointAt(y.text, 0) ?: 0)
        _ => clj_unordered(a, b)
    }
    x: bool => match b {
        y: bool => clj_sign(y, x == y)
        _ => clj_unordered(a, b)
    }
    xs: List<any> => match b {
        ys: List<any> => match length(xs) == length(ys) {
            true => clj_itemOrder(xs, ys, 0)
            false => clj_sign(length(xs) < length(ys), false)
        }
        _ => clj_unordered(a, b)
    }
    _ => match b {
        _w: CljNil => 1
        _w: int => clj_sign(clj_less(a, b), clj_same(a, b))
        _w: float => clj_sign(clj_less(a, b), clj_same(a, b))
        _ => clj_unordered(a, b)
    }
}
fn clj_unordered(a: any, b: any) -> int = match b {
    _v: CljNil => 1
    _ => {
        let _ = clj_fail("ClassCastException", "${clj_written(a)} and ${clj_written(b)} cannot be compared")
        0
    }
}
fn clj_itemOrder(xs: List<any>, ys: List<any>, i: int) -> int = match i >= length(xs) {
    true => 0
    false => match clj_compared(clj_at(xs, i), clj_at(ys, i)) {
        0 => clj_itemOrder(xs, ys, wrapAdd(i, 1))
        found => found
    }
}
// Java's `String.compareTo`: the first difference, or the difference in length.
fn clj_textOrder(x: string, y: string) -> int = match x == y {
    true => 0
    false => clj_charOrder(x, y, 0)
}
fn clj_charOrder(x: string, y: string, i: int) -> int = match codePointAt(x, i) {
    Success { value: a } => match codePointAt(y, i) {
        Success { value: b } => match a == b {
            true => clj_charOrder(x, y, wrapAdd(i, clj_charWidth(x, i)))
            false => clj_unitOrder(a, b)
        }
        Error { message: _ } => clj_unitCount(x, i, 0)
    }
    Error { message: _ } => wrapSub(0, clj_unitCount(y, i, 0))
}
// Two characters differ in their first unit, or in the second when they share the first.
fn clj_unitOrder(a: int, b: int) -> int = match clj_firstUnit(a) == clj_firstUnit(b) {
    true => wrapSub(a, b)
    false => wrapSub(clj_firstUnit(a), clj_firstUnit(b))
}
fn clj_firstUnit(point: int) -> int = match point < 65536 {
    true => point
    false => wrapAdd(55296, shiftRight(wrapSub(point, 65536), 10))
}
fn clj_charWidth(text: string, i: int) -> int = match codePointAt(text, i) {
    Success { value } => codePointWidth(value) ?: 1
    Error { message: _ } => 1
}
"#;
