---
layout: page
title: "+ (Addition Operator)"
description: "Adds numbers, concatenates strings or lists, and merges maps."
---

Adds numbers, concatenates strings or lists, and merges maps. Map entries from the right operand replace matching keys on the left. Integer operands give an `int`; if the result overflows, it raises `Arith.overflow`, which an enclosing `try` returns as a `Failure`. Constant expressions such as the one below are evaluated at compile time. See [Arithmetic Effects](/spec/0037-arithmeticeffects/).

With a float operand, the result is a `float`. Floating-point arithmetic follows IEEE-754: infinity and NaN remain values, and underflow preserves subnormal values and signed zero. It does not request an integer overflow policy. See the [float result contract](/spec/0037-arithmeticeffects/#floating-point-results--float-ieee-results).

## Example

```osprey
let result = 5 + 3  // result = 8
```

```osprey-ml
result = 5 + 3  // result = 8
```
