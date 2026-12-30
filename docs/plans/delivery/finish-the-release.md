# Finish the release

**Open issues:** [#995](https://github.com/Nimblesite/osprey/issues/995) a value read as another type · [#992](https://github.com/Nimblesite/osprey/issues/992) a result that was ready in time is lost · the others in [Issues without a plan](#issues-without-a-plan).

The release is stopped: nothing merged, nothing tagged. This page is everything that the agents had left on 30 December 2026. Work goes on locally, top to bottom. Tick an item with its commit, in the same commit.

- **Branch:** `fix/release-blockers`, [PR 970](https://github.com/Nimblesite/osprey/pull/970). All finished work is on it. Code last changed at `ae7c499f`; later commits are only this plan.
- **Working files:** deleted from the branch. A folder named below without a path is in git history: `git show afeea1638:docs/plans/delivery/handover-files/<folder>/<file>`.
- 🛑 **GitHub starts no job since 30 December 2026, 05:48 UTC:** "your account is locked due to a billing issue". Every job shows as failed within seconds, without a log. The owner has to settle the billing first. The release needs those runners too.
- **No CI run has finished on the newest code.** The last finished one, [52679016570](https://github.com/Nimblesite/osprey/actions/runs/52679016570) on `7c31adc6`, had 11 red jobs. Each cause is fixed on the branch, unproven.
- **Start:** `git switch fix/release-blockers && git fetch --unshallow` if the clone is shallow (the author check needs the whole history), then `make setup build downstream _checkout_examples _runtime`.

## 🛑 The proof gate: no tag before this is done

The owner's order of 30 December 2026. v0.52.0 doesn't go live until the good proofs are back and shown not to be fake. For **each** theorem that is to count, all four, with the evidence written on its line:

1. **It generates the code.** The shipped code is generated from the definition that the theorem is about. Shown by changing that definition: the generated code changes, and the program behaves differently. A proof about a copy or a model counts for nothing. A proof that only reads the emitted IR doesn't pass this gate: it is listed apart, with the reason why its code can't be generated.
2. **The released MutantKit passes it.** 0.5.1 or newer, its released archive with a good checksum. ❌ Its source: nobody clones, copies or builds it.
3. **That MutantKit refuses the fakes.** In the same run, every fake of `fakes/list.txt` is refused by name, for its own reason. One that takes arithmetic to see through can still slip past, so the signers look for that kind themselves.
4. **Two agents sign it** who wrote neither the proof nor its code, each with their own break, words and commit. ❌ Sign for another, ❌ stamp.

**Step A, what the released 0.5.1 said on 30 December 2026:** it refuses all 11 fakes about generated code, each by name. It passes `FakeMirrorProofs` but marks it `restates`, and since `a020240b` our verdict refuses that too. Of our own 321 theorems about generated code it refuses 164, 7 only repeat the code, 108 are steps that name no code, and 42 pass. Each of the 24 Lean sources was broken: 218 of its 234 definitions change the generated code, and for the other 16 the generator refused each change that was more than a name. The generator itself is tested against Lean, not proved.

- [x] The five fakes about emitted code: the released 0.5.1 refuses all five, on the Linux compiler of `b8cedda0`, so all 16 planted fakes are refused.
- [ ] The other emitted proofs, listed apart with the reason. `EmittedHostRules`: three of four pass, `absent_every` leaves the code a choice, so the file counts for nothing yet.
- [ ] `make _test_mutantkit` exits 0 with the released judge.
- **These 15 pass and have two signatures:** `buffer_holds_every_cell`, `compares_as_meant`, `overflow_check_exact`, `zero_check_exact`, `sumFits_iff`, `differenceFits_iff`, `negationFits_iff`, `productFits_iff` (all of FoldMath), `ffi_index_exact`, `ffi_valid_span_iff`, `random_draw_fits`, `win_mode_bits_exact`, `shift_reached`, `cappedProduct_held`, `cutoff_never_wraps`. Still to come: the verdict on the final commit.

**Step C.** Whoever changes a proof can't sign it, so each file has one author and the other two sign. The state of each theorem: run the judge, `docker` image and all, through OspreyClaude2.

| File | Pass, need two signatures | Need an explanation first | Refused: restate without an assumption, or leave out | Author | Signers |
| --- | --- | --- | --- | --- | --- |
| IntervalMath | `cappedSum_held`, `cappedDifference_held`, `sumFits_iff`, `differenceFits_iff`, `productFits_iff` | `least_toInt`, `greatest_toInt`, `quotientKnown_iff` | 29 | OspreyClaude1 | OspreyAntigravity1, OspreyClaude2 |
| WaitRules | `response_gets_its_limit`, `sleeper_wakes_in_time`, `wait_ends_with_its_budget` | `left_value` | 0 | OspreyClaude1 | OspreyAntigravity1, OspreyClaude2 |
| ProcessTable, ListRules | `every_slot_inside_table`, `next_cap_exact`, `slice_bound_inside` | `release_cases`, `release_pending_cases` | 37 | OspreyAntigravity1 | OspreyClaude1, OspreyClaude2 |
| LayoutMath, ModifierRules, CompareCode, IntervalHull | `alignedFits_iff`, `endFits_iff`, `every_broken_rule` | `padding_exact`, `operand_reads`, `operand_text`, `operands_read`, `shift_ends` | 7 | OspreyClaude2 | OspreyClaude1, OspreyAntigravity1 |

**30 December, evening:** all public claims of LayoutMath, IntervalHull, ModifierRules and CompareCode pass 0.5.1 at `05701ab3`: `aligned_is_the_least_multiple`, `fieldEnd_exact`, `both_iff`, `hull_is_least`, `an_overlap_has_a_number`, `shift_reached`, `every_broken_rule`, `compares_as_meant`. The two signatures are missing for all but `shift_reached` and `compares_as_meant`. A claim is refused as "leaves the code a choice" until it says every answer, or a private lemma proves that nothing else meets it (`both_iff_only_low` is an example). Private steps need no explanation and no signature.

- [x] OspreyClaude1 and OspreyAntigravity1 sign those six.
- [ ] A second signature for the seven that OspreyClaude2 signed: the three of WaitRules, `cappedSum_held`, `cappedDifference_held`, `slice_bound_inside`, `every_slot_inside_table`.
- [ ] `sessions.txt` says when each signer was created, looked up by a session that signs nothing (MutantKitClaude1).
- **A session on somebody's computer** signs with its UUID; every commit on a proof or its code ends with `Claude-Session: <id>`, else nobody can sign that file.

- [ ] Step D: `make _mutantkit_verdict` and `make _test_mutantkit` exit 0 on the final commit.

## 1. Before PR 970 merges

### Done, open until the release proves them

- [x] #995, a value read as another type: `096800e1`, reviewed by OspreyAntigravity1. The 54 programs print the right text in the Default and ML flavors and across modules, under gc and arc. Ownership mode refuses them with [MEM-OWNERSHIP-STATIC], and Dart refuses a generic function inside a generic function, as 0.51.2 does. More than 4,000 generated programs: no wrong value and no leak.
- [x] #992, a result that was ready in time: `6f0c6166`, reviewed by OspreyAntigravity1, with `http_server_deadline` for the HTTP handler.

### Signatures and the proof verdict

- [ ] **Run the whole verdict on the final commit.** Never done since the last signatures. `cc40b760`, which signs `negationFits_iff`, `buffer_holds_every_cell` and `shift_reached` again, is on the branch ([row 90](#row-90-high-three-signed-theorems)).
  ```sh
  bash scripts/proof/compiled-proofs.sh --build target/proof/kit   # the newest MutantKit
  make _mutantkit                                                  # every proof; CI splits it with PART=1/9 to 9/9
  make _mutantkit_verdict
  make _test_mutantkit                                             # planted fakes have to be refused
  ```
  **Done:** all exit 0. Expected to count: 12 theorems that already did, those three, the eight of `EmittedFlagConstants` and `EmittedFlagConstantsWasm`, and `win_mode_every`. Until the verdict says so, those of `EmittedFlagConstants` and `EmittedFlagConstantsWasm` count for nothing. The last nine were never judged with their second breaks.
- [ ] CI has to show the same: 16 planted fakes refused by name (it did in run 52679016570), and the newest MutantKit fetched on each run [PROOF-GUARD-LATEST].
- **The rules for signing:** two agents who wrote neither the proof nor its code, each with breaks and words of their own, each committing their own line. ❌ Squash, rewrite or move those commits on the branch. ❌ Stamp a signature: a proof that only repeats the code gets a `# refused:` line, and MutantKit can't see that.
- **Whoever changes a proof or its code** adds their session to `scripts/proof/proof-guard/authors.txt` in the same push. Issue 992 done as designed touches no signed C code; check it. After a fetch or commit: `rm -rf target/proof/compiled/signatures`, then `bash scripts/proof/check-signatures.sh --authors FILE` prints nothing.

### Refused programs, low

- [ ] [Row 92](#row-92-low-refused-programs): two programs are refused with "cannot compile this code yet". Support them or log one issue. 0.51.2 ran ten programs of this shape right, and others wrong.

### CI jobs that nobody has seen green on this code

"Mac" is untried advice: the agents had only Linux.

- [ ] Run each once. Fix a red at its root. ❌ Reruns.

| CI job | Command | State |
| --- | --- | --- |
| CI contracts | `make _ci-contracts`; its parts `make _repo-rules`, `bash scripts/proof/proof-guard.sh` | The two parts pass on `ae7c499f`; the whole never ran to its end |
| Every Osprey program compiles, code rules | `make _check_programs`, `make _code-rules` | Code rules: 0 broken. The programs: not run whole |
| Format & Analyse | `make lint` | Format, and Clippy for the types, cli and lsp crates pass. The rest never ran |
| Duplication | `make _deslop` | Ended with "done"; exit code not seen |
| Rust workspace, coverage | `make _test_rust`, then `make _coverage_check_rust` | Types 1,140 and lsp 341 pass, effects 47, modes 101. Cli: 221 pass, 14 fail for lack of the Wasm runtime, a root user and missing checkouts. The coverage job needs all shards |
| WebAssembly | `make _runtime_wasm _runtime_wasm_direct`, `make -C src/toolchain/website wasm`, `make _test_wasm_goldens _test_wasm_doctests`, then `cargo test --manifest-path src/toolchain/Cargo.toml -p osprey-cli --test cli_e2e` | Never ran |
| Language corpus | `make _conformance-gc`, `make _conformance-arc` | 499 programs pass by an own script, no leak. Not with these commands |
| Documentation examples | `make _doctests-gc _doctests-arc` | Never ran |
| C runtime, coverage | `make _build_c_runtime_tests _test_c_runtime _test_hunt_mock`, `make _coverage_check_c_runtime` | Never ran |
| VS Code extension, coverage | `make _test_vscode_extension`, `make _coverage_check_vscode_extension` | Never ran. ❌ Windows on the user's screen |
| Packages, coverage | `make _coverage_check_packages` | Never ran |
| Website | `npm test` in `src/toolchain/website` | Never ran |
| Canaries | `make split-canaries example-canaries` | Never ran on this code |
| Deezl | `make _test_deezl`, `make _test_deezl SEED=1 COUNT=10` | Failed on `e60cd7ef`: jq gave 9 of 399 random programs another answer. The CPython scripts that asked jq are gone since |
| Proof kernel and gates | the `gates` of job `test-proof` parts in `ci.yml` | "Lean speed gate" was red on `7c31adc6`; no result since |
| Proof verdict | above | |

**Only GitHub can show:**

- the glibc floor of 2.39 in the Linux archives (`make _check_runtime_symbols`, [FFI-LINK-OLDEST-GLIBC]), the extension under xvfb, instruction counts with valgrind, the sandboxed Lean;
- every Windows job. "Type Disciplines" was red on `7c31adc6`;
- the Apple job "iOS apps" failed on `e60cd7ef` because it couldn't clone osprey-examples: "could not read Username". Look whether the next run repeats it.

- [ ] Each push starts a new run and may cancel the one that waits. Put fixes together in one push, then let the run finish.

### Checks of the Dart flavor

- [ ] Checking Flosprey's test package takes 4.1 to 4.6 s; 0.51.2 takes 2.5 s ([#973](https://github.com/Nimblesite/osprey/issues/973)). `menu_anchor.dart` alone takes 14.7 s (0.18 s), `proxy_box.dart` and `object.dart` over 60 s (0.1 to 0.2 s). Measured on 29 December, before the last split. Measure again; decide in the release review whether it is a regression that blocks. Untried idea: merge equal stores in `put_all` and `stores`, which hold the same pair 8 to 30 times.
- [ ] Run the Dart suites of `osprey-cli` (`dart_flavor`, `dart_setter_assignments`, `dart_top_vars_and_ctor_init`, `dart_host_state`) and `scripts/test.py --compiler BIN` in flosprey.
- [ ] 21 older Dart tests say that their output comes from the Dart SDK, and nobody has shown a run. Run them with a real Dart and name its version, or change the words. The Auditor's row 88, low.

### Sign-offs and the squash

- [ ] Nobody has signed off any commit. At least 2 reviewers sign the exact final commit: `SIGN-OFF release <name> PASS @ <SHA>`, also as a comment on the commit ([release skill](../../../.agents/skills/release/SKILL.md)).
- [ ] Each signer judges the `READ` lines of `make _code-rules` (56 at the last count).
- [ ] The squash message keeps every `Claude-Session` line, because the author check reads them, and has no `Co-Authored-By` line. GitHub adds those by itself: 17 older commits carry them.
- [ ] After the merge, look at the signatures on `main` once: `make _mutantkit_verdict` reads who committed each line.

## 2. The release

- [ ] `/release-review` of `main` against v0.51.2.
- [ ] **Release notes** name the deliberate changes:
  - An error anywhere in a project stops a run and its tests ([#1003](https://github.com/Nimblesite/osprey/issues/1003)). Warnings don't.
  - Built-ins that answered a number or nothing on failure answer a `Result` ([#986](https://github.com/Nimblesite/osprey/issues/986), [#990](https://github.com/Nimblesite/osprey/issues/990), [#991](https://github.com/Nimblesite/osprey/issues/991)).
  - An arithmetic fault in a handler arm that a spawned fiber performs is refused by the checker.
  - All wrong modifiers of a declaration are reported at once; `_a` counts as a parameter's name; one ML program needs brackets that it did without.
  - A closure kept in a `let` and used at two types is refused in some generic functions (row 92).
  - The Linux runtime needs glibc 2.39 or newer.
- [ ] Grants first: the last `publish-packages.yml` run has no open `ci.grant` failure, and every new package has a grant. ❌ Revoke or rebind a grant. ❌ Publish by hand.
- [ ] Tag. It has features, so a minor version: v0.52.0 when v0.51.2 is still the last. Push the tag, or start `release.yml` on `main` with the new tag: it stops when the tag exists, else tags `main` and goes on ([RELEASE-DISPATCH]).
- [ ] Every channel is live: GitHub, Homebrew, Scoop, Marketplace, Open VSX, website with playground, packages. The `smoke` job proves each.
- [ ] `/verify-release`: test each issue on the released binaries, then close it. #995, #1003, #1006 and #1008 are fixed or being fixed here and stay open until then.
- [ ] The website shows the new title of the effects page after the deploy.

## 3. After the release

- [ ] **[PR 985](https://github.com/Nimblesite/osprey/pull/985)** by tomavelev: negative numbers in match patterns for the Default flavor. Needs its own review. PR 984, the same for Python, is on this branch ([PATTERN-LITERAL-SIGN]).
- [ ] **Match checking generated from Lean** ([error-model-theorems.md](../proofs/error-model-theorems.md)): `match-search-3/match-search.patch`, on `f8dc2e0d`. Its README has nine open steps. Two bugs to run on the last release and log: `a.osp` passes `--check` and doesn't build; `b.osp` is a complete match that is refused. `c.osp` shows a fault of the patch itself.
- [ ] **Eight Deezl test scripts** to port to Osprey: [deezl-languages.md](../tooling/deezl-languages.md), old text in `deezl-python-checks`. ❌ Run `5d-chess-js` before the owner has decided about it.
- [ ] **[#936](https://github.com/Nimblesite/osprey/issues/936)** a function with hundreds of statements compiles for minutes. **[#997](https://github.com/Nimblesite/osprey/issues/997)** the garbage collector misses a pointer that is only in `rbp`: `gc_scan_roots` and `gc_safepoint_wait` save the registers with `setjmp`, and glibc scrambles that one. Save them explicitly, with a test that keeps the only pointer in each register.
- [ ] **Signatures:** `make _mutantkit_verdict` lists the theorems that pass and wait for two signatures, about 87. The `# withdrawn:` lines of `signatures.txt` name those that lost theirs. Weak ones to state better first: `older/refusals-for-ag.md`, `older/unbacked-assumptions.md`.
- [ ] **Known gaps of the proof job:** MutantKit passes a proof that only repeats the code. A library theorem that no proof uses isn't refused. A remark behind each line of a moved file washes its author out (`ProofGuard.md` says so).
- [ ] **MutantKit asks of Osprey:** issues #777, #782, #778, #493 and #820.
- [ ] **Mutation scores** [MUTATION-SCORE]: no project has one, and CI doesn't check for a missing or lower one. Start with `json`, `prop`, `testing`, `jinja2` and `bounded` (`scores/README.md`).
- [ ] **Proof kernel:** take each check out and see a test fail: `node scripts/proof/kernel-change.mjs target/release/osprey --each src/osprey/examples/proof/kernel`. 135 of 574 answered: 19 without a failing test, 16 undefined (`ci-rules`).
- [ ] **The runtime's proofs on Windows and the Mac:** they are about Clang 21's code. The Windows release uses GCC, and three warnings from MSYS2's headers stop Clang (`windows-runtime`).
- [ ] **Half-done drafts**, to finish or drop: the source position function (`builder/source-position-function.patch`; it also names a bug to check and log: positions are lost inside `Pattern::Structural` and `TypeField.effects`), generated integer compares (`older/ir-to-lean-compare-code.patch`), fiber lifetimes (`fiber-batch-1`), claims of the deleted waiting files (`builder/README.md`, part 3).
- [ ] `map_tests` failed once in CI on `6ddf9a58` with a changed byte in a map's header; 1,600 runs passed. If it comes back, it is a memory fault, not a flake.
- [ ] `osprey hunt` was never run for real on a program that calls `input()`: KLEE was missing.
- [ ] "Dependency vulnerability audit" [failed on `main`](https://github.com/Nimblesite/osprey/actions/runs/52662926351) in "Vulnerable Dependencies". Nobody read its log.
- [ ] Overwatch's gate was red on 26 December on seven undecided functions: `bar`, `Mcp.run`, `refused`, `goldenErrors`, `describe_reason`, `attach`, `resolveDebugConsole`. Check that it wasn't loosened since.
- [ ] FerroUI: the owner asked for the bug to be logged in its repository and for an upgrade if that brings no regression. Look whether the issue is linked in [osprey-native's plans](https://github.com/Nimblesite/osprey-native/blob/main/docs/plans/README.md).
- [ ] CI takes 39 to 43 minutes; the rule is 20 ([CI-PHASES]).
- [ ] **Pull requests that wait for the owner.** ❌ Merge or release them without a word from the owner. [Osprey 1007](https://github.com/Nimblesite/osprey/pull/1007) (the Wonderous film). The manual start of the release workflow: [osprey-packages 274](https://github.com/Nimblesite/osprey-packages/pull/274), [osprey-native 156](https://github.com/Nimblesite/osprey-native/pull/156), [Deslop 730](https://github.com/Nimblesite/Deslop/pull/730), [SharpLsp 771](https://github.com/Nimblesite/SharpLsp/pull/771) and Agent PMO 37, not looked at again. The same change is merged in osprey-ai, osprey-examples, flosprey and perception.

### Issues without a plan

Open issues that no plan names. Commits with the number are on the branch for those marked ✎: check each on the released version. Give each of the others its place in the [index](../README.md).

- [#1008](https://github.com/Nimblesite/osprey/issues/1008) ✎ A closure that a generic function gives back, kept in a `let`, reads a float as an int
- [#1006](https://github.com/Nimblesite/osprey/issues/1006) ✎ LSP: Find All References on a library function misses the programs that use it [LSP-WORKSPACE]
- [#1005](https://github.com/Nimblesite/osprey/issues/1005) Dart flavor: \u, \u{} and \x escapes in a string silently become plain text
- [#998](https://github.com/Nimblesite/osprey/issues/998) listTake on a List of a large sealed hierarchy takes the browser compiler to 448 KB of stack
- [#997](https://github.com/Nimblesite/osprey/issues/997) Memory safety: the garbage collector does not read a pointer that is only in rbp (Linux x86-64)
- [#996](https://github.com/Nimblesite/osprey/issues/996) LSP reports errors in a shared source file when the project that owns it is two or more folders away; build and tests pass
- [#994](https://github.com/Nimblesite/osprey/issues/994) A generic function declared to return `List<any>` crashes: its result is not converted
- [#993](https://github.com/Nimblesite/osprey/issues/993) ✎ A list field of an unannotated record parameter can no longer be passed to a `List<any>` parameter
- [#991](https://github.com/Nimblesite/osprey/issues/991) ✎ Seven terminal built-ins hide a failure: -1 for a size, and nothing at all from termRawMode
- [#990](https://github.com/Nimblesite/osprey/issues/990) ✎ awaitProcess answers -1 for a dead handle, the same as for a process that SIGHUP ended
- [#983](https://github.com/Nimblesite/osprey/issues/983) structuralEquals cannot compare [] with [] or None with None: unresolved type
- [#982](https://github.com/Nimblesite/osprey/issues/982) ✎ structuralEquals refuses a Result, which the spec says it compares
- [#981](https://github.com/Nimblesite/osprey/issues/981) Port the benchmark report scripts from CPython to Osprey
- [#980](https://github.com/Nimblesite/osprey/issues/980) Release tooling missed the ML grammar, the Overwatch extension and two manifest settings
- [#979](https://github.com/Nimblesite/osprey/issues/979) CI does not lint Osprey code in the docs, or the error-model benchmark
- [#978](https://github.com/Nimblesite/osprey/issues/978) Deezl and the Overwatch extension have no coverage gate
- [#977](https://github.com/Nimblesite/osprey/issues/977) The VS Code extension ignores Clojure-flavor files
- [#976](https://github.com/Nimblesite/osprey/issues/976) A proof file can run its own code while the proof guard checks it
- [#975](https://github.com/Nimblesite/osprey/issues/975) ✎ ARC leak report reads the wrong address for a block above 2^48
- [#974](https://github.com/Nimblesite/osprey/issues/974) ✎ Memory safety: the GC unmaps live pages on Linux with 64 KiB system pages, and piles up memory maps on 4 KiB
- [#973](https://github.com/Nimblesite/osprey/issues/973) ✎ Dart flavor: checking a large project does the same work many times over (14.3 s, was 2.4 s in v0.51.2)
- [#972](https://github.com/Nimblesite/osprey/issues/972) ✎ Clojure libraries export Osprey's internal functions to C
- [#969](https://github.com/Nimblesite/osprey/issues/969) ✎ Dart flavor: a getter beside an assignment, a write before a throwing clamp, a const list and an item added in a loop answer wrongly (silent wrong result)
- [#968](https://github.com/Nimblesite/osprey/issues/968) leanexport accepts a theorem that rests on an invented axiom, so it "proves" anything
- [#967](https://github.com/Nimblesite/osprey/issues/967) ✎ ARC only: SIGSEGV in osprey_list_get in a program that passes under GC (0.49.0)
- [#965](https://github.com/Nimblesite/osprey/issues/965) ✎ `jsonDecode` refuses a NUL byte, which `--ast-json` itself writes
- [#961](https://github.com/Nimblesite/osprey/issues/961) ✎ Dart flavor: a call through a local name for a built-in accepts an argument name that doesn't exist
- [#959](https://github.com/Nimblesite/osprey/issues/959) A record type that names a field twice compiles, and the program reads a number as a pointer [TYPE-NAMES-ONCE]
- [#957](https://github.com/Nimblesite/osprey/issues/957) A generic record that swaps its parameters hides a type that can loop forever [EFFECTS-DIV-POSITIVITY]
- [#943](https://github.com/Nimblesite/osprey/issues/943) A record or `None` held as a failure of type `any` is found by no match arm
- [#913](https://github.com/Nimblesite/osprey/issues/913) ✎ Python flavor: keyword arguments out of order run in the wrong order, and a lambda swaps them
- [#907](https://github.com/Nimblesite/osprey/issues/907) Dart flavor: a top-level var set by a function with a capitalized name does not compile
- [#906](https://github.com/Nimblesite/osprey/issues/906) ML flavor: a match line that ends in an uppercase constant is not parsed
- [#905](https://github.com/Nimblesite/osprey/issues/905) Proof kernel refuses proofs made with omega, because it can't compute Nat.gcd
- [#904](https://github.com/Nimblesite/osprey/issues/904) runtime: a program can open only 999 HTTP clients in its life, and after 99 it can't start a server
- [#903](https://github.com/Nimblesite/osprey/issues/903) Dart and TypeScript flavors: toUpperCase and toLowerCase leave accented letters unchanged
- [#902](https://github.com/Nimblesite/osprey/issues/902) An optional built in a match arm from another match or ?: prints a memory address (silent wrong result)
- [#901](https://github.com/Nimblesite/osprey/issues/901) Dart flavor: changes to a List, Set or Map are lost through a cascade, a parameter or a second name, and enum map keys merge (silent wrong result)

95 older ones, which no agent was working on: [#899](https://github.com/Nimblesite/osprey/issues/899) · [#898](https://github.com/Nimblesite/osprey/issues/898) · [#897](https://github.com/Nimblesite/osprey/issues/897) · [#896](https://github.com/Nimblesite/osprey/issues/896) · [#895](https://github.com/Nimblesite/osprey/issues/895) · [#893](https://github.com/Nimblesite/osprey/issues/893) · [#891](https://github.com/Nimblesite/osprey/issues/891) · [#890](https://github.com/Nimblesite/osprey/issues/890) · [#889](https://github.com/Nimblesite/osprey/issues/889) · [#887](https://github.com/Nimblesite/osprey/issues/887) · [#885](https://github.com/Nimblesite/osprey/issues/885) · [#884](https://github.com/Nimblesite/osprey/issues/884) · [#883](https://github.com/Nimblesite/osprey/issues/883) · [#882](https://github.com/Nimblesite/osprey/issues/882) · [#880](https://github.com/Nimblesite/osprey/issues/880) · [#878](https://github.com/Nimblesite/osprey/issues/878) · [#877](https://github.com/Nimblesite/osprey/issues/877) · [#876](https://github.com/Nimblesite/osprey/issues/876) · [#871](https://github.com/Nimblesite/osprey/issues/871) · [#868](https://github.com/Nimblesite/osprey/issues/868) · [#867](https://github.com/Nimblesite/osprey/issues/867) · [#864](https://github.com/Nimblesite/osprey/issues/864) · [#863](https://github.com/Nimblesite/osprey/issues/863) · [#862](https://github.com/Nimblesite/osprey/issues/862) · [#860](https://github.com/Nimblesite/osprey/issues/860) · [#859](https://github.com/Nimblesite/osprey/issues/859) · [#852](https://github.com/Nimblesite/osprey/issues/852) · [#848](https://github.com/Nimblesite/osprey/issues/848) · [#842](https://github.com/Nimblesite/osprey/issues/842) · [#841](https://github.com/Nimblesite/osprey/issues/841) · [#840](https://github.com/Nimblesite/osprey/issues/840) · [#838](https://github.com/Nimblesite/osprey/issues/838) · [#837](https://github.com/Nimblesite/osprey/issues/837) · [#820](https://github.com/Nimblesite/osprey/issues/820) · [#818](https://github.com/Nimblesite/osprey/issues/818) · [#811](https://github.com/Nimblesite/osprey/issues/811) · [#808](https://github.com/Nimblesite/osprey/issues/808) · [#805](https://github.com/Nimblesite/osprey/issues/805) · [#801](https://github.com/Nimblesite/osprey/issues/801) · [#800](https://github.com/Nimblesite/osprey/issues/800) · [#799](https://github.com/Nimblesite/osprey/issues/799) · [#797](https://github.com/Nimblesite/osprey/issues/797) · [#793](https://github.com/Nimblesite/osprey/issues/793) · [#792](https://github.com/Nimblesite/osprey/issues/792) · [#791](https://github.com/Nimblesite/osprey/issues/791) · [#790](https://github.com/Nimblesite/osprey/issues/790) · [#785](https://github.com/Nimblesite/osprey/issues/785) · [#782](https://github.com/Nimblesite/osprey/issues/782) · [#780](https://github.com/Nimblesite/osprey/issues/780) · [#778](https://github.com/Nimblesite/osprey/issues/778) · [#777](https://github.com/Nimblesite/osprey/issues/777) · [#775](https://github.com/Nimblesite/osprey/issues/775) · [#774](https://github.com/Nimblesite/osprey/issues/774) · [#773](https://github.com/Nimblesite/osprey/issues/773) · [#772](https://github.com/Nimblesite/osprey/issues/772) · [#771](https://github.com/Nimblesite/osprey/issues/771) · [#761](https://github.com/Nimblesite/osprey/issues/761) · [#758](https://github.com/Nimblesite/osprey/issues/758) · [#757](https://github.com/Nimblesite/osprey/issues/757) · [#754](https://github.com/Nimblesite/osprey/issues/754) · [#733](https://github.com/Nimblesite/osprey/issues/733) · [#717](https://github.com/Nimblesite/osprey/issues/717) · [#716](https://github.com/Nimblesite/osprey/issues/716) · [#709](https://github.com/Nimblesite/osprey/issues/709) · [#699](https://github.com/Nimblesite/osprey/issues/699) · [#691](https://github.com/Nimblesite/osprey/issues/691) · [#684](https://github.com/Nimblesite/osprey/issues/684) · [#683](https://github.com/Nimblesite/osprey/issues/683) · [#682](https://github.com/Nimblesite/osprey/issues/682) · [#681](https://github.com/Nimblesite/osprey/issues/681) · [#677](https://github.com/Nimblesite/osprey/issues/677) · [#676](https://github.com/Nimblesite/osprey/issues/676) · [#675](https://github.com/Nimblesite/osprey/issues/675) · [#665](https://github.com/Nimblesite/osprey/issues/665) · [#663](https://github.com/Nimblesite/osprey/issues/663) · [#660](https://github.com/Nimblesite/osprey/issues/660) · [#654](https://github.com/Nimblesite/osprey/issues/654) · [#651](https://github.com/Nimblesite/osprey/issues/651) · [#646](https://github.com/Nimblesite/osprey/issues/646) · [#642](https://github.com/Nimblesite/osprey/issues/642) · [#639](https://github.com/Nimblesite/osprey/issues/639) · [#634](https://github.com/Nimblesite/osprey/issues/634) · [#633](https://github.com/Nimblesite/osprey/issues/633) · [#632](https://github.com/Nimblesite/osprey/issues/632) · [#630](https://github.com/Nimblesite/osprey/issues/630) · [#629](https://github.com/Nimblesite/osprey/issues/629) · [#628](https://github.com/Nimblesite/osprey/issues/628) · [#627](https://github.com/Nimblesite/osprey/issues/627) · [#626](https://github.com/Nimblesite/osprey/issues/626) · [#625](https://github.com/Nimblesite/osprey/issues/625) · [#624](https://github.com/Nimblesite/osprey/issues/624) · [#623](https://github.com/Nimblesite/osprey/issues/623) · [#622](https://github.com/Nimblesite/osprey/issues/622) · [#504](https://github.com/Nimblesite/osprey/issues/504) · [#375](https://github.com/Nimblesite/osprey/issues/375)

## The Auditor's open rows

In the Auditor's words, tested on PR 970 at d0cf8fae, 30 December 2026. Nothing merges while row 90 is open.

### Row 90, high: three signed theorems

**`cc40b760` is on the branch since.** The full verdict is still to run.

`negationFits_iff`, `buffer_holds_every_cell` and `shift_reached` did not hold up on d0cf8fae.

- Command: `scripts/proof/compiled-proofs.sh --verdict`, after every share of `--judge` has run
- Printed: exit 1, with "1 of 2 agents have signed it" for the first two and "no break changes the answer for an ordinary input" for `shift_reached`
- Should print: exit 0, with all three as COUNTS
- cc40b760, on this branch, signs all three again. The Auditor ran `check-signatures.sh` on it: all three are good, each with two agents and different breaks. The full verdict on the merged commit still has to run
- Not judged by the Auditor: the eight theorems of `EmittedFlagConstants` and `EmittedFlagConstantsWasm`, and `win_mode_every`. Until then they count for nothing. The next finished run's verdict decides.

### Row 92, low: refused programs

Both are refused with "Osprey cannot compile this code yet":

```osprey
fn S(a) = {
    let same = fn(x) => x
    let al = same
    "${al(a)} ${al(3)}"
}
print(S("w"))
```

should print `w 3`, and

```osprey
fn id(x) = x
fn compose(f, g) = fn(x) => f(g(x))
fn T(p) = {
    let it = compose(id, id)
    "${it(p)} ${it([1.5])}"
}
print(T([7]))
```

should print `[7] [1.5]`. 0.51.2 printed `[7] [4609434218613702656]` for the second one, so refusing it is better than before. Support them or log an issue.
