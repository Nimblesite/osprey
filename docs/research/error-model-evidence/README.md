# Error model evidence — [ERR-MODEL-SEVEN-EVIDENCE]

The [current specs](../../specs/language/0004-TypeSystem.md#resultt-e--err-result) use ordinary Result payload types and explicit `Failure` arms. This evidence records formal models, release runs, checked IR and performance measurements, including earlier Draft 7 experiments.

## Run it

```bash
./docs/research/error-model-evidence/run_all.sh            # Lean files, benchmarks, probes, corpus audit
make _check_fiber_proofs                                   # deadline theorems in Osprey's own proof kernel
bash docs/research/error-model-evidence/verify_osprey_kernel.sh # cross-rule models and targeted mutants
bash docs/research/error-model-evidence/compare/compare.sh # one checked expression in C, Rust, Swift, Go
bash docs/research/error-model-evidence/compare/verify_emitted_price.sh # checked arithmetic, deadline prototype and planned lowering IR
bash scripts/proof/safety-ir-lean.sh "$(command -v osprey)" # Osprey-emitted checked-arithmetic IR
```

Binaries go to a temporary folder and are removed. The prototype gate uses the repository compiler or `OSPREY_BIN`.

The cross-rule gate replays the named models in the GC, ARC and WebAssembly kernels and checks that targeted mutants fail.

## Where to look

| Question | File |
| --- | --- |
| What were the six signed gap decisions before spec updates? | [gap-resolution.md](gap-resolution.md) |
| What does the code look like, and what does it cost? | [examples.md](examples.md) |
| Which theorem or program backs which rule? | [PROOF-DOSSIER.md](PROOF-DOSSIER.md) |
| Which papers were read, what do they say, and where do they disagree? | [citations.md](citations.md) |
| Review record: verdicts and the counterexamples that forced fixes | [Adversarial review record](history/pi-verdicts-final.md) |
| What was tried and thrown out before Draft 7? | [history/](history/) |

## Proofs

Every one of the plan's twelve rules has named kernel-checked theorems about a model. `bash docs/research/error-model-evidence/rule_coverage.sh` prints them rule by rule and fails if one is missing; `run_all.sh` runs it after checking the files.

| File | Model of | Checked by |
| --- | --- | --- |
| [TrySurfaceProofs.lean](TrySurfaceProofs.lean) | Parser, type-and-row checker and evaluator for `try`, `?:`, fault kinds, strict error matches, and the fused failure exit of the benchmark expression | Lean + 13 headline theorems in Osprey's proof kernel |
| [GpuTryProofs.lean](GpuTryProofs.lean) | Device kernel: sticky first fault, early stop, packed 32-bit `atomic_min`, host and device agreement for map, fold, scan and filter | Lean + 5 headline theorems in Osprey's proof kernel |
| [Draft7AdversarialProofs.lean](Draft7AdversarialProofs.lean) | Second-class instances, cleanup exactly once under abort and multishot, the catch-all check | Lean + all 19 theorems in Osprey's proof kernel |
| [ErrorModelProofs.lean](ErrorModelProofs.lean) | Counterexamples that refuted the earlier approaches, and declaration identity | Lean |
| [LossyCounterProofs.lean](LossyCounterProofs.lean) | Why a lossy marker cannot work; multishot outcomes, exact cleanup trace and spanning-cleanup counterexample | Lean + all 11 theorems in Osprey's proof kernel |
| [SpecConsistencyProofs.lean](SpecConsistencyProofs.lean) | The rules the Draft 7 spec audit reconciled: injective `Result` rendering, no `==` on `Result`, sentinel-free handles, `input()` as `Option`, abort without continuation capture, per-effect handlers, dead waits and deadlines, cancellation up to `main`, `Option<out T>`, `repeat`, int `/` vs `intDiv` | Lean + all 36 theorems in Osprey's proof kernel, `axioms: none`, 10 mutants |
| [DocAuditProofs.lean](DocAuditProofs.lean) | Full 80-spec audit proofs: `Result` helpers and tag-isolated user `orFail`, static value-only stage & LSP hint, 6-target capability matrix under [MULTI-DEFERRED] (incl. Python host), 5-flavor lowering parity, lint levels & discards, GPU alloc/declined-launch/kernel purity, C callbacks, private effects, indexing payloads, `META-EVAL-AGREE`, strict vs idempotent frees, `--arith-trace`, total non-suspending `finally` | Lean + all 44 theorems in Osprey's proof kernel, `axioms: none`, 10 mutants |
| [TryFinallyProofs.lean](TryFinallyProofs.lean) | Signed [ERR-MODEL-GAPS-FINALLY] `try { body } finally { cleanup }`: cleanup exactly once and last on every outcome, `Arith` to `Failure`, other aborts pass through | Lean + all 9 theorems in Osprey's proof kernel, `axioms: none`, 3 mutants |
| [GapResolutionProofs.lean](GapResolutionProofs.lean) | All six signed Draft 7 gap resolutions ([gap-resolution.md](gap-resolution.md)): `extern ![]`/`@requires()`, relative `d: int` ms + `satAdd`, opaque `main`-only `DaemonToken` + `DeadlineExceeded`, Default/ML `try … finally`, Rule 10 `ArithFault` + `GpuBackend` abort split | Lean + all 36 theorems in Osprey's proof kernel, `axioms: none`, 7 mutants |
| [FailurePatternProofs.lean](FailurePatternProofs.lean) | [ERR-MATCH] activation and the single-match closed-union check inside `Failure` ([ERR-MODEL-GAPS-PATTERN]) | Lean + all 12 theorems in Osprey's proof kernel, `axioms: none`, 3 mutants |
| [RecursionDescentProofs.lean](RecursionDescentProofs.lean) | Recursion is `div` unless every self-call descends ([ERR-DEADLINE]) | Lean + all 20 theorems in Osprey's proof kernel, `axioms: none`, 4 mutants |
| [WorkflowProofs.lean](WorkflowProofs.lean) | [EFFECTS-WORKFLOW] resilience breaker transitions (pre-admission ticket ownership, stale generation rejection, discarded-grant reopen, exhausted IDs fail closed) and single-budget retry decision rules | Lean + all 12 theorems in Osprey's proof kernel, 3 mutants |
| [MultiDeferredAndUseProofs.lean](MultiDeferredAndUseProofs.lean) | [MULTI-DEFERRED] (`many`/`replayable` rejected across all 5 flavors, bare `control` = `control once`, `control abort` active on every target), [BLOCK-USE] / [FLAVOR-ML-USE] lowering parity and exact-once scoped cleanup, and [EFFECTS-HANDLER-STATE] handler-arm-only `mut`, the shipped `modifier_error` and [MULTI-DECL-ABORT-RESULT] declaration check, and [TYPE-NEVER-BOTTOM] (`never` decides no type variable) | Lean + all 50 theorems in Osprey's proof kernel, `axioms: none`, 15 mutants |
| [EffectRowSoundness.lean](EffectRowSoundness.lean) | Type-and-row soundness across abort handlers, fiber boundaries, C calls, and multishot handlers, including a separate `Result` per branch | Lean and seven selected theorems in Osprey's proof kernel |
| [ErrorModelKernelProofs.lean](ErrorModelKernelProofs.lean) | Host/device fault agreement, guarded arithmetic, deadline and ownership gates, explicit `Failure` arms and ordinary payload exhaustiveness | Osprey's proof kernel |
| [EmittedPriceChecks.lean](compare/EmittedPriceChecks.lean) | Emitted Clang LLVM IR of `compare/try_expr.c` translated via MLIR + `ir_lean` | Osprey's proof kernel (emitted IR + 2 guard mutants) |
| [EmittedDeadlineChecks.lean](compare/EmittedDeadlineChecks.lean) | Expiry at a poll or at result commit, unsigned clock comparison, and effective expiry guards on loops and return paths in Clang's emitted prototype | Osprey's proof kernel (emitted IR + late expiry, unchecked commit, discarded clock read and hoisted clock mutants) |
| [PlannedChecks.lean](compare/PlannedChecks.lean) | Hand-written IR ([planned.ll](compare/planned.ll)) for `try`, `?:`, tagged payloads and deadlines: fault kinds and order, `MIN % -1 = 0`, lazy fallback, nested payload preservation and an unsigned deadline check on every loop cycle | Osprey's proof kernel (all 38 theorems + 11 mutants) |
| [ResumeAtDeadline.lean](probes/ResumeAtDeadline.lean) | Resumption and result-commit boundary examples, plus cancellation and continuation release | Lean and the expiry-resumption theorem in Osprey's proof kernel |
| [FiberDeadline.lean](../../../src/toolchain/benchmarks/proof/tools/FiberDeadline.lean) | Rule 12: no well-founded effect tree runs for ever; a fiber with a deadline reaches a final state within a bound | Osprey's proof kernel (`axioms: none`, 6 mutants) |
| [FiberDeadlineService.lean](../../../src/toolchain/benchmarks/proof/tools/FiberDeadlineService.lean) | Deadline termination with bounded service, and arbitrary delay without it | Osprey's proof kernel (`axioms: none`, 1 mutant) |

Count the theorems with `grep -c '^ *theorem ' <file>`; the total moves as proofs are added. None uses `sorry`, `native_decide` or a custom axiom. The Lean-checked files use `propext`, `Classical.choice` and `Quot.sound` at most, printed by `#print axioms` in each run.

**Scope.** The design rules have formal models. The checked-expression and polling prototypes have proofs over Clang-generated LLVM. The poll proof treats each clock load as a read from the interpreter's supplied memory. Clock publication and scheduler service remain runtime obligations. The checked-arithmetic fixture has proofs over optimized Osprey-generated LLVM, including first-fault behavior for a composed multiply and add. The compiler implementation must connect each new rule to Osprey-emitted code through `ir_lean` and the proof-coverage floor.

## Programs

- [probes/](probes/) are small programs run on the released compiler. Files named `kill_*` are counterexamples that broke an earlier draft or expose a bug in 0.39.2; `probe_*` record current behaviour. [probe_handler_fakes_value.osp](probes/probe_handler_fakes_value.osp) is the flaw the plan starts from: `evenly=0`, `by_zero=0`, `same=true`.
- `bench_*.c` and [bench_gpu_metal_live.m](bench_gpu_metal_live.m) are prototypes of the lowering, not compiler output: explicit context against jump buffers and tagged returns on native and WebAssembly, deep 12-op `try` and Rule 12 loop-poll costs ([bench_elegance_perf.c](bench_elegance_perf.c)), and both functional checks and an 8,388,608-lane GPU throughput benchmark on Metal hardware.
- [compare/](compare/) writes `try a * b + intDiv(c, d) ?: 0` as the proposed lowering and as Rust, Swift and Go spell it, checks that all four give the same checksum over 100 million inputs, and times the handler form 0.39.2 ships.
- [differential/](differential/) builds `try a * b + intDiv(c, d)` on the released compiler from features it already has (non-resuming `Arith` arms, the fault raised in a callee) and checks it against the proved Lean evaluator and the C prototype over 20,736 boundary cases: one checksum, `1167748539688641386`, under GC and ARC.
- [corpus_audit.sh](corpus_audit.sh) counts how the repository's own Osprey code handles `Arith` and `Result` today: 70 `Arith` arms return a literal 0 or an operand.
