# osprey: flavor=python
"""Hunt driver for `Check.near` (the numpy.isclose port): two symbolic texts
decoded by `Check.float_of` exercise the NaN, infinity, equality and tolerance
paths — equal infinities close, opposite infinities far, NaN close only to NaN."""
from testing import Check

RTOL = 0.00001
ATOL = 0.00000001


def read_line():
    match input():
        case Some(value=s):
            return s
        case None:
            return ""


def main():
    a = Check.float_of(read_line())
    b = Check.float_of(read_line())
    print("close" if Check.near(a, b, RTOL, ATOL) else "far")
