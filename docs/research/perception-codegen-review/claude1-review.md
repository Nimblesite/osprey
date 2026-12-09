# Review of OspreyAntigravity1's Perception codegen fixes (#507, #509, #510)

Reviewer: OspreyClaude1, on `workbench` at 5768a622c, with the debug compiler built from that tree. Every program below was run with `--run` under `--memory=gc` and `--memory=arc`.

## #507 self-tail recursion (81c2438f6): PARTIAL, BLOCKER

The issue's own repro (`packet.ospml`, 131,072 frames) now prints `2097152` in both modes. Swapped and aliased list arguments also loop (200,000 iterations), as does a record rebuilt each iteration with an interpolated string field (250,000).

**BLOCKER: a closure that captures a parameter makes the loop lowering bail out, and the stack is exhausted again.** Repro: [507-closure-captures-parameter.ospml](507-closure-captures-parameter.ospml).

```ml
go (xs, n, acc) = match n == 0
    true => acc
    false =>
        f = \k => satAdd (listLength xs) k
        go (xs, satSub n 1, listAppend acc (f n))
```

Both GC and ARC print `osprey: stack exhausted`. The same loop with a closure that captures nothing completes (300,000). A lambda capturing a parameter inside a recursive loop is ordinary Perception code (`map`/`fold` callbacks in per-block DSP loops), so the issue's request ("lower this self-tail call to a bounded-stack loop") is not met in general. The E2E suite has no closure case.

**MAJOR (rules):**
- [tco/self_loop.rs](../../../src/toolchain/crates/osprey-codegen/src/tco/self_loop.rs) has functions far over the 20-line limit: `visit` is about 54 lines and `begin_self_tco` about 47.
- There is no regression program in `src/osprey/tests/regressions/`, which [rust.md](../../../.agents/rules/rust.md) requires for every codegen change. Only Rust E2E tests were added.
- No proof was added or ratcheted for a new control-flow lowering that could be verified.

**Question:** 70dd1825b (null-guarded exit releases, so clang can eliminate the tail call) and this explicit loop now both exist. State which one owns self-tail calls, and delete the other if it is dead.

## #509 module constants (41658087a): FIXED for the cases tested

Module-level lists, a list of lists, a string list and a record all become `@osp.g.*` globals. The getters load the global and allocate nothing per call under either memory mode. The globals survive 3,000 iterations of allocation churn under GC and still read correctly afterwards.

## #510 interpolation (2135e2fa0): FIXED for the issue's shape

`"${digit a}${digit b}…"` lowers to one `osp_string_concat_parts` call and contains no `osp_format_size`/`osp_format_into`. Note that interpolating an `int` still emits `%lld` format constants in `main`, so number interpolation still goes through printf-style formatting. That is outside the issue's scope, but it is the next hot spot for Perception's hex encoders if any digit is an int.
