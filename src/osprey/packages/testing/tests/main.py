# osprey: flavor=python
"""@osprey/testing's own suite: `Check.near` against numpy.isclose's verdicts
(src/osprey/packages/testing/oracle/testing.cpython), then the reporting helpers."""
from testing import Check
from testing_expected import Expected

RTOL = 0.00001
ATOL = 0.00000001


def verdict(name, pair, want):
    a = unwrap_or(listGet(pair, 0), 0.0)
    b = unwrap_or(listGet(pair, 1), 0.0)
    return Check.equal(f"{name}({a}, {b})", Check.near(a, b, RTOL, ATOL), want)


def special(i):
    pair = unwrap_or(listGet(Expected.SPECIAL, i), [])
    values = [Check.float_of(unwrap_or(listGet(pair, 0), "")), Check.float_of(unwrap_or(listGet(pair, 1), ""))]
    return verdict("near.special", values, unwrap_or(listGet(Expected.SPECIAL_VERDICTS, i), False))


def oracle_cases():
    finite = toList(map(range(len(Expected.PAIRS)), lambda i: verdict("near", unwrap_or(listGet(Expected.PAIRS, i), []), unwrap_or(listGet(Expected.VERDICTS, i), False))))
    return listConcat(finite, toList(map(range(len(Expected.SPECIAL)), special)))


def remainder(a, b):
    return a % b


def plus(a, b):
    return a + b


def strict_fault(name, work, expected):
    match Check.strictly(work):
        case Failure(error=message):
            return Check.equal(name, message, expected)
        case Success():
            return Check.failed(name, "the fault did not abort its region")


def explicit_fault_case():
    return strict_fault("strictly.explicit_fault", lambda: print(toString(perform(Check.Fault.halt("explicit test fault")))), "explicit test fault")


def quotient(a, b):
    return a / b


def arithmetic_fault_cases():
    return [
        strict_fault("strictly.overflow", lambda: print(toString(plus(9223372036854775807, 1))), "integer overflow"),
        strict_fault("strictly.division", lambda: print(toString(quotient(3.0, 0.0))), "division by zero"),
        strict_fault("strictly.remainder", lambda: print(toString(remainder(7, 0))), "remainder by zero"),
        Check.equal("attempt.division", toString(attempt(lambda: quotient(3.0, 0.0))), "Failure({ kind: DivideByZero })"),
    ]


def helper_cases():
    return [
        explicit_fault_case(),
        Check.close("close.pair", 1.0, 1.0000001, RTOL, ATOL),
        Check.equal("outcome.detail", Check.Outcome(name="o", ok=False, detail="why").detail, "why"),
        Check.equal("attempt.remainder", toString(attempt(lambda: remainder(7, 0))), "Failure({ kind: RemainderByZero })"),
        Check.equal("attempt.overflow", toString(attempt(lambda: plus(9223372036854775807, 1))), "Failure({ kind: Overflow })"),
        Check.truth("specials.infinities", unwrap_or(listGet(Check.specials(), 0), 0.0) == Check.float_of("inf") and unwrap_or(listGet(Check.specials(), 1), 0.0) == Check.float_of("-inf"), "the first two specials are the infinities"),
        Check.truth("specials.nan", Check.near(unwrap_or(listGet(Check.specials(), 2), 0.0), Check.float_of("nan"), 0.0, 0.0), "the third special is NaN"),
        Check.close_all("close_all.lists", [1.0, 2.0, 3.0], [1.0, 2.0, 3.0000001], RTOL, ATOL),
        Check.truth("close_all.length", not Check.close_all("x", [1.0], [1.0, 2.0], RTOL, ATOL).ok, "lengths differ"),
        Check.equal("close_all.detail", Check.close_all("x", [1.0, 5.0], [1.0, 2.0], RTOL, ATOL).detail, "index 1: got 5.0, want 2.0"),
        Check.ints_equal("ints_equal", [1, 2, 3], [1, 2, 3]),
        Check.equal("ints_equal.detail", Check.ints_equal("x", [1, 2, 4], [1, 2, 3]).detail, "index 2: got [1, 2, 4], want [1, 2, 3]"),
        Check.equal("ints_equal.length", Check.ints_equal("x", [1, 2], [1, 2, 3]).detail, "length 2, want 3: got [1, 2]"),
        Check.equal("ints_text.empty", Check.ints_text([]), "[]"),
        Check.equal("float_of.number", Check.float_of("1.5"), 1.5),
        Check.truth("float_of.unparseable_is_nan", Check.float_of("x") != Check.float_of("x"), "unparseable text decodes to NaN"),
        Check.equal("summary", Check.summary([Check.passed("a"), Check.failed("b", "c")]), "1 passed, 1 failed"),
    ]


def stopped_suite_case():
    """Work that overflows stops and reports why, instead of the fault escaping
    the harness: a `run_or_print` probe prints its result or its labelled stop,
    and a whole suite reports the same way. The golden's first rows are these."""
    Check.run_or_print(lambda: print(f"probe {plus(2, 3)}"), "probe")
    Check.run_or_print(lambda: print(f"probe {plus(9223372036854775807, 1)}"), "probe")
    return Check.run(lambda: [Check.equal("stopped.overflow", plus(9223372036854775807, 1), 0)])


def main():
    """Runs every case and prints the report a golden pins: `report` lists each
    outcome and the totals, under `run_or_print` so a fault stops the suite
    with its reason, exactly as `Check.run` does in stopped_suite_case."""
    stopped_suite_case()
    return Check.run_or_print(lambda: Check.report(listConcat(listConcat(oracle_cases(), helper_cases()), arithmetic_fault_cases())), "suite")
