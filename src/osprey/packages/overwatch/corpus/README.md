# Overwatch Ground-Truth Overfitting Corpus

Real overfitting incidents discovered in `Nimblesite/osprey` via the `anti-overfit` workflow, preserved verbatim at their vulnerable and fixed commits so Overwatch can be benchmarked, calibrated, and regression-tested against genuine production overfitting rather than toy fixtures.

## Recorded Commits

| Role | Commit | Meaning |
| --- | --- | --- |
| Vulnerable baseline | `cf6cc4c3` | Production code shaped around surrounding tests before adversarial audit |
| Adversarial red proof | `50e008be` | Failing permutations + live ARC `SIGSEGV` (`EXIT=139`) with zero production edits |
| General fix + holdouts | `109afa13` | First-principles replacements + unseen holdout tests passing on first run |

## Recorded Cases

1. **`cli_test_plan_missing_plan`** (`src/toolchain/crates/osprey-cli/src/test_plan.rs::missing_plan`)
   - *Smell:* `substring-fake-parser` — `text.contains("\n# tests=") && text.lines().any(is_plan)` mirrored the exact strings from inline unit tests below it in the same file.
   - *Fix:* Strict two-line trailing TAP epilogue parser with checked outcome sum.
2. **`dart_local_slots_kept_heuristic`** (`src/toolchain/crates/osprey-syntax/src/dart/static_cells.rs::kept_closure_writes`, `is_construction`, `local_slots.rs::lower_local_slot`, `add_slot_classes`, `mutable_store.rs::lower_mutable_class`)
   - *Smell:* `narrow-shape-assumption` — gated slot promotion on `char::is_uppercase` constructor calls (`Tap(...)`, `Field(...)`) lifted from Flutter-style tests, missed half of `DartExpr`, collected type parameters file-wide, and skipped `[FLAVOR-DART-FIELD-ROWS]` on mutable-store records.
   - *Fix:* Lexical `SlotScope`, per-declaration `type_scope`, exhaustive AST walk, and closed field rows on mutable stores.
3. **`arc_inlined_lambda_unsealed_moves`** (`src/toolchain/crates/osprey-codegen/src/expr/lambdas.rs::reduce_lambda_inner`, `hold_arguments`)
   - *Smell:* `case-whack-a-mole` — copied `hold_arguments` for fresh-temporary tests (`after(make(n), ...)`) while omitting `arc::sealed_moves`, causing use-after-free `SIGSEGV` (`EXIT=139`) when a last-use named local entered an inlined lambda.
   - *Fix:* Wrapped `reduce_lambda_inner` in `crate::arc::sealed_moves`.

## Negative Controls

- **`fs_path_algebra`** (`src/osprey/packages/fs/src/path.ospml` vs `src/osprey/packages/fs/tests/main.ospml`): general path operations whose implementation does not mirror test fixtures.

## Materialization (Zero Duplication)

No source snapshots are stored in this repository. `manifest.json` records only the commit SHAs (`cf6cc4c3`, `50e008be`, `109afa13`) and repo-relative file paths (`eval_files`). Tests and benchmark runs materialize the exact files into a temporary directory on demand via `git show <sha>:<repo_path>` and clean up afterwards.
