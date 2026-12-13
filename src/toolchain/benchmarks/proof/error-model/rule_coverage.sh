#!/usr/bin/env bash
# [ERR-MODEL-SEVEN] Every rule of the plan, with the kernel-checked theorems that state
# it. Fails if a named theorem is missing from its file, so the table cannot go stale.
# The files themselves are checked by run_all.sh and `make _check_fiber_proofs`.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
fiber="$here/../tools/FiberDeadline.lean"
missing=0

rule() {
  local number=$1 title=$2 file=$3 path names=() name
  shift 3
  path="$here/$file"
  [[ $file == FiberDeadline.lean ]] && path="$fiber"
  for name in "$@"; do
    if grep -Eq "^[[:space:]]*theorem $name( |$|:)" "$path"; then names+=("$name")
    else echo "MISSING rule $number: theorem $name in $file" >&2; missing=1; fi
  done
  printf 'Rule %-2s %-46s %-28s %s\n' "$number" "$title" "$file" "${names[*]}"
}

rule 1  "Result is Success or Failure"                  TrySurfaceProofs.lean        try_fault_is_not_a_success try_reifies_value
rule 1  "the two cases never collapse"                  LossyCounterProofs.lean      distinct_constructors_never_collapse
rule 2  "Arith is sealed; try is its one handler"       TrySurfaceProofs.lean        try_reifies_fault try_never_faults bare_arithmetic_is_rejected try_passes_user_abort sound
rule 2  "try precedence"                                TrySurfaceProofs.lean        A_limit_accepted B_limit_rejected precedence_dispute_never_runs_wrong operand_needs_parens
rule 3  "fault kinds, fixed per operator, site-less"    TrySurfaceProofs.lean        div_zero_is_divideByZero rem_zero_is_remainderByZero min_div_neg_one_is_overflow min_rem_neg_one_is_zero first_fault_wins two_sites_one_value
rule 3  "fault kinds on planned IR"                 compare/PlannedChecks.lean  blend_first_fault_wins blend_divide_by_zero blend_remainder_by_zero remainder_least_by_minus_one_is_zero share_least_by_minus_one_is_overflow
rule 4  "user aborts never resume and run cleanup"      ErrorModelProofs.lean        abort_never_no_resume abort_exit_zero_leaks_exact_frees abort_exit_zero_double_frees
rule 4  "finally runs exactly once on abort"            Draft7AdversarialProofs.lean finally_env_exact_once_with_abort_edge once_abandon_body_finally_abort_forwarded
rule 4  "a handled abort runs the arm"                  EffectRowSoundness.lean      abort_runs_the_arm
rule 4  "try … finally cleanup exactly once"            TryFinallyProofs.lean        cleanup_exactly_once cleanup_runs_last other_abort_passes_through
rule 4  "Default and ML try … finally parity"           GapResolutionProofs.lean     default_and_ml_try_finally_lower_identically
rule 5  "identity is the declaration; mask; instances"  ErrorModelProofs.lean        generative_decl_no_capture target_id_respects_mask target_id_respects_instance
rule 5  "instances are second-class"                    Draft7AdversarialProofs.lean second_class_capture_closed_no_dangling_perform closed_escape_summary_rejects_forwarding propagation_marks_only_escapes escape_propagates_through_two_helpers
rule 6  "?: is lazy and local"                          TrySurfaceProofs.lean        elvis_lazy elvis_failure_is_fallback try_elvis_literal_never_faults try_elvis_passes_user_abort
rule 6  "?: on planned IR"                          compare/PlannedChecks.lean  or_zero_success or_zero_failure
rule 7  "wildcard-free sum match breaks on new case"    TrySurfaceProofs.lean        new_case_breaks_every_strict_match catch_all_takes_the_new_case strict_match_runs_the_named_arm
rule 7  "no catch-all reaching Failure; ordinary E"     ErrorModelKernelProofs.lean  whole_result_forwarding_allowed result_match_rejects_catch_all_reaching_failure guarded_failure_does_not_discharge_catch_all partial_failure_does_not_discharge_catch_all result_match_allows_wildcard_after_whole_failure ordinary_match_preserves_separate_compilation adding_case_breaks_wildcard_free_match
rule 7  "Result sum payload on planned IR"              compare/PlannedChecks.lean   load_parse_keeps_position load_wraps_divide_by_zero describe_parse describe_ledger
rule 7  "single-match closed-union check in Failure"    FailurePatternProofs.lean    whole_failure_discard_accepted partial_failure_wildcard_rejected explicit_exhaustive_failure_accepted adding_timeout_breaks_missing_arm separate_ordinary_match_allows_wildcard wildcard_only_match_is_inactive whole_result_forwarding_accepted success_arm_activates_failure_check failure_arm_activates_failure_check every_named_case_activates_sibling_wildcard_rejection every_unnamed_case_rejects_missing_arm
rule 8  "nothing crosses a fiber or a C call"           EffectRowSoundness.lean      nothing_crosses_a_fiber_boundary nothing_crosses_a_c_call faulting_fiber_body_is_rejected fiber_body_cannot_use_spawners_choice
rule 9  "wrapAdd, satAdd, checkedAdd stay"              EffectRowSoundness.lean      wrapAdd_in_range wrapAdd_exact_when_it_fits satAdd_in_range satAdd_exact_when_it_fits checkedAdd_never_faults checkedAdd_is_try_add
rule 10 "device equals host, first fault, early stop"   GpuTryProofs.lean            gpu_try_exact_host_equivalence gpu_atomic_min_dispatch_eq_host_sequential u32_chunked_dispatch_eq_host_sequential gpuFold_with_break_eq_hostFold gpuScan_with_break_eq_hostScan gpuFilter_with_break_eq_hostFilter
rule 10 "ArithFault result + GpuBackend abort split"    GapResolutionProofs.lean     gpu_arith_fault_stays_bare_result outer_try_yields_success_of_arith_failure backend_abort_crosses_try_untouched backend_abort_runs_cleanup_and_reaches_selector forced_device_decline_never_retries_host gpu_oom_never_fabricates_empty_or_arith
rule 11 "multishot: cleanup, aborts, own Result"        Draft7AdversarialProofs.lean many_finally_runs_exact_once_with_abort_hook many_outer_abort_stops_later_branches many_pre_arm_guard_exact_once
rule 11 "branch results and cleanup traces"             LossyCounterProofs.lean      multishot_amounts_output multishot_session_exact_trace multishot_session_output many_spanning_finally_releases_twice many_inside_finally_releases_once
rule 11 "each branch of a try gets its own Result"      EffectRowSoundness.lean      each_branch_gets_its_own_result both_keeps_the_failure_and_the_value abort_in_branch_stops_the_later_branch
rule 12 "forever is not algebraic; deadlines"           FiberDeadline.lean           forever_is_not_algebraic terminal_within_bound cancellation_delivered expired_copies_frozen expired_return_rejected untimed_cannot_expire
rule 12 "div in arms, spawn and try"                    ErrorModelKernelProofs.lean  handler_rejects_div_arm handler_rejects_div_finally undated_div_spawn_rejected try_never_swallows_deadline
rule 12 "deadline poll on planned IR"               compare/PlannedChecks.lean  every_cycle_polls collatz_at_deadline collatz_past_deadline
rule 12 "extern ![], relative ms clock, DaemonToken"    GapResolutionProofs.lean     omitted_extern_carries_div total_extern_has_no_div wrapper_propagates_omitted_extern_div total_flavors_lower_to_closed_empty nonpos_budget_expires_at_first_poll pos_budget_never_wraps_below_now deadline_equality_expires_on_commit forged_daemon_token_rejected main_daemon_token_accepted_awaits_plain daemon_cannot_expire deadline_bypasses_inner_try
rule 12 "recursion is div unless it descends"     RecursionDescentProofs.lean     descending_arm_finishes descending_recursion_terminates whole_parameter_call_is_rejected tail_descent_is_accepted whole_parameter_call_never_returns fixed_parameter_descent_terminates per_call_parameter_choice_loops strict_bounded_ascent_terminates strict_bounded_descent_terminates strict_step_fits_width equality_guard_past_bound_never_returns moving_bound_never_closes signed_bounded_ascent_terminates signed_step_fits_width signed_bounded_descent_terminates signed_descent_step_fits_width rounded_float_step_never_returns
rule 12 "a lambda reading a reassigned cell is div" KnotProofs.lean               all_of_forall cell_free_returns self_knot_loops relay_knot_loops knots_are_flagged
echo "program: an accepted program leaves no unhandled effect at run time (EffectRowSoundness.lean: accepted_program_returns_a_value)"
grep -Eq "^theorem accepted_program_returns_a_value" "$here/EffectRowSoundness.lean" || missing=1
[[ $missing == 0 ]] || exit 1
echo "PASS rule coverage: every one of the 12 rules has named kernel-checked theorems"
