# Formal verification coverage [PROOF-COVERAGE]

⛔ **[PROVE REAL BEHAVIOUR OR GET OUT](../../../AGENTS.md#-warning-prove-real-behaviour-or-get-out-)** ⛔

**Status:** implemented in `src/toolchain/benchmarks/proof/osprey-proof-coverage` and gated in CI by the proof job (`make _test_proof_coverage`). The public entry point is `make -C src/osprey/examples/proof proof-coverage`.

> **The score counts only [code generated from a proven definition and emitted IR that a theorem is about](MathToCode.md#correct-by-construction-correct-by-construction).** A model never counts. The tool below measures the second kind and does not count generated code yet. A figure says which code it measured: it is never a claim about the whole compiler.

## Aim [PROOF-COVERAGE-AIM]

Report how much of the repository's code Osprey's proof kernel verifies, for each unit and in total, so CI can fail when the share falls. The number must never claim a proof that does not exist. When a rule is unclear, the tool counts the code as unverified.

**EMITTED IR is the main goal ([PROOF-COVERAGE-IR]).** The emitted IR is the code the compiler produces and the code the proofs are about, so its figure is the headline. Every run ends with `EMITTED IR PROVED (the main goal): X% (verified/total instructions, N functions)`. It started at 1.52%, and it never drops. The source figures (`rust`, `c`) and the overall total are reported beside it, never instead of it.

## What counts as verified [PROOF-COVERAGE-GATES]

A function counts as verified only when all of the following are true:

1. A proof gate translates the function's compiled code to Lean. A proof gate is a `scripts/proof/<gate>.sh` that `scripts/make/proof.mk` runs, so CI runs it. A gate translates code in one of two ways:
   - It takes the function from one runtime C file with `llvm-extract --func=<name>`.
   - It selects the function by an `ir_lean` prefix from an Osprey program's `--llvm --memory=<backend>` output.
2. A `theorem` in one of the Lean modules that the gate checks (`prove_module`) names the function in the form `ir_lean` uses: `«symbol»`, or `«base(types)»` when that signature is unique in the module. A theorem may also reach the name through declarations it uses, followed transitively. A doc comment or an unused `def` does not count.
3. For C, the definition is in the file the gate compiled, or in a header that file includes, directly or through other headers. A function with the same name in another file stays unverified.

The tool reads all of this from the gate scripts and the Lean modules, so the measure follows what CI proves and has no second list that could drift. A gate script whose shape the reader does not understand is an error, not a skipped gate. Examples are two compiled runtime files with `--func`, a program gate without prefixes, or a gate without `prove_module`.

Functions that a gate translates but no theorem names are not counted.

Some theorems are concrete-input facts rather than general statements. "Verified" here means only that a kernel-checked theorem names this function's compiled code. It does not say how much of what the function does the theorem covers.

## Units and measure [PROOF-COVERAGE-UNITS]

The measure is code lines in function bodies, from the signature to the closing brace. Blank lines and comment-only lines are not counted. For IR, the measure is instructions, without labels or comments.

| Unit | Command | Functions |
| --- | --- | --- |
| Rust crate | `proof-coverage rust <crate-dir>` | Every function, impl method and provided trait method reachable through the crate's module tree from `src/lib.rs`, `src/main.rs`, `src/bin/*.rs`, `src/bin/*/main.rs` and `build.rs`. `#[path]` is followed. Test code (`#[test]`, `cfg(test)`, `cfg(all(test, ..))`) and files that no `mod` reaches are not counted. Each file is counted once. |
| C library | `proof-coverage c <dir>` | Every function defined in the directory's `.c`, `.h`, `.m` and `.metal` files, platform `#ifdef` branches included. Each multi-line `#define` with a braced body counts as `#define NAME`. Files whose name contains `test` are not counted. |
| IR module | `proof-coverage ir <rows.txt> --program <file.osp> --memory <backend>` | Every function `ir_lean --coverage` reports for the module ([PROOF-COVERAGE-IR]). |
| Repository | `proof-coverage repo --osprey <bin> --ir-lean <ir_lean> --mlir-bin <dir> --out <dir>` | One report for each workspace member (`cargo metadata`), one for `src/toolchain/compiler/runtime`, and one for each `(program, backend)` pair a gate proves. Earlier `*.json` reports in `<dir>` are replaced. |

## Emitted IR [PROOF-COVERAGE-IR]

Emitted IR has its own figure, separate from the source figures. It is the code the compiler actually produces and the code the proofs are about.

The IR-to-Lean package (`src/osprey/examples/proof/ir_lean`) measures it itself. `ir_lean <module.mlir> <Namespace> <prefix...> --coverage` reads the same MLIR as the proof gates and prints one `IR-LEAN-COVERAGE` row per defined function, tab-separated, with these fields:

1. `IR-LEAN-COVERAGE`
2. The function's instruction count. MLIR operations are counted; `llvm.mlir.*` constant and address materialisations are not.
3. `1` if this translation covers the function, `0` if not. A function is not covered when no prefix selects it or when the translation refused it.
4. The function's symbol.
5. The function's signature name, when it has one.

`repo` runs each gate program through `osprey --llvm`, `mlir-translate --import-llvm`, `mlir-opt --mlir-print-op-generic` and `ir_lean --coverage`, with the prefixes of every gate over that program and backend. A function counts as verified when `ir_lean` translated it and a theorem of a gate over that program and backend names it. The Rust tool does no IR parsing of its own.

Each command prints a JSON report: `unit`, `kind`, `total_lines`, `verified_lines`, `basis_points` (hundredths of a percent, rounded down), and every function with `name`, `file`, `lines` and `proofs`, the gates that verify it.

## Totals and the floor [PROOF-COVERAGE-SUM]

`proof-coverage-sum [--min PERCENT | --ratchet THRESHOLDS.json | --projects THRESHOLDS.json] [--json] <report.json|dir>...` adds up the reports. It gives a subtotal for each kind (`TOTAL Rust source`, `TOTAL C source`, `TOTAL EMITTED IR`) as well as the overall total. It recomputes every total from the reports' functions, so an edited total cannot raise the result. It refuses to count a unit twice. It prints one row per unit, the worst first, then a `TOTAL` row of verified and total lines.

- `--min` accepts 0 to 100 with at most two decimals.
- Below `--min`, the command prints `proof coverage (all) X% is below the floor of Y%` and exits 1.
- Bad input exits 2.

## The ratchet [PROOF-COVERAGE-RATCHET]

Formal verification coverage only goes up from PR to PR.

### Figures per project [COVERAGE-PER-PROJECT]

The repository's single thresholds file, `coverage-thresholds.json` in the root, holds one node per project: each Rust crate, C runtime library, package, the editor extension, FerroUI, and each emitted-IR program a proof gate proves (`projects.emitted_ir`). Its shape is declared in `src/toolchain/schemas/coverage.td`; `make models` generates the Rust that reads it. Nothing is lumped at the top: every node states either
- `formal_verification`, its own figures in percent with at most two decimals:
  - `code`: the share of the project's own source a kernel-checked proof covers. A C library counts its source plus every runtime header it includes.
  - `ir`: the share of the IR the project generates that `ir_lean` proves, with `ir_proved` listing every proved symbol, sorted. This guards each proof on its own, so a lost proof fails even when the percentage holds steady.
- or `formal_verification_exempt`: why heavy verification does not pay off (I/O, protocol or driver glue, generated bindings). An emitted-IR program can never be exempt.

`make -C src/osprey/examples/proof proof-coverage-record` writes the measured figures into the nodes (`proof-coverage-sum --projects`, then `scripts/proof/record-proof-floors.py`); no figure is typed by hand.

### The checks

- **The proof job** runs `proof-coverage-sum --ratchet coverage-thresholds.json`. From 30% up it holds each figure to exactly its value; below 30% it prints the figure as a note and never fails, until the figure reaches 30%.
  - Below the floor fails: `proof coverage (projects.<kind>.<name>.formal_verification.<figure>) X% is below the floor of Y%`. The PR must prove more code; it must not lower the floor.
  - Above the floor also fails: `... rose to X% above the floor of Y%`. The PR records `X`, so the gain becomes the new floor.
  - A figure for a kind of unit nothing measured is an error, not a pass. An emitted-IR program at 30% or more with no node fails until it is recorded.
  - A proved symbol missing from the run fails: `EMITTED IR PROOF LOST: <program> :: <symbol>`. A proved symbol missing from `ir_proved` also fails until the PR adds it.
- **The analysis job** runs `scripts/ci/verify-threshold-ratchet.mjs`. Against `main` it fails a lowered test threshold, a lowered figure that was 30% or more, any `ir_proved` symbol removed, and a project that trades its figures for an exemption.

## Accuracy: the measure agrees with the proof runs [PROOF-COVERAGE-CROSSCHECK]

The proof job measures coverage only after every proof gate has run. `proof-coverage repo` then checks the measure against those runs and fails on any disagreement. There is no flag to turn the check off. The check reads each gate's own translated Lean module, `<out>/emitted/<Namespace>.lean`:
- `` /-- `@symbol` -/ `` marks each function the run translated.
- `def «name» : Nat := index` gives each function's names.

For every gate, the functions the reports count as proved by it must equal exactly the functions its run translated and its theorems name. Each of these fails:
- **Overcount:** a function counted as proved that the run did not translate.
- **Undercount:** a function the run proved that the measure did not count.
- **Empty run:** a gate whose run proved nothing.
- **Missing output:** a gate whose run output is missing (`run the proof gates first`).

`proof-coverage crosscheck <report-dir>` repeats the check for saved reports.

A PR that adds code without proofs lowers the share, so it fails until it adds proofs.

## Emitters and targets [PROOF-COVERAGE-EMITTER]

**Status:** specified, not built ([the targets plan](../../plans/targets/compile-targets-and-code-generation.md#target-model-and-emitters-target-plan)). Today there is one emitter, so [PROOF-COVERAGE-IR] and the `ir` floor are the LLVM figure.

Emitted code is what the proofs are about, so every emitter ([TARGET-EMIT](../compiler/Targets.md#emitter-contract-target-emit)) has its own figure and its own floor. The calculation and the threshold are part of the target tooling, not a script beside it.

- **The table drives it.** `proof-coverage repo` takes the emitters from the target table ([TARGET-MODEL-TABLE](../compiler/Targets.md#target-description-target-model)) and measures each gate program once per emitter. No emitter is named in the tool or the Makefile. An external or user soft-coded emitter ([SOFT-IR-COMPILER](../compiler/SoftCodedIR.md#53-mode-1--compiler-level-soft-coded-target-specification-soft-ir-compiler)) is measured by the exact same tool using its `TargetSemantics<T>` lifter `lift_T` and `EmissionCertificate` receipts ([TARGET-EXTERNAL-PROOF](../compiler/Targets.md#targets-outside-this-repository-target-external), [SOFT-IR-CERT](../compiler/SoftCodedIR.md#75-the-emissioncertificate-schema-soft-ir-cert)).
- **One total lifter per emitter.** Each verified emitter has one total translator/lifter `lift_T` to Lean/kernel AST ([SOFT-IR-SEMANTICS-PKG](../compiler/SoftCodedIR.md#71-decentralized-semantic-contract-per-target-soft-ir-semantics-pkg)). It is the authority on the size of each function and on what it lifted, and it prints the row of [PROOF-COVERAGE-IR] with one more field: the emitter. The LLVM route is today's, through MLIR; the WebAssembly route reads the `.wasm` bytes the direct emitter wrote; MLIR/GPU, C, JS, Python and user soft-coded targets supply their own `lift_T`.
- **`[PROOF-COVERAGE-EMITTER-COMPLETE]` Nothing emitted is left out.** Every unit in the emitter's map ([TARGET-EMIT-MAP](../compiler/Targets.md#emitter-contract-target-emit)) must appear in the lifter's rows and in a strict `EmissionCertificate`'s `unitReceipts` ([SOFT-IR-CERT-COMPLETE](../compiler/SoftCodedIR.md#75-the-emissioncertificate-schema-soft-ir-cert)). A unit the lifter did not report is an error, so the denominator is all the code that was emitted.
- **A proof counts for one emitter.** A theorem or `UnitReceipt` verifies the target output it is about. A proof about a function's LLVM IR does not verify that function's WebAssembly or GPU shader.
- **Verified hooks count; `--unsafe` Tier V4 hooks never count.** A safe-mode lowering hook ([SOFT-IR-HOOK](../compiler/SoftCodedIR.md#55-mode-2--scoped-lowering-hooks-with-full-semantic-context-soft-ir-hook)) that passes the Mandatory Output Verification Gate (Tier V1, V2, or V3) and holds a kernel-checked `UnitReceipt` counts as **verified** in `EMITTED IR PROVED`. Coverage is never measured with `--unsafe` or `--allow-unverified-target`: any Tier V4 unverified raw hook or unverified target unit is unconditionally counted as `0%` verified ([TARGET-HOOK-RECORD](../compiler/Targets.md#output-hooks-target-hook), [SOFT-IR-GATE-MANDATORY](../compiler/SoftCodedIR.md#74-mandatory-gate-policy-soft-ir-gate-mandatory)).
- **`[PROOF-COVERAGE-EMITTER-FLOOR]` One floor per emitter.** The floor file names one scope per shipped emitter (`ir` for LLVM, `wasm` for the direct emitter, and one scope for each further shipped soft-coded target). `proof-coverage-sum` prints a `TOTAL EMITTED <emitter>` row for each, and the ratchet holds each scope to its floor. An emitter in the table with no scope in the floor file is an error, as a scope that nothing measured already is.
- **`[PROOF-COVERAGE-EMITTER-ENTRY]` A new emitter does not lower the bar.** It lands with a floor equal to its measured figure, and that figure is at least the lowest floor of the emitters that already exist.
- **Not decided: a floor for a project's own programs,** set in its target profile. It needs proof gates a project can declare, which do not exist yet.


