# @osprey/testing

Assertions for the Python-flavor package ports ([spec 0043](../../../../docs/specs/ecosystem/0043-PythonFlavorPorts.md)). Each check returns an `Outcome` value; `Check.report` prints one `ok`/`FAIL` line per outcome and a `N passed, M failed` total that a golden transcript pins. A suite's `main` returns `Check.run(cases)`: its status is 1 when a check failed or the suite stopped, so `osprey test` fails it.

| Function | Original | Notes |
| --- | --- | --- |
| `Check.near(got, want, rtol, atol)` | `numpy.isclose(got, want, rtol, atol, equal_nan=True)` | Equal infinities are equal, opposite infinities are not, NaN equals NaN |
| `Check.close`, `Check.close_all` | `numpy.isclose`, `numpy.allclose` | `close_all` names the first differing index |
| `Check.equal`, `Check.ints_equal`, `Check.truth` | `assert a == b` | Exact |
| `Check.run(cases)` | — | Reports `cases()` under `Check.strictly` and returns the status `main` ends with: 0 when every check held, 1 otherwise |
| `Check.strictly(work)` | — | Runs a suite under a policy that stops at the first integer overflow or zero division |
| `Check.lenient(work)` | — | A hunt driver's policy ([PORT-HUNT]): an overflow yields the wrapped value, a zero division or remainder yields zero |
| `Check.specials()` | — | `+inf`, `-inf`, NaN, `exp(700)` and the subnormal `exp(-745)`, the values a hunt mixes into its symbolic inputs |

The suite in `tests/` compares each verdict with real `numpy.isclose`; `src/osprey/packages/testing/oracle/testing.cpython` regenerates `tests/expected.py` from it.

## Origin, license and thanks

**Original project:** none; these are Osprey's own assertions. `Check.close` and `Check.close_all` follow the closeness formula of [NumPy](https://github.com/numpy/numpy)'s `isclose` (BSD-3-Clause), reimplemented for Osprey.

**License.** MIT, Copyright NIMBLESITE PTY LTD, Australia. See [NOTICE.md](NOTICE.md).

**Thanks** to the NumPy developers. Naming NumPy credits it; it does not imply that its maintainers endorse this package.

## Bug hunts

`hunt/` holds `osprey hunt` drivers ([PORT-HUNT]), each its own project: `float_of` (one symbolic line through `Check.float_of` and `Check.near`), `near` (two symbolic lines through `Check.near`) and `arith` (`Check.strictly` over `//`, `%`, `/`, `+` on two symbolic ints). `float_of` explored 13,932 paths and `near` 947, all clean. `arith` stops at an `unmodelled __osprey_coro_new` finding by design: `Check.strictly` is a `@control` region, which runs on its own thread, and symbolic execution follows one thread ([SYMEX-MOCK-UNSUPPORTED](../../../../docs/specs/tooling/SymbolicExecution.md)). The policy's four fault classes are verified natively and by the suite instead.
