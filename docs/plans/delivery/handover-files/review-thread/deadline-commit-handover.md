# Handover: issue 992 and the release review

**Not finished.** Notes for the release plan to take in; delete this file once it has. Written at 320b407d, on top of `fix/release-blockers` d0cf8fae.

## Issue 992: a result that was ready in time is lost [ERR-DEADLINE]

[Issue 992](https://github.com/Nimblesite/osprey/issues/992). **No compiler code is written, only the design below.** 0.51.2 has the same bug.

- **Wrong:** a timed fiber whose value is ready before the deadline answers `late` when its `finally` ends after it. Spec 0011 says "A result committed before expiry survives cleanup", and `committed_return_service_bound` claims the same.
- **Shows it:** `osprey src/toolchain/benchmarks/proof/error-model/probes/deadline_in_cleanup.osp --run` prints `late` on its second line. It must print `5`.
- **Cause:** `emit_timed_thunk_body` (`effects/deadline.rs`) calls `fiber_commit_result` after the whole body, so after the `finally`. Inside the cleanup's shield the deadline can't expire, so the commit has to come before the shield.
- **Leave the C runtime alone.** `fiber_commit_result` (`fiber_runtime.c`) already answers yes when it has committed before and no after expiry. Changing the deadline functions voids signed proofs.

### Design

About 150 lines, all in `src/toolchain/crates/osprey-codegen/src/`.

1. `tco/self_loop.rs`: `TailState.position` and `arm_position` become a small `Copy` struct, `TailPosition { own, last }`. `own` is today's flag, the function's own tail. `last` says that this is the timed worker's last work. The files that carry the flag carry both: `expr.rs`, `expr/{block,calls,arguments,lambdas}.rs`, `curry.rs`, `genfn.rs`, `genfn/{loop_readers,inline_lambda}.rs`, `pattern.rs`, `pattern/result*.rs`, `effects/{arith_tag,control}.rs`, `tco/fast_span.rs`, `lower/functions.rs`, `monofn.rs`.
2. `effects/deadline.rs`: `emit_timed_thunk_body` starts its body with `last: true`.
3. `expr.rs`: `Expr::Handler` hands its position to `gen_handler`. The body of an arithmetic `try` gets `{ own: false, last }`. The body of any other `handle` is not last, but that handle's own `finally` is.
4. `effects/abort_try.rs`: `Cleanup` learns whether it is last. `run_cleanup_guarding`, the one place that runs a cleanup with the value ready, then calls `fiber_commit_result` before the cleanup and its shield. The local path in `effects.rs` (`lower_arith_try`) does the same. `forward_outer_abort` never commits.
5. A named function called in last position whose own tail reaches a `finally` gets a separate copy through `monofn::specialize_values`, with "last" in its key and `last: true` at its start. `record_deadlines` finds these functions once, by a fixpoint, and only when the program has a timed spawn. All other calls stay as they are, so work after a `finally` still meets its deadline.
6. Check whether the local path of `lower_arith_try` shields its cleanup at all. It calls `gen_body` without `shielded`, which may break [CANCEL-FINALLY].

### Tests to write first

- Must keep the value: the probe; a nested `finally`; a function that calls it in tail position through `match`, a block, a second function and recursion; generic and typed functions; a fault in `try` that is ready in time; a `finally` on a `handle`.
- Must stay `late`: a value ready after the deadline; work after the `finally` that ends late. The `finally` always runs whole.
- Under gc, arc and ownership.

### Done means

The tests pass. The probe's expected lines and its comment say `5`. `committed_return_service_bound` in [error-model-theorems.md](error-model-theorems.md) is no longer open. `cargo test -p osprey-codegen`, clippy and `make _code-rules` pass. `scripts/proof/deadline-ir-lean.sh` shows that no signed theorem's IR changed.

Look at [ERR-FIBER-SERVER-DEADLINE] too: from reading `fiber_run_with_deadline` in `fiber_waits.h`, an HTTP handler with a late `finally` has the same fault. No program has shown it yet.

## Issue 995: what the review missed

The verdict "good to release" was wrong. `target/release/osprey` still prints `4612811918334230528` for `2.5` on the Auditor's program:

```osprey
fn S(a) = {
    let g = fn(x) => [x]
    "${g(a)} ${g("s")}"
}
fn V(b) = {
    let r = fn(x) => S([x])
    "${mapList([b], r)} ${r(true)}"
}
print(V(2.5))
```

The 7,000 generated programs never gave a lambda with a name to `mapList` and also called it directly at another type, while its body handed `[x]` to a second generic function that uses its own lambda at two types. `mapList` got an inline lambda there, or a function kept in one place.

## Signatures

cc40b760 signs `negationFits_iff`, `buffer_holds_every_cell` and `shift_reached`, each with two breaks: `signatures.txt` and the six `signed-breaks/rmp6zf-*.patch`. MutantKit `--judge` answered `ok` for all seven signatures under the three theorems, `shift_reached` has breaks on ordinary inputs, and no two breaks are twins. **The whole `make _mutantkit_verdict` was not run**, and no CI run has covered this commit. d0cf8fae without it is red: two of the theorems have one signature there.

## Three gaps in `noted()` in `scripts/proof/compiled-proofs.sh`

An unsigned theorem without a note can pass silently. It never counts, so no score is wrong.

1. Only the last part of a name is compared, so a note on `A.same` covers `B.same`.
2. A one-line `/-- … -/ theorem a` never closes the comment, so its note lands on the next theorem without one.
3. A noted copy inside `/- … -/` covers the real theorem.

**Fix:** compare whole names, close a comment at any `-/`, skip plain comments. Plant this file as the test; `B.same`, `B.hidden` and `B.quoted` must be red:

```lean
namespace A
/-- CONSTRUCTED, NOT YET PROVEN. -/
theorem same : True := trivial
end A
namespace B
/-- Mine, no note. -/
theorem same : True := trivial
/-- CONSTRUCTED, NOT YET PROVEN. -/ theorem oneline : True := trivial
/- plain -/
theorem hidden : True := trivial
/- an old copy
/-- CONSTRUCTED, NOT YET PROVEN. -/
theorem quoted : True := trivial
-/
/-- Mine. -/
theorem quoted : True := trivial
end B
```

## Red checks

`make _code-rules` at 320b407d: **11 failed.** 4e181cdf moved the tests of `warnings.rs` to `warnings/tests.rs`, so their old debt counts as new.

- Four tests in `osprey-cli/src/warnings/tests.rs` have 20 lines or more: `each_finding_is_labelled_and_counted_at_its_projects_level`, `compiler_warns_where_a_callback_pyramid_closes_and_not_one_level_short`, `signed_inline_unused_parameters_never_report_compiler_generated_locals`, `assembled_handler_messages_use_the_source_effect_name`.
- So does `references_from_a_library_reach_every_program_built_on_it` in `osprey-lsp/src/server/tests/library_uses.rs`.
- Six moved tests "ran the shipped parse_program, and doesn't now": the five that only call `render` on `unit()`, and `each_finding_is_labelled_and_counted_at_its_projects_level`.
- It also lists 56 `READ` lines, which every signer has to judge. Nobody has judged them.

[CI run 52682529066](https://github.com/Nimblesite/osprey/actions/runs/52682529066) on e60cd7ef. Later commits mean to fix most of these; none was rerun here:

| Job | Failure |
| --- | --- |
| CI contracts | `warnings.rs` over 500 lines, Deezl scripts not in Osprey |
| Check: every Osprey program compiles | `finding` in `memory_safety.rs` over 20 lines |
| Rust workspace (suites) | `programs_whose_values_each_have_one_owner_run_and_free_everything`, on `lists_kept_through_loops` |
| Rust workspace (rest) | `references_on_an_operation_list_its_declaration_arms_and_performs`: two uses in `train.osp` missing |
| Deezl | jq: 9 of 399 random programs differ, such as `ltrimstr` on a number, a `foreach` over two terms joined by `and`, and an error text cut inside a letter |
| Apple (iOS apps) | osprey-examples could not be cloned: "could not read Username for 'https://github.com'" |

## After the release

- PR 984, thanks to tomavelev: branch `python-signed-patterns` at 199c8a48. Left: `make _checkout_examples`, 12 language server tests, deslop, the proof guard, `authors.txt`, docs, two outside signatures for `literal_exact`, then its own PR.
- Match checking generated from Lean: [error-model-theorems.md](error-model-theorems.md).
- The eight Deezl random test scripts, in Osprey: [deezl-languages.md](../tooling/deezl-languages.md). Issues 999 to 1002, low priority.
- [Issue 1008](https://github.com/Nimblesite/osprey/issues/1008): the fix is on the branch and 320b407d is its test. Close it only after checking the released version.
