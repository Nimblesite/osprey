# Proof speed gate

Lean is the pinned development oracle and timing reference for the compatible discipline. Benchmark results measure engineering costs; they do not define a competitive product goal or establish correctness. The existing thresholds, failure conditions and CI gates below remain intact. See the [oracle contract](../../../../docs/messaging/osprey.md#proof-development-and-the-lean-oracle).

`run.sh` is the executable form of [PROOF-SPEED] ([spec 0049](../../../../docs/specs/language/0049-DependentTypesAndProofs.md)): for every case it times Osprey's kernel and Lean's on the same machine in the same run, and it is red unless Osprey's minimum wall time is below Lean's. It runs in CI as the `test-proof` job, which invokes it as `zsh src/toolchain/benchmarks/proof/run.sh`.

```sh
PATH=$HOME/.elan/bin:$PATH PROOF_RUNS=3 zsh src/toolchain/benchmarks/proof/run.sh   # all cases
PATH=$HOME/.elan/bin:$PATH zsh src/toolchain/benchmarks/proof/run.sh m0_identity   # cases whose name matches
```

Exit codes: `0` every case passed, `1` a case failed (slower than Lean, a timed run failed, or a directory is a broken case), no case ran, or a filter matched no case, `2` a prerequisite is missing (no `lean`, no `python3`, no `target/release/osprey`).

## What is measured, and what is not

Each run records both sides' minimum wall time and minimum user+system CPU time over `PROOF_RUNS` runs (default 10) and peak resident set, plus the sha256 of both inputs and both binaries, so a number can be traced to the exact sources and executables that produced it. The verdict is on wall time, as [PROOF-SPEED] states it.

How much the verdict can see: on the recording machine `m1_export` is Osprey 3–6 ms against `lean4checker` 433–748 ms wall (680 ms of it CPU), and a reviewer measured the same Lean side at 440–2055 ms across runs, most of it mapping a 156 MB executable. The gate goes red only if Osprey's kernel becomes roughly a hundred times slower; it pins the ordering, it does not detect a modest kernel regression.

Two cases exist, and they measure different things:

- `m0_identity` is the milestone's regression gate. It times a compiled Osprey program whose identity theorem is written into `src/osprey/examples/proof/kernel/src/main.ospml` against `lean --run id_imp.lean`, which includes Lean's startup and elaboration as well as its kernel. Different work on each side, so do not cite its numbers as kernel-speed evidence.
- `m1_export` is the comparison [PROOF-SPEED] specifies: both kernels re-check the **same recorded Lean module**. `tools/IdImp.lean` (`prelude` + `theorem id_imp`) is built by `lean.setup`; `scripts/proof/proof-export.sh` records its `lean4export` NDJSON as `src/osprey/examples/proof/kernel/exports/id_imp.ndjson`, copied here as `id_imp.ndjson`. On every run `lean.setup` exports the module again and byte-compares the result with the case's `id_imp.ndjson`, so a copy that drifted from the module Lean checks fails the case before anything is timed. The Osprey side (`kernel/`, a link to `src/osprey/examples/proof/export_check`: the same theory modules as `src/osprey/examples/proof/kernel` with an entry that reads the file and requires it to declare `id_imp`) parses that export and puts every declaration through `Infer::sort`/`Infer::check`. The Lean side is `lean4checker IdImp` run directly (`lean.cmd`, with `LEAN_PATH` read from a file `lean.setup` wrote, so no `lake env` start-up is on Lean's clock): it replays every declaration of the same compiled module through Lean's kernel. `lean4checker` prints nothing on success and exits non-zero naming the module it could not load or check, so `lean.cmd` prints `checked: id_imp` only after it exits zero for `IdImp`. One module, one theorem, two kernels, both from a cold process. Still not identical work: Lean's checker reads the `.olean` the compiler wrote and Osprey's reads the export text derived from it, and a Lean process initialises its runtime before the first declaration. The timing is honest about process cost on both sides; it is not a measurement of the type-checking loop alone.

The citable record of either number is the dated trust report of [PROOF-TRUST-REPORT], not this gate's output.

## A case is one directory

`src/toolchain/benchmarks/proof/<case>/` holds:

| path | meaning |
| --- | --- |
| `osprey.toml`, or `kernel` symlink to a project that has one | the Osprey program whose run checks the theorem |
| the case's single `*.lean` (named after the case by convention) | the Lean module `lean --run` elaborates |
| `lean.cmd` (optional) | a shell command line, run from the case directory, that replaces `lean --run <module>` as the Lean side; a case with `lean.cmd` needs no `*.lean` for `lean --run`. It must launch `"$LEAN_BIN"`, which the harness sets to the resolved `lean.bin`; a `lean.cmd` that never names it is a red case |
| `lean.bin` (required with `lean.cmd`) | the path, relative to the case directory, of the executable `lean.cmd` times; its sha256 is the row's `lean_binary`. A `lean.cmd` without it is a red case |
| `lean.reads` (optional) | artifacts the Lean side loads besides its sources, one path per line relative to the case directory (m1_export: the `IdImp.olean` `lean4checker` replays); each is hashed into `lean_input`, and a missing one is a red case |
| `lean.setup` (optional) | a shell command line run once from the case directory, untimed, before either side is preflighted (m1_export builds the Lean tools with it); it must exit zero |
| `args` (optional) | extra arguments appended to the Osprey binary's command line, one per line |

`tools/` and `mathlib/` (`lakefile.toml`), `osprey-proof-coverage/` (`Cargo.toml`) and `error-model/` (`verify_osprey_kernel.sh`) are tooling or standalone verification suites, so they are skipped. Every other directory is a case, and one without an Osprey project or without a Lean side is a broken case, red and named, so deleting a file never makes a case quietly vanish. The Osprey binary is compiled to `target/proof/bin/<case>`, never into the source tree.

Before anything is timed, both sides are run once and must exit zero and print a line starting `checked: `. A case whose kernel never checks anything is red, not fast.

## Failures are red, never a number

Every timed invocation's exit status is checked. A run that exits non-zero prints why, fails its case, and records no timing at all, so a crashing or failing run can never contribute a winning number. A missing measurement is treated the same way: wall time is ceiled to whole milliseconds and an empty or zero wall-time or peak-memory reading is an error.

Peak memory is measured portably by an inline Python 3 helper (`MEASURE_PY` in `run.sh`) that spawns the command with `subprocess` and reads `resource.getrusage(RUSAGE_CHILDREN).ru_maxrss`. That field is bytes on macOS and kilobytes on Linux, so the helper normalises it to KiB by `sys.platform`; `/usr/bin/time -l` is macOS-only and is gone.

## Hashes

Every results line carries:

- `osprey_input`: sha256 over everything the Osprey side reads: the project's `osprey.toml` and every `*.ospml` its `source_roots` name, a root being a directory or a single file and possibly outside the project (m1_export's project lists the nine kernel modules under `src/osprey/examples/proof/kernel/src`), keyed by path relative to the project root; plus every data file in the case directory (`id_imp.ndjson`, `args`) under `case/`. The Lean side's files (`*.lean`, `lean.cmd`, `lean.setup`, `lean.bin`), dotfiles and directories are left out, and a declared root that does not exist is an error. Files are sorted and concatenated as `path\0bytes`, so the kernel modules and the export that determine the result are all in the hash, not just the entry file;
- `lean_input`: sha256 over everything that defines the Lean side: every `*.lean` in the case directory (m1_export links `IdImp.lean` to `tools/IdImp.lean`), `lean.cmd`, `lean.setup`, `lean.bin`, `lean.reads` and the bytes of every artifact `lean.reads` names, so a rebuilt `.olean` is a different input;
- `osprey_binary`: sha256 of the timed binary (`target/proof/bin/<case>`, removed afterwards);
- `osprey_compiler`: sha256 of the `target/release/osprey` that compiled it, and `runs`, the `PROOF_RUNS` the minima are over, so a row alone names its compiler and its sample size;
- `lean_binary`: sha256 of the executable actually timed: the file `lean.bin` names when `lean.cmd` is in use (m1_export: the built `lean4checker`), else the toolchain's own `lean`. `~/.elan/bin/lean` is elan's multiplexer, so the script resolves the real binary through `elan which lean` (falling back to `lean --print-prefix`) and hashes that.

Hashing is done in Python rather than with `shasum`/`sha256sum`, whose names differ between macOS and Ubuntu.

## Outputs

- `target/proof/results.jsonl` — one JSON line per case per run, including `at` (UTC ISO timestamp) and the Lean version.
- `target/proof/reports/<YYYY-MM-DD>.md` — the human-readable report for that UTC day: a header naming the Lean and Osprey binaries with their hashes and the run count, then one row per case (case, osprey ms, lean ms, peak KiB each, verdict, all four hashes). A later run on the same day appends rows to the existing file.

Both are generated evidence written under `target/`, outside the source tree. They are never committed: the numbers a claim cites belong in the dated trust report.

## Platforms and toolchain

macOS and Ubuntu both work, and CI runs the Ubuntu path. The script is `zsh` — CI calls it as `zsh src/toolchain/benchmarks/proof/run.sh`, and `ubuntu-latest` runners ship `zsh` preinstalled — and it needs `python3` (present on macOS and on the Ubuntu runners) and Lean from [elan](https://github.com/leanprover/elan).

`m1_export` needs `tools/.lake`, which `lean.setup` fills with a network `lake build` of `lean4export` and `lean4checker` the first time; from a fresh clone without network the case is red at setup, never green. CI restores `tools/.lake` from its cache.

CI pins Lean to `leanprover/lean4:v4.25.0`, and `tools/lake-manifest.json` pins `lean4export` and `lean4checker` to their `v4.25.0` tags, so the baseline does not float mid-comparison; CI caches `tools/.lake` on those pins and `lean.setup` rebuilds whatever is stale. The pin is bumped **by hand on each Lean release**, and the benchmark is re-run and re-recorded at the same time; a moved baseline makes the comparison noise. Nothing in the script hides the version: it prints the measured Lean version in the report header and in every results line, alongside the hash of the Lean binary that produced the timing.
