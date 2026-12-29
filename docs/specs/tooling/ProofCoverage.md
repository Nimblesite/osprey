🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨

# Formal verification coverage [PROOF-COVERAGE]

**Status:** implemented in `src/toolchain/benchmarks/proof/osprey-proof-coverage` and gated in CI by the proof job (`make _test_proof_coverage`).

## The one command [PROOF-COVERAGE-TABLE]

```bash
bash scripts/proof/score-run.sh
```

It measures everything from zero and prints one table: the commit, then every score. `--table` prints the table of the last run again, however it ended.

- **It needs** LLVM 21 with its MLIR tools, the Lean of `src/toolchain/benchmarks/proof/tools/lean-toolchain`, Rust, a C compiler, the headers of OpenSSL and SQLite, and the whole git history. It stops at the start and lists everything that is missing. On Ubuntu, `scripts/ci/install-tools.sh compiler proof lean` installs all but Rust.
- **Several machines can share one run ([PROOF-COVERAGE-PARTS])**, as the jobs of one CI run do. `--part` checks and breaks a share of the proofs and packs what it signed, and `--join` measures from the packs. It refuses a pack of another run, a file that changed after it was signed, and a run with a part missing.
- **`NOT MEASURED` ([PROOF-COVERAGE-MEASURED])** stands in place of a score when a step that it rests on didn't run, failed or was cut short, with the step and the reason. `0.00%` means that it was measured and nothing counts. The run exits 1 unless every score is measured.
- **Under each score** stand the theorems that don't count and the functions that aren't proven, by reason, and at the end every rejected signature by name.
- **[Constructed and proven](ProofGuard.md#constructed-and-proven-proof-guard-constructed)** are two scores.

## Aim [PROOF-COVERAGE-AIM]

Say how much of Osprey is formally verified, and never claim a proof that does not exist. When a rule is unclear, the tool counts the code as unverified.

## The two scores [PROOF-COVERAGE-SCORES]

| Score | Proven part | Total |
| --- | --- | --- |
| **Compiler score** | Lines of the compiler's own code that are generated from a proven definition or proven themselves. | Every code line in every function of every Rust crate in the workspace, without tests. |
| **Emitted IR score** | Runtime functions and language features whose emitted IR is proven for every input. | Every function of the C runtime on every platform, plus every [language feature](#language-features-proof-coverage-features). |

- **They are never added or averaged.** There is no figure over both, and a published figure names its score.
- **What is not proven stays in the total.** New code and new features lower a score until they are proven.
- **Two agents have signed what counts.** A theorem without [two good signatures](ProofGuard.md#two-signatures-proof-guard-signed) raises nothing.
- **Only the tool's answer counts.** Nobody types in what a proof is. A theorem counts only when [the proof guard](ProofGuard.md#what-a-proof-is-really-about-proof-guard-kind) wrote, in the proof's own run, that it is about that function. A missing answer stops the measure.
- **Each item of the emitted IR score weighs the same**, so one long function is not worth more than a feature every program uses.

These raise neither score. Each is printed as a count of its own:

- **Example programs.** A proof about the IR of one program proves that program ([PROOF-COVERAGE-IR](#example-programs-proof-coverage-ir)).
- **Proofs for picked inputs.** A theorem that runs a runtime function on inputs somebody chose proves those runs.
- **Osprey packages.** Lines generated from proven Lean ship in a package, not in the compiler.
- **Explanatory proofs, models and tests** are not counted anywhere.

A run ends like this:

```text
COMPILER SCORE: X% (proven/total lines of the compiler's own code)
EMITTED IR SCORE: X% (proven/total runtime functions and language features, for every input)
In neither score:
  example programs: N functions proven in N programs
  runtime functions proven only for inputs somebody picked: N
  Osprey package lines generated from proven Lean: N
```

### Every input [PROOF-COVERAGE-ANY-INPUT]

The tool accepts one shape of theorem and refuses every other, so a doubt never counts:

```lean
theorem tryAdd_every {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    observeResult EmittedSafetyMod.«tryAdd(i64,i64)» a b = if IsInt (a + b) then … else …
```

- Every argument is a variable of its own. No argument is a chosen value, and no variable stands twice.
- An integer argument ranges over `Int`, a flag over `Bool`. A pointer, a float or an unknown type is not covered yet.
- Nothing is assumed about them, except that a 64-bit argument is a 64-bit number (`IsInt`).
- The answer is one value, without "or", and is not a failed run.

The tool goes by the names `run`, `observe` and `observeResult`. That these start the function from an empty memory and add no assumption is for a reviewer to check.

A function without parameters has one input, so a theorem about that one run covers it.

### Language features [PROOF-COVERAGE-FEATURES]

The list of features comes from the compiler's own definitions, so nobody keeps it by hand and a new feature counts as unproven from its first day:

- every expression, statement, pattern and `select` operation in `src/toolchain/schemas/ast.td`, without the ones that emit no code (imports, namespaces, types, signatures)
- each operator once for each type it takes, such as `+ int` and `+ string`
- every built-in function

[`scripts/proof/ir-features.txt`](../../../scripts/proof/ir-features.txt) ties a feature to a function whose emitted IR is that feature and nothing else. A line fails the build when it names no feature, no gate, or a function that no theorem proves for every input, or one whose source uses any other operator or function, or more than one. That the function shows the feature and nothing else is for a reviewer to judge.

## What counts as verified [PROOF-COVERAGE-GATES]

A proof is about a function only when all of the following are true:

1. A proof gate translates the function's compiled code to Lean. A proof gate is a `scripts/proof/<gate>.sh` that `scripts/make/proof.mk` runs, so CI runs it. A gate translates code in one of two ways:
   - It takes the function from one runtime C file with `llvm-extract --func=<name>`.
   - It selects the function by an `ir_lean` prefix from an Osprey program's `--llvm --memory=<backend>` output.
2. A `theorem` in one of the Lean modules that the gate checks (`prove_module`) names the function in the form `ir_lean` uses: `«symbol»`, or `«base(types)»` when that signature is unique in the module. A theorem may also reach the name through declarations it uses, followed transitively. A doc comment or an unused `def` does not count.
3. For C, the definition is in the file the gate compiled, or in a header that file includes, directly or through other headers. A function with the same name in another file stays unverified.

The tool reads the functions from its own table, `scripts/proof/compiled-proofs.txt`, and compiles and translates them itself. The gate scripts of Osprey programs read their functions from the same table.

Functions that a gate translates but no theorem names are not counted.

### Broken code [PROOF-COVERAGE-BROKEN]

The score takes a function only when every break of it makes a signed statement about it false. Each run makes these breaks itself, for a generated definition and for compiled code:

- another answer everywhere;
- another answer for a single input: 5, 1, and 23456, an ordinary number that nobody picks;
- for compiled code, each write to memory left out;
- **a useless function ([PROOF-COVERAGE-USELESS]):** always `0`, `2147483647`, true, false, empty or none, or something that it was given, handed back. For a number with a fault flag, also `0` and one and the same flag wherever the right number is not `0`. A function that answers nothing does nothing;
- **a deaf function:** one of its numbers or flags is always the same, whatever the caller gives;
- **several useless functions at once ([PROOF-COVERAGE-TOGETHER]):** every one that can be, in the same way, or each in the way that lets nothing happen or everything pass. `leave (enter n) = n` is false when one of the two hands its argument back, and true when both do.

A theorem that accepts one of the last three kinds [counts for nothing](ProofGuard.md#useless-code-proof-guard-vacuous), whatever else notices it.

That is enough for the counts of example programs and picked inputs. The emitted IR score also wants [every input](#every-input-proof-coverage-any-input).

## Units and measure [PROOF-COVERAGE-UNITS]

The measure is code lines in function bodies, from the signature to the closing brace. Blank lines and comment-only lines are not counted. For IR, the measure is instructions, without labels or comments.

| Unit | Command | Functions |
| --- | --- | --- |
| Rust crate | `proof-coverage rust <crate-dir>` | Every function, impl method and provided trait method reachable through the crate's module tree from `src/lib.rs`, `src/main.rs`, `src/bin/*.rs`, `src/bin/*/main.rs` and `build.rs`. `#[path]` is followed. Test code (`#[test]`, `cfg(test)`, `cfg(all(test, ..))`) and files that no `mod` reaches are not counted. Each file is counted once. |
| C library | `proof-coverage c <dir>` | Every function defined in the directory's `.c`, `.h`, `.m` and `.metal` files, platform `#ifdef` branches included. Each multi-line `#define` with a braced body counts as `#define NAME`. Files whose name contains `test` are not counted. |
| IR module | `proof-coverage ir <rows.txt> --program <file.osp> --memory <backend>` | Every function `ir_lean --coverage` reports for the module ([PROOF-COVERAGE-IR]). |
| Repository | `proof-coverage repo --osprey <bin> --ir-lean <ir_lean> --mlir-bin <dir> --out <dir>` | One report for each workspace member (`cargo metadata`), one for `src/toolchain/compiler/runtime`, one for each Osprey package, one for the language features, and one for each `(program, backend)` pair a gate proves. Earlier `*.json` reports in `<dir>` are replaced. |

## Example programs [PROOF-COVERAGE-IR]

Most proofs of emitted IR are about one program that shows a rule of the compiler. They prove that program's IR and no other, so they are counted apart and raise neither score.

The IR-to-Lean package (`src/osprey/examples/proof/ir_lean`) measures it itself. `ir_lean <module.mlir> <Namespace> <prefix...> --coverage` reads the same MLIR as the proof gates and prints one `IR-LEAN-COVERAGE` row per defined function, tab-separated, with these fields:

1. `IR-LEAN-COVERAGE`
2. The function's instruction count. MLIR operations are counted; `llvm.mlir.*` constant and address materialisations are not.
3. `1` if this translation covers the function, `0` if not. A function is not covered when no prefix selects it or when the translation refused it.
4. The function's symbol.
5. The function's signature name, when it has one.

`repo` runs each gate program through `osprey --llvm`, `mlir-translate --import-llvm`, `mlir-opt --mlir-print-op-generic` and `ir_lean --coverage`, with the prefixes of every gate over that program and backend. A function counts as verified when `ir_lean` translated it and a theorem of a gate over that program and backend names it. The Rust tool does no IR parsing of its own.

Each command prints a JSON report: `unit`, `kind`, `total_lines`, `verified_lines`, `basis_points` (hundredths of a percent, rounded down), and every function with `name`, `file`, `lines` and `proofs`, the gates that verify it. A runtime function that a gate proves only for picked inputs lists that gate under `picked` instead.

## The report [PROOF-COVERAGE-SUM]

`proof-coverage-sum [--ratchet THRESHOLDS.json | --projects THRESHOLDS.json] [--json] <report.json|dir>...` prints one row per unit, the worst first, then [the two scores](#the-two-scores-proof-coverage-scores). It works every figure out again from the reports' functions, so an edited total cannot raise the result. It refuses to count a unit twice. There is no total over everything and no floor for one. Bad input exits 2.

## The ratchet [PROOF-COVERAGE-RATCHET]

Formal verification coverage only goes up from PR to PR.

### Figures per project [COVERAGE-PER-PROJECT]

The repository's single thresholds file, `coverage-thresholds.json` in the root, holds one node per project: each Rust crate, C runtime library, package, the editor extension, FerroUI, and each emitted-IR program a proof gate proves (`projects.emitted_ir`). Its shape is declared in `src/toolchain/schemas/coverage.td`; `make models` generates the Rust that reads it. `projects.scores` holds the two scores, `compiler` and `emitted_ir`, each in a node of its own. Every other node says which code it measured and is no score. It states either
- `formal_verification`, its own figures in percent with at most two decimals:
  - `code`: the proven share of the project's own code. A C library counts its source plus every runtime header it includes, and only what is proven for every input.
  - `ir`: the share of the IR the project generates that `ir_lean` proves, with `ir_proved` listing every proved symbol, sorted. This guards each proof on its own, so a lost proof fails even when the percentage holds steady.
- or `formal_verification_exempt`: why heavy verification does not pay off (I/O, protocol or driver glue, generated bindings). An emitted-IR program can never be exempt.

`make -C src/osprey/examples/proof proof-coverage-record` writes the measured figures into the nodes (`proof-coverage-sum --projects`, then `scripts/proof/record-proof-floors.py`); no figure is typed by hand.

### Main's old record of the example programs [PROOF-COVERAGE-UNSIGNED-RECORD]

Before signatures existed, `main` recorded a percentage and 153 functions for 11 example programs. `unsigned_example_proofs` in `coverage-thresholds.json` keeps that record unchanged, for explanatory value only. Nobody signed the proofs behind it.
- It counts in no score, stands outside `projects`, and is not measured again. Never present it as a score. What the tool measures for the same programs stands under `projects.example_programs`, where only what two agents signed counts.
- Three of its functions, the list helpers of `bounded_intervals`, no longer exist.
- `scripts/ci/verify-threshold-ratchet.mjs` fails on any change to it. It can't tell whether the old results still hold; each program's own gate checks that.

### The checks

- **The proof job** runs `proof-coverage-sum --ratchet coverage-thresholds.json`. It holds both scores to exactly their value from the first hundredth, with every proven function and feature by name. From 30% up it holds each project's figure to exactly its value; below 30% it prints the figure as a note and never fails, until the figure reaches 30%.
  - Below the floor fails: `proof coverage (projects.<kind>.<name>.formal_verification.<figure>) X% is below the floor of Y%`. The PR must prove more code; it must not lower the floor.
  - Above the floor also fails: `... rose to X% above the floor of Y%`. The PR records `X`, so the gain becomes the new floor.
  - A figure for a kind of unit nothing measured is an error, not a pass. An emitted-IR program at 30% or more with no node fails until it is recorded.
  - A proved symbol missing from the run fails: `EMITTED IR PROOF LOST: <program> :: <symbol>`. A proved symbol missing from `ir_proved` also fails until the PR adds it.
- **The analysis job** runs `scripts/ci/verify-threshold-ratchet.mjs`. Against `main` it fails a lowered test threshold, a lowered score, a lowered figure once it has reached 30, any `ir_proved` symbol removed, and a project that trades its figures for an exemption.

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

**Status:** specified, not built ([the targets plan](../../plans/targets/compile-targets-and-code-generation.md#target-model-and-emitters-target-plan)). Today there is one emitter, so the emitted IR score is the LLVM figure.

Every emitter ([TARGET-EMIT](../compiler/Targets.md#emitter-contract-target-emit)) has its own emitted IR score and its own floor. The calculation and the threshold are part of the target tooling, not a script beside it.

- **The table drives it.** `proof-coverage repo` takes the emitters from the target table ([TARGET-MODEL-TABLE](../compiler/Targets.md#target-description-target-model)) and measures each gate program once per emitter. No emitter is named in the tool or the Makefile. An external or user soft-coded emitter ([SOFT-IR-COMPILER](../compiler/SoftCodedIR.md#53-mode-1--compiler-level-soft-coded-target-specification-soft-ir-compiler)) is measured by the exact same tool using its `TargetSemantics<T>` lifter `lift_T` and `EmissionCertificate` receipts ([TARGET-EXTERNAL-PROOF](../compiler/Targets.md#targets-outside-this-repository-target-external), [SOFT-IR-CERT](../compiler/SoftCodedIR.md#75-the-emissioncertificate-schema-soft-ir-cert)).
- **One total lifter per emitter.** Each verified emitter has one total translator/lifter `lift_T` to Lean/kernel AST ([SOFT-IR-SEMANTICS-PKG](../compiler/SoftCodedIR.md#71-decentralized-semantic-contract-per-target-soft-ir-semantics-pkg)). It is the authority on the size of each function and on what it lifted, and it prints the row of [PROOF-COVERAGE-IR] with one more field: the emitter. The LLVM route is today's, through MLIR; the WebAssembly route reads the `.wasm` bytes the direct emitter wrote; MLIR/GPU, C, JS, Python and user soft-coded targets supply their own `lift_T`.
- **`[PROOF-COVERAGE-EMITTER-COMPLETE]` Nothing emitted is left out.** Every unit in the emitter's map ([TARGET-EMIT-MAP](../compiler/Targets.md#emitter-contract-target-emit)) must appear in the lifter's rows and in a strict `EmissionCertificate`'s `unitReceipts` ([SOFT-IR-CERT-COMPLETE](../compiler/SoftCodedIR.md#75-the-emissioncertificate-schema-soft-ir-cert)). A unit the lifter did not report is an error, so the denominator is all the code that was emitted.
- **A proof counts for one emitter.** A theorem or `UnitReceipt` verifies the target output it is about. A proof about a function's LLVM IR does not verify that function's WebAssembly or GPU shader.
- **Verified hooks count; `--unsafe` Tier V4 hooks never count.** A safe-mode lowering hook ([SOFT-IR-HOOK](../compiler/SoftCodedIR.md#55-mode-2--scoped-lowering-hooks-with-full-semantic-context-soft-ir-hook)) that passes the Mandatory Output Verification Gate (Tier V1, V2, or V3) and holds a kernel-checked `UnitReceipt` counts as **verified** in the emitted IR score. Coverage is never measured with `--unsafe` or `--allow-unverified-target`: any Tier V4 unverified raw hook or unverified target unit is unconditionally counted as `0%` verified ([TARGET-HOOK-RECORD](../compiler/Targets.md#output-hooks-target-hook), [SOFT-IR-GATE-MANDATORY](../compiler/SoftCodedIR.md#74-mandatory-gate-policy-soft-ir-gate-mandatory)).
- **`[PROOF-COVERAGE-EMITTER-FLOOR]` One floor per emitter.** The floor file names one scope per shipped emitter (`ir` for LLVM, `wasm` for the direct emitter, and one scope for each further shipped soft-coded target). `proof-coverage-sum` prints an emitted IR score for each, and the ratchet holds each scope to its floor. An emitter in the table with no scope in the floor file is an error, as a scope that nothing measured already is.
- **`[PROOF-COVERAGE-EMITTER-ENTRY]` A new emitter does not lower the bar.** It lands with a floor equal to its measured figure, and that figure is at least the lowest floor of the emitters that already exist.
- **Not decided: a floor for a project's own programs,** set in its target profile. It needs proof gates a project can declare, which do not exist yet.


