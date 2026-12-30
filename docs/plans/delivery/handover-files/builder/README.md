# Builder handover (branch feat/overwatch-and-proof-kernel, tip 4657dd44)

## 1. Benchmark slowdown: arithmetic-slowdown.patch, NOT pushed
Applies cleanly to 4657dd44. `+ - *` call LLVM's checked instruction directly, and `remSigned` tests `a = min and b = -1`.
- Passed: clippy; osprey-lean, osprey-codegen and osprey-math tests; llvm-agrees-with-lean; the instruction gate against the recorded ratios, untouched; bounded-intervals-ir-lean.sh.
- coprime measured 1.624 against a recorded 1.746. It was 1.274 just before this change, so it got slower inside the limit.
- BLOCKER: safety-ir-lean.sh stops at the broken copy `swapped-division`. Lean needs over 11 GB to refuse it (killed once, for lack of memory). The theorem that blows up is `divSigned_every` or `remSigned_every` in EmittedArithmeticExact.lean: a wrong instruction should fail fast, so find the tactic that unfolds `srem`/`sdiv` there. Breaks 1 to 10 are refused; 11, 12 and 13 have not finished. The replays on gc, arc and wasm passed.
- Not run: osprey-cli wasm_direct and GPU IR tests.
- Voids signatures on `remSigned_exact` and `remSigned_right_iff`. Eleven signed breaks no longer apply (their context lines hold the old remSigned): docs-claims-rem-divides-unsigned, docs-claims-udiv-rounds-up, fable2-exact-divUnsigned, fable2-exact-remSigned, haiku-exact_X8, haiku-exact_X9, lead-checked_math-divUnsigned_right_iff, lead-checked_math-remSigned_exact, lead-checked_math-remSigned_right_iff, sonnet-checked_math-divUnsigned_right_iff, sonnet-checked_math-remSigned_right_iff. The signers remake them.
- The CI thread wanted the commit, to rerun the instruction-count gate. The IR to Lean thread was asked to wait for it before editing arithmetic/checked.rs.

## 2. Seven theorems: pushed in 0d7fd9e7, waiting for two signatures each
- `own_variables_change_nothing`, `replacements_compose`: unchanged; the break tool can show a Map now (`Repr` in sorted_map.lean).
- `no_such_variable_iff_unchanged`: speaks of every replacement, with no condition on it. The tool could not sample the condition before. It is false on real breaks now.
- `no_handed_place_is_missing`, `no_place_is_found_in_vain`: replaced by `places_are_the_handed_ones`, an iff.
- `reach_goes_all_the_way`, `reach_goes_no_further`: removed. `reach_is_what_names_lead_to`, an iff, already implies both.
- source-proof-check.sh tried every break: each theorem named here is false on several.

## 3. Claims from the six deleted waiting files: not started
Old text: `git show e8517f96:src/toolchain/benchmarks/proof/waiting/<name>.lean`. State them over generated code, don't restore the models.
- Positivity: `checker_bounds_total_calls`, `checker_establishes_rank`. An approved program can't call itself for ever.
- BoundedIntervals: `length_sound`, `min_unknown_sound`, `max_unknown_sound`, `clamp_unknown_sound`. `lengthBound` in builtins.ospml is handwritten.
- ServerDeadline, FiberDeadlineService: an expired request answers unavailable within a bound; a finished response is never sent by a worker still running.
- GapResolutionProofs: extern effect rows, daemon token checks on spawn, GPU backend abort rules.
- GpuTryProofs: map, fold, scan and filter on a device answer what the host loop answers.

## 4. Source position function: source-position-function.patch, half done
Made on 9e001371, before later changes to tree/values.rs, use `git apply --3way`. It has not been built on the tip. given.rs is 520 lines (limit 500) and misses a `;` at line 406. Left: Lean-against-Rust check for given types, the theorem `leaves (offsetProgram p n) = (leaves p).map (move n)`, make and manifest lines, deleting the handwritten code. Bug found, not filed: positions are forgotten in sub-patterns of `Pattern::Structural` and in `TypeField.effects`.

## 5. Fixed and pushed, no issue filed
a896cd36: a record type naming one field twice was accepted, which was a memory safety bug. Now refused.

Nothing has run in CI.
