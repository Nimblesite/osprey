# `@osprey/prop`

Native, zero-dependency property-based testing, Hypothesis-style internal shrinking, coverage-guided semantic fuzzing, and stateful handler/fiber model checking for Osprey (`[VERIFY-FALSIFY]`).

## Modules

- `prop::Rng` — deterministic SplitMix64 PRNG using wrapping arithmetic (`wrapAdd`, `wrapMul`, `bitXor`, `shiftRightLogical`), zero panics.
- `prop::ChoiceStream` — finite byte/word choice sequences decoupling generation from shrinking.
- `prop::Shrink` — lexicographic Hypothesis-style internal reducer (block deletion, zeroing, binary-search minimization, adjacent swap) that shrinks arbitrary generated values without hand-written shrinkers.
- `prop::Gen` — composable generators with mandatory boundary-value bias (`0`, `±1`, `Int64.MIN/MAX`, `±0.0`, `NaN`, `±Inf`, empty/singleton lists, embedded-`\0` strings) and QuickChick-style precondition narrowing (`intIn`, `intRel`, `suchThat`).
- `prop::Fuzz` — AFLFast energy-scheduled corpus mutator and deterministic `*.test.osp` regression test emitter.
- `prop::Prop` — time-budgeted pre-proof falsifier (`<= 50 ms` default), vacuity detector (`[VERIFY-FALSIFY-VACUITY]`), coverage-guided fuzzer, and stateful model checker with automatic command-sequence shrinking.

## Origin and license

Original Osprey code, not a port of another project. MIT, Copyright NIMBLESITE PTY LTD, Australia; see [LICENSE](LICENSE) and [NOTICE.md](NOTICE.md).

