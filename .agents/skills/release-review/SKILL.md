---
name: release-review
description: Hostile review of the current branch (or main HEAD) against the last Osprey release tag, hunting regressions, memory-safety holes, weakened tests and gates, and breaking each change by attack. Files each confirmed released bug as a GitHub issue. Use when the user says "release review", "adversarial review", "regression review", "review against the release", and at every step of a release.
---

🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](../../../docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨

# Release Review 🕵️

🔄 **[TMC-SYNC](../../../AGENTS.md):** read TMC every 5 minutes in a loop; joining mid-way → read the captain's plan, claim an `open:` job, start now; report each step to the captain, move only on its `GO`.

Assume the release is broken and prove where. A clean verdict needs evidence for every file, not an absence of findings.

1. 📊 `git fetch --tags && git diff <last tag>...HEAD --stat`. Read **every** changed file beside its old version (`git show <tag>:<path>`), riskiest first: C runtime, codegen and wasm32, type inference, parser and grammar, CLI, stdlib and `src/osprey/packages/`, LSP and the VS Code extension, CI and release workflows. ❌ sampling; generated files are checked against their generator
2. 🔒 Memory safety first: bounds, lifetimes, GC vs ARC ownership, fibers, FFI and WASI capabilities, untrusted HTTP/WebSocket input, integer overflow
3. 🚨 Every removed guard, error path, default, `Result` or effect handler is guilty until proven safe. Osprey never panics ([FAILURE-EXPLICIT]); a program with errors never builds or runs ([COMPILER-RED-FAILS]); different output under GC, ARC or `OSPREY_TARGET=wasm32` is a finding
4. 🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](../../../docs/specs/tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨 🧪 Weakened proof is a regression: deleted or skipped tests (`--diff-filter=D`), dropped assertions or permutations, loosened `.expectedoutput` goldens, lowered `coverage-thresholds.json` or proof floor, lost `ir_proved` entries, a model or a test in the formal verification score, an explanatory proof cited as evidence, a proof of some IR sold as a proof of the compiler ([CORRECT-BY-CONSTRUCTION]), removed `failscompilation/` programs, new `if:` skips, raised timeouts, lint `allow`s
5. ⚔️ **Attack every behaviour change:** write a failing test or repro (empty, huge, unicode, concurrent, malformed, off-by-one) and run it, `cargo test --manifest-path src/toolchain/Cargo.toml --test <file> <name>`. Run the released binary beside HEAD where behaviour should match. ❌ full CI
6. 🔌 Wiring: Makefile target → CI job → required `CI` check; LSP-thread blocking, missing timeouts, Windows paths
7. ✅ Confirm each finding: input → wrong output, with the command. Unproven → keep attacking or drop it
8. 📋 Bug in the released tag → `gh issue list --search` for duplicates, then `gh issue create --label bug` (`critical` for memory safety). Branch-only bug → failing test, fixed or sent to its owner on TMC. Report severity first with repros, plus the full file list reviewed. Any confirmed regression blocks the release
9. 🤖 Pi: ALWAYS `zai/glm-5.4`, one bounded file set each. You launched it, you own its output: confirm every claim yourself
