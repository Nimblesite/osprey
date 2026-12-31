# The deleted error-model claims, judged one by one

PR #879 deleted 688 claims about the error model from `src/toolchain/benchmarks/proof/error-model/`. They were called dead because they did not match the code. That is no reason: the code can be the wrong side ([PROOF-GUARD-DISAGREE](../../specs/tooling/ProofGuard.md#when-they-disagree-proof-guard-disagree)). So each was judged again, against the spec and against a program that ran on the shipped compiler.

No verdict here makes a claim count. "The compiler does it" means that the programs named beside it gave the answer worked out from the spec, not that it holds for every input.

## Was the claim wrong, or the code?

Before you call a claim wrong, or leave a deleted one deleted:

1. Find the spec rule, as it was then and as it is now. No rule → the spec is silent: fix the spec first.
2. Work out from the rule, not from the compiler, what a program must print.
3. Run that program on the shipped compiler, under `gc` and `arc`. It becomes a probe in `error-model/probes`.
4. Program and rule disagree → the code is most likely wrong. Log it and fix it. A test that holds the wrong answer is corrected, with the spec sentence beside it.
5. All agree → prove it on what ships: generate the code, or prove the emitted IR.
6. Only a claim that says nothing, or contradicts today's spec, stays deleted, with the reason written here.

## What the check found

| Verdict | Claims |
| --- | --- |
| right, and the compiler does it | 343 |
| step in a proof | 118 |
| right and constructed, but counts for nothing until signed | 73 |
| about a prototype, not the compiler | 54 |
| about a design that is not in force | 48 |
| about an old mistake or a rejected choice | 35 |
| the rule has changed since | 9 |
| spec and claim right, compiler wrong | 8 |

The code was wrong in these places:

- `structuralEquals` refused two `Result`s, and its tests held that in place. Fixed (#982). `EmittedResultEquality.lean` states it of the emitted IR and counts for nothing until two agents sign it.
- Sixteen builtins answered a failure as a number or a text where their specs say `Result`, and a JSON test held that in place. Fixed in v0.52.1. `builtin_spec_tests.rs` now compares each signature in the specs with the compiler's own.
- `spawn` of a handler value that changes a local `mut` did not build. Fixed in v0.52.1; ownership still refuses it by name: [#987](https://github.com/Nimblesite/osprey/issues/987).
- Awaiting a fiber twice leaked its value under ownership. Fixed in v0.52.1.
- A lint told you to remove a `-> None` that changes the output. Fixed in v0.52.1.
- A shared handler lost updates between fibers, against [EFFECTS-FIBER-PERFORM]. It was fixed before the claims were deleted, and `LogicalTurn.lean` describes the fix.

The specs were stale in two places, now fixed: [STAGE-WASM] and [MULTI-WASM] said that `abort` does not build for wasm32 and the library targets, and [GPU-DEVICE-FAULT] said that the program aborts after a fault on a device.

## Worth proving on the code that ships

- [x] `modifierError`: `EffectOperation::modifier_errors` (`osprey-ast/src/signature.rs`) runs Rust that the build writes from `modifier_rules.lean` ([MULTI-DECL], [MULTI-DEFERRED], [MULTI-AXIS-STATIC]). `ModifierRulesProofs.lean` is right and constructed, but counts for nothing until signed.
- [ ] `checkGap5Match`: prove for every match that the `implicit-failure` lint reports what the spec says. 112 of 112 matches agree ([ERR-MATCH]).
- [ ] Recursion: generate the decisions of `termination.rs` and `bounded.rs`, and prove that what they accept ends, together with `positivity.lean` ([ERR-DEADLINE-RECURSION]).
- [ ] Effect rows: an accepted program has no unhandled effect or fault, and `resume` cannot escape. `effect_rows` decides it by hand ([ARITH-EFFECT-DISCHARGE], [MULTI-HANDLE]).
- [ ] Emitted IR of `blend.osp`, for every input: it ends, with the right answer and nothing left or freed twice. The deleted form was also true of code that always crashes ([GC-ARC-PERCEUS]).
- [ ] Emitted IR of cleanup on an abort, for every body ([EFFECTS-FINALIZATION]).
- [ ] Emitted GPU kernels, by translating them ([ARITH-DEVICE-RECOVERY]).
- [ ] Which recursive sums become a loop: generate the decision of `tco.rs` ([ARITH-EFFECT-OPS]).
- [ ] Emitted IR of `memory_gc_waits.h`: a fiber that is reported can never be woken ([CONCURRENCY-DEADLOCK]).
- [ ] Emitted IR of the list that handle finalizers fill: no handle is lost or let go twice ([CONCURRENCY-FIBER-LIFETIME]).

**In Osprey itself?** The rules of the `Result` helpers, the total arithmetic helpers and the resilience library are about ordinary Osprey functions, so they can be stated and shown in Osprey ([0055](../../specs/language/0055-ProofKernelAndLeanBridge.md)). They would not count today: nothing links such a proof to the code that ships ([0058](../../specs/language/0058-ContractsAndVerifiedCode.md)). The rest is about the compiler and the runtime, which are not written in Osprey.

## Limits of this check

- The GPU programs ran on the host only. No Metal or OpenCL device was at hand.
- `abort` ran on native and wasm32. For the library targets only the check of the target's capabilities ran, because their toolchains were missing; the Python library was built, not loaded.
- The other claims of PR #879 are not in the count above. 186 of them, about ARC, bounded loops, effect rows and fibers, are judged [below](#the-models-of-the-tools). The rest are about emitted code or the model of LLVM.

## Every claim

Programs are probes in [`error-model/probes`](../../../src/toolchain/benchmarks/proof/error-model/probes) unless the row says otherwise. `gap.py` is a script that compared `checkGap5Match` with the compiler on 112 matches.

### DocAuditProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `nat_beq_refl`, `nat_beq_false_of_ne` | step in a proof |  |  | says nothing about Osprey on its own |
| `orDefault_keeps_success`, `orDefault_uses_default_on_failure`, `discardError_none_iff_failure`, `discardError_some_means_success`, `andThen_short_circuits_failure`, `mapError_comp` | right, and the compiler does it | [ERR-DROP], [ERR-RESULT] | result_default, result_helpers | they are ordinary Osprey functions: could be shown in Osprey itself (0055), once linked to shipped code |
| `orFail_catches_own_tag`, `orFail_isolates_distinct_user_tags` | right, and the compiler does it | [BLOCK-USE-RESULT] | user_abort_passes_try, innermost_handler | a user-written `orFail` is an abort; only its own handler takes it |
| `static_only_admits_value`, `control_once_never_suggested_static`, `static_hint_requires_value_mode` | right, and the compiler does it | [STAGE-HANDLE-STATIC] | static_effect, static_control_refused | only value operations |
| `every_target_rejects_many` | about a design that is not in force | [MULTI-DEFERRED] | many_refused, replayable_refused | multishot is a non-goal; the compiler refuses `many`, as the spec says |
| `every_target_supports_abort`, `native_supports_once`, `rejected_feature_is_once_or_deferred_many`, `python_host_matches_mobile_and_wasm` | right, and the compiler does it | [MULTI-WASM] | `once` and `abort` built for wasm32, ios, macos, android, python, native | `once` is refused off native, naming the operation. SPEC STALE: [STAGE-WASM] said that wasm32 still refuses `abort`; it builds and runs |
| `all_five_flavors_lower_try_identically` | right, and the compiler does it | [ARITH-CHECKED] | flavor_try in Default, ML, Python, TypeScript | same answers |
| `all_five_flavors_lower_drop_identically` | right, and the compiler does it | [ERR-DROP] | result_default, flavor_try | same answers |
| `python_and_ts_short_failure_arms_accepted`, `default_bare_failure_rejected`, `wildcard_reaching_failure_always_rejected` | the rule has changed since | [ERR-MATCH] | gap.py: 112 of 112 | then: refused. Today: the `implicit-failure` warning |
| `unused_result_defaults_to_warn`, `read_binding_has_no_unused_result_lint`, `explicit_discard_has_no_unused_result_lint`, `unused_result_and_failure_payload_share_one_rule` | right, and the compiler does it | [ERR-LINT-UNUSED] | lint run: 3 warnings | an unread `Result` and an unread failure warn |
| `deny_always_fails_build`, `allow_never_fails_build`, `warn_fails_iff_warnings_as_errors` | right, and the compiler does it | [LINT-LEVELS] | lint run: exit 0, and 1 with --warnings-as-errors | warn fails only when warnings are errors |
| `non_unit_non_result_bare_discard_errors`, `explicit_discard_drops_non_result`, `discarded_result_always_errors` | right, and the compiler does it | [ERROR-RESULT-DISCARD], [BLOCK-DISCARD] | discard_refused, discard_value_refused | refused, a `Result` even through `let _ =` |
| `gpu_alloc_refusal_never_fabricates_empty`, `gpu_alloc_zero_succeeds` | right, and the compiler does it | [GPU-BUFFER] | gpu_negative_count, gpu_faults | a refusal is an error, never an empty buffer |
| `gpu_arith_fault_ne_declined_launch` | right, and the compiler does it | [GPU-KERNEL-FAILURE] | gpu_faults | a fault is a `Result`; a back end failure aborts |
| `gpu_kernel_admits_only_safe_ops` | right, and the compiler does it | [STAGE-GPU-LEGAL] | gpu_kernel_div_refused | refused |
| `c_callback_rejects_control_and_div`, `admissible_c_callback_may_be_spawned` | right, and the compiler does it | [ERR-FIBER] | c_callback_control_refused | refused |
| `private_effect_hidden_outside_module`, `exported_effect_visible_outside_module` | right, and the compiler does it | [MODULES-EFFECTS] | private_effect_hidden, exported_effect_visible | as the spec says |
| `list_index_is_structured_string_and_map_are_text` | right, and the compiler does it | [BUILTIN-LIST-GET] | index_kinds | a list index fails with the index and the length, a text index with a text |
| `meta_eval_agrees_with_runtime_arith` | right and constructed, but counts for nothing until signed | [ARITH-EFFECT-CONST] | meta_same_as_runtime, const_overflow_refused, const_divide_by_zero_refused | `FoldMathProofs`: the folding code is generated |
| `dropHandle_clears_target` | spec and claim right, compiler wrong | [BUILTIN-JSON] | handles, failure_is_no_number | `jsonGet` refused a released handle, `jsonLength` answered `-1` as a success. FIXED (#986) |
| `strict_double_free_returns_failure` | right, and the compiler does it | [BUILTIN-JSON] | handles | a second `jsonFree` fails |
| `idempotent_double_close_succeeds` | right, and the compiler does it | [BUILTIN-WEBSOCKET] | failure_is_no_number, line 5 | closing twice is `Success(0)` |
| `arith_trace_preserves_fault_equality` | right, and the compiler does it | [ARITH-EFFECT-OPS] | arith_kinds | two faults of a kind are equal |
| `admissible_finalizer_never_suspends`, `admissible_finalizer_is_total` | right, and the compiler does it | [EFFECTS-FINALLY-TOTAL] | finally_refuses_control, finally_refuses_div | refused |
| `spawn_rejects_every_control_op`, `admissible_finalizer_may_be_spawned` | right, and the compiler does it | [ERR-FIBER] | fiber_control_refused, fiber_once_refused, fiber_fault_refused | refused |

### Draft7AdversarialProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `foldl_max_ge_init`, `scopeFloor_mem_lt`, `priorCoversFailure_false_iff`, `deviceMinFaultAux_ge` | step in a proof |  |  | says nothing about Osprey on its own |
| `non_capture_closed_closure_dangles`, `second_class_capture_closed_no_dangling_perform`, `closed_escape_summary_rejects_forwarding`, `propagation_marks_only_escapes`, `escape_propagates_through_two_helpers` | right, and the compiler does it | [MULTI-HANDLE] | once_escape_refused | `resume` and a handler's capture can't leave. WORTH REDOING: the escape marks in `effect_rows` are a graph rule like `positivity.lean` |
| `finally_env_abort_leaks_without_edge`, `finally_env_exact_once_with_abort_edge` | right, and the compiler does it | [EFFECTS-FINALIZATION] | finally_order, once_suspended: 0 live objects under arc | an old leak on abort; gone |
| `once_abandon_body_finally_abort_forwarded` | right, and the compiler does it | [MULTI-COST-ABORT] | once_suspended | cleanup runs once |
| `many_post_arm_drop_skips_on_abort`, `many_pre_arm_guard_exact_once`, `many_finally_skips_on_abort_without_hook`, `many_finally_runs_exact_once_with_abort_hook`, `many_reinstalled_abort_bypasses_return_clause`, `many_outer_abort_stops_later_branches` | about a design that is not in force | [MULTI-DEFERRED] | many_refused, replayable_refused | multishot is a non-goal; the compiler refuses `many`, as the spec says |
| `rule7_value_check_rejects_iff_unwritten_failure_reachable`, `rule7_accepted_match_forbids_unwritten_failure_drop` | the rule has changed since | [ERR-MATCH] | gap.py: 112 of 112 | then: refused. Today: a warning. The condition itself agrees |
| `gpu_lowest_failing_index_host_eq_device`, `gpu_two_lane_div0_overflow_gives_div0` | right and constructed, but counts for nothing until signed | [GPU-KERNEL-FAILURE] | gpu_faults | `GpuFaultRulesProofs.first_failing_lane_wins` |

### EffectRowSoundness.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `in_range_iff`, `Sound.mono`, `wrap_in_range_aux`, `wrap_exact_aux`, `sat_in_range_aux`, `sat_exact_aux` | step in a proof |  |  | says nothing about Osprey on its own |
| `checked_sound`, `binVal_sound`, `sound`, `accepted_program_returns_a_value` | right, and the compiler does it | [ARITH-EFFECT-DISCHARGE] | bare_arithmetic_refused, user_abort_passes_try | WORTH REDOING: an accepted program has no unhandled effect. `effect_rows` decides it by hand |
| `nothing_crosses_a_fiber_boundary`, `nothing_crosses_a_c_call`, `registrar_with_present_callback_checks_it`, `registrar_with_missing_callback_does_not_invoke_it`, `faulting_fiber_body_is_rejected` | right, and the compiler does it | [ERR-FIBER] | fiber_fault_refused, fiber_control_refused, c_callback_control_refused | refused |
| `fiber_body_cannot_use_spawners_choice`, `each_branch_gets_its_own_result`, `both_is_accepted`, `both_keeps_the_failure_and_the_value`, `sweep_is_accepted`, `sweep_value`, `abort_in_branch_is_accepted`, `abort_in_branch_stops_the_later_branch` | about a design that is not in force | [MULTI-DEFERRED] | many_refused, replayable_refused | multishot is a non-goal; the compiler refuses `many`, as the spec says |
| `try_passes_user_abort`, `abort_runs_the_arm` | right, and the compiler does it | [MULTI-HANDLE-ABORT] | user_abort_passes_try, abort_skips_return_clause | an abort passes `try` and runs its arm |
| `wrapAdd_in_range`, `wrapAdd_exact_when_it_fits`, `satAdd_in_range`, `satAdd_exact_when_it_fits`, `checkedAdd_never_faults`, `checkedAdd_is_try_add` | right and constructed, but counts for nothing until signed | [ARITH-EFFECT-TOTAL-HELPERS] | total_helpers | every pair of operands, at every width: `CheckedMathProofs`, `DivisorMathProofs`; the code is generated from their definitions |

### ErrorModelKernelProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `decode_faultCode`, `faultCode_ne_zero`, `faultCode_lt_four`, `natMin_comm`, `natMin_assoc`, `natMin_le_left`, `minOpt_comm`, `minOpt_assoc`, `ble_succ_self_false`, `ble_refl_true` | step in a proof |  |  | says nothing about Osprey on its own |
| `safeDivisor_never_zero`, `min_rem_neg_one_is_zero_no_fault`, `min_div_neg_one_is_overflow`, `div_zero_is_divideByZero`, `rem_zero_is_remainderByZero` | right and constructed, but counts for nothing until signed | [ARITH-CHECKED-MATH] | arith_kinds, blend, narrow_widths | every pair of operands, at every width: `CheckedMathProofs`, `DivisorMathProofs`; the code is generated from their definitions |
| `stickySet_preserves_first_arith`, `stickySet_preserves_first_abort`, `evalGpuFold_eq_host`, `gpu_sticky_try_eq_host`, `gpu_try_elvis_isolates_arith`, `gpu_try_preserves_user_abort` | right, and the compiler does it | [ARITH-DEVICE-RECOVERY] | gpu_faults, gpu_try_in_kernel, user_abort_passes_try | seen on the host. NOT RUN on a Metal or OpenCL device here |
| `pack_strictly_monotone`, `minOpt_picks_lowest_lane`, `mergeChunks_append` | right and constructed, but counts for nothing until signed | [GPU-KERNEL-FAILURE] | gpu_faults | `GpuFaultRulesProofs.first_failing_lane_wins`, on the generated rule |
| `try_never_swallows_deadline`, `try_never_swallows_user_abort`, `deadline_inside_try_escapes_and_runs_finally` | right, and the compiler does it | [ERR-DEADLINE] | deadline_passes_try, user_abort_passes_try, deadline_table | neither a deadline nor a user's abort is swallowed |
| `handler_rejects_div_arm`, `handler_rejects_div_finally` | right, and the compiler does it | [ERR-DEADLINE] | arm_refuses_div, finally_refuses_div | refused |
| `undated_div_spawn_rejected`, `algebraic_spawn_no_deadline_tax`, `daemon_never_sees_deadline_exceeded` | right, and the compiler does it | [ERR-DEADLINE] | undated_div_spawn_refused, recursion_accepted, daemon | as the table in spec 0011 |
| `abort_is_affine_safe`, `once_is_affine_safe`, `linear_abort_unwind_exact_once`, `ownership_preserves_linearity` | right, and the compiler does it | [MULTI-HANDLE-ONCE] | once_resumed_twice, once_suspended | one use at most, cleaned up once |
| `multishot_violates_affine_ownership`, `multishot_both_per_branch_try`, `multishot_branch_result_is_branch_local`, `multishot_outer_try_ends_every_branch`, `multishot_finally_accepted_iff_releases_once`, `multishot_inside_finally_answer`, `multishot_accepted_resume_never_outlives_handler`, `multishot_resume_escape_rejected` | about a design that is not in force | [MULTI-DEFERRED] | many_refused, replayable_refused | multishot is a non-goal; the compiler refuses `many`, as the spec says |
| `whole_result_forwarding_allowed`, `result_match_accepts_explicit_failure`, `result_match_allows_wildcard_after_whole_failure`, `ordinary_match_preserves_separate_compilation`, `ordinary_match_allows_wildcard`, `adding_case_breaks_wildcard_free_match`, `naming_all_cases_passes` | right, and the compiler does it | [ERR-MATCH], [TYPE-MATCH-EXHAUSTIVE] | ordinary_match_wildcard, missing_case_refused, failure_all_named | the compiler does it |
| `result_match_rejects_catch_all_reaching_failure`, `guarded_failure_does_not_discharge_catch_all`, `partial_failure_does_not_discharge_catch_all`, `result_match_rejects_catch_all_before_failure` | the rule has changed since | [ERR-MATCH] | gap.py: 112 of 112 | then: refused. Today's spec: a warning, which a project can raise to an error. The compiler follows today's |

### ErrorModelProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `not_add_pos_le`, `not_pos_add_le`, `I64_MIN_le_nat`, `natAbs_le_of_bounds`, `bounds_of_natAbs_le`, `payload_over`, `wrap_fits`, `wrap_under`, `mutualRun_step`, `mutualRun_above`, `bind_ok`, `bind_over`, `site_over` | step in a proof |  |  | says nothing about Osprey on its own |
| `checkedAdd_payload_breaks_tco`, `checkedAdd_site_breaks_tco` | right, and the compiler does it | [ARITH-EFFECT-OPS] | tail_reassociation, tail_reassociation_right | sums must not be rearranged when a fault can say where it came from; the compiler doesn't rearrange them |
| `proved_total_i8_unsound` | right, and the compiler does it | [ARITH-CHECKED-MATH] | narrow_widths | found a compiler bug at the time. Fixed: `int8` faults on -128 / -1 and abs(-128) |
| `widening_i32_mul_total` | right and constructed, but counts for nothing until signed | [ARITH-CHECKED-MATH] | narrow_widths | every pair of operands, at every width: `CheckedMathProofs`, `DivisorMathProofs`; the code is generated from their definitions |
| `nonzero_not_closed_and_still_overflows`, `lossy_syntactic_bypass`, `lossy_semantic_overtaint`, `total_arith_div_zero_collapses`, `rule3_laundering_bypass_unmarked`, `rule3_cons_nil_discard_collapses`, `rule3_http_response_false_positive`, `rule3_unit_empty_catch_silences_effect` | about an old mistake or a rejected choice | [ERR-RESULT] | result_default, discard_refused | argues against a rule or a helper that was dropped |
| `injective_result_to_T_no_collapse` | right, and the compiler does it | [ERR-RESULT] | result_format | `Success` and `Error` never meet |
| `sticky_polled_mutual_runs_past_fault` | right, and the compiler does it | [ARITH-DEVICE-RECOVERY] | gpu_faults, gpu_local_try (probe) | why nothing may run on after a fault; loops stop |
| `tunneling_captures_monomorphic_arith`, `target_id_respects_mask`, `target_id_respects_instance`, `reflect_shared_string_accidental_capture`, `generative_decl_no_capture` | right, and the compiler does it | [STAGE-LOWER-ORDER] | innermost_handler, handler_masks, other_handler_leaves_it_unhandled | the innermost handler of that declaration answers |
| `reflecting_vs_sealed_observational_diff`, `standard_abort_types_both_result_and_early_exit` | right, and the compiler does it | [MULTI-HANDLE-ABORT], [ARITH-EFFECT-OPS] | abort_skips_return_clause, blend | an abort answers for the region; the first fault wins |
| `abort_never_no_resume` | right, and the compiler does it | [MULTI-HANDLE-ABORT] | abort_arm_cannot_resume | an abort can't be resumed |
| `abort_exit_zero_leaks_exact_frees`, `abort_exit_zero_double_frees` | right, and the compiler does it | [EFFECTS-FINALIZATION] | every abort program ends with 0 live objects under arc | WORTH REDOING on the emitted IR; `EmittedTryFinallyChecks` holds it for one program; it counts for nothing until signed |
| `fiber_row_at_spawn_unsound` | right, and the compiler does it | [ERR-FIBER] | fiber_control_refused, fiber_once_refused, fiber_value_operation | why no control operation crosses `spawn`; the compiler refuses it |

### FailurePatternProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `whole_failure_discard_accepted`, `explicit_exhaustive_failure_accepted`, `separate_ordinary_match_allows_wildcard`, `wildcard_only_match_is_inactive`, `whole_result_forwarding_accepted` | right, and the compiler does it | [ERR-MATCH] | failure_all_named, ordinary_match_wildcard; gap.py | accepted |
| `partial_failure_wildcard_rejected`, `top_level_wildcard_reaching_failure_rejected`, `success_arm_activates_failure_check`, `failure_arm_activates_failure_check`, `every_named_case_activates_sibling_wildcard_rejection` | right, and the compiler does it | [ERR-MATCH] | the Auditor's gap.py: 112 of 112 matches | the compiler gives the `implicit-failure` lint. The definition `checkGap5Match` agrees with it everywhere: DESERVES A REAL PROOF for every match |
| `adding_timeout_breaks_missing_arm`, `every_unnamed_case_rejects_missing_arm` | right, and the compiler does it | [ERR-MATCH] | failure_uncovered_refused, missing_case_refused | refused, naming the case |

### GapResolutionProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `omitted_extern_carries_div`, `wrapper_propagates_omitted_extern_div` | right, and the compiler does it | [ERR-MODEL-GAPS-EXTERN] | extern_omitted_div | the caller carries `div` |
| `total_extern_has_no_div`, `total_extern_admissible_in_total_context` | right, and the compiler does it | [ERR-MODEL-GAPS-EXTERN] | extern_total | accepted |
| `extern_rejects_other_effects` | right, and the compiler does it | [ERR-MODEL-GAPS-EXTERN] | extern_other_effect_refused | refused |
| `total_flavors_lower_to_closed_empty`, `omitted_flavors_carry_div` | right, and the compiler does it | [ERR-MODEL-GAPS-EXTERN] | extern_omitted_div, extern_total | run in Default only |
| `natLt_irrefl`, `natLe_refl`, `natLe_succ_right`, `natLe_add_right`, `natLt_succ_self`, `natLt_succ_right`, `natLt_add_pos` | step in a proof |  |  | says nothing about Osprey on its own |
| `nonpos_budget_expires_at_first_poll`, `pos_budget_never_wraps_below_now`, `pos_budget_under_cap_allows_initial_poll`, `wrapping_add_counterexample`, `no_time_remains_at_or_after_cutoff`, `remaining_time_is_positive_before_cutoff` | right and constructed, but counts for nothing until signed | [ERR-MODEL-GAPS-CLOCK] | deadline_table | `WaitRulesProofs.cutoff_never_wraps` and `wait_ends_with_its_budget`, on the generated rule |
| `deadline_equality_expires_on_commit`, `before_deadline_commit_succeeds` | right, and the compiler does it | [ERR-DEADLINE] | deadline_table | the emitted IR for chosen ticks: `EmittedDeadlineChecks.thunk_boxed_tie_expires_and_frees_box`; it counts for nothing until signed |
| `forged_daemon_token_rejected`, `omitted_daemon_token_rejected` | right, and the compiler does it | [ERR-MODEL-GAPS-DAEMON] | daemon_token_cannot_be_made | refused |
| `main_daemon_token_accepted_awaits_plain`, `daemon_cannot_expire` | right, and the compiler does it | [ERR-MODEL-GAPS-DAEMON] | daemon | awaits to the plain value |
| `undated_div_rejected` | right, and the compiler does it | [ERR-DEADLINE] | undated_div_spawn_refused | refused |
| `timed_try_worker_exact_type` | right, and the compiler does it | [ERR-DEADLINE] | deadline_table | the fault stays inside, the deadline outside |
| `deadline_bypasses_inner_try` | right, and the compiler does it | [ERR-DEADLINE] | deadline_passes_try | `try` doesn't take it |
| `default_and_ml_try_finally_lower_identically` | right, and the compiler does it | [ERR-MODEL-GAPS-FINALLY] | finally_order, finally_ml | same behaviour |
| `gpu_arith_fault_stays_bare_result`, `outer_try_yields_success_of_arith_failure` | right, and the compiler does it | [GPU-KERNEL-FAILURE] | gpu_faults | the fault is the kernel's `Error` |
| `backend_abort_crosses_try_untouched`, `backend_abort_runs_cleanup_and_reaches_selector`, `forced_device_decline_never_retries_host`, `gpu_oom_never_fabricates_empty_or_arith` | right, and the compiler does it | [GPU-KERNEL-FAILURE] | gpu_backend_abort (probe) | the abort crosses `try`. NOT RUN on a Metal or OpenCL device here |

### GpuTryProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `launch_status_preserves_arith_kind`, `launch_status_disjoint_from_success_and_backend_failure`, `unpack_pack_roundtrip`, `pack_strictly_monotone_in_lane`, `u32_pack_wraps_without_bound`, `u32_pack_toNat_eq`, `u32_pack_lt_sentinel`, `u32_pack_strictly_monotone`, `u32_unpack_pack_roundtrip` | right and constructed, but counts for nothing until signed | [GPU-KERNEL-FAILURE] | gpu_faults | `GpuFaultRulesProofs`, on the generated `gpu_fault_rules_gen.h` |
| `ArithKind.code_bounds`, `ArithKind.code_injective`, `evalGpu_aborted_arith`, `evalGpu_aborted_user`, `pack_before_next_lane`, `first_word_le_pack`, `first_word_increases`, `atomicMin_comm`, `atomicMin_assoc`, `atomicMin_idem`, `atomicMin_none_left`, `atomicMin_none_right`, `reduceAtomicMin_append`, `reduceAtomicMin_swap`, `gpuMapDispatchAux_bound`, `or_even_low_bit`, `nat_mul4_lor_lt4`, `u32_pack_as_nat`, `u32ChunkAux_bound` | step in a proof |  |  | says nothing about Osprey on its own |
| `gpu_8edccd8f6_nonsticky_overwrites_first_fault`, `gpu_8edccd8f6_unshortcircuited_loop_enters_on_fake_zero` | about an old mistake or a rejected choice | [ARITH-DEVICE-RECOVERY] | gpu_try_in_kernel | the two faults of an old commit; the program they broke now answers right |
| `runGpuFold_eq_runHostFold`, `gpu_try_exact_host_equivalence`, `gpu_try_elvis_contains_arith_locally`, `gpu_try_never_swallows_user_abort`, `runLaneGpu_eq_runLaneHost`, `gpuMapDispatchAux_eq_hostMapLoop`, `gpu_atomic_min_dispatch_eq_host_sequential`, `u32ChunkAux_eq_hostMapLoop`, `u32_chunk_dispatch_eq_hostMapLoop`, `hostMapLoop_append`, `u32_chunked_dispatch_eq_host_sequential`, `runFoldStepGpu_eq_host`, `gpuFold_with_break_eq_hostFold`, `gpuScan_with_break_eq_hostScan`, `gpuFilter_with_break_eq_hostFilter` | right, and the compiler does it | [ARITH-DEVICE-RECOVERY] | gpu_faults, gpu_try_in_kernel | host and device agree: run on the host only, NOT on a Metal or OpenCL device here. WORTH REDOING on the emitted kernel, by translating it |
| `negative_lane_count_refuses_dispatch`, `nonnegative_lane_count_is_preserved` | right, and the compiler does it | [GPU-IOTA] | gpu_negative_count | a negative count is refused |

### KnotProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `all_of_forall` | step in a proof |  |  | says nothing about Osprey on its own |
| `cell_free_returns`, `self_knot_loops`, `relay_knot_loops`, `knots_are_flagged` | right and constructed, but counts for nothing until signed | [ERR-DEADLINE] | positivity_knot_refused, positivity_mutual_refused | `PositivityProofs.call_knots_iff` states it of the generated `positivity.rs` |

### LiteralCopyProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `appendAssoc`, `appendNil` | step in a proof |  |  | says nothing about Osprey on its own |
| `sequential_stores_equal_copy`, `initialized_words_in_order` | right, and the compiler does it | [TYPE-LIST] | list_literal_order | the store order of a list literal. `list_literal` in codegen writes it by hand |

### LogicalTurn.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `independent_waits`, `nested_reentry_balances`, `independent_cannot_release`, `last_leave_admits_waiter`, `resume_carries_driver_owner`, `unowned_resume_preserves_body_owner` | right, and the compiler does it | [EFFECTS-FIBER-PERFORM] | fiber_shared_state, fiber_shared_cell_with_pause, cross_fiber_wait | the code WAS the wrong side: updates were lost (error-model plan) until `effects_turn.h` got one owner. Now 120 runs with a pause between read and write lose none. "Doesn't match the C" was only that the C counts nesting from 1. `effects_turn.h` could be generated |
| `turn_deadline_bypasses_local_arith`, `local_arith_fault_tags_preserved` | right, and the compiler does it | [ERR-DEADLINE] | deadline_passes_try, arith_kinds | codes that the deadline and the faults share in the C runtime; behaves as the spec says |

### LossyCounterProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `guarded_collapses`, `identity_eliminator_always_collapses`, `nonidentity_eliminator_still_collapses` | about an old mistake or a rejected choice | [ERR-RESULT] | result_default | why a lossy counter on `?:` was not built |
| `distinct_constructors_never_collapse` | right, and the compiler does it | [ERR-RESULT] | result_format, structural_equals_result (language test) | `Success` and `Error` never meet |
| `same_name_other_declaration_never_captures`, `other_library_handler_leaves_it_unhandled` | right, and the compiler does it | [STAGE-LOWER-ORDER] | innermost_handler, other_handler_leaves_it_unhandled | an effect answers only for its own declaration |
| `multishot_amounts_output`, `many_spanning_finally_releases_twice`, `many_inside_finally_releases_once`, `multishot_session_exact_trace`, `multishot_session_output` | about a design that is not in force | [MULTI-DEFERRED] | many_refused, replayable_refused | multishot is a non-goal; the compiler refuses `many`, as the spec says |

### MultiDeferredAndUseProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `control_many_rejected_every_flavor`, `replayable_rejected_every_flavor`, `bare_control_equals_control_once`, `bare_control_is_single_shot`, `control_abort_accepted_every_flavor`, `accepted_op_is_value_once_or_abort` | right, and the compiler does it | [MULTI-DEFERRED] | many_refused, replayable_refused, once_suspended | follows from `modifier_errors` |
| `shipped_many_rejected_first`, `shipped_replayable_rejected`, `shipped_accepted_never_many`, `shipped_accepted_never_replayable`, `shipped_bare_control_is_control_once`, `shipped_runtime_control_accepted`, `shipped_existing_rules_unchanged` | right, and the compiler does it | [MULTI-DEFERRED], [MULTI-DECL] | many_refused, replayable_refused, control_on_static_refused, multiplicity_on_value_refused | `EffectOperation::modifier_errors` runs generated code and names every broken rule, so `first` is gone: an order was a copy of the code. `ModifierRulesProofs.lean` says the rest: right and constructed, but counts for nothing until signed |
| `abort_result_not_never_rejected`, `abort_returning_never_accepted`, `accepted_abort_returns_never`, `result_rule_only_for_abort`, `modifier_errors_take_precedence` | right, and the compiler does it | [MULTI-DECL-ABORT-RESULT] | abort_result_not_never | refused. The same generated decision would carry it |
| `never_fits_every_slot`, `never_decides_nothing`, `decision_ignores_bottom`, `never_elements_change_nothing`, `never_beside_a_value_takes_the_value`, `mismatch_still_rejected`, `bottom_only_returned_is_never`, `bottom_in_a_parameter_generalizes`, `decided_wins_over_bottom`, `value_into_never_rejected`, `link_keeps_the_bottom`, `linked_bottom_only_returned_is_never` | right, and the compiler does it | [TYPE-NEVER-BOTTOM] | never_fits, never_refuses_value, never_mismatch | the slot rule is part of inference (`osprey-types`), written by hand |
| `many_usable_as_ordinary_name_but_not_control_modifier` | right, and the compiler does it | [MULTI-DEFERRED] | many_is_a_name | only the modifier is gone |
| `every_target_supports_active_value_and_abort`, `non_native_targets_reject_bare_control` | right, and the compiler does it | [MULTI-WASM] | `once` and `abort` built for six targets | `once` is refused off native |
| `use_bare_ident_rejected`, `use_literal_rejected`, `use_call_and_method_call_accepted`, `use_last_line_rejected`, `use_outside_block_rejected` | right, and the compiler does it | [BLOCK-USE-REJECT] | use_bare_refused, use_literal_refused, use_last_line_refused, use_top_level_refused | refused, naming the fix |
| `use_zero_arg_call_lowers_to_unary_callback`, `use_with_args_appends_callback_last`, `default_and_ml_use_lower_identically`, `use_equals_explicit_call_ast`, `use_scope_matches_explicit_call`, `use_resource_releases_exactly_once`, `use_unrelated_abort_keeps_unwinding`, `use_arith_fault_reifies_after_release` | right, and the compiler does it | [BLOCK-USE] | use_same_as_call | `use` and the written call do the same; one release on a value, a fault and an abort |
| `releaseCount_append`, `argEvents_have_no_release` | step in a proof |  |  | says nothing about Osprey on its own |
| `mut_assign_only_in_handler_arm`, `ordinary_stmt_mutation_rejected` | right, and the compiler does it | [EFFECTS-HANDLER-STATE] | assign_ordinary_statement_refused, assign_needs_mut | refused |

### Positivity.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `fix_rejected`, `fix_value_call_carries_div`, `fix_named_call_unchanged`, `alias_knot_rejected`, `alias_itself_rejected`, `generic_value_call_at_fix_carries_div`, `mutual_a_rejected`, `mutual_b_rejected`, `type_argument_rejected`, `two_argument_negative_rejected`, `any_holder_rejected`, `any_crate_rejected`, `knot_never_returns`, `self_edge_has_no_rank` | right and constructed, but counts for nothing until signed | [ERR-DEADLINE] | positivity_knot_refused, positivity_generic_refused, positivity_mutual_refused, positivity_box_refused | the compiler refuses each knot. `PositivityProofs.knots_iff_hands_itself` proves it for every type table |
| `generic_value_call_judged_generically_misses` | about an old mistake or a rejected choice | [ERR-DEADLINE] | positivity_generic_refused | shows what goes wrong if a generic call is judged once; the compiler judges each use |
| `generic_value_call_at_int_total`, `tree_accepted`, `two_argument_head_accepted`, `callback_accepted`, `callback_value_call_total`, `unrelated_arrow_accepted`, `any_int_field_accepted` | right and constructed, but counts for nothing until signed | [ERR-DEADLINE] | positive_types_accepted | `PositivityProofs.knots_iff_hands_itself`, in the direction "nothing else is refused" |
| `list_accepted`, `bool_or_eq_true`, `bool_or_inl`, `bool_or_inr`, `list_any_true_of_mem`, `list_mem_of_any_true`, `list_mem_append_left`, `list_mem_append_right`, `list_mem_flatMap`, `list_mem_filterMap`, `natRange_length`, `mem_natRange`, `range_loop_mem`, `nat_beq_self`, `nat_beq_eq`, `gReach_refl`, `gReach_mono`, `gReach_step`, `walk_to_gReach`, `gReach_to_walk`, `walk_verts_lt`, `eraseOne_length`, `mem_eraseOne`, `nodup_length_le`, `walk_drop_from_nodup`, `walk_shorten`, `gReach_bounded`, `filter_length_le`, `filter_length_lt`, `graphRank_le`, `lex_lt_of_fst` | step in a proof |  |  | says nothing about Osprey on its own |
| `ranked_chain_bounded`, `total_calls_bounded`, `edge_outside_scc_lowers_rank`, `acyclic_named_call_lowers_callRank`, `value_call_field_dom_lowers_typeRank`, `checker_establishes_rank`, `checker_bounds_total_calls`, `unrelated_value_call_drops_typeRank` | right, and the compiler does it | [ERR-DEADLINE] | positive_types_accepted, recursion_accepted | WORTH REDOING: what the compiler accepts as total ends. No proof today joins `positivity.lean` to termination |

### RecursionDescentProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `descending_arm_finishes`, `descending_recursion_terminates`, `tail_descent_is_accepted`, `fixed_parameter_descent_terminates`, `strict_bounded_ascent_terminates`, `strict_bounded_descent_terminates`, `strict_step_fits_width`, `signed_bounded_ascent_terminates`, `signed_bounded_descent_terminates`, `signed_descent_step_fits_width`, `signed_step_fits_width` | right, and the compiler does it | [ERR-DEADLINE-RECURSION] | recursion_accepted, recursion_mutual_refused | WORTH REDOING: `termination.rs` and `bounded.rs` decide this by hand and could be generated |
| `whole_parameter_call_is_rejected`, `whole_parameter_call_never_returns` | right, and the compiler does it | [ERR-DEADLINE-RECURSION] | recursion_whole_refused | the compiler refuses it |
| `every_result_done` | step in a proof |  |  | says nothing about Osprey on its own |
| `ping_first_call_shrinks_a`, `ping_second_call_shrinks_b`, `per_call_parameter_choice_loops` | right, and the compiler does it | [ERR-DEADLINE-RECURSION] | recursion_per_call_choice_refused | the loop that the spec warns of; the compiler refuses it |
| `rounded_float_step_never_returns` | right, and the compiler does it | [ERR-DEADLINE-RECURSION-BOUNDED] | recursion_float_step_refused | the compiler refuses it |
| `equality_guard_past_bound_never_returns` | right, and the compiler does it | [ERR-DEADLINE-RECURSION-BOUNDED] | recursion_equality_refused | the compiler refuses it |
| `moving_bound_never_closes` | right, and the compiler does it | [ERR-DEADLINE-RECURSION-BOUNDED] | recursion_moving_bound_refused | the compiler refuses it |

### ServerDeadline.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `released_worker_frozen`, `server_step_keeps_safe`, `serve_keeps_safe`, `fresh_request_safe`, `response_follows_exit`, `return_step_keeps_path`, `return_run_keeps_path` | right, and the compiler does it | [ERR-FIBER-SERVER-DEADLINE] | server_timed, server_total | the answer waits for the worker. `http_server*.c` orders this by hand; a candidate for a proof on the runtime's IR |
| `expired_request_answers_unavailable`, `awaited_timed_worker_bounded`, `service_widen`, `expired_request_within_blocking_bound`, `unavailable_is_not_handler`, `handoff_run_is_serve`, `handoff_widen`, `expired_request_answers_within_bounded_handoff` | right, and the compiler does it | [ERR-FIBER-SERVER-DEADLINE] | server_timed | the 503 arrives. The number of steps is about the model's own clock |
| `total_handler_never_unavailable` | right, and the compiler does it | [ERR-FIBER-SERVER-DEADLINE] | server_total, server_untimed_refused | a total handler is never answered 503 |
| `one_quantum_is_insufficient`, `sending_after_completion_can_be_delayed` | about an old mistake or a rejected choice | [ERR-FIBER-SERVER-DEADLINE] | server_timed | shows which time bound can't be promised; the spec promises none |
| `response_write_valid`, `response_budget_decreases`, `response_poll_stays_within_budget`, `response_retry_never_extends_budget`, `response_refuses_write_on_or_after_expiry`, `response_progress_skips_poll`, `response_blocked_wait_expires` | right and constructed, but counts for nothing until signed | [ERR-FIBER-SERVER-DEADLINE] | server_timed | `WaitRulesProofs.response_gets_its_limit` and `wait_ends_with_its_budget`, on the generated `wait_rules.h` |

### SpecConsistencyProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `append_single_cancel`, `nat_beq_refl`, `nat_beq_false_of_ne`, `never_has_no_value`, `either_reachable_arm_supplies_value`, `joining_two_never_arms_is_uninhabited` | step in a proof |  |  | says nothing about Osprey on its own |
| `render_injective` | right, and the compiler does it | [ERR-RESULT-FORMAT] | result_format, stack_of_failures | different values print differently. For every value: nothing shows it |
| `expect_bare_is_success` | right, and the compiler does it | [TYPE-VARIANCE-COERCION] | stack_of_failures | a bare value becomes a `Success` |
| `eq_rejects_result` | right, and the compiler does it | [ERR-RESULT] | equals_on_result_refused | refused |
| `seqRes_sound`, `seqRes_refl`, `seqRes_success_failure` | spec and claim right, compiler wrong | [BUILTIN-STRUCTURAL-EQUALS] | structural_equals_result (language test) | the compiler refused to compare two `Result`s and its tests held that in place. FIXED in 916097a5 (#982). Back as `EmittedResultEquality.sameText_every` and `sameNumber_every`, on the emitted IR; it counts for nothing until signed |
| `try_fault_forgets_site`, `same_kind_faults_equal` | right, and the compiler does it | [ARITH-EFFECT-OPS] | arith_kinds | faults of a kind are equal |
| `open_then_use_succeeds`, `use_after_close_fails`, `failure_is_no_integer` | spec and claim right, compiler wrong | [ERR-RESULT], [BUILTIN-JSON], [BUILTIN-WEBSOCKET] | failure_is_no_number | sixteen builtins answered a failure as a number, against their specs, and a JSON test held it in place. FIXED (#986) |
| `close_is_idempotent` | spec and claim right, compiler wrong | [BUILTIN-WEBSOCKET] | failure_is_no_number | closing twice does nothing, as it should; using the closed handle answered a number. FIXED (#986) |
| `input_lines_then_none`, `input_none_only_at_eof`, `input_empty_line_distinct_from_eof` | right, and the compiler does it | [BUILTIN-INPUT] | input_eof | an empty line is `Some`, the end is `None` |
| `evalK_eq_bind`, `abort_needs_no_continuation`, `handler_passes_other_abort`, `handler_catches_own_abort` | right, and the compiler does it | [MULTI-HANDLE-ABORT] | abort_skips_return_clause, user_abort_passes_try, wasm32 abort run | an abort needs no continuation: it runs on wasm32 |
| `dead_wait_diverges`, `dead_wait_reaches_deadline`, `dead_wait_not_early` | right, and the compiler does it | [ERR-DEADLINE] | wait_nobody_wakes | the wait ends at the deadline. Arithmetic of it: `WaitRulesProofs`; it counts for nothing until signed |
| `discarded_result_rejected`, `unused_result_binding_warns` | right, and the compiler does it | [ERR-LINT-UNUSED], [ERROR-RESULT-DISCARD] | lint run; discard_refused | warned; refused |
| `cancel_reaches_main`, `done_reaches_main` | about a design that is not in force | [CANCEL-JOIN] |  | the spec marks cancellation as not built |
| `option_covariant_keeps_variant`, `option_coerce_id` | right, and the compiler does it | [TYPE-VARIANCE-COERCION] | abort_skips_return_clause, input_eof | an `Option` keeps its case |
| `repeat_zero_is_empty`, `repeat_negative_fails` | right, and the compiler does it | [BUILTIN-STRING-REPEAT] | repeat | as the spec says |
| `slash_never_overflows` | right, and the compiler does it | [ARITH-EFFECT] | slash_never_overflows | `/` never overflows |
| `intDiv_min_neg_one_overflows` | right and constructed, but counts for nothing until signed | [ARITH-CHECKED-MATH] | arith_kinds, blend, narrow_widths | every pair of operands, at every width: `CheckedMathProofs`, `DivisorMathProofs`; the code is generated from their definitions |
| `port_unport`, `unport_port`, `port_preserves_match` | about an old mistake or a rejected choice | [ERR-RESULT] |  | about renaming `Error` in an old migration; finished |
| `queued_worker_cannot_access_caller_cleanup_stacks`, `queued_worker_restores_caller_evidence`, `snapshot_holds_environment_after_activation_exits`, `snapshot_release_balances_all_copied_references` | right, and the compiler does it | [ERR-FIBER] | fiber_value_operation, fiber_shared_state, fiber_await_twice (#988) | the caller's handlers are back after the fiber, nothing is left live. The counting is `arc_count` (`ArcCountProofs`); it counts for nothing until signed |
| `orDefault_success`, `orDefault_failure`, `discardError_success`, `discardError_failure`, `mapError_id`, `mapError_comp`, `discardError_mapError` | right, and the compiler does it | [ERR-DROP], [ERR-RESULT] | result_default, result_helpers | as the spec says; stated twice, also in DocAudit |
| `python_none_and_unit_match_default`, `python_none_expr_distinct_from_unit`, `python_return_none_under_none_is_unit` | right, and the compiler does it | [FLAVOR-PYTHON-FUNCTIONS] | python_none, python_unit_is_not_none | `None` and Unit stay apart |

### TraitProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `trait_is_tail_resumptive_effect`, `discharge_bind`, `abort_is_not_a_trait`, `coherence`, `resolution_terminates`, `Result.map_id`, `Result.map_comp`, `Chainable.map_id`, `Chainable.map_comp`, `empty_row_is_pure`, `trait_call_performs_nothing`, `pure_arms_are_a_dictionary`, `trait_discharge_commutes`, `evidence_sem`, `elaborate_sem`, `insertAt_inj`, `hole_deterministic`, `hole_ambiguous_without_rule` | about a design that is not in force | docs/plans/language/traits.md |  | Osprey has no traits; no program can be run. Kept for the plan |

### TryFinallyProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `steps_have_no_cleanup`, `cleanups_append_one`, `lastEv_append_one` | step in a proof |  |  | says nothing about Osprey on its own |
| `cleanup_exactly_once`, `success_answers_success`, `arith_answers_failure`, `other_abort_passes_through`, `cleanup_runs_last`, `no_finally_is_plain_try` | right, and the compiler does it | [EFFECTS-FINALIZATION] | finally_order, nested_finally_first_fault, finally_ml | for one program on the emitted IR: `EmittedTryFinallyChecks`. For every body: nothing shows it; it counts for nothing until signed |
| `wasm_empty_frame_tail_return`, `wasm_split_reads_same_target`, `wasm_split_writes_same_target`, `wasm_split_restores_parent_record`, `wasm_guarded_primitive`, `wasm_unguarded_primitive_preserves_pending`, `wasm_remainder_clear_loop`, `wasm_remainder_guard_first_taken` | about an old mistake or a rejected choice | [MULTI-WASM] | abort and finally on wasm32: `clean clean 5 -9` as native | justified single optimisations of the wasm back end, about a model of them; the program behaves |

### TrySurfaceProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `try_reifies_fault`, `try_reifies_value`, `try_never_faults`, `try_passes_user_abort`, `try_fault_is_not_a_success`, `elvis_lazy`, `elvis_failure_is_fallback`, `try_elvis_literal_never_faults`, `try_elvis_passes_user_abort` | right, and the compiler does it | [ARITH-CHECKED], [PATTERN-RESULT-DEFAULT] | user_abort_passes_try, result_default, try_binds | for every body: nothing says it of the emitted IR. `EmittedSafetyChecks` holds chosen inputs; it counts for nothing until signed |
| `div_zero_is_divideByZero`, `rem_zero_is_remainderByZero`, `checked_overflow_of_gt`, `min_div_neg_one_is_overflow`, `min_rem_neg_one_is_zero`, `max_plus_one_is_overflow`, `price_division_guard` | right and constructed, but counts for nothing until signed | [ARITH-CHECKED-MATH] | arith_kinds, blend, narrow_widths | every pair of operands, at every width: `CheckedMathProofs`, `DivisorMathProofs`; the code is generated from their definitions |
| `neg_one_ne_zero`, `not_succ_ofNat_le`, `not_add_one_le`, `binVal_add_eq`, `div_neg_one_aux`, `rem_neg_one_aux`, `natAbs_gt_one`, `natAbs_le_of_bounds`, `bounds_of_natAbs_lt`, `neg_in_bounds_iff`, `division_guard_aux` | step in a proof |  |  | says nothing about Osprey on its own |
| `first_fault_wins`, `two_sites_one_value` | right, and the compiler does it | [ARITH-EFFECT-OPS] | arith_kinds, blend | the first from the left, with no site |
| `binVal_sound`, `sound`, `accepted_program_returns_a_value`, `bare_arithmetic_is_rejected` | right, and the compiler does it | [ARITH-EFFECT-DISCHARGE] | bare_arithmetic_refused | WORTH REDOING: an accepted program never ends in an unhandled fault. `effect_rows` decides it by hand |
| `A_arith_parse`, `A_limit_parse`, `A_limit_accepted`, `A_divisible_accepted`, `A_two_tests_accepted`, `A_divisible_total` | right, and the compiler does it | [ARITH-CHECKED] | try_binds | `try` covers the comparison |
| `price_branch_equivalent` | about a prototype, not the compiler | [ARITH-CHECKED] | arith_kinds | about a C prototype |
| `A_B_agree_on_arithmetic`, `B_limit_parse`, `B_limit_rejected`, `B_divisible_rejected`, `B_two_tests_rejected`, `B_limit_needs_parens`, `B_compare_result_accepted`, `precedence_dispute_never_runs_wrong` | about an old mistake or a rejected choice | [ARITH-CHECKED] | try_binds | compares the chosen precedence with the one not chosen |
| `A_compare_result_rejected`, `A_compare_result_parens_accepted`, `operand_needs_parens` | right, and the compiler does it | [ARITH-CHECKED] | equals_on_result_refused, try_as_operand_refused, try_binds | as the spec says |
| `new_case_breaks_every_strict_match`, `catch_all_survives_new_case`, `catch_all_takes_the_new_case`, `strict_match_runs_the_named_arm`, `strict_implies_lax` | right, and the compiler does it | [TYPE-MATCH-EXHAUSTIVE] | missing_case_refused, failure_all_named, ordinary_match_wildcard | a new case breaks a match that names its cases. Exhaustiveness in `pattern.rs` could be generated |

### WorkflowProofs.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `first_ticket_owns_probe`, `second_ticket_cannot_take_probe`, `foreign_ticket_cannot_settle_probe`, `stale_generation_cannot_settle_probe`, `discarded_grant_still_reopens`, `healthy_probe_survives_finalization`, `exhausted_generation_fails_closed`, `exhausted_ticket_is_not_reused`, `failure_at_deadline_times_out`, `attempt_limit_stops_retry`, `backoff_at_deadline_stops_retry`, `terminal_and_rejected_do_not_retry` | right, and the compiler does it | [RESILIENCE-BREAKER], [RESILIENCE-RETRY] | resilient_call_workflow (language test, 4 of 4) | about the example library, not the compiler. Its rules are Osprey code: a candidate for a proof written in Osprey (0058), waiting for the link to shipped code |

### compare/EmittedDeadlineChecks.lean, deleted, counts for nothing

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `poll_at_deadline`, `poll_after_deadline`, `poll_before_deadline`, `commit_at_deadline_without_loop`, `commit_before_deadline_without_loop`, `poll_compares_ticks_as_unsigned`, `every_cycle_checks_deadline`, `every_return_checks_deadline_after_work` | about a prototype, not the compiler | [ERR-DEADLINE] | deadline_table, deadline_passes_try | the IR of a prototype. The same claims about the emitted IR are `EmittedDeadlineChecks` today; it counts for nothing until signed |

### compare/EmittedPriceChecks.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `divides_toward_zero`, `handles_zero_divisor`, `handles_division_overflow`, `handles_multiplication_overflow`, `handles_addition_overflow`, `accepts_minimum_quotient`, `accepts_half_minimum` | about a prototype, not the compiler | [ARITH-CHECKED] | arith_kinds, blend | the IR of a prototype. The emitted IR is held by `EmittedSafetyChecks` today; it counts for nothing until signed |

### compare/PlannedChecks.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `share_divides`, `share_truncates_toward_zero`, `share_by_zero_is_divide_by_zero`, `share_least_by_minus_one_is_overflow`, `share_least_by_one_is_exact`, `blend_exact`, `blend_product_overflow`, `blend_first_fault_wins`, `blend_divide_by_zero`, `blend_remainder_by_zero`, `blend_division_before_remainder`, `blend_quotient_overflow`, `remainder_least_by_minus_one_is_zero`, `remainder_least_by_zero_is_remainder_by_zero`, `remainder_takes_the_dividend_sign`, `blend_remainder`, `blend_negative_remainder` | about a prototype, not the compiler | [ARITH-CHECKED] | blend, arith_kinds | the IR of a prototype of `try`. The same inputs give the same answers on the compiler |
| `or_zero_success`, `or_zero_failure`, `report_success`, `report_overflow`, `report_divide_by_zero`, `report_remainder_by_zero` | about a prototype, not the compiler | [PATTERN-RESULT-DEFAULT] | blend, result_default | the IR of a prototype; the compiler gives the same answers |
| `blend_ledger`, `report_ledger`, `describe_ledger` | about a prototype, not the compiler | [GC-ARC-PERCEUS] | blend, stack_of_failures | a claim for every input, but about the IR of a prototype, and also true of code that always crashes. WORTH REDOING on the emitted IR of `blend.osp`: nothing is freed twice or left |
| `load_passes_success_through`, `load_parse_keeps_position`, `load_wraps_divide_by_zero`, `describe_success`, `describe_divide_by_zero`, `describe_parse` | about a prototype, not the compiler | [ERR-PAYLOAD] | stack_of_failures | the IR of a prototype; the compiler keeps each payload whole |
| `collatz_two_before_deadline`, `collatz_four_before_deadline`, `collatz_one_is_done`, `collatz_at_deadline`, `collatz_past_deadline`, `every_cycle_polls` | about a prototype, not the compiler | [ERR-DEADLINE] | deadline_table | the IR of a prototype. `EmittedDeadlineChecks.spin_every_cycle_polls` says it of the emitted IR; it counts for nothing until signed |

### probes/ResumeAtDeadline.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `resume_at_expiry_rejected` | right, and the compiler does it | [ERR-DEADLINE] | deadline_table | the row "resume at tick 10" of the table in spec 0011. Belongs in `wait_rules.lean` |

## The models of the tools

These 186 claims were about handwritten models in `src/toolchain/benchmarks/proof/tools/`, judged the same way. Nothing generated code from those files, so none of them comes back as it was. Where the same claim is made about what ships, the row names that file; it counts for nothing until two agents sign it.

### ArcAnalysis.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `rebound_never_lends`, `dead_never_lends`, `rebound_has_no_borrower`, `borrow_read_is_live` | right, and the compiler does it | [MEM-OWNERSHIP-STATIC-BORROWS] | borrow_from_mut, borrow_from_let | a `mut` lends to nobody: refused. A borrower keeps its owner alive: 0 live objects, right text |
| `rodata_never_promoted`, `arm_owned_never_promoted`, `promoted_join_counted_arms_own`, `ownership_refuses_unmovable_arm`, `mark_gate_protects_outer`, `named_never_taken_by_phi`, `lent_never_taken_by_phi` | right, and the compiler does it | [GC-ARC-PERCEUS] | join_of_owners | one owner whichever arm ran: right text and 0 live objects under `arc` and `ownership`. The model was a copy of `arc/phi.rs`, so breaking that file did not break it |

### ArcLifetime.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `parked_is_absorbing`, `parked_never_reclaims`, `immortal_is_absorbing`, `immortal_never_reclaims`, `no_double_reclaim`, `immortal_forever` | right and constructed, but counts for nothing until signed | [IR-LEAN-ARC] | `arc-breaks/breaks.txt` | `EmittedArcRuntime.lives_until_the_last_release`, for every address, count, layout and order of calls |
| `reclaim_iff_last_release`, `retain_at_max_saturates`, `retain_release_pair` | right and constructed, but counts for nothing until signed | [IR-LEAN-ARC] | `arc-breaks/breaks.txt` | `EmittedArcRuntime.drop_does` and `retain_does`, for every address and count |
| `run_balanced`, `run_append`, `alloc_balanced_release_reclaims_once` | right and constructed, but counts for nothing until signed | [IR-LEAN-ARC] | `arc-breaks/breaks.txt` | `EmittedArcRuntime.lives_until_the_last_release`, for calls in any order, not only in pairs |

### BoundedIntervals.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `inInt64Bool_eq_true`, `int_in_range_of_bounds`, `checkedOp_some_iff`, `checkedMul_some_iff`, `span_sound`, `min_le_both`, `le_max_both`, `min4_le_1`, `le_max4_1`, `min4_inInt64`, `max4_inInt64`, `mul_between_left`, `mul_between_right`, `mul_in_four_corners`, `my_min_self`, `my_max_self`, `my_min_assoc`, `my_max_assoc`, `int64Min_le_max`, `clampInt64_mono`, `clampInt64_min`, `clampInt64_max`, `int_ofNat_le_negSucc_absurd`, `int_negSucc_le_negSucc`, `tdiv_mono_left`, `tdiv_anti_right_nonneg`, `tdiv_mono_right_nonpos`, `bitAndN_le_right`, `bitAndN_comm`, `bitAndW_nonneg_right`, `bitAndW_comm`, `fdiv_nonneg_eq_nat`, `toNat_le_toNat_of_le` | step in a proof |  |  | says nothing about Osprey on its own |
| `multiply_listFold_eq_multiply`, `multiplyListFold_sound` | about a prototype, not the compiler |  |  | a second way to write the product rule, which nothing ships |
| `add_sound`, `subtract_sound`, `multiply_sound`, `multiply_overflow_rejects`, `satAdd_sound`, `satSub_sound`, `satMul_sound`, `clampInt64_inInt64` | right and constructed, but counts for nothing until signed | [TYPES-DISCIPLINE-REFERENCE] | `bounded/tests/rules.ospml` | `IntervalMathProofs`: `sum_range`, `sum_known`, `difference_range`, `difference_known`, `product_exact`, `product_known` and the three `capped…_held` |
| `covers_refl`, `covers_trans`, `covers_sound`, `literal_sound`, `length_sound` | right and constructed, but counts for nothing until signed | [TYPES-DISCIPLINE-REFERENCE] | `bounded/tests/rules.ospml` | `IntervalMathProofs.covers_iff`; the range of a literal and of a length are read off, and the tests hold them |
| `intDiv_sound`, `rem_nonneg_sound`, `bitAnd_one_sound`, `bitAnd_both_sound` | right and constructed, but counts for nothing until signed | [TYPES-DISCIPLINE-REFERENCE] | `bounded/tests/rules.ospml` | `IntervalMathProofs`: `quotient_exact`, `remainder_exact`, `mask_known`, `mask_exact` |
| `min_sound`, `max_sound`, `min_unknown_sound`, `max_unknown_sound`, `clamp_unknown_sound`, `join_sound`, `intersect_sound`, `shiftRight_tight_sound`, `shiftRight_nonneg_sound` | right and constructed, but counts for nothing until signed | [TYPES-DISCIPLINE-REFERENCE] | `bounded/tests/rules.ospml` | `IntervalHullProofs`: `hull_is_least`, `both_iff`, `an_overlap_has_a_number`, `shift_reached` |
| `effect_handle_sound` | right, and the compiler does it | [VERIFY-EFFECTS-CALLER], [VERIFY-EFFECTS-HANDLER] | `bounded/tests/effect_cases.ospml` | WORTH REDOING on the checker itself, which is handwritten Osprey |

### CheckedAddTco.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `checkedAdd_assoc`, `foldR_spec`, `foldAcc_spec` | step in a proof |  |  | says nothing about Osprey on its own |
| `tco_checked_add_sound`, `tco_checked_add_zero_base_signed` | right, and the compiler does it | [ARITH-EFFECT-OPS] | tail_sum_edges, tail_reassociation, tail_reassociation_right | the loop gives the value and the fault of the recursion, to the last number that fits. WORTH REDOING: which sums become a loop is decided by hand in `tco.rs` |

### EffectRows.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `mem_append`, `mem_union_left`, `mem_union_right`, `mem_filter`, `subsumes_refl`, `subsumes_trans`, `discharge_subsumes`, `discharge_complete` | step in a proof |  |  | says nothing about Osprey on its own |
| `discharge_removes`, `handle_discharges_body`, `entry_valid_handle_complete` | right, and the compiler does it | [EFFECTS-ARM-SCOPE] | arm_performs_outward, innermost_handler | a handled effect does not escape, and the program is accepted |
| `handle_arm_effects_escape`, `entry_valid_no_unhandled` | right, and the compiler does it | [EFFECTS-ARM-SCOPE] | arm_performs_outward, arm_performs_unhandled_refused, other_handler_leaves_it_unhandled | an arm performs outside its own handler: the one around it answers, and without one the program is refused |

### FiberDeadline.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `tree_accessible`, `no_chain_from`, `tick_keeps_settled`, `algebraic_running`, `fiber_step_keeps_settled`, `two_more`, `one_more`, `work_burns`, `clone_burns`, `resume_burns`, `cleanup_fits`, `fiber_step_burns_fuel`, `tick_keeps_fuel`, `steps_bounded`, `fuel_at_most`, `no_fuel_is_done`, `nothing_left`, `fiber_step_keeps_stopped`, `run_keeps_stopped`, `spent_one`, `still_running_spent`, `active_run_to_run` | step in a proof |  |  | says nothing about Osprey on its own |
| `forever_is_not_algebraic`, `algebraic_needs_no_deadline`, `untimed_cannot_expire` | right, and the compiler does it | [ERR-DEADLINE] | undated_div_spawn_refused, recursion_accepted, daemon | a body that may not end needs a deadline or a daemon; one that ends needs neither, and never expires |
| `terminal_within_bound`, `expired_can_cancel`, `not_done_can_step`, `done_is_final`, `diverging_unbounded_before_deadline`, `cancellation_delivered`, `expired_step_preserves_deadline_path`, `expired_run_preserves_deadline_path` | right, and the compiler does it | [ERR-DEADLINE] | deadline_table, kill_deadline_unpolled_loop, deadline_passes_try | work that never ends is ended at its deadline, its cleanup runs, and no inner `try` takes the abort. The bound in steps was the model's: it assumed that every loop polls |
| `expired_return_rejected` | right, and the compiler does it | [ERR-DEADLINE] | deadline_table, deadline_in_cleanup | a budget of 0 has expired: equality belongs to expiry. The rule ships from `deadline_rules.lean` |
| `done_holds_no_copies`, `expired_copies_frozen`, `active_step_preserves_single_copy`, `active_run_preserves_single_copy` | about a design that is not in force | [MULTI-DEFERRED] | many_refused | a continuation that is resumed more than once is refused, so there is no copy |

### FiberDeadlineService.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `service_elapsed`, `service_finishes`, `minNat_zero_right`, `minNat_le_left`, `minNat_le_right`, `active_service_to_service`, `active_service_to_run`, `sub_eq_zero_of_le_pure`, `add_sub_of_le_pure`, `service_done_stays` | step in a proof |  |  | says nothing about Osprey on its own |
| `active_service_preserves_single_copy`, `single_resume_deadline_service_bound` | about a design that is not in force | [MULTI-DEFERRED] | many_refused | about copies of a continuation |
| `expired_wait_is_zero`, `clamped_wait_within_remaining`, `clamped_wake_bounded_by_deadline`, `unclamped_wait_exceeds_bound` | right, and the compiler does it | [ERR-DEADLINE] | deadline_in_cleanup, wait_nobody_wakes | a wait of 20 s with 60 ms left ends at the deadline. `wait_rules.lean` generates the length of a wait |
| `expired_finishes_within_service_bound`, `runtime_single_resume_service_bound`, `expired_can_starve` | assumes what the code doesn't check | [ERR-DEADLINE] |  | each bounds the time if every step takes at most a given time. Nothing checks that, and the spec promises no such bound |
| `committed_return_service_bound` | right, and the compiler does it | [ERR-DEADLINE] | deadline_in_cleanup, `deadline_result_ready.test.osp`, `http_server_deadline` | a value that was ready in time survives finalizers that end late: the compiler commits it before the `finally`. It speaks of a model of that, so it counts for nothing |

### FiberDeadlock.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `step_keeps_known`, `step_keeps_live`, `step_keeps_stuck`, `stuck_for_ever`, `stuck_never_runs`, `reachable_wait_is_live` | right, and the compiler does it | [CONCURRENCY-DEADLOCK] | `fibers_blocked_for_ever_are_named_by_the_collector`, `fiber_runtime_tests` | the argument is sound and the collector follows it: one stuck fiber reported, and one whose channel is still named woken. WORTH REDOING on the loop in `memory_gc_waits.h`: still owed |

### FiberLifetime.lean

| Names | Verdict | Rule | Programs | Why |
| --- | --- | --- | --- | --- |
| `acquire_one`, `release_one`, `run_step`, `occurrences_append`, `held_step`, `pushed_cons`, `drained_pending`, `pushed_drain` | step in a proof |  |  | says nothing about Osprey on its own |
| `run_valid`, `freed_iff`, `freed_is_final`, `awaits_valid`, `spawn_then_both_release`, `channel_then_handle_release` | right and constructed, but counts for nothing until signed | [CONCURRENCY-FIBER-LIFETIME] | `fiber_runtime_tests` | `EmittedFiberLifetime`, on the IR of `handle_lifetime.h`, for any calls in any order and any function at the object's `free`. What each `free` that ships does with the object is owed |
| `share_is_acquire`, `free_is_release`, `free_last_iff` | right and constructed, but counts for nothing until signed | [IR-LEAN-OWNERSHIP-RT] | `ownership-breaks/breaks.txt` | `EmittedOwnershipRuntime.share_does` and `free_does`, `EmittedOwnershipLives.any_calls` |
| `dead_list_conserves`, `drained_releases_each_once` | right, and the compiler does it | [CONCURRENCY-FIBER-LIFETIME] | `fiber_runtime_tests`: 50,000 fibers dropped | WORTH REDOING on the emitted IR of the list that finalizers fill: still owed |

## Match checking generated from Lean

- [ ] `match-search-3/match-search.patch`, on `f8dc2e0d`; its README has nine open steps (where to find it: [left over from v0.52.1](contracts-and-verified-code.md#left-over-from-v0521-verify-unfinished)). Run two programs on the last release and log what fails: `a.osp` passes `--check` and doesn't build, `b.osp` is a complete match that is refused. `c.osp` shows a fault of the patch itself.
