# Formal verification coverage [PROOF-COVERAGE]

**Status:** implemented in `src/toolchain/crates/osprey-proof-coverage` and gated in CI by the proof job (`make _test_proof_coverage`). The public entry point is `make -C src/osprey/examples/proof proof-coverage`.

## Aim [PROOF-COVERAGE-AIM]

Report how much of the repository's code Osprey's proof kernel verifies, for each unit and in total, so CI can fail when the share falls. The number must never claim a proof that does not exist. When a rule is unclear, the tool counts the code as unverified.

## What counts as verified [PROOF-COVERAGE-GATES]

A function counts as verified only when all of the following are true:

1. A proof gate translates the function's compiled code to Lean. A proof gate is a `scripts/proof/<gate>.sh` that `scripts/make/proof.mk` runs, so CI runs it. A gate translates code in one of two ways:
   - It takes the function from one runtime C file with `llvm-extract --func=<name>`.
   - It selects the function by an `ir_lean` prefix from an Osprey program's `--llvm --memory=<backend>` output.
2. A `theorem` in one of the Lean modules that the gate checks (`prove_module`) names the function in the form `ir_lean` uses: `«symbol»`, or `«base(types)»` when that signature is unique in the module. A theorem may also reach the name through declarations it uses, followed transitively. A doc comment or an unused `def` does not count.
3. For C, the definition is in the file the gate compiled, or in a header that file includes, directly or through other headers. A function with the same name in another file stays unverified.

The tool reads all of this from the gate scripts and the Lean modules, so the measure follows what CI proves and has no second list that could drift. A gate script whose shape the reader does not understand is an error, not a skipped gate. Examples are two compiled runtime files with `--func`, a program gate without prefixes, or a gate without `prove_module`.

Not counted:
- Lean models of Rust passes (`ArcAnalysis.lean`, `EffectRows.lean`). They prove the model, not the Rust code.
- The path reflections in `ownership-lowering.sh`. They follow some paths through a function, not the whole function.
- Functions a gate translates but no theorem names.

Some theorems are concrete-input facts rather than general statements. "Verified" here means only that a kernel-checked theorem is about this function's compiled code.

## Units and measure [PROOF-COVERAGE-UNITS]

The measure is code lines in function bodies, from the signature to the closing brace. Blank lines and comment-only lines are not counted. For IR, the measure is instructions, without labels or comments.

| Unit | Command | Functions |
| --- | --- | --- |
| Rust crate | `proof-coverage rust <crate-dir>` | Every function, impl method and provided trait method reachable through the crate's module tree from `src/lib.rs`, `src/main.rs`, `src/bin/*.rs`, `src/bin/*/main.rs` and `build.rs`. `#[path]` is followed. Test code (`#[test]`, `cfg(test)`, `cfg(all(test, ..))`) and files that no `mod` reaches are not counted. Each file is counted once. |
| C library | `proof-coverage c <dir>` | Every function defined in the directory's `.c`, `.h`, `.m` and `.metal` files, platform `#ifdef` branches included. Each multi-line `#define` with a braced body counts as `#define NAME`. Files whose name contains `test` are not counted. |
| IR module | `proof-coverage ir <module.ll> --program <file.osp> --memory <backend>` | Every `define` in the module. |
| Repository | `proof-coverage repo --osprey <bin> --out <dir>` | One report for each workspace member (`cargo metadata`), one for `src/toolchain/compiler/runtime`, and one for each `(program, backend)` pair a gate proves. Earlier `*.json` reports in `<dir>` are replaced. |

Each command prints a JSON report: `unit`, `kind`, `total_lines`, `verified_lines`, `basis_points` (hundredths of a percent, rounded down), and every function with `name`, `file`, `lines` and `proofs`, the gates that verify it.

## Totals and the floor [PROOF-COVERAGE-SUM]

`proof-coverage-sum [--min PERCENT] [--json] <report.json|dir>...` adds up the reports. It recomputes every total from the reports' functions, so an edited total cannot raise the result. It refuses to count a unit twice. It prints one row per unit, the worst first, then a `TOTAL` row of verified and total lines.

- `--min` accepts 0 to 100 with at most two decimals.
- Below the floor, the command prints `proof coverage X% is below the floor of Y%` and exits 1.
- Bad input exits 2.

## The ratchet [PROOF-COVERAGE-RATCHET]

Formal verification coverage only goes up from PR to PR. Two CI checks enforce this:

- **The proof job** runs `proof-coverage-sum --ratchet src/toolchain/benchmarks/proof/proof-coverage-floor.txt`, which holds the measured total to exactly the committed floor.
  - Below the floor fails: `proof coverage X% is below the floor of Y%`. The PR must prove more code; it must not lower the floor.
  - Above the floor also fails: `proof coverage rose to X%`. The PR must write `X` to the floor file, so the gain becomes the new floor.
- **The analysis job** runs `scripts/ci/verify-threshold-ratchet.mjs`, which fails any floor lower than the one on `main`.

A PR that adds code without proofs lowers the share, so it fails until it adds proofs.
