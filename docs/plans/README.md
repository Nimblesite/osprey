# Backlog map [PLAN-MAP]

This is the order in which Osprey's open plans and issues get worked. [`/choose-work-item`](../../.agents/skills/choose-work-item/SKILL.md) and [`/factory`](../../.agents/skills/factory/SKILL.md) read it first: take the highest workstream that still has unclaimed work, and inside it follow the listed order. The picture of the same issues is [the issue graph](https://www.ospreylang.dev/docs/issue-graph/).

Snapshot: 2026-12-14, v0.41.1, 114 open issues. Recount with `grep -c '^\s*- \[ \]' docs/plans/*/*.md` and `gh issue list --state open`.

## Rules

- ✅ **Tick items as you work.** The moment an item is done and tested, mark it `- [x]` with its commit SHA, in the same commit as the fix. Work with no plan item gets one first: an issue fixed without a tick is invisible.
- **Ticked items go once a release proves them.** `/verify-release` deletes the items it verified on the released binaries, and a plan when its last item goes; move a rule that code cites into `docs/specs/` first. Git keeps the history.
- **Every open issue belongs to one workstream below.** A new issue gets a line here and in its plan's **Open issues** line in the same change.
- **A plan with a few items left is folded into its neighbour**, items word for word, never dropped.
- **Root before leaves.** Where an issue has sub-issues or blocks another, the root is listed first: fixing it usually closes the rest.
- Issues close only through `/verify-release`, on the released binaries.

## Order of attack

| # | Workstream | Why it comes here | Plan | Factory scope |
| --- | --- | --- | --- | --- |
| 1 | [Circuit breaker](#1-circuit-breaker) | CI proves nothing about three products; four other plans wait on it | [packages and split repositories](delivery/packages-and-split-repositories.md) | `/factory 4 hard #561` |
| 2 | [Memory safety and soundness](#2-memory-safety-and-soundness) | Use-after-free, escapes and crashes beat everything (AGENTS.md) | [safety/](safety/) | `/factory 4 hard docs/plans/safety/memory-safety-and-compile-time-ownership.md` |
| 3 | [Gates that tell the truth](#3-gates-that-tell-the-truth) | Every later fix is only as proven as CI is honest | [CI reliability](delivery/ci-reliability.md) | `/factory 4 hard docs/plans/delivery/ci-reliability.md` |
| 4 | [Errors on the right line](#4-errors-on-the-right-line) | One root cause behind a showstopper and its sub-issues | [diagnostics and language gaps](language/diagnostics-and-language-gaps.md) | `/factory 4 hard docs/plans/language/diagnostics-and-language-gaps.md` |
| 5 | [Editor showstoppers](#5-editor-showstoppers) | What a new user meets first | [debugger, profiler and module explorer](tooling/debugger-profiler-and-module-explorer.md) | `/factory 3 hard #442 #344 #385 #499` |
| 6 | [Performance](#6-performance) | Real-time audio and `--check` cost | [error model](safety/error-model.md), [compile targets](targets/compile-targets-and-code-generation.md) | `/factory 4 hard #565` |
| 7 | [Windows](#7-windows) | A whole platform without shell-free builtins | [compile targets](targets/compile-targets-and-code-generation.md) | `/factory 3 hard #519` |
| 8 | [Symbolic bug hunting](#8-symbolic-bug-hunting) | The hunt gate cannot be required until it completes | [memory safety](safety/memory-safety-and-compile-time-ownership.md#symbolic-bug-hunting) | `/factory 3 hard #307 #306 #341 #567` |
| 9 | [Code generation and overfitting](#9-code-generation-and-overfitting) | Programs that pass `--check` and fail to build | [compile targets](targets/compile-targets-and-code-generation.md) | `/factory 3 hard #283 #329 #340 #566` |
| 10 | [Language leftovers](#10-language-leftovers) | Small plans that only need finishing | [language/](language/) | `/factory 2 easy docs/plans/language/patterns-conditionals-and-flat-binding.md` |
| 11 | [Proofs](#11-proofs) | The ratchet only goes up | [proofs/](proofs/) | `/factory 4 hard docs/plans/proofs/proof-performance.md` |
| 12 | [Targets and GPU](#12-targets-and-gpu) | The largest backlog, lowest urgency | [targets/](targets/) | `/factory 4 hard docs/plans/targets/gpu-and-sized-numerics.md` |
| — | [Parked](#parked) | New features; stabilization mode | | |

Issue arrows: `A → B` means A blocks B or B is A's sub-issue, so do A first.

### 1. Circuit breaker

[#561](https://github.com/Nimblesite/osprey/issues/561) (showstopper). The error model shipped, so Native, Perception and osprey-packages can migrate; each fix lands on that repository's `main` first. Closing it unblocks: the canaries, the workbench in the VSIX (4 items), the split-repository leftovers (5 items), the Tally program gate and publishing every package. Also here: [#580](https://github.com/Nimblesite/osprey/issues/580), [#523](https://github.com/Nimblesite/osprey/issues/523), [#501](https://github.com/Nimblesite/osprey/issues/501), [#370](https://github.com/Nimblesite/osprey/issues/370), [#528](https://github.com/Nimblesite/osprey/issues/528), [#425](https://github.com/Nimblesite/osprey/issues/425), [#426](https://github.com/Nimblesite/osprey/issues/426).

### 2. Memory safety and soundness

In this order:

1. [#415](https://github.com/Nimblesite/osprey/issues/415) HTTP client use-after-free; [#355](https://github.com/Nimblesite/osprey/issues/355) store writes escape through symlinks; [#575](https://github.com/Nimblesite/osprey/issues/575) sandbox defaults to allow_all.
2. [#356](https://github.com/Nimblesite/osprey/issues/356) → [#368](https://github.com/Nimblesite/osprey/issues/368) Windows GC roots.
3. [The error model's](safety/error-model.md) open safety items: runtime exit paths ([FAILURE-EXPLICIT]), [ERR-FIBER], [EFFECTS-FIBER-PERFORM], [EFFECTS-INSTANCE] forwarding and reassigned callable cells. [#526](https://github.com/Nimblesite/osprey/issues/526), [#353](https://github.com/Nimblesite/osprey/issues/353).
4. Crashes: [#560](https://github.com/Nimblesite/osprey/issues/560), [#320](https://github.com/Nimblesite/osprey/issues/320), [#317](https://github.com/Nimblesite/osprey/issues/317).
5. [Ownership analysis and runtime hardening](safety/memory-safety-and-compile-time-ownership.md): [#521](https://github.com/Nimblesite/osprey/issues/521), [#351](https://github.com/Nimblesite/osprey/issues/351).
6. [Effects and structured concurrency](safety/algebraic-effects-and-structured-concurrency.md): [#200](https://github.com/Nimblesite/osprey/issues/200) has every sub-issue closed, so verify and close it; then [#402](https://github.com/Nimblesite/osprey/issues/402), [#346](https://github.com/Nimblesite/osprey/issues/346).

### 3. Gates that tell the truth

- [#232](https://github.com/Nimblesite/osprey/issues/232) (showstopper) → [#197](https://github.com/Nimblesite/osprey/issues/197), [#198](https://github.com/Nimblesite/osprey/issues/198), [#225](https://github.com/Nimblesite/osprey/issues/225), [#226](https://github.com/Nimblesite/osprey/issues/226), and [#220](https://github.com/Nimblesite/osprey/issues/220) → [#215](https://github.com/Nimblesite/osprey/issues/215).
- [#352](https://github.com/Nimblesite/osprey/issues/352) loosened tests; [#573](https://github.com/Nimblesite/osprey/issues/573) coverage floors.
- [#349](https://github.com/Nimblesite/osprey/issues/349) → [#199](https://github.com/Nimblesite/osprey/issues/199); [#576](https://github.com/Nimblesite/osprey/issues/576) deslop headroom.
- [#348](https://github.com/Nimblesite/osprey/issues/348) → [#204](https://github.com/Nimblesite/osprey/issues/204), [#203](https://github.com/Nimblesite/osprey/issues/203), [#202](https://github.com/Nimblesite/osprey/issues/202), [#456](https://github.com/Nimblesite/osprey/issues/456).
- [#571](https://github.com/Nimblesite/osprey/issues/571), [#572](https://github.com/Nimblesite/osprey/issues/572), [#386](https://github.com/Nimblesite/osprey/issues/386), [#308](https://github.com/Nimblesite/osprey/issues/308), [#487](https://github.com/Nimblesite/osprey/issues/487).

**State, 14 December 2026.** Fixed on the branch and waiting for verify-release, so do not reproduce them again: [#232](https://github.com/Nimblesite/osprey/issues/232), [#197](https://github.com/Nimblesite/osprey/issues/197), [#198](https://github.com/Nimblesite/osprey/issues/198), [#225](https://github.com/Nimblesite/osprey/issues/225), [#226](https://github.com/Nimblesite/osprey/issues/226), [#220](https://github.com/Nimblesite/osprey/issues/220), [#215](https://github.com/Nimblesite/osprey/issues/215), [#204](https://github.com/Nimblesite/osprey/issues/204), [#199](https://github.com/Nimblesite/osprey/issues/199), [#352](https://github.com/Nimblesite/osprey/issues/352), [#571](https://github.com/Nimblesite/osprey/issues/571), [#572](https://github.com/Nimblesite/osprey/issues/572), [#576](https://github.com/Nimblesite/osprey/issues/576) (3.37% measured against the 3.48% ceiling). Still open work: [#349](https://github.com/Nimblesite/osprey/issues/349) (one file, a Deslop depth limit), [#573](https://github.com/Nimblesite/osprey/issues/573), [#348](https://github.com/Nimblesite/osprey/issues/348) with [#203](https://github.com/Nimblesite/osprey/issues/203) and [#202](https://github.com/Nimblesite/osprey/issues/202), [#386](https://github.com/Nimblesite/osprey/issues/386), [#487](https://github.com/Nimblesite/osprey/issues/487). Outside this repository: [#456](https://github.com/Nimblesite/osprey/issues/456) (osprey-native `ios.sh`), [#308](https://github.com/Nimblesite/osprey/issues/308) (GitHub pre-receive hook).

### 4. Errors on the right line

[#455](https://github.com/Nimblesite/osprey/issues/455) (showstopper) → [#513](https://github.com/Nimblesite/osprey/issues/513), [#402](https://github.com/Nimblesite/osprey/issues/402), [#496](https://github.com/Nimblesite/osprey/issues/496). Then checker and code generation agreeing: [#574](https://github.com/Nimblesite/osprey/issues/574), [#578](https://github.com/Nimblesite/osprey/issues/578), [#201](https://github.com/Nimblesite/osprey/issues/201), [#371](https://github.com/Nimblesite/osprey/issues/371). Then [#345](https://github.com/Nimblesite/osprey/issues/345) → [#465](https://github.com/Nimblesite/osprey/issues/465), [#464](https://github.com/Nimblesite/osprey/issues/464), [#530](https://github.com/Nimblesite/osprey/issues/530), [#433](https://github.com/Nimblesite/osprey/issues/433).

### 5. Editor showstoppers

- [#442](https://github.com/Nimblesite/osprey/issues/442) (showstopper) → [#502](https://github.com/Nimblesite/osprey/issues/502): Test Explorer.
- [#344](https://github.com/Nimblesite/osprey/issues/344) (showstopper): native editor focus on macOS.
- [#385](https://github.com/Nimblesite/osprey/issues/385) → [#445](https://github.com/Nimblesite/osprey/issues/445), [#497](https://github.com/Nimblesite/osprey/issues/497), [#500](https://github.com/Nimblesite/osprey/issues/500): Modules view. [#499](https://github.com/Nimblesite/osprey/issues/499), [#384](https://github.com/Nimblesite/osprey/issues/384).
- [Package registry selection](tooling/package-registry-selection.md): [#527](https://github.com/Nimblesite/osprey/issues/527), [#479](https://github.com/Nimblesite/osprey/issues/479).
- [Checked examples and tutorials](tooling/checked-examples-and-video-tutorials.md): [#494](https://github.com/Nimblesite/osprey/issues/494), [#159](https://github.com/Nimblesite/osprey/issues/159). [#429](https://github.com/Nimblesite/osprey/issues/429) is Native's workbench.

### 6. Performance

- [#565](https://github.com/Nimblesite/osprey/issues/565) → runtime [#516](https://github.com/Nimblesite/osprey/issues/516), [#517](https://github.com/Nimblesite/osprey/issues/517), [#511](https://github.com/Nimblesite/osprey/issues/511); code generation [#508](https://github.com/Nimblesite/osprey/issues/508), [#512](https://github.com/Nimblesite/osprey/issues/512). [#397](https://github.com/Nimblesite/osprey/issues/397) global heap lock.
- [The error model's](safety/error-model.md#abort-lowering) performance findings: deadline polling, `--check` latency ([#577](https://github.com/Nimblesite/osprey/issues/577)), timed channels, the Wasm regressions.
- [Proof performance](proofs/proof-performance.md): [#529](https://github.com/Nimblesite/osprey/issues/529).

### 7. Windows

[#519](https://github.com/Nimblesite/osprey/issues/519) → [#493](https://github.com/Nimblesite/osprey/issues/493), [#492](https://github.com/Nimblesite/osprey/issues/492), [#228](https://github.com/Nimblesite/osprey/issues/228). The Windows items of [runtime hardening](safety/memory-safety-and-compile-time-ownership.md#runtime-hardening) (heap ceiling, parent watch) go with them.

### 8. Symbolic bug hunting

[#307](https://github.com/Nimblesite/osprey/issues/307) → [#306](https://github.com/Nimblesite/osprey/issues/306), then make `hunt-corpus` a required check. [#341](https://github.com/Nimblesite/osprey/issues/341), [#567](https://github.com/Nimblesite/osprey/issues/567), [#459](https://github.com/Nimblesite/osprey/issues/459). No KLEE runs on a shared development machine.

### 9. Code generation and overfitting

[#283](https://github.com/Nimblesite/osprey/issues/283) → [#329](https://github.com/Nimblesite/osprey/issues/329); [#340](https://github.com/Nimblesite/osprey/issues/340); [#288](https://github.com/Nimblesite/osprey/issues/288); [#566](https://github.com/Nimblesite/osprey/issues/566) → [#545](https://github.com/Nimblesite/osprey/issues/545) (waits for Dart). Wasm: [#30](https://github.com/Nimblesite/osprey/issues/30) → [#537](https://github.com/Nimblesite/osprey/issues/537).

### 10. Language leftovers

[Patterns, conditionals and flat binding](language/patterns-conditionals-and-flat-binding.md), [matching on type over `any`](language/any-type-matching.md), [Python flavor](flavors/python-flavor-interop-and-flavor-conversion.md) ([#350](https://github.com/Nimblesite/osprey/issues/350), [#342](https://github.com/Nimblesite/osprey/issues/342)), and the collection hardening [#65](https://github.com/Nimblesite/osprey/issues/65) → [#64](https://github.com/Nimblesite/osprey/issues/64) under [#66](https://github.com/Nimblesite/osprey/issues/66).

### 11. Proofs

[Proof performance](proofs/proof-performance.md) first, because slow replay taxes every other proof item. Then [the proof kernel](proofs/proof-kernel-lean-bridge-and-mathlib.md) ([#347](https://github.com/Nimblesite/osprey/issues/347) → [#463](https://github.com/Nimblesite/osprey/issues/463)) and [contracts and verified code](proofs/contracts-and-verified-code.md), which the user authorized despite stabilization mode.

### 12. Targets and GPU

[Compile targets](targets/compile-targets-and-code-generation.md) and [GPU and sized numerics](targets/gpu-and-sized-numerics.md): [#346](https://github.com/Nimblesite/osprey/issues/346).

## Quick wins (`easy` mode)

- [#527](https://github.com/Nimblesite/osprey/issues/527) and the Manage Packages header: two items finish sections 1 and 2 of [package registry selection](tooling/package-registry-selection.md).
- Bring the issue-graph suite into CI: one item in [packages and split repositories](delivery/packages-and-split-repositories.md#issue-graph-package-issue-graph).
- [#465](https://github.com/Nimblesite/osprey/issues/465), [#464](https://github.com/Nimblesite/osprey/issues/464), [#513](https://github.com/Nimblesite/osprey/issues/513), [#530](https://github.com/Nimblesite/osprey/issues/530): one-file reproductions.
- [#576](https://github.com/Nimblesite/osprey/issues/576), [#572](https://github.com/Nimblesite/osprey/issues/572), [#456](https://github.com/Nimblesite/osprey/issues/456), [#494](https://github.com/Nimblesite/osprey/issues/494), [#502](https://github.com/Nimblesite/osprey/issues/502) (after #442).
- [#200](https://github.com/Nimblesite/osprey/issues/200): verify on the release and close.
- Spec 0037 still says "target design, not implemented" although sealed `Arith` shipped in v0.41.0: run `/spec-check` over it.

## Parked

New features wait until the user lifts stabilization mode for them: [compile-time metaprogramming](language/compile-time-metaprogramming.md); [the Dart flavor and Flutter port](flavors/dart-flavor-and-flutter.md) ([#518](https://github.com/Nimblesite/osprey/issues/518), [#504](https://github.com/Nimblesite/osprey/issues/504), [#29](https://github.com/Nimblesite/osprey/issues/29)); [the local coding model](targets/local-coding-model-and-agent.md) ([#375](https://github.com/Nimblesite/osprey/issues/375)); new collection surface ([#62](https://github.com/Nimblesite/osprey/issues/62), [#63](https://github.com/Nimblesite/osprey/issues/63)); [#286](https://github.com/Nimblesite/osprey/issues/286), [#469](https://github.com/Nimblesite/osprey/issues/469), [#461](https://github.com/Nimblesite/osprey/issues/461).
