# Backlog map [PLAN-MAP]

This is the order in which Osprey's open plans and issues get worked. [`/choose-work-item`](../../.agents/skills/choose-work-item/SKILL.md) and [`/factory`](../../.agents/skills/factory/SKILL.md) read it first: take the highest workstream that still has unclaimed work, and inside it follow the listed order. The picture of the same issues is [the issue graph](https://www.ospreylang.dev/docs/issue-graph/).

Delete plans after you have proven they are complete
Update this doc every time the set of plans changes

Snapshot: 2026-12-30, v0.51.2 (v0.52.0 stopped before the merge), 297 open issues. Recount with `grep -c '^\s*- \[ \]' docs/plans/*/*.md` and `gh issue list --state open`.

## Rules

- ✅ **Tick items as you work.** The moment an item is done and tested, mark it `- [x]` with its commit SHA, in the same commit as the fix. Work with no plan item gets one first: an issue fixed without a tick is invisible.
- **Ticked items go once a release proves them.** `/verify-release` deletes the items it verified on the released binaries, and a plan when its last item goes; move a rule that code cites into `docs/specs/` first. Git keeps the history.
- **Every open issue belongs to one workstream below.** A new issue gets a line here and in its plan's **Open issues** line in the same change.
- **An item names its cases and a check that fails without them.** "Reuse memory in place" is not an item: list the cases, and for each the check on a compiled program that goes red when the case is missing. The item is ticked when every case passes, so half of it stays open. A fix that recognises the issue's own program is not a fix: the check also runs that program changed in ways that must not matter. [In-place reuse](safety/memory-safety-and-compile-time-ownership.md#in-place-reuse-mem-reuse) is the model, and the reason for this rule.
- **A plan with a few items left is folded into its neighbour**, items word for word, never dropped.
- **Root before leaves.** Where an issue has sub-issues or blocks another, the root is listed first: fixing it usually closes the rest.
- Issues close only through `/verify-release`, on the released binaries.

## Plans in the split repositories [PLAN-MAP-SPLIT]

These products moved to their own repositories ([REPO-SPLIT]) and keep their plans there. Their backlogs carry the same weight as this one: a canary or circuit-breaker item here ([#561](https://github.com/Nimblesite/osprey/issues/561)) is usually closed by work in one of them.

- [Osprey Native](https://github.com/Nimblesite/osprey-native/blob/main/docs/plans/README.md): native apps, FerroUI and the shared-memory hosts, design systems, the proof workbench.
- [Perception](https://github.com/Nimblesite/perception/tree/main/docs/plans): the synth, Studio, Orchestra and devices.
- [Package manager](https://github.com/Nimblesite/osprey-packages/tree/main/docs/plans): `osprey-pkg`, the registry and hosted publishing.
- [Osprey AI](https://github.com/Nimblesite/osprey-ai/blob/main/docs/plans/README.md): Python ports and the local coding model.
- [Osprey Flutter](https://github.com/Nimblesite/flosprey/blob/main/docs/plans/README.md): the Flutter port and its example apps.
- [Showcase examples](https://github.com/Nimblesite/osprey-examples/blob/main/docs/plans/README.md): the example apps run as canaries here.

## Confirmed bugs, worst first [PLAN-MAP-BUGS]

Take the first open one before anything in the table below. Each was run on 29 releases from 0.4.0 to 0.51.2 and on `main` on 26 December 2026. The first six, and #946, were found on 27 December and run on 0.51.2 and a few older releases only. A newly confirmed bug gets its issue and its line here at once.

**Open.** None is a regression: no release got them right.

0. 🛑 **[Finish the release](delivery/finish-the-release.md)**: all that is left of v0.52.0, before anything else on this page. First in it, two bugs: 🔴 [#995](https://github.com/Nimblesite/osprey/issues/995) a value read as another type, and [#992](https://github.com/Nimblesite/osprey/issues/992) a result that was ready in time is lost.
1. 🚨 [#1003](https://github.com/Nimblesite/osprey/issues/1003) **any error stops everything.** First because it hides every other error here: a file or a test in a project with an error still ran, and passed. Fixed on `fix/release-blockers`: [COMPILER-RED-FILE], [TESTING-RED-STOPS]. Closes once the release is checked.
2. [#926](https://github.com/Nimblesite/osprey/issues/926) bytes piped to standard input cannot be read.
3. [#930](https://github.com/Nimblesite/osprey/issues/930) a match arm that can never run is accepted when the match is flat, such as a second `true`. No value is lost.
4. [#936](https://github.com/Nimblesite/osprey/issues/936) a function with hundreds of statements, or a match with hundreds of arms, takes minutes to compile. Under ARC it also keeps every temporary until it ends.

**Fixed on `feat/overwatch-and-proof-kernel`, not released.** Each closes once a release is checked. 🚧 That branch does not merge while a regression is open.

- **Builds:** 🔴 [#954](https://github.com/Nimblesite/osprey/issues/954) a compiler run inside an Osprey checkout links that checkout's runtime · [#955](https://github.com/Nimblesite/osprey/issues/955) two builds of the same program differ · 🔴 [#916](https://github.com/Nimblesite/osprey/issues/916) a second name for a builtin passes `--check` and does not build, or is refused
- **Proof kernel:** 🔴 [#946](https://github.com/Nimblesite/osprey/issues/946) it accepted a proof of False with no axioms, because it compared universe levels as text (0.38.0 to 0.51.2). No theorem in the repository is known to rest on it: Lean checks each one first and refuses the trick. · 🔴 [#948](https://github.com/Nimblesite/osprey/issues/948) a Lean definition named `satSub` took over the call that writes the least `int`, so generated Osprey answered differently from the Lean it came from (0.50.0 to 0.51.2); every builtin the generator writes is now tried against a definition, a parameter and a `let`.
- **Regressions:** 🔴 [#894](https://github.com/Nimblesite/osprey/issues/894) ARC frees a value that has a second name while it is still used (`m = m` worked up to 0.48.0, a name given in one arm up to 0.20.0) · 🔴 [#931](https://github.com/Nimblesite/osprey/issues/931) under ARC, `mapList` over a range list with a function that returns a `Result` of a number reads freed memory (right up to 0.48.0) · [#924](https://github.com/Nimblesite/osprey/issues/924) Dart: `[...b.l, b.up(3)]` reads the list after `b.up` changed it (wrong only on that branch) · [#927](https://github.com/Nimblesite/osprey/issues/927) `input()` makes one system call for each byte (fast up to 0.15.0).
- **Memory safety, never right:** 🔴 [#960](https://github.com/Nimblesite/osprey/issues/960) a bare value where a type parameter is a `Result`, such as `listAppend([half(1)], 5)`, was read as an address and crashed · 🔴 [#953](https://github.com/Nimblesite/osprey/issues/953) an empty reserved list stayed writable after it was shared (found through the C runtime, no Osprey program known) · 🔴 [#917](https://github.com/Nimblesite/osprey/issues/917) a match arm's type is believed without a check · 🔴 [#935](https://github.com/Nimblesite/osprey/issues/935) a `List<any>` and a `List<string>` that meet are taken for each other · 🔴 [#941](https://github.com/Nimblesite/osprey/issues/941) a match on a plain `None`, or an `Error` inside another value · 🔴 [#937](https://github.com/Nimblesite/osprey/issues/937) a fault or an abort in a handler's arm goes to the wrong handler or `try` · 🔴 [#918](https://github.com/Nimblesite/osprey/issues/918) Dart: a map literal that holds a number and a list. · 🔴 [#947](https://github.com/Nimblesite/osprey/issues/947) [#952](https://github.com/Nimblesite/osprey/issues/952) a program crashed or printed `(null)` when memory ran out; it now stops with status 71 and names the refused operation
- **Wrong or missing results, never right:** [#942](https://github.com/Nimblesite/osprey/issues/942) a name bound to `[]`, `Map()` or a bare `Error` does not build · [#933](https://github.com/Nimblesite/osprey/issues/933) a list or map takes a `Result` only from a literal · 🔴 [#938](https://github.com/Nimblesite/osprey/issues/938) an abort in an arm that a spawned fiber runs stops the program (the checker now refuses it) · 🔴 [#939](https://github.com/Nimblesite/osprey/issues/939) a `finally` is skipped once a fiber's deadline has passed · 🔴 [#940](https://github.com/Nimblesite/osprey/issues/940) `spawn(deadline:)` never ends a loop inside a `control once` handler · 🔴 [#919](https://github.com/Nimblesite/osprey/issues/919) Dart: writes in a block that also declares a variable are lost · 🔴 [#920](https://github.com/Nimblesite/osprey/issues/920) `Error(Low) => …` also takes every other error · 🔴 [#921](https://github.com/Nimblesite/osprey/issues/921) endless recursion through a `Success` arm is accepted · 🔴 [#928](https://github.com/Nimblesite/osprey/issues/928) a pipeline that ends in `toList` hides its faults and effects · 🔴 [#932](https://github.com/Nimblesite/osprey/issues/932) a function handed to `spawnProcess` or to C stops with `unhandled effect` · [#923](https://github.com/Nimblesite/osprey/issues/923) Dart: `b.n -= (i = b.up(2))` reads the old value too late · [#922](https://github.com/Nimblesite/osprey/issues/922) the compiler overflows its stack on a type that holds a function taking the same type · [#925](https://github.com/Nimblesite/osprey/issues/925) a generic function named as a callback over a list of functions does not link · [#929](https://github.com/Nimblesite/osprey/issues/929) `[] | [_, ..._]` is refused · [#934](https://github.com/Nimblesite/osprey/issues/934) `use _ <- f(a)` leaves the value readable as `_`. · 🔴 [#950](https://github.com/Nimblesite/osprey/issues/950) `jsonGet`, `env`, `input` and the HTTP reads gave the reason of another failure when memory ran out · 🔴 [#949](https://github.com/Nimblesite/osprey/issues/949) a `select` inside `finally` ignored a ready message after the deadline · 🔴 [#951](https://github.com/Nimblesite/osprey/issues/951) `mediaRender` returned an empty string on failure, now an `Error` with the reason

## Order of attack

| # | Workstream | Why it comes here | Plan | Factory scope |
| --- | --- | --- | --- | --- |
| 🛑 | [Finish the release](delivery/finish-the-release.md) | Everything the release agents had left on 30 December 2026. The release waits for it | [finish the release](delivery/finish-the-release.md) | |
| 0 | [Osprey proves its own code](proofs/proof-kernel-lean-bridge-and-mathlib.md#osprey-proves-its-own-code-proof-self) | User priority: we depend on Lean until it can ([#956](https://github.com/Nimblesite/osprey/issues/956)) | [proof kernel](proofs/proof-kernel-lean-bridge-and-mathlib.md#osprey-proves-its-own-code-proof-self) | `/factory 8 hard docs/plans/proofs/proof-kernel-lean-bridge-and-mathlib.md#osprey-proves-its-own-code-proof-self` |
| 1 | [Circuit breaker](#1-circuit-breaker) | CI proves nothing about three products; four other plans wait on it | [packages and split repositories](delivery/packages-and-split-repositories.md) | `/factory 4 hard #561` |
| 2 | [Memory safety and soundness](#2-memory-safety-and-soundness) | Use-after-free, escapes and crashes beat everything (AGENTS.md) | [safety/](safety/) | `/factory 4 hard docs/plans/safety/memory-safety-and-compile-time-ownership.md` |
| 2a | [In-place memory reuse](#2a-in-place-memory-reuse) | Overdue, user priority: ARC frees a block and allocates the same block again on every record, union and list step | [memory safety](safety/memory-safety-and-compile-time-ownership.md#in-place-reuse-mem-reuse) | `/factory 8 hard docs/plans/safety/memory-safety-and-compile-time-ownership.md#in-place-reuse-mem-reuse` |
| 3 | [Builtins under another name](#3-builtins-under-another-name) | Done on `feat/overwatch-and-proof-kernel` (`4ed878c1`), not released | [diagnostics and language gaps](language/diagnostics-and-language-gaps.md#2-the-checker-and-code-generation-agree) | |
| 4 | [Gates that tell the truth](#4-gates-that-tell-the-truth) | Every later fix is only as proven as CI is honest | [CI reliability](delivery/ci-reliability.md) | `/factory 4 hard docs/plans/delivery/ci-reliability.md` |
| 4a | [Automatic contract solving](#4a-automatic-contract-solving) | User priority: people only use contracts that need no extra work | [contracts and verified code](proofs/contracts-and-verified-code.md#automatic-solving-first-verify-provers-auto) | `/factory 4 hard docs/plans/proofs/contracts-and-verified-code.md#automatic-solving-first-verify-provers-auto` |
| 4b | [Multicore](#4b-multicore) | User priority: fibers that build values run slower on four cores than on one | [effects and structured concurrency](safety/algebraic-effects-and-structured-concurrency.md#multicore-concurrency-multicore) | `/factory 8 hard docs/plans/safety/algebraic-effects-and-structured-concurrency.md#multicore-concurrency-multicore` |
| 4c | [Mutation testing](tooling/mutation-testing.md) | User priority: one tool that breaks code and shows whether unit tests and proofs notice. A stub, research first | [mutation testing](tooling/mutation-testing.md) | `/factory 2 hard docs/plans/tooling/mutation-testing.md` |
| 5 | [Errors on the right line](#5-errors-on-the-right-line) | One root cause behind a showstopper and its sub-issues | [diagnostics and language gaps](language/diagnostics-and-language-gaps.md) | `/factory 4 hard docs/plans/language/diagnostics-and-language-gaps.md` |
| 6 | [Editor showstoppers](#6-editor-showstoppers) | What a new user meets first | [debugger, profiler and module explorer](tooling/debugger-profiler-and-module-explorer.md) | `/factory 3 hard #344 #385` |
| 7 | [Performance](#7-performance) | Real-time audio and `--check` cost | [error model](safety/error-model.md), [compile targets](targets/compile-targets-and-code-generation.md) | `/factory 4 hard #565` |
| 8 | [Windows](#8-windows) | A whole platform without shell-free builtins | [compile targets](targets/compile-targets-and-code-generation.md) | `/factory 3 hard #519` |
| 9 | [Symbolic bug hunting](#9-symbolic-bug-hunting) | The hunt gate cannot be required until it completes | [memory safety](safety/memory-safety-and-compile-time-ownership.md#symbolic-bug-hunting) | `/factory 3 hard #307 #306 #341 #567` |
| 10 | [Code generation and overfitting](#10-code-generation-and-overfitting) | Programs that pass `--check` and fail to build | [compile targets](targets/compile-targets-and-code-generation.md) | `/factory 3 hard #566` |
| 11 | [Language leftovers](#11-language-leftovers) | Small plans that only need finishing | [language/](language/) | `/factory 2 easy docs/plans/language/patterns-conditionals-and-flat-binding.md` |
| 12 | [Proofs](#12-proofs) | Nothing in the compiler, the emitted IR or the runtime counts as proven yet | [proofs/](proofs/) | `/factory 4 hard docs/plans/proofs/contracts-and-verified-code.md#critical-projects-first-the-ir-the-compiler-emits` |
| 13 | [Targets and GPU](#13-targets-and-gpu) | The largest backlog, lowest urgency | [targets/](targets/) | `/factory 4 hard docs/plans/targets/gpu-and-sized-numerics.md` |
| 14 | [Later guarantees and targets](#14-later-guarantees-and-targets) | Wanted by the user, after everything above; never at the cost of structural typing | [contracts and verified code](proofs/contracts-and-verified-code.md#phase-8-units-secrets-and-costs-verify-later), [targets/](targets/) | `/factory 4 hard docs/plans/proofs/contracts-and-verified-code.md#phase-8-units-secrets-and-costs-verify-later` |
| — | [Parked](#parked) | New features; stabilization mode | | |

Issue arrows: `A → B` means A blocks B or B is A's sub-issue, so do A first.

### 1. Circuit breaker

[#561](https://github.com/Nimblesite/osprey/issues/561) (showstopper). The error model shipped, so Native, Perception and osprey-packages can migrate; each fix lands on that repository's `main` first. Closing it unblocks: the canaries, the workbench in the VSIX (4 items), the split-repository leftovers (5 items), the Tally program gate and publishing every package. Also here: [#501](https://github.com/Nimblesite/osprey/issues/501), [#370](https://github.com/Nimblesite/osprey/issues/370), [#528](https://github.com/Nimblesite/osprey/issues/528), [#426](https://github.com/Nimblesite/osprey/issues/426).

**State, 25 December 2026.** Back in CI on `feat/overwatch-and-proof-kernel`: the four Rust tests skipped since the breaker run in their own job (`test-downstream-rust`), and the package manager has its own split canary (client, registry server and 367 of its tests, [REPO-SPLIT-CANARY-PACKAGES]). Every split canary and every app smoke canary (Linux, macOS, Windows) passed in CI on that branch at `38198e11`: osprey-ai 40, flosprey 24, osprey-examples 140, osprey-packages 367, osprey-native 36. Still out: the workbench in the VSIX (waits for `@osprey/workbench` on the new error model) and the Tally program gate.

### 2. Memory safety and soundness

🛑 **Contracts that do not hold come first.** A contract the checker ignores, or passes when it is broken, is a soundness hole: the author reads a guarantee that nothing enforces. Items are in [contracts and verified code](proofs/contracts-and-verified-code.md#no-silent-contracts-verify-no-silent).

- [#851](https://github.com/Nimblesite/osprey/issues/851) a `resume` inside `try (...) ?:` escaped `@ensures`, so an out-of-range answer passed `--check`. Fixed on `main`; closes once a release is checked.
- [#850](https://github.com/Nimblesite/osprey/issues/850) → [#849](https://github.com/Nimblesite/osprey/issues/849) a misspelled contract word, or a contract line in a doc or block comment, was silently ignored. Fixed on `main`; closes once a release is checked.
- [#828](https://github.com/Nimblesite/osprey/issues/828) a contract line in a module with no `types=` header was silently ignored. It is now one warning a module. Making it an error waits for Perception, where 486 such lines in 84 files name no discipline.
- [#866](https://github.com/Nimblesite/osprey/issues/866) under ARC, a value read twice in an inlined lambda was freed at its first read, which crashed the proof workbench. Fixed on `main` except for a lambda applied where it is written, which is fixed on `feat/overwatch-and-proof-kernel`; stays open until that release is checked.
- [#858](https://github.com/Nimblesite/osprey/issues/858) Dart flavor: a sealed or generic class's constructor silently dropped its initializer list. Fixed on `main`; closes once a release is checked. So are [#865](https://github.com/Nimblesite/osprey/issues/865) (a local assigned after its declaration), [#870](https://github.com/Nimblesite/osprey/issues/870) (a closure written in a constructor call that writes a local; four other forms are still refused) a field written in a constructor's body (the write was lost, in 0.51.2 too), and four of the five warnings of [#861](https://github.com/Nimblesite/osprey/issues/861). Fixed on the branch: [#873](https://github.com/Nimblesite/osprey/issues/873) a `late int` read too early throws, and [#908](https://github.com/Nimblesite/osprey/issues/908) a local `late` runs its initializer at its first read. Still open: [#875](https://github.com/Nimblesite/osprey/issues/875) a constructor body in a generic class is refused (it was silently dropped), and [#872](https://github.com/Nimblesite/osprey/issues/872) `super(x)` to a constructor that computes its fields is refused. Three silent wrong answers are open: [#963](https://github.com/Nimblesite/osprey/issues/963) `map`, `where` and `sync*` run all of their code at once, [#962](https://github.com/Nimblesite/osprey/issues/962) a `late` field runs its initializer when the object is made, and [#909](https://github.com/Nimblesite/osprey/issues/909) a set, or a whole `num`, held as `Object` prints another text than Dart's.

Then, in this order:

1. [#355](https://github.com/Nimblesite/osprey/issues/355) store writes escape through symlinks: fixed in both hosts, needs only a Windows run of the WinUI host. [#575](https://github.com/Nimblesite/osprey/issues/575) sandbox defaults to allow_all: needs the owner's decision on the default (deny for which code, with what opt-out) before any code.
2. [#356](https://github.com/Nimblesite/osprey/issues/356) → [#368](https://github.com/Nimblesite/osprey/issues/368) Windows GC roots.
3. [The error model's](safety/error-model.md) open safety items: runtime exit paths ([FAILURE-EXPLICIT]), [ERR-FIBER], [EFFECTS-FIBER-PERFORM], [EFFECTS-INSTANCE] forwarding and reassigned callable cells. [#353](https://github.com/Nimblesite/osprey/issues/353).
4. [Ownership analysis and runtime hardening](safety/memory-safety-and-compile-time-ownership.md).
5. [Effects and structured concurrency](safety/algebraic-effects-and-structured-concurrency.md): [#402](https://github.com/Nimblesite/osprey/issues/402), [#346](https://github.com/Nimblesite/osprey/issues/346).

### 2a. In-place memory reuse

🛑 **Overdue.** Reuse is the second half of the design Osprey's ARC follows, and only list and map loops have it. [In-place reuse](safety/memory-safety-and-compile-time-ownership.md#in-place-reuse-mem-reuse) lists ten steps in order, and the [table of cases](../specs/compiler/0018-MemoryManagement.md#what-must-be-reused-mem-reuse-shapes) says how many blocks each may take. Root: [#806](https://github.com/Nimblesite/osprey/issues/806). It finishes the memory backend Osprey already ships, so stabilization mode does not hold it back, and a step too large for one session is split and continued, never parked. The workstream is empty when every row of the table is at its required figure in CI.

### 3. Builtins under another name

[#916](https://github.com/Nimblesite/osprey/issues/916): fixed on `feat/overwatch-and-proof-kernel` (`4ed878c1`, [BUILTIN-VALUES](../specs/runtime/0012-Built-InFunctions.md#built-ins-as-values--builtin-values)); closes once a release is checked.

### 4. Gates that tell the truth

- [#573](https://github.com/Nimblesite/osprey/issues/573) coverage floors; [#813](https://github.com/Nimblesite/osprey/issues/813) every project below 95% test coverage, tracked as [CPP.2 in contracts and verified code](proofs/contracts-and-verified-code.md#coverage-per-project-coverage-per-project).
- [#349](https://github.com/Nimblesite/osprey/issues/349): every row resolved or obsolete under Deslop 0.53.2 on 18 December 2026; closes once a release is checked.
- [#697](https://github.com/Nimblesite/osprey/issues/697): flaky LSP cross-file hover test under parallel load.
- [#348](https://github.com/Nimblesite/osprey/issues/348) CI reliability and cost.
- [#386](https://github.com/Nimblesite/osprey/issues/386), [#487](https://github.com/Nimblesite/osprey/issues/487).

### 4a. Automatic contract solving

**User priority.** An author writes `@requires` and `@ensures`; the checker does the rest and the kernel has the last word. [#832](https://github.com/Nimblesite/osprey/issues/832) contracts that relate two values → the automatic solver ([4.10](proofs/contracts-and-verified-code.md#automatic-solving-first-verify-provers-auto)) → [#831](https://github.com/Nimblesite/osprey/issues/831) no overflow check where the range is known. It needs nothing from the larger work in [section 12](#12-proofs). The verified list index ([#826](https://github.com/Nimblesite/osprey/issues/826)) builds on it.

### 4b. Multicore

**User priority, after [memory reuse](#2a-in-place-memory-reuse).** Fibers already run on separate cores, and arithmetic speeds up as it should. Anything that builds a value waits on one lock for the whole heap: [#397](https://github.com/Nimblesite/osprey/issues/397). [Multicore](safety/algebraic-effects-and-structured-concurrency.md#multicore-concurrency-multicore) lists eight steps, starting with a CI count of how often a program waits. Memory reuse comes first because both rest on knowing that a value has one owner, and reuse removes most of the allocations that wait today.

### 5. Errors on the right line

[#455](https://github.com/Nimblesite/osprey/issues/455) (showstopper) → [#513](https://github.com/Nimblesite/osprey/issues/513), [#402](https://github.com/Nimblesite/osprey/issues/402). What is left of all three is one change: `Expr::Call` and the other 23 expression variants carry no position, so an error found at a call lands on its statement. [#402](https://github.com/Nimblesite/osprey/issues/402)'s method chain is charged its effects on `feat/overwatch-and-proof-kernel`; its error still names the statement that reaches the call. #513's message now names the parameter, the function and the line for a condition, a written `match` on `true` or `false`, a named argument and a parameter handed on through other functions; it still sits on the calling statement. Then checker and code generation agreeing: [#661](https://github.com/Nimblesite/osprey/issues/661), [#574](https://github.com/Nimblesite/osprey/issues/574), [#595](https://github.com/Nimblesite/osprey/issues/595), [#371](https://github.com/Nimblesite/osprey/issues/371). Then [#345](https://github.com/Nimblesite/osprey/issues/345) → [#465](https://github.com/Nimblesite/osprey/issues/465), [#464](https://github.com/Nimblesite/osprey/issues/464), [#647](https://github.com/Nimblesite/osprey/issues/647), [#650](https://github.com/Nimblesite/osprey/issues/650), [#648](https://github.com/Nimblesite/osprey/issues/648), [#433](https://github.com/Nimblesite/osprey/issues/433).

### 6. Editor showstoppers

- **User priority, first:** [#794](https://github.com/Nimblesite/osprey/issues/794) Modules view refuses to open the dependency sources it lists ("outside this workspace" error toasts). Modules view remaining dependency drill-in and package actions ([#497](https://github.com/Nimblesite/osprey/issues/497), [#385](https://github.com/Nimblesite/osprey/issues/385)), and its Dependencies group shows "Dependencies unavailable" because `osprey-pkg` refuses `source_roots` the compiler accepts ([osprey-packages#248](https://github.com/Nimblesite/osprey-packages/issues/248)).
- [#344](https://github.com/Nimblesite/osprey/issues/344) (showstopper): native editor focus on macOS.
- Critical, reported on 0.43.0: [#601](https://github.com/Nimblesite/osprey/issues/601) package manager button always fails (waits for #561); [#600](https://github.com/Nimblesite/osprey/issues/600) declaration hover without whole-project wait; [#598](https://github.com/Nimblesite/osprey/issues/598) unknown `osprey.toml` keys; [#611](https://github.com/Nimblesite/osprey/issues/611) `osprey test` and `build` run silently; [#607](https://github.com/Nimblesite/osprey/issues/607) remaining ML wrong-indent format cases; [#604](https://github.com/Nimblesite/osprey/issues/604) remaining guarantee hover cases.
- [#385](https://github.com/Nimblesite/osprey/issues/385) → [#445](https://github.com/Nimblesite/osprey/issues/445), [#497](https://github.com/Nimblesite/osprey/issues/497): Modules view. [#384](https://github.com/Nimblesite/osprey/issues/384), [#587](https://github.com/Nimblesite/osprey/issues/587). [#615](https://github.com/Nimblesite/osprey/issues/615): the language server and the bounded suite clash over checker builds.
- [Package registry selection](tooling/package-registry-selection.md): [#479](https://github.com/Nimblesite/osprey/issues/479).
- [Deezl's languages](tooling/deezl-languages.md), low priority: [#999](https://github.com/Nimblesite/osprey/issues/999), [#1000](https://github.com/Nimblesite/osprey/issues/1000), [#1001](https://github.com/Nimblesite/osprey/issues/1001), [#1002](https://github.com/Nimblesite/osprey/issues/1002).
- [Checked examples and tutorials](tooling/checked-examples-and-video-tutorials.md): [#159](https://github.com/Nimblesite/osprey/issues/159). [#429](https://github.com/Nimblesite/osprey/issues/429) is Native's workbench.

### 7. Performance

- [#565](https://github.com/Nimblesite/osprey/issues/565) real-time audio performance. The global heap lock is in [Multicore](#4b-multicore).
- [#619](https://github.com/Nimblesite/osprey/issues/619) (critical): switch Osprey Native screenshot comparison from Rust to Osprey (all compiler/runtime causes closed in v0.48.0). [List loops](targets/compile-targets-and-code-generation.md#list-loops-builtin-list-append).
- [The error model's](safety/error-model.md#abort-lowering) performance findings: deadline polling, `--check` latency ([#577](https://github.com/Nimblesite/osprey/issues/577)), timed channels, the Wasm regressions.
- [Proof performance](proofs/proof-performance.md): [#529](https://github.com/Nimblesite/osprey/issues/529).

### 8. Windows

[#519](https://github.com/Nimblesite/osprey/issues/519) → [#493](https://github.com/Nimblesite/osprey/issues/493), [#492](https://github.com/Nimblesite/osprey/issues/492), [#228](https://github.com/Nimblesite/osprey/issues/228). The Windows items of [runtime hardening](safety/memory-safety-and-compile-time-ownership.md#runtime-hardening) (heap ceiling, parent watch) go with them.

### 9. Symbolic bug hunting

[#307](https://github.com/Nimblesite/osprey/issues/307) → [#306](https://github.com/Nimblesite/osprey/issues/306), then make `hunt-corpus` a required check. [#341](https://github.com/Nimblesite/osprey/issues/341), [#567](https://github.com/Nimblesite/osprey/issues/567), [#459](https://github.com/Nimblesite/osprey/issues/459). No KLEE runs on a shared development machine.

### 10. Code generation and overfitting

[#566](https://github.com/Nimblesite/osprey/issues/566) → [#545](https://github.com/Nimblesite/osprey/issues/545) (waits for Dart). [#595](https://github.com/Nimblesite/osprey/issues/595) a curried function that calls itself in tail position exhausts the stack: needs an uncurried worker the checker and code generator both know, not a patch in the tail-call pass. Wasm: [#537](https://github.com/Nimblesite/osprey/issues/537), [#823](https://github.com/Nimblesite/osprey/issues/823) `tail_call_behind_logic` exhausts the Wasm call stack under wasmtime.

[#958](https://github.com/Nimblesite/osprey/issues/958) 🛑 [Overwatch](tooling/overwatch.md) ([spec](../specs/tooling/Overwatch.md)) is broken and out of CI: it flags clean functions as overfitted. It is meant to find functions that recognise the inputs of their own tests. Vectors, the tests that are near and the judge's place are built; open are the corpus of real code that measures it, the comparison with the reference tool, the first mechanical proof on an AST and a key for the judge.

Every lowering added or changed here lands with its `ir_lean` proof in the same PR ([CPP.5](proofs/contracts-and-verified-code.md#critical-projects-first-the-ir-the-compiler-emits)).

### 11. Language leftovers

[Patterns, conditionals and flat binding](language/patterns-conditionals-and-flat-binding.md), [matching on type over `any`](language/any-type-matching.md), [Python flavor](flavors/python-flavor-interop-and-flavor-conversion.md) ([#350](https://github.com/Nimblesite/osprey/issues/350), [#342](https://github.com/Nimblesite/osprey/issues/342)), the [Dart flavor](flavors/dart-flavor.md) ([#886](https://github.com/Nimblesite/osprey/issues/886) and five cases of [#888](https://github.com/Nimblesite/osprey/issues/888) fixed on `feat/overwatch-and-proof-kernel`, three open in #888; 🛑 [#892](https://github.com/Nimblesite/osprey/issues/892) a class's own `cancel`, `complete` or `compareTo` is silently replaced by the core stand-in and the program prints wrong numbers: needs Flosprey's full suite on the candidate compiler; [#784](https://github.com/Nimblesite/osprey/issues/784) map order, fixed there too), the [Clojure flavor](flavors/clojure-flavor.md), and the collection hardening [#65](https://github.com/Nimblesite/osprey/issues/65) → [#64](https://github.com/Nimblesite/osprey/issues/64) under [#66](https://github.com/Nimblesite/osprey/issues/66).

### 12. Proofs

[#603](https://github.com/Nimblesite/osprey/issues/603) (critical) first: the remaining `@bound` work: record, list and length bounds, loose-bound warnings and publishing `@osprey/bounded`. Calls across modules have been checked since v0.51.0. Per-project figures in `coverage-thresholds.json` ([COVERAGE-PER-PROJECT]) drive [#814](https://github.com/Nimblesite/osprey/issues/814) (every eligible project to 30% proved) and [#815](https://github.com/Nimblesite/osprey/issues/815) (compile-time guarantee opportunities), items CPP.3 and CPP.4 of [contracts and verified code](proofs/contracts-and-verified-code.md#coverage-per-project-coverage-per-project).

**Critical projects first ([CPP.5 to CPP.10](proofs/contracts-and-verified-code.md#critical-projects-first-the-ir-the-compiler-emits)):** every codegen pass lands with its IR proof, then emitted IR measured over the whole test corpus, ownership IR to 60%, the C runtime memory core to 30%, a Rust proof path for `osprey-types` and `osprey-codegen`, and `@osprey/ir_lean` proving its own translation. **In the record ([`coverage-thresholds.json`](../../coverage-thresholds.json)), only code generated from Lean counts as proven: some lines of the compiler and some functions of the C runtime. No emitted IR counts** ([the rule](../../AGENTS.md#-proofs)). Existing theorems about compiled code are explanatory.

[Proof performance](proofs/proof-performance.md) next, because slow replay taxes every other proof item. Then [the proof kernel](proofs/proof-kernel-lean-bridge-and-mathlib.md) ([#347](https://github.com/Nimblesite/osprey/issues/347) → [#463](https://github.com/Nimblesite/osprey/issues/463)) and [contracts and verified code](proofs/contracts-and-verified-code.md), which the user authorized despite stabilization mode. Its [automatic solver](#4a-automatic-contract-solving) comes much earlier; after that, its first end-to-end target is a verified list index ([#826](https://github.com/Nimblesite/osprey/issues/826)).

### 13. Targets and GPU

[Compile targets](targets/compile-targets-and-code-generation.md), [GPU and sized numerics](targets/gpu-and-sized-numerics.md) ([#346](https://github.com/Nimblesite/osprey/issues/346)), and (parked behind stabilization) [soft-coded IR and verified multi-target emitters](targets/soft-coded-ir-and-verified-emitters.md) ([spec](../specs/compiler/SoftCodedIR.md)).

### 14. Later guarantees and targets

The user wants these five after everything above, in this order:

1. [Units of measure](proofs/contracts-and-verified-code.md#phase-8-units-secrets-and-costs-verify-later) (8.1).
2. [Secrets that do not leak through timing](proofs/contracts-and-verified-code.md#phase-8-units-secrets-and-costs-verify-later) (8.2).
3. [Complexity costs](proofs/contracts-and-verified-code.md#phase-8-units-secrets-and-costs-verify-later) (8.3).
4. [Automatic differentiation](targets/gpu-and-sized-numerics.md#gpu-computation-and-graphics-backends).
5. [FPGA circuits](targets/compile-targets-and-code-generation.md#targets-outside-this-repository-target-external).

🛑 **Correct by construction.** Each is generated from its one Lean definition. A part that can't be generated yet stays hand written: tests cover it, the item says why it is not generated, and it adds nothing to the formal verification score.

🛑 **None of them may touch structural typing.** They add no kind of type, no subtyping and no exception to how types are compared ([TYPES-DISCIPLINE-STRUCTURAL](../specs/language/0050-TypeDisciplines.md#the-existing-language-is-untouched-types-discipline-no-harm)). Each item says what fits that rule and what does not. What does not fit is not built.

## Parked

New features wait until the user lifts stabilization mode for them: [compile-time metaprogramming](language/compile-time-metaprogramming.md) and its Level-1c backend extension [soft-coded IR and verified multi-target emitters](targets/soft-coded-ir-and-verified-emitters.md) ([spec](../specs/compiler/SoftCodedIR.md)); [traits and container traits](language/traits.md) (proposal: `trait`/`impl` on the effects machinery); [the Dart flavor](flavors/dart-flavor.md) ([#518](https://github.com/Nimblesite/osprey/issues/518), [#29](https://github.com/Nimblesite/osprey/issues/29)); new collection surface ([#62](https://github.com/Nimblesite/osprey/issues/62), [#63](https://github.com/Nimblesite/osprey/issues/63)); exponent float literals ([#465](https://github.com/Nimblesite/osprey/issues/465): [the lexical spec](../specs/language/0002-LexicalStructure.md) rejects them); match arms inside brackets ([#464](https://github.com/Nimblesite/osprey/issues/464): [FLAVOR-ML-LAYOUT] suppresses layout there); [#286](https://github.com/Nimblesite/osprey/issues/286), [#469](https://github.com/Nimblesite/osprey/issues/469), [#461](https://github.com/Nimblesite/osprey/issues/461).

Last of all, behind everything above: the [gancemaxx flavor](flavors/gancemaxx-flavor.md) ([spec](../specs/language/0060-GancemaxxFlavorSyntax.md)). No compiler work starts on it without the user's go-ahead.
