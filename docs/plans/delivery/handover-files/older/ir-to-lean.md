# Handover: get the IR to Lean scores off zero

Branch `feat/overwatch-and-proof-kernel`, my last commit eecfd96e. Both IR scores are still at zero counted features and functions. I never ran a measurement.

## Pushed
- `<`, `<=`, `>`, `>=`, `==`, `!=` on `int` and `==`, `!=`, `&&`, `||`, `!` on `bool`, on variables, native and wasm32 (`EmittedOperators.lean`, `EmittedOperatorsWasm.lean`). `signatures.txt` has two signatures for all ten binary bool and int operators in both files. `!` (`opposite_every`) showed none in my count.
- 36 bool theorems with a constant (`EmittedFlagConstants.lean`, `EmittedFlagConstantsWasm.lean`, program `safety/flag_constants.osp`, gates `flag-constants-ir-lean` and `flag-constants-wasm-ir-lean`). Both gates pass in Osprey's kernel, each refuses 9 broken copies, and the tool's break of each of the 36 functions turns a theorem false. NOT SIGNED when I stopped. `trueOr`, `falseAnd`, `notTrue`, `notFalse` are flagged `restates` in both files, so a signature on them needs `| adds: ...`.
- Score tool: a function that holds one constant is refused as `constant`; every constant form is needed on wasm32 too; bool needs true and false on each side. Tests in `tests/cases/features.rs`.
- Score tool: `breaks.rs` asks git only about theorems of the function it holds up. The features tests went from over 6 minutes to 28 s.
- C rule theorems (`EmittedProcessRules`, `EmittedProcessStatus`, `EmittedHostRules`, `EmittedFfiRules`) say what each rule is for, for every input. Shared lemmas are in `LlvmSubset/Words.lean`, which `LlvmSubset` does not import, because a change to the library voids the operator signatures.

## Not checked
- After the `breaks.rs` change I ran the 7 features tests, clippy, the contract tests and `proof-guard.sh`, not the score tool's other 68 tests.
- The tool's own breaks of the process, host and FFI gates never finished. The gates' own broken copies are all refused.
- No CI run.

## In the patch: `ir-to-lean-compare-code.patch` (applies on eecfd96e)
- `compare_code.lean` generates the Rust that writes an integer literal and an integer compare instruction. `gen_comparison` and `Expr::Integer` use it. `Int64` is new in the tree generator and in `TreeAgree.lean`.
- It builds, clippy is clean on both crates, and the generated Rust agrees with Lean on 180 sampled answers.
- The IR was the same as before in 98 of 100 compiled outputs. The other 2 are `failscompilation/ml_field_declared_twice.ospml`, native and wasm32. The old compiler emitted IR for it. I did not look into why, and the old binary was also older than the last merge.
- No proof is written. Missing: `CompareCodeProofs.lean`, manifest, gate, make target, CI, the `[INT-COMPARE-CODE]` spec, codegen tests.
- The Judge thread will NOT sign the theorem as I designed it: handwritten Rust still hands the literal over, so it could treat one constant differently. Its condition: the whole lowering of "compare with a literal", from the AST node to the emitted lines, is generated from Lean, so that no handwritten branch sees the constant. It also refused checking many sampled constants.

## Left
1. Two signatures on the 36 bool theorems, then measure. That is the shortest way to the first counted features. `!` also needs its variable form signed twice.
2. Int operators for every constant, on the Judge's condition above.
3. `+ - * %` and `intDiv` in every form. Not started. The "Build compiler core correct by construction" thread had unpushed changes in `arithmetic/checked.rs`, `wide.rs`, `checked_math.lean`, `list_cursor.rs` and `osprey-lean/src/llvm/emit.rs`.
4. Release C runtime with the proofs' Clang (21) on every target. NOT STARTED, nothing changed in the build files. The releases use GCC on Linux and Windows, and `release-builds.txt` has the Mac compiler as unknown. The tool needs compiler AND target to match, and the gates only prove `x86_64-pc-linux-gnu`. So Linux x64 can count once its release uses Clang 21. Mac (arm64) and Windows (x64) also need the gates run on their own IR. Speed against GCC is not measured. Files: `.github/workflows/release.yml`, `.github/actions/setup-osprey-compiler`, `scripts/make/config.mk` (`CC ?= cc`), `scripts/proof/release-ir.sh`.
