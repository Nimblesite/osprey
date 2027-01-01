# Built-in Functions

Reference for built-in functions available in every Osprey program. A fallible
built-in returns a `Result` ([ERR-RESULT](../language/0004-TypeSystem.md#resultt-e--err-result));
arithmetic built-ins abort `Arith` instead.

Built-ins are shared by both language flavors. Examples use the Default
surface unless an ML example clarifies different call syntax.

## Built-ins as Values — [BUILTIN-VALUES]

A built-in function is a function value. `let say = print` means `let say = |x| => print(x)`, in every flavor, so a built-in works wherever a declared function does: under another name, in a module's `let`, reassigned, handed to a function, returned from one, or held in a record or a list. A call that reaches it that way gives the direct call's answer, effects, faults and sandbox refusals.

- **A plain second name is the built-in itself.** Each use of an unannotated, immutable `let` that only names a built-in, or names such a name again, is a use of the built-in. So `let bigger = max` takes two `int`s in one call and two `float`s in the next, and a lazy `map` under another name stays one pipeline.
- **Any other binding is a value of one type.** That covers `mut`, an annotated `let`, a parameter, a field and an element.
- **A program's own binding wins.** A parameter or a local with the name of a built-in, or of a second name, hides it inside its scope and nowhere else.
- **Some built-ins need what is written in their own call.** `spawnProcess`, `spawnArgv` and `httpListen` take a callback that must be shown to end ([ERR-FIBER](../language/0011-LightweightFibersAndConcurrency.md#fibers-and-c-callbacks-err-fiber)), and `expectAll` and `checkAll` read their list literal ([TESTING-ASSERT-ALL](../language/0027-TestingFramework.md#grouped-assertions--testing-assert-all)). They work under a second name and are refused as any other value. `signalDependencies` and `signalSnapshot` report `<unknown>` for a callback they receive through a function.

`await` is a keyword, not a built-in function.

## Basic I/O Functions

### `print(value: printable) -> Unit` — [BUILTIN-PRINT]

`printable` is documentation shorthand, not a user-declared type. Every value made of data is printable: `int`, `float`, `bool`, `string`, `Unit`, a record, a union, a `List` of printable elements, a `Result<T, E>` whose two sides are printable, and an erased `any`. A function, `Map`, iterator, fiber, channel, pointer, GPU buffer or capability is rejected at compile time, alone or as a record field, union variant field, list element or `Result` side, through any number of generic calls. `print` appends a newline.

A value renders the way its literal is written — [BUILTIN-PRINT-FORM]:

| Value | Rendering |
| --- | --- |
| `int`, `float`, `bool` | the literal: `42`, `2.5`, `true` |
| `string` | its text; in quotes when it is inside a record, variant or list |
| `Unit` | `0` |
| record | `{ code: 1, why: "empty" }`, fields in declaration order |
| union variant | `DivZero`, `Overflow { by: 3 }`, `Node(Leaf, Leaf)` |
| `List` | `[1, 2, 3]`, `[]` when empty |
| `Result` | `Success(value)` or `Error(payload)`, the payload as `toString` renders it ([ERR-RESULT-FORMAT](../language/0004-TypeSystem.md#formatting--err-result-format)) |

A record prints its fields and not its type name: records are structural, so two declarations with the same fields are the same shape and print alike. A quoted string is escaped exactly as its literal is written ([LEX-STRING-LITERAL](../language/0002-LexicalStructure.md#booleans-and-strings--lex-string-literal)): `\"`, `\\`, `\n`, `\r`, `\t`, `\e` and `\0`, so `{ why: "a\"b" }` reads back unambiguously. A string on its own prints as its bare text. Nesting composes: a record holding a list of unions prints each level by its own row. GC, ARC and wasm32 produce the same text. An erased `any` renders through its shape descriptor to the same text as the typed value; a `Map` or opaque runtime handle inside one shows a kind label such as `<map>`, never the pointer word.

A `Map` has no rendering, by design. Its iteration order is unspecified ([BUILTIN-MAP](#mapstring-v--builtin-map)), so any text it printed would either vary with the hash layout, which breaks goldens and assertion equality, or hide a sort inside every `print`. A program states the order it wants: `mapKeys(m) |> listSort` and render each entry. See [TYPE-ANY](../language/0004-TypeSystem.md#the-any-type--type-any).

```osprey
type MathError = DivZero | Overflow { by: int }
type Report = { code: int, why: string, tags: List<int>, cause: MathError }
print(Report { code: 1, why: "empty", tags: [1, 2], cause: Overflow { by: 3 } })
// { code: 1, why: "empty", tags: [1, 2], cause: Overflow { by: 3 } }
```

```osprey-ml
type MathError = DivZero | Overflow { by : int }
type Report = { code : int, why : string, tags : List<int>, cause : MathError }
print (Report(code = 1, why = "empty", tags = [1, 2], cause = Overflow(by = 3)))
// { code: 1, why: "empty", tags: [1, 2], cause: Overflow { by: 3 } }
```

```osprey warns=consecutive-print
print("Hello World")
print(42)
print(true)
```

```osprey-ml warns=consecutive-print
print "Hello World"
print 42
print true
```

### `input() -> Option<string>` — [BUILTIN-INPUT]
Reads one line from standard input (without its trailing newline) and returns
`Some { value: line }`. End-of-file ends a line just as a newline does; at
end-of-file with nothing read, including when stdin is closed or not connected,
the result is `None`, so an empty line and no input never look alike. Each line arrives as `Some`, and `None` means end of input only. Elapsed silence is not
end-of-file: a producer that is connected but has not written yet is waited for,
so a slow writer's line still arrives whole. A launcher that cannot supply input
must close the child's standard input. `input` takes the line and its newline and
nothing behind them, so a key read or a child process that follows gets the rest.
Parse the line with
`parseInt`/`parseFloat` when a number is wanted.

```osprey
let line = input()                 // None if there is no input
let n    = match input() {
    Some { value } => parseInt(value) ?: 0
    None => 0
}
```

```osprey-ml
line = input ()                    // None if there is no input
n =
    match input ()
        Some value =>
            match parseInt value
                Success value => value
                Error _ => 0
        None => 0
```

**[BUILTIN-INPUT-PIECES]** Reading a line from a file, or from a pipe on Linux, takes a few system calls and not one for each byte. A terminal, and a pipe on other systems, is still read byte by byte, because bytes read too far could not be given back.

**[BUILTIN-INPUT-SHARED]** Fibers may call `input()` at the same time. Each line goes to one of them, whole, and none is lost or split. Which fiber gets which line is not fixed.

### `args() -> List<string>` — [BUILTIN-PROCESS-ARGS]
Returns the program's command-line arguments in order, without the program
name. A program started with no arguments gets `[]`. A compiled binary reads
its own argv: `_NSGetArgv` on Apple platforms, the `.init_array` arguments on
Linux and Android, `__argv` on Windows, and WASI `args_get` on wasm32. A library
target loaded into a host process (iOS, Android, Python) reads that process's
argv and environment.

**[CLI-RUN-ARGS]** `osprey <file> --run [flags] -- <args...>` passes everything
after `--` to the program unchanged, including words that look like flags; under
`--target=wasm32` they go to the WASI host. Arguments after `--` without
`--run` are a usage error (exit 2).

```osprey
match listGet(args(), 0) {
    Success { value } => print("first: ${value}")
    Error { message: _ } => print("usage: tool <name>")
}
```

```osprey-ml
main () = print (join (args ()) ",")
```

### `env(name: string) -> Result<string, string>` — [BUILTIN-PROCESS-ENV]
Reads one environment variable. A set variable, even an empty one, is
`Success`; an unset one is `Error("env: variable is not set")`. A WASI host
exposes only the variables it was told to pass through.

```osprey
let token = env("API_TOKEN") ?: ""
```

### `toString(value: printable) -> string` — [BUILTIN-TOSTRING]
Uses the same accepted types and formatting as `print`, without writing output.

## Testing Functions

```osprey
test(name: string, body: fn() -> a) -> Unit
expect(actual: T, expected: T) -> Unit
check(label: string, expected: T, actual: T) -> Unit
```

Their behavior, shadowing rule, TAP output, filtering, discovery, coverage, and
editor integration are specified in [Testing Framework](../language/0027-TestingFramework.md).

## Numeric Functions

The numeric builtins are inside the arithmetic totality guarantee: none may trap, panic, wrap silently, or return an unspecified value ([ARITH-TOTAL](../language/0037-ArithmeticEffects.md#the-guarantee--arith-total)). `abs` and `intDiv` preserve the input numeric type; an unrepresentable integer result aborts `Arith`, handled by `try` ([ARITH-EFFECT](../language/0037-ArithmeticEffects.md#the-model--arith-effect)). `checkedAdd`/`checkedSub`/`checkedMul` return `Result<int, ArithFault>`. The wrapping and saturating helpers are total and perform nothing.

### `abs(n: T) -> T`, where `T` is any numeric type — [BUILTIN-ABS]
Returns the absolute value with the input's numeric type. Because the most negative value of a signed type has no positive counterpart, `abs(-9223372036854775808)` and `abs` of `int8` `-128` abort `Overflow`; it never wraps. On an unsigned type `abs` is the identity. A constant integer argument other than the minimum is total.

For a float, `abs` clears the sign: `abs(-0.0)` is positive zero, either infinity becomes positive infinity, and NaN remains NaN. This overload is total and never aborts. Both overloads remain usable through function values, including aliases, callbacks and returned or stored functions. Numeric overload inference follows the existing arithmetic rule: a helper with an unresolved numeric type retains one overload selected by its uses; separate builtin uses, also through a plain second name ([BUILTIN-VALUES]), can select different numeric types. Nonnumeric arguments and Result wrappers are rejected. See [FLOAT-IEEE-RESULTS](../language/0037-ArithmeticEffects.md#floating-point-results--float-ieee-results).

### `intDiv(a: T, b: T) -> T`, where `T` is any integer type — [BUILTIN-INTDIV]
Truncates toward zero at the operand type. A zero divisor aborts `DivideByZero` and the most negative signed value divided by `-1` (`intDiv(-128, -1)` at `int8`) aborts `Overflow`. A literal divisor other than `0` and `-1` is total, so `half` below needs no `try`; a caller of `ratio` writes `try ratio(a, b)`. The `/` operator instead returns `float`.

```osprey
intDiv(7, 2)        // 3
intDiv(255643, 10)  // 25564
fn half(n) = intDiv(n, 2)
fn ratio(a, b) = intDiv(a, b)
```

```osprey-ml
intDiv (7, 2)        // 3
intDiv (255643, 10)  // 25564
half n = intDiv (n, 2)
ratio (a, b) = intDiv (a, b)
```

### `min(a: T, b: T) -> T` / `max(a: T, b: T) -> T`, where `T` is any numeric type — [BUILTIN-MIN-MAX]

**Status: implemented** in the checker and on every host backend (`float16` through binary32), with the numeric corpus in both flavors as its regression. The GPU form, constant folding, the `float32`/`float16`, shadowing and rejection coverage and the source sweep remain in [the or-patterns and min/max plan](../../plans/language/patterns-conditionals-and-flat-binding.md).

`min` returns the smaller of two values of one numeric type and `max` the larger. Both are total: no input traps, wraps or aborts, so neither needs `try` ([ARITH-TOTAL](../language/0037-ArithmeticEffects.md#the-guarantee--arith-total)).

```osprey
min(3, 7)                      // 3
max(3, 7)                      // 7
fn clamp(x, low, high) = max(low, min(x, high))
let longest = foldList(lengths, 0, max)
```

```osprey-ml
min (3, 7)                     // 3
max (3, 7)                     // 7
clamp (x, low, high) = max (low, min (x, high))
longest = foldList (lengths, 0, max)
```

**[BUILTIN-MIN-MAX-INT]** For an integer type the comparison is the type's own order: signed for `int`, `int8`, `int16` and `int32`, unsigned for `uint8`, `uint16` and `uint32` ([TYPE-NUMERIC-SIZED](../language/0004-TypeSystem.md#sized-numeric-types--type-numeric-sized)). The result is one of the two arguments, at their type. When the arguments are equal, the result is that value.

**[BUILTIN-MIN-MAX-FLOAT]** For a float type the functions are IEEE 754-2019 `minimum` and `maximum`:

| Input | `min` | `max` |
| --- | --- | --- |
| Either argument is NaN | NaN | NaN |
| `-0.0` and `0.0`, in either order | `-0.0` | `0.0` |
| `-inf` and any other number | `-inf` | the other number |
| `inf` and any other number | the other number | `inf` |

A NaN is never dropped, so a NaN anywhere in a fold of `min` or `max` reaches the result. This is the rule WebAssembly's `f64.min` and `f64.max` already follow, so native and wasm32 results are bit-identical. See [FLOAT-IEEE-RESULTS](../language/0037-ArithmeticEffects.md#floating-point-results--float-ieee-results).

**[BUILTIN-MIN-MAX-TYPE]** Both arguments have the same numeric type and the result has that type. Mixing `int` and `float`, or two integer widths, is a compile error that names both types; convert one argument first ([BUILTIN-CONVERT-INT], [BUILTIN-CONVERT-FLOAT]). Non-numeric arguments and `Result` wrappers are rejected. Overload inference follows `abs` ([BUILTIN-ABS]): a helper with an unresolved numeric type keeps one overload chosen by its uses.

**[BUILTIN-MIN-MAX-VALUE]** Each is a function value: it may be aliased, stored, returned and passed as a callback, as in `foldList(xs, first, max)`. Both are pure, so a GPU kernel may call or name them, and the device result equals the host result for every input, NaN and signed zeros included.

**[BUILTIN-MIN-MAX-SHADOWING]** `min` and `max` are common identifiers and are not reserved. A user function, `extern` or module member with the same name shadows the builtin in the type environment and in codegen dispatch, as the testing names do ([TESTING-SHADOWING](../language/0027-TestingFramework.md)). `np.max(array)` in the NumPy port is such a member.

### `wrapAdd` / `wrapSub` / `wrapMul` / `satAdd` / `satSub` / `satMul` — [BUILTIN-TOTAL-ARITH]

```osprey
wrapAdd(a: T, b: T) -> T
wrapSub(a: T, b: T) -> T
wrapMul(a: T, b: T) -> T
satAdd(a: T, b: T) -> T
satSub(a: T, b: T) -> T
satMul(a: T, b: T) -> T
```

Each has signature `(a: T, b: T) -> T` for any integer type `T` and never aborts. The `wrap` helpers return the result modulo 2 to the type's width; the `sat` helpers clamp to the type's range ([TYPE-NUMERIC-ARITH-WIDTH](../language/0004-TypeSystem.md#arithmetic-at-width--type-numeric-arith-width)). They are the sanctioned spelling for code where wraparound or clamping is the definition rather than a fault — hashes, checksums, PRNGs ([ARITH-EFFECT-TOTAL-HELPERS](../language/0037-ArithmeticEffects.md#total-helpers--arith-effect-total-helpers)).

```osprey
wrapAdd(9223372036854775807, 1)   // -9223372036854775808
wrapMul(4294967296, 4294967296)   // 0
satAdd(9223372036854775807, 1)    // 9223372036854775807
satSub(-9223372036854775808, 1)   // -9223372036854775808
```

```osprey-ml
wrapAdd (9223372036854775807, 1)   // -9223372036854775808
wrapMul (4294967296, 4294967296)   // 0
satAdd (9223372036854775807, 1)    // 9223372036854775807
satSub (-9223372036854775808, 1)   // -9223372036854775808
```

### Integer conversions — [BUILTIN-CONVERT-INT]

```osprey
toInt(value: T) -> int
toInt8(value: T) -> int8
toInt16(value: T) -> int16
toInt32(value: T) -> int32
toUint8(value: T) -> uint8
toUint16(value: T) -> uint16
toUint32(value: T) -> uint32
```

`toInt`, `toInt8`, `toInt16`, `toInt32`, `toUint8`, `toUint16` and `toUint32`
each take one value of any integer type ([TYPE-NUMERIC-SIZED](../language/0004-TypeSystem.md#sized-numeric-types--type-numeric-sized))
and return the type they are named for. A widening or same-kind conversion
that fits is exact. A result outside the target's range aborts
`Overflow`, exactly as `+` does: `try toUint8(300)` is `Error` ([ARITH-TOTAL](../language/0037-ArithmeticEffects.md#the-guarantee--arith-total)).
A constant argument that fits is total and needs no `try`. Each is open over
its source type the way `abs` is: one helper selects one source type per
program. Pure, so a kernel may call or name any of them; on a device an
out-of-range conversion records the overflow fault ([GPU-DEVICE-FAULT](0034-GPUComputation.md#faults--gpu-device-fault)).

```osprey
toInt32(70000)            // 70000
toUint8(200)              // 200
toInt(toUint32(4000000000)) // 4000000000
```

```osprey-ml
toInt32 70000             // 70000
toUint8 200               // 200
toInt (toUint32 4000000000) // 4000000000
```

### Float conversions — [BUILTIN-CONVERT-FLOAT]

```osprey
toFloat(value: T) -> float
toFloat32(value: T) -> float32
toFloat16(value: T) -> float16
```

`toFloat`, `toFloat32` and `toFloat16` each take one value of any numeric
type — integer or float, any width — and return the float type they are
named for, rounding to nearest with ties to even. The conversion is total:
every number has a nearest value in the target format, an overflow is the
signed infinity, and no `Result` is involved. `toFloat` is exact for every
`int` with `|n| <= 2^53`; `toFloat32(16777217)` is `16777216.0`;
`toFloat16(65520.0)` is infinity. Widening a float to a wider float is exact.

These are the explicit element conversions GPU kernels use; a buffer never
widens or narrows implicitly at its boundary ([GPU-CONVERT](0034-GPUComputation.md#element-conversion--gpu-convert)).
Each may be passed by name as a kernel, not only called directly.

```osprey
toFloat(7)                        // 7.0
toFloat32(0.1)                    // 0.1, the nearest binary32
fn widen(buf: GpuBuffer<int>) = gpuMap(buf, toFloat32)
```

```osprey-ml
toFloat 7                         // 7.0
toFloat32 0.1                     // 0.1, the nearest binary32
widen (buf : GpuBuffer<int>) = gpuMap (buf, toFloat32)
```

### `sqrt` / `exp` / `ln` / `tanh` — [BUILTIN-MATH]

```osprey
sqrt(x: T) -> T
exp(x: T) -> T
ln(x: T) -> T
tanh(x: T) -> T
```

Each has signature `(x: T) -> T`, where `T` is `float`, `float32` or `float16`.
An undecided argument defaults to `float`. Each is total over IEEE values,
returns the argument's floating-point type and never performs an `Arith` operation
([FLOAT-IEEE-RESULTS](../language/0037-ArithmeticEffects.md#floating-point-results--float-ieee-results)):
a domain error yields NaN (`sqrt(-1.0)`, `ln(-1.0)`), `ln(0.0)` is negative
infinity, an `exp` too large for a double is positive infinity, and `tanh`
stays within `[-1.0, 1.0]`. The natural logarithm is spelled `ln`, not `log`,
so a program keeps `log` for its own logger. `sqrt`, `exp`, `ln` and `tanh`
are reserved builtin names like every other builtin: a program may not define
its own function under one of them (`cannot redefine built-in function`).

The argument must be a floating-point value. There is no implicit integer conversion:
`exp(3)` is a type error, and the program writes `exp(toFloat(3))`
or `exp(toFloat32(3))`. Each function is pure, so a GPU kernel may call it
or *be* it, passed by name ([GPU-KERNEL-FORM](0034-GPUComputation.md)):
`scores |> gpuMap(exp)` extracts a kernel whose body is the function.

At `float32`, intrinsic names end in `.f32` and C math symbols take the `f` suffix.
At `float16`, the operation computes in binary32 and rounds back once.
The `f64` symbols below describe the default `float` case.

Lowering: `sqrt`, `exp` and `ln` are the LLVM `llvm.sqrt.f64`,
`llvm.exp.f64` and `llvm.log.f64` intrinsics; `tanh` is the C library's
`tanh`. A program whose IR references `exp`, `ln`, `tanh` or the float `%`
operator is linked against `libm`.

```osprey
sqrt(2.0)                       // 1.4142135623730951
fn gelu(x) = 0.5 * x * (1.0 + tanh(0.7978845608 * (x + 0.044715 * x * x * x)))
let probabilities = scores |> gpuMap(exp)
```

```osprey-ml
sqrt 2.0                        // 1.4142135623730951
gelu x = 0.5 * x * (1.0 + tanh (0.7978845608 * (x + 0.044715 * x * x * x)))
probabilities = scores |> gpuMap exp
```

### Trigonometric functions — [BUILTIN-MATH-TRIG]

```osprey
sin(x: T) -> T
cos(x: T) -> T
tan(x: T) -> T
asin(x: T) -> T
acos(x: T) -> T
atan(x: T) -> T
atan2(y: T, x: T) -> T
```

`sin`, `cos`, `tan`, `asin`, `acos`, `atan` and the two-argument `atan2`
extend [BUILTIN-MATH] with the elementary trigonometric functions. Each
unary one has signature `(x: T) -> T`; `atan2` is
`(y: T, x: T) -> T`, with the float types and width rules of [BUILTIN-MATH]. All are total over IEEE values and return
the same floating-point type, never an `Arith` operation ([FLOAT-IEEE-RESULTS]): `asin` and
`acos` of an argument outside `[-1.0, 1.0]` yield NaN, `tan` at a pole yields
the large finite neighbour (the argument is an approximation of π/2, so the
exact pole is unreachable). `atan2(y, x)` returns the angle of `(x, y)` in `[-π, π]`, including signed-zero quadrants: `atan2(0.0, 0.0)` is `0.0`, `atan2(±0.0, -1.0)` is `±π`, and `atan2(±0.0, 1.0)` is `±0.0`. Each function can be called inside a GPU kernel or passed by name, as in `gpuMap(sin)` ([GPU-KERNEL-FORM]).

Lowering: `sin` and `cos` are the LLVM `llvm.sin.f64` and `llvm.cos.f64`
intrinsics; `tan`, `asin`, `acos`, `atan` and `atan2` are the C library's
symbols, like `tanh`. A program whose IR references any of them is linked
against `libm`.

```osprey
sin(1.0)     // 0.8414709848078965
cos(1.0)     // 0.5403023058681398
atan2(1.0, -1.0)  // 2.356194490192345
```

### Hyperbolic functions — [BUILTIN-MATH-HYPERBOLIC]

```osprey
sinh(x: T) -> T
cosh(x: T) -> T
asinh(x: T) -> T
acosh(x: T) -> T
atanh(x: T) -> T
```

`sinh`, `cosh`, `asinh`, `acosh` and `atanh` complete the hyperbolic family
started by `tanh` in [BUILTIN-MATH]. Each has signature
`(x: T) -> T` at the float types and widths of [BUILTIN-MATH], is total over IEEE values and returns the same type:
`sinh` and `cosh` of a large argument yield infinity, `acosh` of an argument
below `1.0` yields NaN, `atanh` of a magnitude above `1.0` yields NaN and
`atanh(±1.0)` yields `±infinity`. Pure, so a kernel may call or name them.

Lowering: all five are the C library's symbols. Their IR references link the
program against `libm`.

```osprey
sinh(1.0)    // 1.1752011936438014
cosh(1.0)    // 1.5430806348152437
asinh(1.0)   // 0.881373587019543
```

### Logarithmic and exponential families — [BUILTIN-MATH-LOG]

```osprey
log2(x: T) -> T
log10(x: T) -> T
log1p(x: T) -> T
expm1(x: T) -> T
```

`log2`, `log10`, `log1p` and `expm1` extend [BUILTIN-MATH] with the base-2
and base-10 logarithms and the cancellation-avoiding companions of `ln` and
`exp`. Each has signature `(x: T) -> T` and is total: `log2(0.0)` and
`log10(0.0)` are negative infinity, `log2`/`log10` of a negative argument are
NaN, `log1p(-1.0)` is negative infinity, `log1p` below `-1.0` is NaN, and
`expm1` of a large argument is infinity. `log1p(x)` is `ln(1.0 + x)` computed
without the cancellation that makes `ln(1.0 + 1e-16)` equal `0.0`;
`expm1(x)` is `e^x - 1.0` computed without the cancellation that makes
`exp(1e-16) - 1.0` equal `0.0`. Pure, so a kernel may call or name them.

Lowering: `log2` and `log10` are the LLVM `llvm.log2.f64` and
`llvm.log10.f64` intrinsics; `log1p` and `expm1` are the C library's symbols.
Their IR references link the program against `libm`.

```osprey
log2(8.0)     // 3.0
log10(1000.0) // 3.0
log1p(1e-16)  // 1e-16
```

### Error functions — [BUILTIN-MATH-SPECIAL]

```osprey
erf(x: T) -> T
erfc(x: T) -> T
```

`erf` and `erfc` are the Gaussian error function and its complement. Each has
signature `(x: T) -> T` and is total: `erf(±infinity)` is `±1.0`,
`erfc(+infinity)` is `0.0`, `erfc(-infinity)` is `2.0`. `erfc` is computed
as `1.0 - erf(x)` without cancellation, so the tail keeps its relative
precision. Pure, so a kernel may call or name them. Both are the C library's
symbols; their IR references link the program against `libm`.

```osprey
erf(1.0)   // 0.8427007929497148
erfc(1.0)  // 0.15729920705028516
```

### Rounding and floating-point classification — [BUILTIN-MATH-ROUNDING]

```osprey
floor(x: T) -> T
ceil(x: T) -> T
trunc(x: T) -> T
round(x: T) -> T
pow(x: T, y: T) -> T
hypot(x: T, y: T) -> T
fmod(x: T, y: T) -> T
copysign(x: T, y: T) -> T
floatDiv(x: T, y: T) -> T
```

`floor`, `ceil`, `trunc` and `round` have signature `(x: T) -> T`;
`pow`, `atan2` (see [BUILTIN-MATH-TRIG]), `hypot`, `fmod`, `copysign` and
`floatDiv` have signature `(x: T, y: T) -> T` at one float type `T` ([BUILTIN-MATH]). All are total and pure, so a
kernel may call or name them.

- `floor` is the greatest integer `<= x`, `ceil` the least `>= x`, `trunc`
  the integer part toward zero. Each returns its input type, so
  `floor(-2.7)` is `-3.0`. `floor`/`ceil`/`trunc` of an infinity or NaN is
  that value itself; a signed zero is preserved.
- `round` rounds to the nearest integer, with **halfway cases rounded to
  even** — Python's `round` and numpy's rounding, never C's
  half-away-from-zero. `round(2.5)` is `2.0`, `round(3.5)` is `4.0`,
  `round(-2.5)` is `-2.0`.
- `pow(x, y)` is C `pow`: `pow(0.0, 0.0)` is `1.0`, a negative base needs an
  integer exponent (else NaN), overflow is infinity, underflow is zero. It never aborts; the result is an IEEE value.
- `hypot(x, y)` is `sqrt(x*x + y*y)` without intermediate overflow or
  underflow: `hypot(3.0, 4.0)` is `5.0`, `hypot(1e308, 1e308)` is about
  `1.414e308` rather than infinity.
- `fmod(x, y)` is C `fmod`: the remainder of `x/y` truncated toward zero,
  with `x`'s sign. `fmod(-7.5, 2.0)` is `-1.5`. A zero divisor yields NaN —
  unlike `%`, which aborts `RemainderByZero`.
- `copysign(x, y)` is `x`'s magnitude with `y`'s sign: `copysign(3.0, -1.0)`
  is `-3.0`. A NaN keeps its payload and takes `y`'s sign bit.
- `floatDiv(x, y)` is the IEEE quotient — [BUILTIN-MATH-FLOATDIV]. A zero
  divisor yields an infinity with the sign of `x/y` (`floatDiv(1.0, -0.0)` is
  `-inf`), and `0/0` or a NaN operand yields NaN. The `/` operator on floats
  aborts `DivideByZero` instead, so code that wants IEEE division, such as a softmax's reciprocal total,
  writes `floatDiv`. It lowers to the `fdiv` instruction on the host, the
  software binary64 divide for `float` kernels, and the device's own division
  (IEEE under Metal's safe math mode) for `float32` and `float16` kernels.

Like every builtin, `round` is a reserved name: a program may not define its
own function under it (`cannot redefine built-in function`).

Lowering: `floor`, `ceil`, `trunc` and `round` are the LLVM `llvm.floor.f64`,
`llvm.ceil.f64`, `llvm.trunc.f64` and `llvm.roundeven.f64` intrinsics
(`roundeven` is what makes halfway cases round to even); `pow` and `copysign`
are the LLVM `llvm.pow.f64` and `llvm.copysign.f64` intrinsics; `hypot` is the
C library's symbol; `fmod` is the `frem` instruction itself, which for doubles
*is* C `fmod`. Their IR references link the program against `libm`.

```osprey
floor(-2.7)      // -3.0
round(2.5)       // 2.0
pow(2.0, 10.0)   // 1024.0
fmod(-7.5, 2.0)  // -1.5
copysign(3.0, -1.0)  // -3.0
```

### `floatBits` / `float32Bits` / `float16Bits` and their inverses — [BUILTIN-FLOAT-BITS]

```osprey
floatBits(x: float) -> int
floatFromBits(bits: int) -> float
float32Bits(x: float32) -> int32
float32FromBits(bits: int32) -> float32
float16Bits(x: float16) -> int16
float16FromBits(bits: int16) -> float16
```

Bit-level views of the three float formats as the integer type of the same
width. All six are total and pure bitcasts: they preserve NaN payloads, signed
zeros, infinities and subnormals exactly, and each pair inverts.

- `floatBits(x: float) -> int` and `floatFromBits(bits: int) -> float`.
  `floatBits(1.0)` is `4607182418800017408`.
- `float32Bits(x: float32) -> int32` and `float32FromBits(bits: int32) -> float32`.
  `float32Bits(toFloat32(0.1))` is `1036831949`.
- `float16Bits(x: float16) -> int16` and `float16FromBits(bits: int16) -> float16`.
  `float16Bits(toFloat16(1.0))` is `15360`.

There is no rounding builtin: rounding to a narrower format is
`toFloat32` or `toFloat16` ([BUILTIN-CONVERT-FLOAT](#float-conversions--builtin-convert-float)),
and arithmetic at that format stays there ([TYPE-NUMERIC-ARITH-WIDTH](../language/0004-TypeSystem.md#arithmetic-at-width--type-numeric-arith-width)).

### `floatToInt(x: F) -> Result<int, string>`, where `F` is any float type — [BUILTIN-FLOATTOINT]
Checked truncation toward zero from `float`, `float32` or `float16`. `Success(n)` when `x` is finite and `n` fits
in the `int` range (`-2^63 <= n < 2^63`); `Error` with a clear message when
`x` is NaN, an infinity, or a finite value whose truncation falls outside the
range. A narrower integer is reached with `toInt32` and its siblings afterwards. `floatToInt(-2.9)` is `Success(-2)`; `floatToInt(sqrt(-1.0))` is `Error`. Because it returns a `Result`, it cannot occupy a GPU combinator's scalar return slot. Convert on the host before creating a buffer, or keep a rounded value as a float with `trunc`.

### Bitwise integer builtins — [BUILTIN-BITWISE]

```osprey
bitAnd(a: T, b: T) -> T
bitOr(a: T, b: T) -> T
bitXor(a: T, b: T) -> T
bitNot(a: T) -> T
shiftLeft(a: T, n: T) -> T
shiftRight(a: T, n: T) -> T
shiftRightLogical(a: T, n: T) -> T
```

`bitAnd`, `bitOr`, `bitXor` (`(a: T, b: T) -> T`), `bitNot`
(`(a: T) -> T`), and the three shifts `shiftLeft`, `shiftRight`,
`shiftRightLogical` (`(a: T, n: T) -> T`), for any integer type `T`, are the
two's-complement operations at `T`'s width. None of them performs an `Arith`
operation and none of them can fault; the shifts are **total** over every
shift count, defined as the limit of repeated shifting, with `W` the width:

- `shiftLeft(a, n)` and `shiftRightLogical(a, n)` are `0` for a count outside
  `0..W-1`.
- `shiftRight(a, n)` is the arithmetic shift: `0` for `a >= 0` and `-1` for
  `a < 0` when the count is outside `0..W-1`; on an unsigned type it is the
  logical shift.

`shiftRightLogical(-16, 2)` is `4611686018427387900` (the bits move, the sign
is not copied); `shiftRight(-16, 2)` is `-4` (the sign is copied). All are
pure, so a kernel may call or name them; the device forms are the Metal/OpenCL
long operations with the same total-clamp contract.

```osprey
bitAnd(12, 10)             // 8
bitOr(12, 10)              // 14
bitXor(12, 10)             // 6
bitNot(12)                 // -13
shiftLeft(1, 40)           // 1099511627776
shiftRight(-16, 2)         // -4
shiftRightLogical(-16, 2)  // 4611686018427387900
```

### `checkedAdd` / `checkedSub` / `checkedMul` — [BUILTIN-CHECKED-ARITH]

```osprey
checkedAdd(a: T, b: T) -> Result<T, ArithFault>
checkedSub(a: T, b: T) -> Result<T, ArithFault>
checkedMul(a: T, b: T) -> Result<T, ArithFault>
```

Overflow-checked, for any integer type `T`:
integer addition, subtraction, and multiplication, lowering to
`llvm.sadd.with.overflow`, `llvm.ssub.with.overflow`, and
`llvm.smul.with.overflow` respectively. An overflowing operation returns
`Error { message: { kind: Overflow } }`; otherwise `Success(result)`. They are `try a + b` without the `try` ([ARITH-CHECKED](../language/0037-ArithmeticEffects.md#try--arith-checked)). Their `Success` payload is never implicitly unwrapped.

```osprey
checkedAdd(2, 3)                      // Success(5)
checkedMul(4294967296, 4294967296)    // Error({ kind: Overflow })
fn twice(n) -> Result<int, ArithFault> = checkedMul(n, 2)
```

```osprey-ml
checkedAdd (2, 3)                      // Success(5)
checkedMul (4294967296, 4294967296)    // Error({ kind: Overflow })

twice : int -> Result<int, ArithFault>
twice n = checkedMul (n, 2)
```

### `random() -> Result<int, string>` — [BUILTIN-RANDOM]
A cryptographically-secure uniform random non-negative integer in `[0, 2^63-1]`,
drawn fresh from the operating system's CSPRNG (`arc4random_buf` on macOS/BSD,
`getrandom(2)` on Linux, falling back to `/dev/urandom`, `rand_s` on Windows,
`getentropy` on wasm). It carries no userspace seed or state, so calls are not
reproducible. When no source can fill the request it returns
`Error("random: the OS entropy source failed")`; it never returns zeros or a
predictable value, and it never stops the program.

```osprey
let token = random() ?: 0   // e.g. 7240982340198 (varies every call)
fn coinFlip() = randomBelow(2) ?: 0   // 0 or 1
```

```osprey-ml
token = random () ?: 0   // e.g. 7240982340198 (varies every call)
coinFlip () =
    match randomBelow 2   // 0 or 1
        Success value => value
        Error _       => 0
```

### `randomBelow(n: int) -> Result<int, string>` — [BUILTIN-RANDOM-BELOW]
A cryptographically-secure uniform random integer in the half-open range
`[0, n)`. The result is **unbiased**: it is drawn by rejection sampling, so every
value in the range is equally likely (a plain `random() % n` is not). A
non-positive `n` returns `Error`; otherwise `Success(value)` with
`0 <= value < n`. Compose for an arbitrary range: `lo + (randomBelow(hi - lo) ?: 0)`.

```osprey
let die = randomBelow(6) ?: 0          // a fair face 0..5
match randomBelow(0) { Success { value } => value  Error { message: _ } => 0 - 1 }  // Error
```

```osprey-ml
die =
    match randomBelow 6           // a fair face 0..5
        Success value => value
        Error _       => 0
match randomBelow 0
    Success value => value
    Error _ => 0 - 1           // Error
```

### `secureRandomBytes(n: int) -> Result<List<int>, string>` — [BUILTIN-RANDOM-BYTES]

Draws `n` bytes (`0 <= n <= 65536`) from the operating system's CSPRNG (the same source `random()` uses) and returns them as a `List<int>` of values in `0..=255`, for keys, nonces and login state without shelling out to `/dev/urandom`. A count outside `0..=65536` returns `Error` naming the requested count and range (`secureRandomBytes: <n>: count must be 0 to 65536`). Works on every target, including Windows and wasm32.

```osprey
let nonce = secureRandomBytes(16) ?: []
```

## Host Clocks and Platform Identity

### `nowUnixMillis() -> int` and `monotonicMillis() -> int` — [BUILTIN-CLOCK]

`nowUnixMillis` reads the UTC wall clock as milliseconds since the Unix epoch (`CLOCK_REALTIME` on POSIX/WASI, `GetSystemTimeAsFileTime` on Windows) without spawning a shell. `monotonicMillis` reads a monotonic clock in milliseconds (`CLOCK_MONOTONIC` on POSIX/WASI, `GetTickCount64` on Windows) that never moves backwards; only differences between two readings are meaningful, for timeouts, retries and backoff. Both work on every target, including Windows and wasm32.

```osprey
let epochSeconds = nowUnixMillis() / 1000
fn elapsedSince(start) = monotonicMillis() - start
```

### `osName() -> string` — [BUILTIN-OS-NAME]

Returns the target operating system as one lowercase word: `"macos"`, `"linux"`, `"windows"`, `"wasi"` or `"unix"`. Works on every target without spawning `uname`.

```osprey
let host = osName()  // "macos", "linux", "windows", "wasi" or "unix"
```

## Structural Comparison — [BUILTIN-STRUCTURAL-EQUALS]

### `structuralEquals(a: T, b: T) -> bool`

`structuralEquals` compares two values by their contents. It walks both values
in field order and stops at the first field that differs, so two equal values
cost their whole size and two unequal ones cost up to the difference. It is meant to be rare and
explicit. `==` deliberately does not do this
([BOOL-EQUALITY](../language/0009-BooleanOperations.md#what--and--compare-bool-equality)).
Before reaching for it, compare a key, an id or a revision field instead,
which answers most "did this change?" questions in constant time.

Two values are equal when:

| Type | Equal when |
| --- | --- |
| `int`, `string`, `bool` | `==` says so |
| `float` | `==` says so, so NaN is unequal to itself and a value holding NaN is unequal to itself |
| a record or tuple | every field is equal |
| a union | both are the same variant and every payload field is equal |
| `List<T>` | both have the same length and equal elements in the same order |
| `Map<string, V>` | both have the same keys and equal values for each key |
| `Result<T, E>` | both are `Success` with equal values or both are `Error` with equal errors |

`T` must be a type whose every part has a decided equality. A type that
contains a function, a runtime handle (a fiber, a channel, an HTTP or file
handle, a GPU buffer) or `any` is a compile error. A function's
equality is not decided, and a handle names an external resource, so neither
has contents to compare. As with `==`, a generic caller carries the
requirement to each call site, which is checked at its own type. On a `Result` it is true exactly when the two values are equal, and a `Success` never equals a `Error`.

```osprey
type Route = { tab: string, depth: int }
let same = structuralEquals(Route { tab: "home", depth: 1 }, Route { tab: "home", depth: 1 })   // true
let differ = structuralEquals([1, 2], [1, 2, 3])                                                 // false
```

The Default/ML twins `src/osprey/tests/regressions/basics/operators/structural_equals.test.*`
pin every row but the last; `structural_equals_result.test.*` beside them pin the `Result`
row. `src/osprey/examples/failscompilation/structural_equals_*.ospo` pin the rejected types.

## Result Functions — [BUILTIN-RESULT]

| Function | Signature | Behavior |
| --- | --- | --- |
| `orDefault` | `(Result<T, E>, T) -> T` | Returns `value` on `Success`, or eager `default` on `Error` ([ERR-DROP](../language/0007-PatternMatching.md#dropping-a-failure-on-purpose--err-drop)) |
| `discardError` | `Result<T, E> -> Option<T>` | Converts `Success { value }` to `Some { value }` and `Error` to `None` ([ERR-DROP](../language/0007-PatternMatching.md#dropping-a-failure-on-purpose--err-drop)) |
| `andThen` | `(Result<T, E>, (T) -> Result<U, E>) -> Result<U, E>` | Passes `Success` payload to `next`, returns `Error` unchanged ([BLOCK-USE-RESULT](../language/0008-BlockExpressions.md#sequencing-results--block-use-result)) |
| `mapError` | `(Result<T, E>, (E) -> F) -> Result<T, F>` | Transforms a `Error` payload with `f`, returns `Success` unchanged ([BLOCK-USE-RESULT](../language/0008-BlockExpressions.md#sequencing-results--block-use-result)) |

## String Functions — [BUILTIN-STRING]

Strings are immutable, NUL-terminated UTF-8 byte sequences. String operations
return new values and do not mutate their arguments.

### Rules

Total operations return plain values; invalid indices, arguments, or parses
return `Result`. The subject is the first argument so calls compose with `|>`.
Except for the explicit UTF-8 cursor functions, lengths and indices are byte
based. Case conversion and whitespace handling cover ASCII.

### Calling Style — [BUILTIN-STRING-UFCS]

String functions support pipe, direct-call, and Default-flavor method syntax.

```osprey
// Pipe chain
"  Hello, World  " |> trim |> toLowerCase |> split(", ")

// Direct call
toLowerCase(trim("  Hello  "))

// Method-call (UFCS) — sugar, equivalent to the direct form
"  Hello  ".trim().toLowerCase()
```

```osprey-ml
// Pipe chain
"  Hello, World  " |> trim |> toLowerCase |> split ", "

// Direct call
toLowerCase (trim "  Hello  ")

// Chained UFCS (`.trim().toLowerCase()`) has no ML surface; use the pipe form:
"  Hello  " |> trim |> toLowerCase
```

All three desugar to the same call. Rules:

- **Pipe (`x |> f`)** rewrites to `f(x)`. With extra args, `x |> f(a, b)` becomes `f(x, a, b)`. A bare identifier on the right (`x |> f`) is auto-promoted to a call — no parens needed for single-arg functions. See [Iterators](../language/0010-LoopConstructsAndFunctionalIterators.md#pipe-operator--builtin-iter-pipe).
- **UFCS (`x.f(args)`)** rewrites to `f(x, args)`. **Parens are required** to disambiguate from field access — `x.f` always means field access, never a method call. If a record has a field named `f`, field access wins; UFCS is the fallback.
- **Direct call** is ordinary function application.

For dotted calls, the receiver's resolved type determines the choice. A
declared field named `f` is selected even when a free function with that name
is in scope. The field value must be callable; a non-callable field is an
error and does not enable fallback. Calling the field passes only the written
arguments. UFCS passes the receiver first, followed by the written arguments,
and is considered only when the receiver has no such field.

This rule also applies inside generic functions. If the receiver is still a
type variable when the body is checked, selection remains deferred and is
resolved for each instantiation. For example, `dispatch<T>(x:T) = x.m()` may
select a record's `m` field for one call and a free `m(x)` for a scalar call.
The receiver, argument, result, and callback type constraints remain linked
through generalization and instantiation. An annotation cannot be required
solely to compensate for losing those links.

Written type arguments apply to the selected callable's declaration binders.
A function-valued field has no declaration binders, so `record.f<int>()` is
rejected even if an in-scope free `f` declares a type parameter. The selected
callable also determines the call's effect requirements: an ignored free
function contributes none, and selecting a field cannot discard its effects.
Evaluation of the receiver and written argument expressions still contributes
their own effects exactly once.

Multi-argument functions in this spec are documented subject-first (e.g. `split(s: string, separator: string)`) so all three forms work uniformly.

### Inspection (total) — [BUILTIN-STRING-INSPECTION]

#### `length(s: string) -> int` — [BUILTIN-STRING-LENGTH]
Returns the number of bytes. It is equivalent to `byteLength` for strings.

#### `isEmpty(s: string) -> bool` — [BUILTIN-STRING-ISEMPTY]
True iff `length(s) == 0`. Equivalent to `length(s) == 0` but constant-time.
The same names accept `List<T>` and `Map<string, V>` as described under
[Collection Functions](#collection-functions); no other receiver type is
accepted.

### Search (total) — [BUILTIN-STRING-SEARCH]

#### `contains(s: string, needle: string) -> bool` — [BUILTIN-STRING-CONTAINS]
True if `needle` occurs anywhere in `s`. An empty `needle` returns `true`.

```osprey
contains("hello world", "world")  // true
contains("hello", "")             // true
```

```osprey-ml
contains ("hello world", "world")  // true
contains ("hello", "")             // true
```

#### `startsWith(s: string, prefix: string) -> bool` — [BUILTIN-STRING-STARTSWITH]
#### `endsWith(s: string, suffix: string) -> bool` — [BUILTIN-STRING-ENDSWITH]

```osprey
"GET /api/users" |> startsWith("GET ")   // true
"image.png"      |> endsWith(".png")     // true
```

```osprey-ml
"GET /api/users" |> startsWith "GET "   // true
"image.png"      |> endsWith ".png"     // true
```

#### `indexOf(s: string, needle: string) -> Result<int, string>` — [BUILTIN-STRING-INDEXOF]
Returns the byte index of the first occurrence of `needle`, or
`Error` with `"indexOf: substring not found"` if absent. An empty `needle`
returns `Success { value: 0 }`.

### Cursor Access — [BUILTIN-STRING-CURSOR]

These primitives give indexed access to UTF-8 bytes and codepoints. Only
`byteLength` is total; `byteAt`, `codePointAt`, and `codePointWidth` are
fallible and return `Result` on a bad index, a non-boundary index, or malformed
UTF-8. Only `fromCodePoint` allocates.

A runtime string is a bare NUL-terminated `char*` carrying no stored length, so
every entry point here begins with a `strlen` and is **O(n) in the string's byte
length**, not O(1). A scan that re-derives `byteLength` per step is therefore
quadratic. Making these O(1) requires a length-carrying string ABI.

#### `byteLength(s: string) -> int` — [BUILTIN-STRING-BYTELENGTH]
Byte length of the underlying UTF-8 storage. Equivalent to `length(s)`.

#### `byteAt(s: string, i: int) -> Result<int, string>` — [BUILTIN-STRING-BYTEAT]
Returns the UTF-8 byte at index `i` as an `int` in `[0, 255]`, or `Error` if
`i < 0` or `i >= byteLength(s)`. Does **not** allocate.

#### `codePointAt(s: string, byteIndex: int) -> Result<int, string>` — [BUILTIN-STRING-CODEPOINTAT]
Decodes the UTF-8 codepoint starting at `byteIndex` and returns it as an `int`.
Returns `Error` if the index is out of range, does not land on a codepoint
boundary, or begins a truncated, overlong, surrogate, out-of-range, or otherwise
malformed UTF-8 sequence. Decoding reads at most 4 bytes once the index is
bounds-checked. Pair with `codePointWidth` to advance:

```osprey
type CharStep = { codePoint: int, nextIndex: int }

fn nextChar(s, i) = match codePointAt(s, i) {
    Success { value: cp } => match codePointWidth(cp) {
        Success { value: w } => Success { value: CharStep { codePoint: cp, nextIndex: i + w } }
        Error   { message: error }  => Error { message: error }
    }
    Error { message } => Error { message }
}
```

```osprey-ml
type CharStep =
    codePoint : int
    nextIndex : int

nextChar (s, i) =
    match codePointAt (s, i)
        Success cp =>
            match codePointWidth cp
                Success w => Success(value = CharStep(codePoint = cp, nextIndex = i + w))
                Error error => Error(message = error)
        Error error => Error(message = error)
```

#### `codePointWidth(codepoint: int) -> Result<int, string>` — [BUILTIN-STRING-CODEPOINTWIDTH]
Returns the number of UTF-8 bytes the codepoint encodes to (1–4), or `Error`
if `codepoint` is not a valid Unicode scalar value.

#### `fromCodePoint(codepoint: int) -> Result<string, string>` — [BUILTIN-STRING-FROMCODEPOINT]
Builds a single-codepoint `string`. Inverse of `codePointAt`. Returns `Error`
for surrogates, values outside `0..0x10FFFF`, and U+0000, which the
NUL-terminated string ABI cannot represent.

### Substrings — [BUILTIN-STRING-SUBSTRINGS]

#### `substring(s: string, start: int, end: int) -> Result<string, string>` — [BUILTIN-STRING-SUBSTRING]
Extracts bytes in `[start, end)`. Returns `Error` if
`start < 0`, `end > length(s)`, or `start > end`. This is the byte-level
operation a decoder walks with, so a bound inside a UTF-8 character yields part of
that character.

**[BUILTIN-STRING-FUSED]** `match` and `?:` directly over `substring` or `replace` build no `Result`: the program tests the runtime's answer, and the text goes straight to the `Success` arm. The same holds for `byteAt`, `codePointAt` and `codePointWidth`, so a scan of a text allocates nothing.

#### `take(s: string, n: int) -> string` — [BUILTIN-STRING-TAKE]
Returns the first `n` bytes. If `n <= 0`, returns `""`; if
`n >= length(s)`, returns `s`. A count that falls inside a UTF-8 character
includes the whole character, so the result is always valid UTF-8.

#### `drop(s: string, n: int) -> string` — [BUILTIN-STRING-DROP]
Returns `s` without its first `n` bytes, with the same clamping rules and the
same character rule as `take`: `take(s, n) + drop(s, n)` is always `s`.

### Splitting and Joining — [BUILTIN-STRING-LIST]

#### `split(s: string, separator: string) -> Result<List<string>, string>` — [BUILTIN-STRING-SPLIT]
Splits `s` on every occurrence of `separator`. Returns `Error` with
`"split: separator must not be empty"` if `separator` is empty.

```osprey
match split("a,b,c", ",") {
    Success { value }   => forEachList(value, print)   // "a" "b" "c"
    Error   { message: error } => print("split error: ${error}")
}
```

```osprey-ml
match split ("a,b,c", ",")
    Success value   => forEachList (value, print)   // "a" "b" "c"
    Error _   => print "split error"
```

#### `join(parts: List<string>, separator: string) -> string` — [BUILTIN-STRING-JOIN]
Concatenates `parts` with `separator` between each pair. Returns `""` if `parts` is empty. `parts` may be a list in either representation — a flat list literal or a runtime list built by `listAppend`, `toList`, `lines`, `words` or `split` — and the result is the same string.

#### `lines(s: string) -> List<string>` — [BUILTIN-STRING-LINES]
Splits on `"\n"`. A trailing newline does not produce an empty final element.

#### `words(s: string) -> List<string>` — [BUILTIN-STRING-WORDS]
Splits on runs of ASCII whitespace, dropping empty results.

### Transformation (total) — [BUILTIN-STRING-TRANSFORM]

#### `toUpperCase(s: string) -> string` — [BUILTIN-STRING-TOUPPERCASE]
#### `toLowerCase(s: string) -> string` — [BUILTIN-STRING-TOLOWERCASE]
ASCII case conversion. Other bytes are copied unchanged.

#### `trim(s: string) -> string` — [BUILTIN-STRING-TRIM]
#### `trimStart(s: string) -> string` — [BUILTIN-STRING-TRIMSTART]
#### `trimEnd(s: string) -> string` — [BUILTIN-STRING-TRIMEND]
Remove leading, trailing, or both runs of ASCII whitespace.

#### `replace(s: string, needle: string, replacement: string) -> Result<string, string>` — [BUILTIN-STRING-REPLACE]
Replaces every occurrence of `needle` with `replacement`. Returns `Error` if
`needle` is empty.

#### `repeat(s: string, n: int) -> Result<string, string>` — [BUILTIN-STRING-REPEAT]
Concatenates `s` with itself `n` times. Returns `Error` if `n < 0`.
`repeat(s, 0)` is `Success { value: "" }`.

#### `reverse(s: string) -> string` — [BUILTIN-STRING-REVERSE]
Reverses byte order.

#### `padStart(s: string, targetLength: int, fill: string) -> Result<string, string>` — [BUILTIN-STRING-PADSTART]
#### `padEnd(s: string, targetLength: int, fill: string) -> Result<string, string>` — [BUILTIN-STRING-PADEND]
Pads `s` on the left or right with repeated bytes from `fill` until it reaches
`targetLength` bytes. Returns `s` unchanged if already long enough and `Error`
if `fill` is empty.

### Parsing — [BUILTIN-STRING-PARSING]

#### `parseInt(s: string) -> Result<int, string>` — [BUILTIN-STRING-PARSEINT]
Parses a base-10 signed integer. Leading/trailing whitespace is rejected;
callers must `trim` first. Returns `Error` on invalid or out-of-range input.

#### `parseFloat(s: string) -> Result<float, string>` — [BUILTIN-STRING-PARSEFLOAT]
Parses a finite base-10 number with an optional sign, decimal point, and
decimal exponent. At least one digit is required; surrounding whitespace,
NaN, infinity, hexadecimal floats, malformed exponents, and non-finite results
return `Error`.

### Concatenation Operator — [BUILTIN-STRING-CONCAT]

The `+` operator on two `string` values returns `string` directly. String concatenation cannot fail and is never `Result`-wrapped.

```osprey
let greeting = "Hello, " + name + "!"
```

```osprey-ml
greeting = "Hello, " + name + "!"
```

## File System Functions — [BUILTIN-FILE]

### `writeFile(path: string, content: string) -> Result<int, string>`
Writes or replaces a file and returns the number of bytes written. `Success`
means every byte reached the file: a partial write and a failed flush are both
`Error`. Buffering means the bytes leave for the file when it is closed, so a
full disk or a hung-up pipe is discovered there rather than at the write, and
either one is reported.

### `readFile(path: string) -> Result<string, string>`
Reads a complete stream. The length is whatever the stream produced, not what
seeking to the end claimed it would be — a FIFO, socket or character device
cannot be seeked and reports its size as `-1`, so a seek-derived length reads
those sources as empty and truncates or overruns their contents.

### `readFileBytes(path: string, offset: int, count: int) -> Result<List<int>, string>` — [BUILTIN-FILE-BYTES]

File reads and HTTP response bodies store each byte in one byte of memory. `listDrop` shares the buffer. Joining two packed lists copies both spans in bulk, and `structuralEquals` compares their bytes. Appending or prepending an integer widens the result so it can hold values outside 0 to 255.

Reads at most `count` bytes of the file at `path`, starting at byte `offset`, as a list of integers from 0 to 255. It reads binary, so NUL is an ordinary byte; `readFile` returns text and a string ends at its first NUL. The list is shorter than `count` only because the file ended, and an `offset` at or past the end is an empty list. A pipe, such as `/dev/stdin` when another program sends the input, can be read from `offset` 0 only. A negative `offset` or `count`, a file that can't be opened and a failed read are each a `Error` naming the reason; none of them yields a shorter list. `--no-fs` refuses it.

```osprey
match readFileBytes("model.gguf", 0, 4) {
    Success { value } => print("${listLength(value)} bytes")
    Error { message: error } => print(error)  // readFileBytes: model.gguf: No such file or directory
}
```

### `writeFileBytes(path: string, bytes: List<int>) -> Result<int, string>` — [BUILTIN-FILE-WRITE-BYTES]

Writes `bytes` to the file at `path` as binary, replacing any file there, and returns how many bytes it wrote. Each element must be from 0 to 255; NUL is an ordinary byte, which `writeFile`'s text cannot hold. An element outside 0 to 255 is a `Error` naming its index and value (`writeFileBytes: logo.png: element 3 is 256, outside 0..255`), and it is refused before the file is opened, so nothing on disk changes. A path that can't be opened or a failed write is a `Error` naming the system's reason, never a partial success. `--no-fs` refuses it.

```osprey
match writeFileBytes("logo.png", [137, 80, 78, 71]) {
    Success { value } => print("${value} bytes written")
    Error { message: error } => print(error)
}
```

### `fileSize(path: string) -> Result<int, string>` — [BUILTIN-FILE-SIZE]

The byte length of the regular file at `path`, as `stat` reports it, so a reader of a large binary file (a GGUF header, a tensor table) knows where the file ends before its first `readFileBytes`. A path that cannot be stated is a `Error` naming the system's reason; a path that is not a regular file (a directory, FIFO, socket or device, whose length `stat` cannot vouch for) is `fileSize: <path>: not a regular file`. It never returns a guessed or negative length. `--no-fs` refuses it.

```osprey
match fileSize("model.gguf") {
    Success { value } => print("${value} bytes")
    Error { message: error } => print(error)  // fileSize: model.gguf: No such file or directory
}
```

### `listDir(path: string) -> Result<List<string>, string>` — [BUILTIN-FILE-LISTDIR]

The entries of one directory, as full child paths built by the runtime's single path joiner (`osp_path_child`). Exactly one separator ever joins the parts, so `listDir("a/")` yields `a/x`, never `a//x`. A directory entry carries one trailing `/`, so a walker recurses without stating every entry. A symbolic link is never marked as a directory, so following the marks cannot loop. `.` and `..` never appear, and the order is the filesystem's: sort it when the order matters. Any failure (a missing path, a file, a read error mid-listing, a path too long) is a `Error` naming the reason. It is never a partial list. `--no-fs` refuses it, and wasm32 rejects it at compile time.

```osprey
match listDir("src") {
    Success { value } => forEachList(listSort(value), print)  // src/main.osp, src/util/
    Error { message: error } => print(error)  // listDir: src: No such file or directory
}
```

### `kindOf(path: string) -> Result<string, string>` — [BUILTIN-FILE-KIND]

`"dir"`, `"file"` or `"other"` for one path, as `stat` reports it. A path that cannot be stated is a `Error` naming the reason, never a guessed kind. `--no-fs` refuses it, and wasm32 rejects it at compile time.

### `makeDir(path: string) -> Result<int, string>` — [BUILTIN-FILE-MAKEDIR]

Creates one directory. It is idempotent: an existing directory is `Success 0`. A file in the way, a missing parent or a refused permission is a `Error` naming the reason. `--no-fs` refuses it, and wasm32 rejects it at compile time.

### `pathKind(path: string) -> Result<string, string>` — [BUILTIN-FILE-PATHKIND]

Classifies one path without following a symbolic link (`lstat` on POSIX, `GetFileAttributesA` on Windows): `"missing"`, `"dir"`, `"file"`, `"symlink"` or `"other"`. Unlike `kindOf`, an absent path (or a path whose component is a regular file) returns `Success("missing")` rather than `Error`; only a path that cannot be checked (such as an unreadable parent directory) is a `Error` naming the system's reason. `--no-fs` refuses it, and wasm32 rejects it at compile time.

```osprey
match pathKind("osprey.lock") {
    Success { value } => print(value)
    Error { message: error } => print(error)
}
```

### `fileMode(path: string) -> Result<int, string>` — [BUILTIN-FILE-MODE]

Returns the permission bits of one path (`st_mode & 0o7777`, so `0o755` is `493`) without following a symbolic link. Windows has no POSIX mode bits: a read-only file reports `0o444`, any other file reports `0o666`, directories include `0o111`, and no file is marked executable. A missing or inaccessible path is a `Error` naming the reason. `--no-fs` refuses it, and wasm32 rejects it at compile time.

```osprey
match fileMode("run.sh") {
    Success { value } => print("mode: ${toString(value)}")
    Error { message: error } => print(error)
}
```

#### The host rules — [BUILTIN-FILE-RULES]

Three pure decisions behind these builtins live once in `host_rules.h`: the Windows mode bits above, which errno means "absent" (exactly `ENOENT` and `ENOTDIR`, so the removals are idempotent), and the `secureRandomBytes` count check (0 to 65536; negatives refused). Tests check all three.

### `linkCount(path: string) -> Result<int, string>` — [BUILTIN-FILE-LINKS]

Returns how many hard links name the file at `path` (`st_nlink` on POSIX, `nNumberOfLinks` via `FILE_FLAG_OPEN_REPARSE_POINT` on Windows) without following a symbolic link. A missing or inaccessible path is a `Error` naming the reason. `--no-fs` refuses it, and wasm32 rejects it at compile time.

### `removeFile(path: string) -> Result<int, string>` — [BUILTIN-FILE-REMOVE]

Deletes one file or symbolic link (`unlink` on POSIX, `DeleteFileA` on Windows) without following a link. It is idempotent: an absent path is `Success 0`. A directory or a permission failure is a `Error` naming the reason. `--no-fs` refuses it, and wasm32 rejects it at compile time.

### `removeTree(path: string) -> Result<int, string>` — [BUILTIN-FILE-REMOVE-TREE]

Deletes a file, symbolic link or entire directory tree depth-first without following any symbolic link or Windows reparse point outside the tree. It is idempotent: an absent path is `Success 0`. On Windows, read-only attributes inside the tree are cleared before removal. Any failure to list or unlink an entry is a `Error` naming the reason. `--no-fs` refuses it, and wasm32 rejects it at compile time.

### `renamePath(from: string, to: string) -> Result<int, string>` — [BUILTIN-FILE-RENAME]

Moves `from` to `to`, replacing an existing file at `to` (`rename` on POSIX, `MoveFileExA` with `MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH` on Windows), atomically when both paths are on the same file system. A missing source or OS refusal is a `Error` naming the reason. `--no-fs` refuses it, and wasm32 rejects it at compile time.

### `makeDirExclusive(path: string) -> Result<int, string>` — [BUILTIN-FILE-MAKEDIR-EXCLUSIVE]

Creates one new directory exclusively and fails with `Error` if anything already exists at `path`, so it works as a lock or a private scratch claim. On POSIX the directory is created with mode `0700` (owner-only); on Windows it inherits the parent directory's ACL (owner-only inside the per-user temp directory). `--no-fs` refuses it, and wasm32 rejects it at compile time.

### `tempDir() -> string` — [BUILTIN-TEMP-DIR]

Returns the host directory for temporary files with no trailing separator: `TMPDIR` (fallback `/tmp`) on POSIX and WASI, or `TEMP`, then `TMP`, then `USERPROFILE` (fallback `C:\Windows\Temp`) on Windows.

```osprey
let scratch = "${tempDir()}/osprey-work"
```

### `findOnPath(name: string) -> Result<string, string>` — [BUILTIN-FIND-ON-PATH]

Locates the first runnable program named `name` along `PATH`, matching `command -v` on POSIX (regular file with execute permission) and `where` on Windows (trying `.exe`, `.com`, `.cmd` and `.bat`, or `name` verbatim when it already contains `.`). A name containing `/` or `\`, an empty name, an unset `PATH` or a missing program is a `Error` naming the reason. `--no-fs` refuses it, and wasm32 rejects it at compile time.

```osprey
match findOnPath("git") {
    Success { value } => print(value)
    Error { message: error } => print(error)
}
```

### `loadTensor(path: string, name: string) -> Result<List<float>, string>` — [BUILTIN-FILE-TENSOR]

Reads the tensor `name` out of the safetensors file at `path` as a host list. Every `F64`, `F32`, `F16` or `BF16` element widens exactly to the `float` it holds, in file order. A missing name, an unsupported dtype, malformed `data_offsets`, and a file that ends before the tensor does are each a `Error` naming the reason; none of them yields a shorter list. The reader is the one `gpuLoadTensor` uses ([GPU-BUFFER-TENSOR](0034-GPUComputation.md)), so the two loaders accept and refuse the same files, but `loadTensor` builds no `GpuBuffer` and calls nothing on the GPU surface. A program that loads its weights this way and never names a GPU built-in links no GPU code. Like `gpuLoadTensor`, it may answer an operation of a static handler; `--no-fs` refuses it.

```osprey
match loadTensor("model.safetensors", "wte.weight") {
    Success { value } => print("${listLength(value)} floats")
    Error { message: error } => print(error)  // loadTensor: wte.weight: no tensor of that name in the header
}
```

### Failure reasons — [BUILTIN-FILE-ERRMSG]

A `Error` from a file operation carries the operation, the subject and the
operating system's own explanation:

```osprey
match writeFile("out/report.txt", body) {
    Success { value } => print("wrote ${toString(value)} bytes")
    Error { message: error } => print(error)  // writeFile: out/report.txt: No such file or directory
}
```

Discarding that reason makes a missing directory, a permissions denial and a
full disk indistinguishable at the point they are handled, so a program cannot
choose to create the directory, ask for access, or free space. The reason
travels on a thread-local channel that the caller clears immediately before the
operation and takes ownership of immediately after, which is what lets a
`Result` outlive later I/O without inheriting an unrelated failure's message. A
runtime operation that reports no reason falls back to a fixed description.

## Process Operations — [BUILTIN-PROCESS]

### `spawnProcess(command: string, callback: fn(int, int, string) -> Unit) -> Result<int, string>`
Starts a process and returns its handle. The callback receives the handle,
event kind (`1` stdout, `2` stderr, `3` exit), and event text.

`spawnProcess` passes `command` to the platform's shell: `/bin/sh -c <command>`
on POSIX, and `cmd.exe /c <command>` (up to 8191 characters) on Windows. Quoting,
redirection and built-in commands differ between `/bin/sh` and `cmd.exe`, so the
same command string does not behave identically across operating systems. For
portable file, path, clock, temp-directory and `PATH` operations, use the
shell-free built-ins documented above instead of shelling out.

```osprey warns=unused-parameter,unused-result
fn processEventHandler(processID, eventType, data) = match eventType {
    1 => print("[STDOUT] ${data}")
    2 => print("[STDERR] ${data}")
    3 => print("[EXIT] Code: ${data}")
    _ => print("[UNKNOWN] ${data}")
}

let result = spawnProcess("echo 'Hello'", processEventHandler)
```

### Function values as callbacks — [BUILTIN-PROCESS-CLOSURE]

The callback may be any function value, including a lambda that captures its surroundings. A named function is passed as its code pointer; any other function value is passed as its closure, and the runtime calls the closure with its environment. The closure stays alive until `cleanupProcess` releases the handle, because the monitor thread may still call it. Before this, a lambda passed here was called as if it were plain code and the program crashed.

### Effects in a process callback — [BUILTIN-PROCESS-EFFECTS]

The callback runs on the process's own monitor thread, and the handlers around the `spawnProcess` or `spawnArgv` call answer the value operations it performs, as they do for a fiber. They stay alive for the callback after the scope that installed them has ended. Control operations and `div` are refused at compile time ([ERR-FIBER](../language/0011-LightweightFibersAndConcurrency.md#fibers-and-c-callbacks-err-fiber)). A spawn that has no memory left for the handlers is an `Error`. Issue [#932](https://github.com/Nimblesite/osprey/issues/932).

### `awaitProcess(processId: int) -> Result<int, string>`
Waits for process completion. `Success` holds the termination status under
[BUILTIN-PROCESS-STATUS]: the exit code (`0` to `255`) for a normal exit, `-N`
when ended by signal `N` (`-11` for `SIGSEGV`, `-6` for `SIGABRT`, `-9` for
`SIGKILL`), and `-9` when ended by `killProcess`. `Error` says why there is no
status: the handle was never issued, it has been released, the host reaped the
process first (it does where `SIGCHLD` is ignored, and how the process ended is
then lost), or the call comes from the process's own callback.

### Termination status — [BUILTIN-PROCESS-STATUS]

A normal exit and death by signal never share a number. Issue
[#788](https://github.com/Nimblesite/osprey/issues/788).

- **`awaitProcess` and exit events.** A normal exit reports its exact exit code
  (`0` to `255`), so `exit 139` reports `139`. Death by signal `N` reports `-N`
  (`-11` for `SIGSEGV`, `-6` for `SIGABRT`, `-9` for `SIGKILL`, `-15` for
  `SIGTERM`). A process ended by `killProcess` reports `-9` on every platform,
  so a caller knows its own kill ended it and never mistakes a fault (`-11`,
  `-6`, `-8`, `-10`, `-4`, `-5`) for a kill. No number stands for a failure:
  `Success(-1)` is death by `SIGHUP`, and a never-issued or released handle is
  an `Error`. An exit event whose status is lost has the text `unknown`. Issue
  [#990](https://github.com/Nimblesite/osprey/issues/990).
- **`runStatus` and `runSignal`.** `runStatus(handle)` returns `Success(code)`
  for a normal exit (`0` to `255`, including `139`), and `Error` naming the
  signal when a signal ended the run (for example
  `runStatus: process 3: ended by signal 11 (SIGSEGV)`). It never maps signals
  to `128 + N`. `runSignal(handle) -> Result<int, string>` returns `Success(0)`
  for a normal exit, `Success(N)` when signal `N` ended the run, and `Error`
  for a dead or unknown handle. When the host has reaped the program already, as
  it does where `SIGCHLD` is ignored, how it ended is lost, so `runArgv` itself
  returns `Error` and there is no handle.
- **Windows.** Windows has no POSIX signals: normal exit codes are reported as
  is, `runSignal` returns `Success(0)`, and a process ended by `killProcess`
  reports `-9`.
- **Rules.** The three status rules (`osp_process_exit_status`,
  `osp_capture_status_outcome`, `osp_capture_signal_outcome`) are pure C
  functions in `process_rules.h`: a normal exit returns its code, a signal
  death returns `-N` (and `-2` from `runStatus`, disjoint from `0..255`), a
  dead handle is refused, and `runSignal` never returns a negative signal.
  Tests of the process builtins cover them.

### `cleanupProcess(processId: int) -> Unit` — [BUILTIN-PROCESS-RELEASE]

Releases a handle and everything the runtime holds for it. A process that is still running is ended first, with its whole tree, as `killProcess` would end it. The release then waits for the runtime's monitor of that process to finish, so its last events have arrived before `cleanupProcess` returns and none arrive after. A released handle is dead: `awaitProcess` and `killProcess` refuse it, and a second `cleanupProcess` does nothing.

`awaitProcess` may be called any number of times, from any number of threads or fibers, and each call returns the same status. A release that races an `awaitProcess` never frees the process record while the await is reading it: the last of them to finish frees it. Called from the process's own event callback, `cleanupProcess` does nothing and `awaitProcess` returns `Error`, because the monitor running the callback cannot wait for itself.

Before this, releasing a running process freed its record while the monitor still read it (a use-after-free that AddressSanitizer reports), and a second `awaitProcess` joined an already-joined thread.

### `killProcess(processId: int) -> Result<Unit, string>` — [BUILTIN-PROCESS-KILL]

Ends a spawned process and every process it started, so a caller can enforce a
timeout around `awaitProcess`. A hung child, such as a test suite stuck in an
infinite loop, otherwise holds its handle and its caller for ever.

```osprey
fn onEvent(_pid, _kind, data) = print(trim(data))
match spawnProcess("sleep 60", onEvent) {
    Success { value } => {
        let ended = match killProcess(value) {
            Success { value: _ } => "ended"
            Error { message: error } => error
        }
        print("${ended}; exit: ${awaitProcess(value)}")
        cleanupProcess(value)
    }
    Error { message: error } => print("Process failed: ${error}")
}
```

- **The whole tree.** On POSIX each spawned shell leads its own process group, and the kill sends `SIGKILL` to the group. On Windows each child starts suspended inside its own Job Object, and the kill ends the job. Either way the shell and everything it started end together.
- **Status.** After a kill, `awaitProcess` returns `Success(-9)`, the exit event reports `-9`, and the handle stays occupied until `cleanupProcess` releases it under [BUILTIN-PROCESS-RECYCLE].
- **Idempotent.** Killing a handle twice, or killing a process that has already exited, is `Success` and changes nothing: the process keeps its own exit status.
- **Refused handles.** A handle never issued, or already released by `cleanupProcess`, is an `Error` that names the handle. So is a kill the operating system refuses.
- **No recycled pids.** The kill and the runtime's reaping of the shell take the same lock, so the kill only ever signals a shell that has not been reaped. Its process id, which is also its group id, cannot yet belong to another process.
- **Leftovers.** When the shell exits, anything it left running in its group or job is ended before the runtime collects the shell's status. A process tree never outlives its shell, so `spawnProcess("server &", ...)` does not leave a server behind. A descendant that left the group on purpose, with `setsid` for example, is a daemon and keeps running after a natural exit; `killProcess`, `cleanupProcess` and the parent's death end it under [BUILTIN-PROCESS-TREE].
- **Foreground.** Because the child leads its own process group, it is not in the terminal's foreground job. A Ctrl-C at the terminal reaches the Osprey program but not its children, and a child that reads from the terminal is stopped. Pass input through a file or a pipe in the command instead.
- **Targets.** Like the other process builtins, `killProcess` is rejected at compile time on WebAssembly, iOS and Android, and by `--sandbox`.
- **Rules.** What a kill returns and whether a handle is still live are pure C functions in `process_rules.h`. A dead handle is refused whatever its flags, only a refused kill of a running tree is `-2`, and a released handle stays dead after a later handle reuses its slot. Tests of the process builtins cover them.

### Descendants in new sessions — [BUILTIN-PROCESS-TREE]

`killProcess`, `cleanupProcess` of a running process and the death of the Osprey program end the whole tree, including a descendant that left the shell's process group with `setsid()` or `setpgid(0, 0)`. Issue [#787](https://github.com/Nimblesite/osprey/issues/787).

- **POSIX.** A process group is not a tree, so the tree is frozen first: `SIGSTOP` to the group, then to every process whose parent or group is already in the set, over fresh process-table snapshots until one adds nothing. A stopped process cannot fork and its children keep it as their parent, so nothing slips out while the set grows. Then every member gets `SIGKILL`. The runtime reads the table with `proc_listallpids` on macOS and `/proc` on Linux (`process_tree_posix.h`); the watchdog does the same with `ps` when the program dies.
- **Windows.** The Job Object already holds every descendant.
- **Limit.** A descendant whose parent exited before the freeze, such as a double-forked daemon, belongs to init and is out of reach on POSIX.
- **Tests.** `children_die_with_their_killed_parent` runs every case with the sleeper in the shell's group and in a session of its own; `kill_process_ends_descendants_in_new_sessions` kills the shell with `killProcess` and requires both gone within one second.

### Children end with their parent — [BUILTIN-PROCESS-ORPHANS]

A child of `spawnProcess` or `runArgv` never outlives the Osprey program that started it, however the program ends: a normal exit, a crash, `SIGKILL` or `TerminateProcess`. Issue [#770](https://github.com/Nimblesite/osprey/issues/770).

- **POSIX.** The first child starts a watchdog: a `/bin/sh` that init adopts, in its own process group, ignoring the terminal's signals. It reads from a socket whose other end only the Osprey program holds; no child inherits that end. Each child leads its own process group and is registered with the watchdog until it is reaped. When the program ends for any reason, the kernel closes its end of the socket, the watchdog reads end of file and sends `SIGKILL` to every group still registered. A watchdog killed from outside is replaced on the next spawn, and the replacement is told every live group again. If no watchdog can be started, the spawn fails with an `Error` and the child is ended at once rather than left unguarded.
- **Windows.** Each child runs in its own Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`. The child starts suspended and joins the job before it runs. When the program ends, Windows closes the job handle and ends every process in the job.
- **Rules.** The watchdog's two decisions are pure C functions in `process_rules.h`: a watchdog is replaced only when there is none or its peer is gone, never while it lives (replacing a live one would end every child), and a full table of 4096 groups refuses another. Tests of the process builtins cover them.
- **`runArgv`.** The program's tree also ends when the program exits: anything it left running is ended before `runArgv` returns, on both platforms.
- **Tests.** `children_die_with_their_killed_parent` (`src/toolchain/crates/osprey-cli/tests/fiber_suite/children_die_with_parent.rs`) compiles a program that starts a shell with a `sleep` grandchild through each of `spawnProcess` and `runArgv`, under GC and ARC, kills the program with `SIGKILL` and `SIGTERM`, and requires the shell and the sleeper gone within one second. The C suites cover leftovers after a natural exit, release of a running tree, and the job's kill-on-close limit on Windows.

### Failure and resource release — [BUILTIN-PROCESS-FAILURE]

`spawnProcess` yields `Success` only for a handle a monitor is already
watching; every other outcome is `Error`. The `Error` names the cause: a missing command or callback, the handle space
used up, the process record not allocated, a pipe not opened, the monitor
thread not started, or the process not created. The argument check runs before
the capacity check, so a call that is both malformed and unaffordable reports
the missing argument.

Every failing path leaves the process as the call found it: no descriptor
opened for the attempt stays open, no child stays unreaped, no table slot stays
occupied, and a later `spawnProcess` succeeds once the condition clears. A
failed spawn does consume a handle number — handle numbers only ever increase —
but never a table slot. `awaitProcess` on a handle whose slot was released
returns `Error`.

### Slot reuse — [BUILTIN-PROCESS-RECYCLE]

The runtime holds at most 1000 unreleased processes at once, not 1000 over the program's life. Handle numbers keep increasing, and a handle lives in slot `handle mod 1000`, so `cleanupProcess` frees a slot that a later, larger handle reuses. A released handle stays dead: `awaitProcess` on it returns `Error` even after its slot holds another process. A full table means every slot holds a process that was never released. A long-running program, such as a server that runs `git` for each request, can spawn for as long as it releases what it spawns. Before this, the 1000th spawn of the program's life failed even when every slot was free.

### Shell-free argv execution — [BUILTIN-PROCESS-ARGV]

```osprey
runArgv(program: string, args: List<string>, cwd: string) -> Result<int, string>
runStatus(handle: int) -> Result<int, string>
runSignal(handle: int) -> Result<int, string>
runStdout(handle: int) -> Result<string, string>
runStderr(handle: int) -> Result<string, string>
runFree(handle: int) -> Result<int, string>
```

`runArgv` executes `program` directly with `args` and no intermediate shell (`fork` + `execvp` on POSIX, `CreateProcessA` with `CommandLineToArgvW` quoting on Windows), inside `cwd` (or the current directory when `cwd` is `""`), waiting until it exits and capturing stdout, stderr (each capped at 64 MiB), the exit status and any terminating signal behind a handle. The run ends when the program exits, not when its pipes close: a descendant in a session of its own that still holds them cannot hang `runArgv` (#786). Output already written when the program exits is kept. Every argument arrives verbatim on every OS without shell quoting, variable expansion or redirection. A missing program, invalid `cwd`, stream overflow or exhausted handle table (256 concurrent handles) returns `Error` naming the reason. Read the captured fields with `runStatus`, `runSignal`, `runStdout` and `runStderr` (see [BUILTIN-PROCESS-STATUS]), then release the handle once with `runFree`. Invalid or freed handles return `Error` from all five. A freed handle stays dead: its slot's next run gets a new handle, so the old one never reads or frees that run. A run that wrote nothing is `Success("")`. `--sandbox` refuses all six functions, and wasm32, iOS and Android reject them at compile time.

```osprey
match runArgv("git", ["rev-parse", "--short", "HEAD"], "") {
    Success { value } => {
        print("status=${runStatus(value) ?: -1} out=${trim(runStdout(value) ?: "")}")
        let _ = runFree(value)
    }
    Error { message: error } => print(error)
}
```

#### Batch scripts are refused — [BUILTIN-PROCESS-ARGV-BATCH]

A `.bat` or `.cmd` script only runs through `cmd.exe`, and `cmd.exe` re-parses its arguments: `&`, `|`, `%`, `!` and `"` act as commands, so no argument quoting makes them safe. `runArgv` therefore returns `Error` for any program whose name ends in `.bat` or `.cmd`, in any case and ignoring the trailing dots and spaces Windows drops from a name. It does this on every host, before anything runs. A program that really needs `cmd.exe` names it, `runArgv("cmd.exe", ["/c", ...], cwd)`, and passes only trusted text.

### Killable argv processes with file stdio — [BUILTIN-PROCESS-SPAWN-ARGV]

```osprey
spawnArgv(program: string, args: List<string>, cwd: string, stdio: List<string>, callback: fn(int, int, string) -> Unit) -> Result<int, string>
```

`spawnArgv` starts `program` with `args` and no shell, in `cwd` (the current directory when `""`), and returns at once with a handle that `awaitProcess`, `killProcess` and `cleanupProcess` take, exactly as a `spawnProcess` handle. Untrusted text never passes through a shell, and a caller can enforce a deadline with `killProcess`. Issue [#786](https://github.com/Nimblesite/osprey/issues/786).

`stdio` lists three modes, for stdin, stdout and stderr:

- `"pipe"` (stdout, stderr): the stream reaches the callback as events `1` and `2`.
- `"null"`: the null device (`/dev/null`, `NUL`).
- `"<path"` (stdin): read from the file at `path`.
- `">path"` (stdout, stderr): written to a file created new at `path`; an existing file is an `Error` and is never truncated (`O_CREAT | O_EXCL`, `CREATE_NEW`).

A missing program, a bad `cwd`, a bad mode, a file that cannot be opened or created, and a batch script ([BUILTIN-PROCESS-ARGV-BATCH]) are each an `Error` naming the cause, returned before the handle exists: the runtime waits for the child's `exec` before it returns. The child leads its own group or job, so [BUILTIN-PROCESS-KILL], [BUILTIN-PROCESS-TREE] and [BUILTIN-PROCESS-ORPHANS] hold for it. Like `runArgv`, it is refused by `--sandbox` and rejected at compile time on WebAssembly, iOS and Android.

```osprey
fn onEvent(_pid, kind, data) = match kind {
    1 => print("out: ${data}")
    _ => print("")
}
match spawnArgv("sort", [], "", ["<input.txt", "pipe", "null"], onEvent) {
    Success { value } => print("exit ${awaitProcess(value)}")
    Error { message: error } => print(error)
}
```

## JSON Document Functions — [BUILTIN-JSON]

```osprey
jsonParse(text: string) -> Result<int, string>
jsonGet(document: int, path: string) -> Result<string, string>
jsonLength(document: int, path: string) -> Result<int, string>
jsonFree(document: int) -> Result<int, string>
```

`jsonParse` returns a positive opaque document handle. Paths use dotted object
keys and bracketed array indices, such as `user.items[0].name`; `""` addresses
the root. `jsonGet` converts a string, number, boolean, or null scalar to a
string. Its `Error` says which failure it is: `no such key in the document`,
`the value is an object or an array` or `invalid document handle`. A value that
is there but cannot be copied ends the run ([MEM-REFUSED-STOP]).
`jsonLength` returns an array length or object member count, or `Error`
for an invalid path, handle, or scalar. A successful handle must be released
once with `jsonFree`; an invalid handle or double free returns `Error`.

### Malformed documents and string grammar — [BUILTIN-JSON-STRING]

`jsonParse` returns `Error` for any text that is not one complete JSON value,
and it returns exactly that one failure: a document is either parsed whole or
rejected whole, never truncated at the first surprise and reported as a
success. Trailing text after the value, a missing separator, an unterminated
container, and an empty document are all rejections.

Inside a string the accepted grammar is RFC 8259's, with no extensions:

- the only escapes are `\"`, `\\`, `\/`, `\b`, `\f`, `\n`, `\r`, `\t` and
  `\uXXXX`. Any other character after a backslash is a rejection — the
  backslash is never dropped and the character never taken literally;
- `\u` must be followed by exactly four hexadecimal digits. Fewer digits, a
  non-hexadecimal digit, or the end of the text is a rejection;
- a `\u` escape naming a high surrogate (U+D800–U+DBFF) must be immediately
  followed by a `\u` escape naming a low surrogate (U+DC00–U+DFFF); the pair
  decodes to the one code point they spell. A high surrogate followed by
  anything else, and a low surrogate that no high surrogate precedes, are both
  rejections; and
- the characters U+0000 through U+001F must appear escaped. A raw one is a
  rejection; and
- the text is UTF-8. A literal byte sequence that is not valid UTF-8 — an
  overlong form, a surrogate spelled in UTF-8, a code point past U+10FFFF, a
  truncated sequence, or a continuation byte with no lead — is a rejection,
  exactly as the equivalent `\u` escape is; and
- `\u0000` is rejected outright, escaped or not, with an error that says it is
  not supported in a string. `osprey --ast-json` writes it for a source text
  that holds `\0`, so a program that reads that output meets this error. Every scalar is delivered as a
  NUL-terminated string, so a decoded U+0000 would not embed a NUL — it would
  truncate the value, and `"a\u0000b"` would read back as `a` with nothing
  reporting the loss.

### Number grammar — [BUILTIN-JSON-NUMBER]

A number is stored as its source text and `jsonGet` returns that text
unchanged, so whatever the grammar accepts is what a caller reads back. The
accepted form is RFC 8259's, and nothing else:

```
number = [ "-" ] int [ frac ] [ exp ]
int    = "0" / ( digit1-9 *DIGIT )
frac   = "." 1*DIGIT
exp    = ( "e" / "E" ) [ "+" / "-" ] 1*DIGIT
```

So `-`, `+1`, `.5`, `1.`, `1.e5`, `1e`, `1e+`, `--1` and `1..2` are all
rejected, and a leading zero ends the integer part: `01` is `0` followed by
text that is not part of the number. Inside a container that unfinished number
makes the whole document malformed; at the root a value that is complete and
followed by more text is the distinct trailing-text failure instead.

Allocation failure at any point during a parse is reported the same way as
malformed input — `Error`, no handle, and nothing retained — because a
partially built document is not a document. A parse that fails, for either
reason, frees everything it allocated.

`jsonDecode` reads numbers as values. A number with neither fraction nor
exponent is an integer and must fit in 64 bits; any other number must be a
finite double. A number outside those ranges is a `Error` naming its byte,
never a rounded or clamped value. The handle API keeps such a number as text.

### Typed values — [BUILTIN-JSON-TYPED]

```osprey
type Json = JsonNull | JsonBool(bool) | JsonInt(int) | JsonFloat(float)
          | JsonString(string) | JsonArray(List<Json>) | JsonObject(List<JsonMember>)
type JsonMember = JsonMember(string, Json)

jsonEncode(json: Json) -> Result<string, string>
jsonDecode(text: string) -> Result<Json, string>
jsonQuote(text: string) -> Result<string, string>
jsonField(value: Json, name: string) -> Result<Json, string>
jsonIndex(value: Json, index: int) -> Result<Json, string>
jsonText(value: Json) -> Result<string, string>
jsonInt(value: Json) -> Result<int, string>
jsonFloat(value: Json) -> Result<float, string>
jsonBool(value: Json) -> Result<bool, string>
```

`Json` is an ordinary union with positional payloads, so a program builds a
document as data and reads one with `match`. Object members keep their order.
Integers and floats stay distinct in both directions: `jsonDecode` gives `1` as
`JsonInt` and `1.0` or `1e0` as `JsonFloat`, and `jsonEncode` writes every float
with a decimal point or exponent, so the text decodes back to a float.

`jsonDecode` accepts exactly the texts `jsonParse` accepts, under
[BUILTIN-JSON-STRING], [BUILTIN-JSON-NUMBER] and [BUILTIN-JSON-LIMITS], and
holds no handle once it returns.

`jsonEncode` writes compact RFC 8259 text into one buffer and returns it as one
string. It escapes `"`, `\` and U+0001–U+001F with the shortest escape (`\n`,
`\t`, … or `\u00XX`) and writes all other characters as UTF-8. A float that is
NaN or infinite, or a string that is not valid UTF-8, has no JSON spelling and
is a `Error`. `jsonQuote(text)` is `jsonEncode(JsonString(text))`.

`jsonField` returns the first member with the given name. `jsonIndex` returns
an array element. `jsonText`, `jsonInt`, `jsonFloat` and `jsonBool` return a
scalar's value; `jsonFloat` also accepts `JsonInt` and widens it. Each accessor
returns `Error` with a message naming the accessor and the reason, such as
`jsonField: no member email` or `jsonIndex: not an array`.

These declarations are one unit of Osprey source that the compiler attaches
to a program that names any of them; the prelude is a list of such
independent units, each attached on its own demand. A program that names
none of a unit compiles exactly as written. A program that declares a type,
constructor or effect with one of a unit's names keeps its own declarations
and gets none of that unit. A program that declares a function with one of
these names keeps its own function in place of that one only. A unit written
against another unit's declarations — the signals unit is written against
these — attaches only beside it, so naming a signals declaration attaches
this unit too ([STAGE-SIGNALS-STD]).

### Limits and failure reasons — [BUILTIN-JSON-LIMITS]

Containers nest at most 128 levels. A deeper document is rejected before the
parser recurses, so hostile input cannot exhaust the stack. An object that
repeats a member name is rejected whole: lookups would otherwise depend on
which duplicate a reader keeps. Names compare after unescaping, so `"ab"` and
`"a\u0062"` are the same name. Neither parser imposes a byte limit on the
text.

A rejection's `Error` message names the operation, the byte offset where the
text stopped being JSON, and the reason:
`jsonDecode: byte 3: expected ',' or ']' in array`. A repeated name is
reported at its object's opening brace. A text that is absent entirely reports
`document: no text`.

## Terminal Functions — [BUILTIN-TERM]

```osprey
termReadKey() -> Result<string, string>
termRawMode(enabled: int) -> Result<Unit, string>
termCols() -> Result<int, string>
termRows() -> Result<int, string>
termClear() -> Result<int, string>
termMoveCursor(row: int, column: int) -> Result<int, string>
termHideCursor() -> Result<int, string>
termShowCursor() -> Result<int, string>
```

On POSIX terminals, `termRawMode(1)` disables canonical input and echo and
enters the alternate screen; `termRawMode(0)` restores the saved mode and
screen. It is an `Error` when standard input is not a terminal or the terminal
refuses the mode. `termReadKey` returns normalized key names such as `Enter`,
`Up`, or `Ctrl-C`, or the literal input byte, and `Error` once the input has
ended. `termCols` and `termRows` are an `Error` when standard output is not a
terminal that knows its size. The remaining functions write ANSI control
sequences: `Success(0)`, or an `Error` when standard output refused the write.
Cursor coordinates below `1` are clamped to `1`. On Windows each of these
functions is an `Error` that says so
([#991](https://github.com/Nimblesite/osprey/issues/991)).

## Collection Functions

Collection operations return new values without changing their inputs. Except
for `length` and `isEmpty`, public names are prefixed with `list` or `map`.

### Common (`List` and `Map`)

#### `length(list: List<T>) -> int` &nbsp; / &nbsp; `length(map: Map<string, V>) -> int` — [BUILTIN-COLLECTION-LENGTH]
Returns the element count. `listLength` and `mapLength` are equivalent
type-specific spellings.

```osprey
listLength(list: List<T>) -> int
mapLength(map: Map<string, V>) -> int
```

#### `isEmpty(list: List<T>) -> bool` &nbsp; / &nbsp; `isEmpty(map: Map<string, V>) -> bool` — [BUILTIN-COLLECTION-ISEMPTY]
Returns whether the element count is zero. The receiver type selects string,
list, or map behavior for both common functions.

### `List<T>` — [BUILTIN-LIST]

```osprey
List() -> List<T>
```

`List()` creates an empty list. List literals create populated lists.
[`toList`](../language/0010-LoopConstructsAndFunctionalIterators.md#tolistiterator-iteratort---listt--builtin-iter-tolist)
collects an iterator pipeline into one ([BUILTIN-ITER-TOLIST]).

#### `listGet(list: List<T>, index: int) -> Result<T, IndexOutOfBounds>` — [BUILTIN-LIST-GET]
Equivalent to `list[index]`. An index outside `0 <= index < length` returns `Error` holding the built-in record `IndexOutOfBounds`: the index asked for and the list's length.

```osprey
type IndexOutOfBounds = { index: int, length: int }

match listGet([10, 20, 30], 7) {
    Success { value }   => print("${value}")
    Error   { message: error } => print("no element ${error.index} in a list of ${error.length}")
}
```

A loop that reads a list remembers the chunk it read last, so each read is a bounds test and a load. Where that chunk may hold one byte per element ([BUILTIN-FILE-BYTES]), the read of a word runs straight on and the read of a byte takes the jump, because most lists hold words.

The record is a prelude unit of its own, attached beside every list read. A program that declares a type or constructor named `IndexOutOfBounds` is rejected.

A string list bound to a name — the result of `lines`, `words` or `split` — is settled into the runtime representation once, at the binding, so every `listGet` on the bound name is a constant-time read and never a copy of the list.

A loop that reads a list defined before it remembers the 32-element chunk it last read, so reading neighbouring elements does not look the chunk up again (#617). A list of bytes read from a file is one chunk.

**[BUILTIN-LIST-CONSTANT]** A function that reads a file-scope list of integer literals by name (`primes[i]` where `primes = [2, 3, 5]`) reads it from a table in the program's read-only data: one bounds check and one load. The table uses the narrowest of 8, 16, 32 or 64 bits that holds every element. A `mut` binding, or a local of the same name, is read as any other list.

**[BUILTIN-LIST-SHORT-TAIL]** A list built one element at a time starts with room for 4 elements, and the room doubles as it fills up to the 32 of a full chunk, so a short list takes little memory.
In ownership mode, a function that also recurses outside tail position uses ordinary list reads to keep cursor scratch space out of each recursive stack frame ([OPT-TAIL-SHORT-CIRCUIT]).

#### `listPrepend(list: List<T>, value: T) -> List<T>` — [BUILTIN-LIST-PREPEND]
Returns a list with `value` at the front. The result shares the original list's storage and the cost is amortised constant, so building a list by repeated prepends, or rebuilding one element by element through `[head, ...tail]`, takes time linear in its length.

#### `listAppend(list: List<T>, value: T) -> List<T>` — [BUILTIN-LIST-APPEND]
Returns a list with `value` at the end. `list` itself never changes.

A loop that builds a list this way fills it in place, under every memory backend, when nothing but the loop can hold the list. That is so when each step of a `fold`, `foldList` or self-recursive loop only appends to the accumulator, reads it with `length`, `listLength`, `isEmpty` or `listGet`, or passes it on. The same holds for a loop that only prepends. Any other use, such as storing the list, capturing it or giving it to another function, makes the append copy when the list is shared. The result is the same either way ([`list_accumulator_in_place.test.osp`](../../../src/osprey/tests/regressions/issues/list_accumulator_in_place.test.osp), #517, #616).

#### `listConcat(left: List<T>, right: List<T>) -> List<T>` — [BUILTIN-LIST-CONCAT]
Concatenates two lists. `left + right` is equivalent.

#### `listReverse(list: List<T>) -> List<T>` — [BUILTIN-LIST-REVERSE]
Returns the elements in reverse order.

#### `listDrop(list: List<T>, count: int) -> List<T>` — [BUILTIN-LIST-DROP]
Returns the suffix after the first `count` elements in constant time by sharing the original storage. A count of zero or less returns the full list. A count at least as large as the list's length returns an empty list.

#### `listTake(list: List<T>, count: int) -> List<T>` — [BUILTIN-LIST-TAKE]
Returns the first `count` elements. It is `listSlice(list, 0, count)`: a count of zero or less returns an empty list, and a count at least as large as the list's length returns the full list.

#### `listSlice(list: List<T>, start: int, stop: int) -> List<T>` — [BUILTIN-LIST-SLICE]
Returns the elements from index `start` up to, but not including, index `stop`. Both bounds are clamped into `0..length`, so no bound is an error, and a `stop` at or before `start` returns an empty list.

The result shares the original list's storage: no element is copied except the at most 32 in the result's last chunk, and the cost does not grow with the length of the slice. `list` itself never changes, and the result can be appended to, prepended to and sliced again like any other list. A slice keeps the storage it shares alive, so a short slice of a long list holds that list's earlier chunks until the slice is released ([`list_take_slice.test.osp`](../../../src/osprey/tests/regressions/basics/memory/list_take_slice.test.osp), #511).

#### `listContains(list: List<T>, value: T) -> bool` — [BUILTIN-LIST-CONTAINS]
Compares `value` with each element by `==`
([BOOL-EQUALITY](../language/0009-BooleanOperations.md#what--and--compare-bool-equality)):
ints, strings and bools by value, floats under [FLOAT-COMPARE] (so NaN is
never found), and payload-free union values by variant. An element type with
no decided equality, such as a record, a list, a union that may carry a
payload, or a function, is a compile error. Use
`structuralEquals` in a search of your own when a deep comparison is really
needed.

#### `forEachList(list: List<T>, function: fn(T) -> Unit) -> Unit` — [BUILTIN-LIST-FOREACH]
Calls `function` once per element in index order.

#### `mapList(list: List<T>, function: fn(T) -> U) -> List<U>` — [BUILTIN-LIST-MAP]
Returns a new list with `function` applied to every element, in index order.

#### `filterList(list: List<T>, predicate: fn(T) -> bool) -> List<T>` — [BUILTIN-LIST-FILTER]
Returns a new list keeping the elements that satisfy `predicate`, in index order.

#### `foldList(list: List<T>, initial: U, function: fn(U, T) -> U) -> U` — [BUILTIN-LIST-FOLD]
Reduces a list to a single value by repeatedly applying `function`, starting from `initial`.

#### `listSort(list: List<T>) -> List<T>` — [BUILTIN-LIST-SORT]
Returns a new list sorted in ascending order by the elements' natural order: integers compare by value and strings by byte content. The sort is stable. `T` must be `int` or `string`; any other element type is a compile-time type error, never a runtime crash.

#### `listSortBy(list: List<T>, compare: fn(T, T) -> int) -> List<T>` — [BUILTIN-LIST-SORT-BY]
Returns a new list sorted by `compare`, for any element type. `compare(a, b)` returns a negative number when `a` comes first, a positive number when `b` comes first, and zero to keep the two in their original order: the sort is stable. It performs O(n log n) comparisons. `compare` may be a lambda that captures its scope, a named function or a function value, and its effects are those of the call.

```osprey
type Evidence = { title: string, at: int }
fn order(a, b) = if a < b { -1 } else { if a > b { 1 } else { 0 } }
listSortBy(evidence, fn(x, y) => order(x.title, y.title))
```

### `Map<string, V>` — [BUILTIN-MAP]

```osprey
Map() -> Map<string, V>
```

`Map()` and map literals create string-keyed maps. Map iteration order is
unspecified. The runtime walks a map in the order its keys were first added,
because the Dart flavor needs it
([FLAVOR-DART-CORE](../language/0057-DartFlavorSyntax.md)); other code must not
rely on it.

#### `mapGet(map: Map<string, V>, key: string) -> Result<V, string>` — [BUILTIN-MAP-GET]
Equivalent to `map[key]`. A missing key returns `Error`.

#### `mapContains(map: Map<string, V>, key: string) -> bool` — [BUILTIN-MAP-CONTAINS]
Returns whether `key` is present.

#### `mapSet(map: Map<string, V>, key: string, value: V) -> Map<string, V>` — [BUILTIN-MAP-SET]
Returns a map with `key` bound to `value`, replacing any prior binding.

#### `mapRemove(map: Map<string, V>, key: string) -> Map<string, V>` — [BUILTIN-MAP-REMOVE]
Returns a map without `key`. A missing key leaves the map unchanged.

#### `mapMerge(left: Map<string, V>, right: Map<string, V>) -> Map<string, V>` — [BUILTIN-MAP-MERGE]
Returns the right-biased union. `left + right` is equivalent.

#### `mapKeys(map: Map<string, V>) -> List<string>` — [BUILTIN-MAP-KEYS]
Returns all keys in unspecified order.

#### `mapValues(map: Map<string, V>) -> List<V>` — [BUILTIN-MAP-VALUES]
Returns all values in the same traversal order as `mapKeys`.

## Iterators and Pipe

`range`, `forEach`, `map`, `filter`, `fold`, `toList`, and `|>` are documented in
[Iterators and Iteration](../language/0010-LoopConstructsAndFunctionalIterators.md).

## HTTP

See [HTTP](0014-HTTP.md).

## WebSockets

See [WebSockets](0015-WebSockets.md).

## Fibers and Channels

`spawn`, `await`, `send`, `recv`, `yield`, `Fiber<T>`, `Channel<T>` are documented in [Fibers and Concurrency](../language/0011-LightweightFibersAndConcurrency.md).

## GPU Computation

`toGpu`, `fromGpu`, `gpuLength`, `gpuMap`, `gpuFold`, and `GpuBuffer<T>` are documented in [GPU Computation](0034-GPUComputation.md).

## Native Frames

`@osprey/native` writes its rows with these; an app uses the package.

```osprey
nativeViewRow(kind: int, parent: int, action: int, words: string, ink: int, fill: int, points: float, inset: float, gap: float, corner: float, heft: int) -> int
nativeViewExtend(row: int, wide: float, tall: float, share: float, traits: int, edge: int, hint: string) -> int
nativeSceneShape(code: int, index: int, x: float, y: float, width: float, height: float, angle: float, tint: int, layer: int, words: string) -> int
nativeAsk(field: int, number: int, words: string) -> int
```

The number isn't where a failure is reported. Once a frame refuses a row it stays
refused: every later call answers `-1` or `1`, the frame publishes nothing, and
the host says why. The rules are in
[Osprey Native Hosts](https://github.com/Nimblesite/osprey-native/blob/main/docs/specs/applications/0047-OspreyNativeHosts.md)
([NATIVE-SHM-SAFETY]).

## Internal Primitives — [BUILTIN-INTERNAL]

The compiler writes calls to these. A program calls the functions built on them.

```osprey
__jsonDecodeOpen(text: string) -> Result<int, string>
__jsonDecodePythonOpen(text: string) -> Result<int, string>
__jsonDecodeClose(document: int) -> Result<int, string>
__jsonNodeKind(document: int, node: int) -> int
__jsonNodeFirst(document: int, node: int) -> int
__jsonNodeEnd(document: int, node: int) -> int
__jsonNodeKey(document: int, node: int) -> string
__jsonNodeText(document: int, node: int) -> string
__jsonNodeInt(document: int, node: int) -> int
__jsonNodeFloat(document: int, node: int) -> float
__jsonWriterOpen() -> Result<int, string>
__jsonWriteRaw(writer: int, token: string) -> Unit
__jsonWriteString(writer: int, text: string) -> Unit
__jsonWriteInt(writer: int, number: int) -> Unit
__jsonWriteFloat(writer: int, number: float) -> Unit
__jsonWriterClose(writer: int) -> Result<string, string>
__utf16Length(text: string, bytes: int) -> int
__utf16Offset(text: string, units: int) -> int
__utf16Substring(text: string, start: int, end: int) -> Result<string, string>
```

`jsonDecode` and `jsonEncode` are built on the first two groups, and the Dart
flavor's text on the last. `__utf16Offset` answers `-1` outside the text and `-2`
inside a character that counts as two units. The flavor's own code turns both
into a fault before a program sees them.
