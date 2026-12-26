#!/usr/bin/env python3
"""[ERR-MODEL-SEVEN] What `try a * b + intDiv(c, d)` means in exact integers: the value, or the first fault from left to right.

Prints one checksum over every combination of twelve boundary values, 20,736 cases. `try_today.osp` must reach the same one when it is
compiled. CPython works it out, because its integers have no limit and Osprey is what this checks.
"""

from itertools import product

SMALLEST, LARGEST = -(2**63), 2**63 - 1
EDGES = (SMALLEST, SMALLEST + 1, -(2**32), -2, -1, 0, 1, 2, 2**31, 2**32, LARGEST - 1, LARGEST)
OVERFLOW, DIVIDE_BY_ZERO = 1_000_003, 2_000_003


def fits(number):
    return SMALLEST <= number <= LARGEST


def truncated(dividend, divisor):
    quotient = abs(dividend) // abs(divisor)
    return quotient if (dividend < 0) == (divisor < 0) else -quotient


def answer(a, b, c, d):
    """The value, or the code of the fault that ends the expression."""
    if not fits(a * b):
        return OVERFLOW
    if d == 0:
        return DIVIDE_BY_ZERO
    quotient = truncated(c, d)
    total = a * b + quotient
    return total if fits(quotient) and fits(total) else OVERFLOW


def wrapped(number):
    """What is left in 64 bits, as `wrapAdd` and `wrapMul` leave it."""
    return (number - SMALLEST) % 2**64 + SMALLEST


def checksum():
    total = 0
    for d, c, b, a in product(EDGES, repeat=4):
        total = wrapped(wrapped(total * 31) + answer(a, b, c, d))
    return total


print(checksum())
