# Backlog map [PLAN-MAP]

This is the order in which Osprey's open plans and issues get worked. [`/choose-work-item`](../../.agents/skills/choose-work-item/SKILL.md) and [`/factory`](../../.agents/skills/factory/SKILL.md) read it first: take the highest workstream that still has unclaimed work, and inside it follow the listed order. The picture of the same issues is [the issue graph](https://www.ospreylang.dev/docs/issue-graph/).

Snapshot: 2026-12-19, v0.45.0, 145 open issues. Recount with `grep -c '^\s*- \[ \]' docs/plans/*/*.md` and `gh issue list --state open`.

## Rules

- ✅ **Tick items as you work.** The moment an item is done and tested, mark it `- [x]` with its commit SHA, in the same commit as the fix. Work with no plan item gets one first: an issue fixed without a tick is invisible.
- **Ticked items go once a release proves them.** `/verify-release` deletes the items it verified on the released binaries, and a plan when its last item goes; move a rule that code cites into `docs/specs/` first. Git keeps the history.
- **Every open issue belongs to one workstream below.** A new issue gets a line here and in its plan's **Open issues** line in the same change.
- **A plan with a few items left is folded into its neighbour**, items word for word, never dropped.
- **Root before leaves.** Where an issue has sub-issues or blocks another, the root is listed first: fixing it usually closes the rest.
- Issues close only through `/verify-release`, on the released binaries.

## Plans in the split repositories [PLAN-MAP-SPLIT]

These products moved to their own repositories ([REPO-SPLIT]) and keep their plans there. Their backlogs carry the same weight as this one: a canary or circuit-breaker item here ([#561](https://github.com/Nimblesite/osprey/issues/561), [#686](https://github.com/Nimblesite/osprey/issues/686)) is usually closed by work in one of them.

- [Osprey Native](https://github.com/Nimblesite/osprey-native/blob/main/docs/plans/README.md): native apps, FerroUI and the shared-memory hosts, design systems, the proof workbench.
- [Perception](https://github.com/Nimblesite/perception/tree/main/docs/plans): the synth, Studio, Orchestra and devices.
- [Package manager](https://github.com/Nimblesite/osprey-packages/tree/main/docs/plans): `osprey-pkg`, the registry and hosted publishing.
- [Osprey AI](https://github.com/Nimblesite/osprey-ai/blob/main/docs/plans/README.md): Python ports and the local coding model.
- [Osprey Flutter](https://github.com/Nimblesite/osprey-flutter/blob/main/docs/plans/README.md): the Flutter port and its example apps.
- [Showcase examples](https://github.com/Nimblesite/osprey-examples/blob/main/docs/plans/README.md): the example apps run as canaries here.

## Order of attack

| # | Workstream | Why it comes here | Plan | Factory scope |
| --- | --- | --- | --- | --- |
| 1 | [Circuit breaker](#1-circuit-breaker) | CI proves nothing about three products; four other plans wait on it | [packages and split repositories](delivery/packages-and-split-repositories.md) | `/factory 4 hard #561` |
| 2 | [Memory safety and soundness](#2-memory-safety-and-soundness) | Use-after-free, escapes and crashes beat everything (AGENTS.md) | [safety/](safety/) | `/factory 4 hard docs/plans/safety/memory-safety-and-compile-time-ownership.md` |
| 3 | [Gates that tell the truth](#3-gates-that-tell-the-truth) | Every later fix is only as proven as CI is honest | [CI reliability](delivery/ci-reliability.md) | `/factory 4 hard docs/plans/delivery/ci-reliability.md` |
| 4 | [Errors on the right line](#4-errors-on-the-right-line) | One root cause behind a showstopper and its sub-issues | [diagnostics and language gaps](language/diagnostics-and-language-gaps.md) | `/factory 4 hard docs/plans/language/diagnostics-and-language-gaps.md` |
| 5 | [Editor showstoppers](#5-editor-showstoppers) | What a new user meets first | [debugger, profiler and module explorer](tooling/debugger-profiler-and-module-explorer.md) | `/factory 3 hard #344 #385` |
| 6 | [Performance](#6-performance) | Real-time audio and `--check` cost | [error model](safety/error-model.md), [compile targets](targets/compile-targets-and-code-generation.md) | `/factory 4 hard #565` |
| 7 | [Windows](#7-windows) | A whole platform without shell-free builtins | [compile targets](targets/compile-targets-and-code-generation.md) | `/factory 3 hard #519` |
| 8 | [Symbolic bug hunting](#8-symbolic-bug-hunting) | The hunt gate cannot be required until it completes | [memory safety](safety/memory-safety-and-compile-time-ownership.md#symbolic-bug-hunting) | `/factory 3 hard #307 #306 #341 #567` |
| 9 | [Code generation and overfitting](#9-code-generation-and-overfitting) | Programs that pass `--check` and fail to build | [compile targets](targets/compile-targets-and-code-generation.md) | `/factory 3 hard #566` |
| 10 | [Language leftovers](#10-language-leftovers) | Small plans that only need finishing | [language/](language/) | `/factory 2 easy docs/plans/language/patterns-conditionals-and-flat-binding.md` |
| 11 | [Proofs](#11-proofs) | The ratchet only goes up | [proofs/](proofs/) | `/factory 4 hard docs/plans/proofs/proof-performance.md` |
| 12 | [Targets and GPU](#12-targets-and-gpu) | The largest backlog, lowest urgency | [targets/](targets/) | `/factory 4 hard docs/plans/targets/gpu-and-sized-numerics.md` |
| — | [Parked](#parked) | New features; stabilization mode | | |

Issue arrows: `A → B` means A blocks B or B is A's sub-issue, so do A first.

### 1. Circuit breaker

[#561](https://github.com/Nimblesite/osprey/issues/561) (showstopper). The error model shipped, so Native, Perception and osprey-packages can migrate; each fix lands on that repository's `main` first. Closing it unblocks: the canaries, the workbench in the VSIX (4 items), the split-repository leftovers (5 items), the Tally program gate and publishing every package. Also here: [#501](https://github.com/Nimblesite/osprey/issues/501), [#370](https://github.com/Nimblesite/osprey/issues/370), [#528](https://github.com/Nimblesite/osprey/issues/528), [#426](https://github.com/Nimblesite/osprey/issues/426).

### 2. Memory safety and soundness

In this order:

1. [#593](https://github.com/Nimblesite/osprey/issues/593) `@osprey/ferroui` `Ferro::eventText` dangling event buffer (pinned in `@osprey/ferroui` `6b7ac09ed`; remaining raw borrow tracked in `osprey-native#107`); [#662](https://github.com/Nimblesite/osprey/issues/662) ARC mutable-store UAF (`1bc2e0c8d`, awaits release verification); [#355](https://github.com/Nimblesite/osprey/issues/355) store writes escape through symlinks; [#575](https://github.com/Nimblesite/osprey/issues/575) sandbox defaults to allow_all.
2. [#356](https://github.com/Nimblesite/osprey/issues/356) → [#368](https://github.com/Nimblesite/osprey/issues/368) Windows GC roots.
3. [The error model's](safety/error-model.md) open safety items: runtime exit paths ([FAILURE-EXPLICIT]), [ERR-FIBER], [EFFECTS-FIBER-PERFORM], [EFFECTS-INSTANCE] forwarding and reassigned callable cells. [#353](https://github.com/Nimblesite/osprey/issues/353).
4. Crashes: [#320](https://github.com/Nimblesite/osprey/issues/320), [#317](https://github.com/Nimblesite/osprey/issues/317).
5. [Ownership analysis and runtime hardening](safety/memory-safety-and-compile-time-ownership.md).
6. [Effects and structured concurrency](safety/algebraic-effects-and-structured-concurrency.md): [#402](https://github.com/Nimblesite/osprey/issues/402), [#346](https://github.com/Nimblesite/osprey/issues/346).

### 3. Gates that tell the truth

- [#573](https://github.com/Nimblesite/osprey/issues/573) coverage floors.
- [#349](https://github.com/Nimblesite/osprey/issues/349): every row resolved or obsolete under Deslop 0.53.2 on 18 December 2026; closes once a release is checked.
- [#697](https://github.com/Nimblesite/osprey/issues/697): flaky LSP cross-file hover test under parallel load.
- [#348](https://github.com/Nimblesite/osprey/issues/348) → [#456](https://github.com/Nimblesite/osprey/issues/456).
- [#386](https://github.com/Nimblesite/osprey/issues/386), [#487](https://github.com/Nimblesite/osprey/issues/487).

**State, 15 December 2026.** Verified and closed on v0.42.0: `#197`, `#198`, `#199`, `#200`, `#204`, `#215`, `#220`, `#225`, `#226`, `#232`, `#521`, `#526`, `#560`, `#571`, `#572`, `#576`, `#578`, `#582`, `#583`. Still open work: [#349](https://github.com/Nimblesite/osprey/issues/349) (one file, a Deslop depth limit), [#573](https://github.com/Nimblesite/osprey/issues/573), [#348](https://github.com/Nimblesite/osprey/issues/348), [#386](https://github.com/Nimblesite/osprey/issues/386), [#487](https://github.com/Nimblesite/osprey/issues/487). Outside this repository: [#456](https://github.com/Nimblesite/osprey/issues/456) (osprey-native `ios.sh`).

### 4. Errors on the right line

[#455](https://github.com/Nimblesite/osprey/issues/455) (showstopper) → [#513](https://github.com/Nimblesite/osprey/issues/513), [#402](https://github.com/Nimblesite/osprey/issues/402). Then checker and code generation agreeing: [#669](https://github.com/Nimblesite/osprey/issues/669), [#661](https://github.com/Nimblesite/osprey/issues/661), [#670](https://github.com/Nimblesite/osprey/issues/670), [#694](https://github.com/Nimblesite/osprey/issues/694), [#631](https://github.com/Nimblesite/osprey/issues/631), [#574](https://github.com/Nimblesite/osprey/issues/574), [#595](https://github.com/Nimblesite/osprey/issues/595), [#371](https://github.com/Nimblesite/osprey/issues/371). Then [#345](https://github.com/Nimblesite/osprey/issues/345) → [#465](https://github.com/Nimblesite/osprey/issues/465), [#464](https://github.com/Nimblesite/osprey/issues/464), [#647](https://github.com/Nimblesite/osprey/issues/647), [#643](https://github.com/Nimblesite/osprey/issues/643), [#650](https://github.com/Nimblesite/osprey/issues/650), [#652](https://github.com/Nimblesite/osprey/issues/652), [#649](https://github.com/Nimblesite/osprey/issues/649), [#648](https://github.com/Nimblesite/osprey/issues/648), [#433](https://github.com/Nimblesite/osprey/issues/433).

### 5. Editor showstoppers

- **User priority, first:** the Modules view has no context menus on any row ([#602](https://github.com/Nimblesite/osprey/issues/602), [#497](https://github.com/Nimblesite/osprey/issues/497), [#385](https://github.com/Nimblesite/osprey/issues/385)), and its Dependencies group shows "Dependencies unavailable" because `osprey-pkg` refuses `source_roots` the compiler accepts ([osprey-packages#248](https://github.com/Nimblesite/osprey-packages/issues/248)).
- [#344](https://github.com/Nimblesite/osprey/issues/344) (showstopper): native editor focus on macOS.
- Critical, reported on 0.43.0: [#601](https://github.com/Nimblesite/osprey/issues/601) package manager button always fails (waits for #561); [#600](https://github.com/Nimblesite/osprey/issues/600) hover sticks on Loading; [#598](https://github.com/Nimblesite/osprey/issues/598) a broken `osprey.toml` reports nothing; [#611](https://github.com/Nimblesite/osprey/issues/611) `osprey test` and `build` run silently; [#607](https://github.com/Nimblesite/osprey/issues/607) Format Document does nothing on a wrong indent; [#604](https://github.com/Nimblesite/osprey/issues/604) no hover on guarantees; [#696](https://github.com/Nimblesite/osprey/issues/696) hover inside a namespace or module shows `_` holes; [#602](https://github.com/Nimblesite/osprey/issues/602) package rows need Build, Run, Debug and Test.
- [#385](https://github.com/Nimblesite/osprey/issues/385) → [#445](https://github.com/Nimblesite/osprey/issues/445), [#497](https://github.com/Nimblesite/osprey/issues/497), [#597](https://github.com/Nimblesite/osprey/issues/597), [#614](https://github.com/Nimblesite/osprey/issues/614): Modules view. [#384](https://github.com/Nimblesite/osprey/issues/384), [#587](https://github.com/Nimblesite/osprey/issues/587). [#615](https://github.com/Nimblesite/osprey/issues/615): the language server and the bounded suite clash over checker builds.
- [Package registry selection](tooling/package-registry-selection.md): [#479](https://github.com/Nimblesite/osprey/issues/479).
- [Checked examples and tutorials](tooling/checked-examples-and-video-tutorials.md): [#159](https://github.com/Nimblesite/osprey/issues/159). [#429](https://github.com/Nimblesite/osprey/issues/429) is Native's workbench.

### 6. Performance

- [#565](https://github.com/Nimblesite/osprey/issues/565) → runtime [#516](https://github.com/Nimblesite/osprey/issues/516), [#517](https://github.com/Nimblesite/osprey/issues/517), [#511](https://github.com/Nimblesite/osprey/issues/511); code generation [#508](https://github.com/Nimblesite/osprey/issues/508), [#512](https://github.com/Nimblesite/osprey/issues/512). [#397](https://github.com/Nimblesite/osprey/issues/397) global heap lock.
- [#619](https://github.com/Nimblesite/osprey/issues/619) (critical): lists too slow to compare screenshots → [#517](https://github.com/Nimblesite/osprey/issues/517), [#617](https://github.com/Nimblesite/osprey/issues/617), [#618](https://github.com/Nimblesite/osprey/issues/618) and [#516](https://github.com/Nimblesite/osprey/issues/516). [List loops](targets/compile-targets-and-code-generation.md#list-loops-builtin-list-append).
- [The error model's](safety/error-model.md#abort-lowering) performance findings: deadline polling, `--check` latency ([#577](https://github.com/Nimblesite/osprey/issues/577)), timed channels, the Wasm regressions.
- [Proof performance](proofs/proof-performance.md): [#529](https://github.com/Nimblesite/osprey/issues/529).

### 7. Windows

[#519](https://github.com/Nimblesite/osprey/issues/519) → [#493](https://github.com/Nimblesite/osprey/issues/493), [#492](https://github.com/Nimblesite/osprey/issues/492), [#228](https://github.com/Nimblesite/osprey/issues/228). The Windows items of [runtime hardening](safety/memory-safety-and-compile-time-ownership.md#runtime-hardening) (heap ceiling, parent watch) go with them.

### 8. Symbolic bug hunting

[#307](https://github.com/Nimblesite/osprey/issues/307) → [#306](https://github.com/Nimblesite/osprey/issues/306), then make `hunt-corpus` a required check. [#341](https://github.com/Nimblesite/osprey/issues/341), [#567](https://github.com/Nimblesite/osprey/issues/567), [#459](https://github.com/Nimblesite/osprey/issues/459). No KLEE runs on a shared development machine.

### 9. Code generation and overfitting

[#566](https://github.com/Nimblesite/osprey/issues/566) → [#545](https://github.com/Nimblesite/osprey/issues/545) (waits for Dart). Wasm: [#537](https://github.com/Nimblesite/osprey/issues/537).

### 10. Language leftovers

[Patterns, conditionals and flat binding](language/patterns-conditionals-and-flat-binding.md), [matching on type over `any`](language/any-type-matching.md), [Python flavor](flavors/python-flavor-interop-and-flavor-conversion.md) ([#350](https://github.com/Nimblesite/osprey/issues/350), [#342](https://github.com/Nimblesite/osprey/issues/342)), and the collection hardening [#65](https://github.com/Nimblesite/osprey/issues/65) → [#64](https://github.com/Nimblesite/osprey/issues/64) under [#66](https://github.com/Nimblesite/osprey/issues/66).

### 11. Proofs

[#603](https://github.com/Nimblesite/osprey/issues/603) (critical) first: `@bound` guarantees are not enforced across modules; then [#606](https://github.com/Nimblesite/osprey/issues/606) the guarantees docs page (`ff6d8bbc4`, awaits release verification) and [#609](https://github.com/Nimblesite/osprey/issues/609) Lean math sources lack `min`, `max` and rounding.

[Proof performance](proofs/proof-performance.md) next, because slow replay taxes every other proof item. Then [the proof kernel](proofs/proof-kernel-lean-bridge-and-mathlib.md) ([#347](https://github.com/Nimblesite/osprey/issues/347) → [#463](https://github.com/Nimblesite/osprey/issues/463)) and [contracts and verified code](proofs/contracts-and-verified-code.md), which the user authorized despite stabilization mode.

### 12. Targets and GPU

[Compile targets](targets/compile-targets-and-code-generation.md) and [GPU and sized numerics](targets/gpu-and-sized-numerics.md): [#346](https://github.com/Nimblesite/osprey/issues/346).

## Quick wins (`easy` mode)

- [x] [#456](https://github.com/Nimblesite/osprey/issues/456): `scripts/mobile/goldens.mjs` had no caller left here once the iOS host moved to osprey-native; deleted with its test and CI step.

## Parked

New features wait until the user lifts stabilization mode for them: [compile-time metaprogramming](language/compile-time-metaprogramming.md); [the Dart flavor](flavors/dart-flavor.md) ([#518](https://github.com/Nimblesite/osprey/issues/518), [#29](https://github.com/Nimblesite/osprey/issues/29)); new collection surface ([#62](https://github.com/Nimblesite/osprey/issues/62), [#63](https://github.com/Nimblesite/osprey/issues/63)); exponent float literals ([#465](https://github.com/Nimblesite/osprey/issues/465): [the lexical spec](../specs/language/0002-LexicalStructure.md) rejects them); match arms inside brackets ([#464](https://github.com/Nimblesite/osprey/issues/464): [FLAVOR-ML-LAYOUT] suppresses layout there); [#286](https://github.com/Nimblesite/osprey/issues/286), [#469](https://github.com/Nimblesite/osprey/issues/469), [#461](https://github.com/Nimblesite/osprey/issues/461).
