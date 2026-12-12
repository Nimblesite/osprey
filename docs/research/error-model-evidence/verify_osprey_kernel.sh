#!/usr/bin/env bash
# [ERR-MODEL-SEVEN] Replay error-model Lean proofs directly in Osprey's own proof
# kernel (`check-batch.gc`, `check-batch.arc`, `check-batch.wasm`) and reject
# broken mutants. Compiles temporary .olean/.ndjson strictly into $TMPDIR.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
tools="$root/src/toolchain/benchmarks/proof/tools"
build="$(mktemp -d "${TMPDIR:-/tmp}/osprey-kernel-replay.XXXXXX")"
trap 'rm -rf "$build"' EXIT

for bin in check-batch.gc check-batch.arc check-batch.wasm; do
  if [[ ! -f "$root/target/proof/openai/$bin" ]]; then
    echo "Missing $root/target/proof/openai/$bin — building proof batch checkers..."
    make -C "$root" _test_proof_batch_gc _test_proof_batch_arc _test_proof_batch_wasm >/dev/null
    break
  fi
done

python3 -u - "$root" "$tools" "$here" "$build" <<'PY'
import os, re, subprocess, sys, pathlib, time
from concurrent.futures import ThreadPoolExecutor

root = pathlib.Path(sys.argv[1])
tools = pathlib.Path(sys.argv[2])
here = pathlib.Path(sys.argv[3])
build = pathlib.Path(sys.argv[4])

subprocess.run(["lake", "build", "lean4export"], cwd=tools, check=True, capture_output=True)
exporter = subprocess.check_output(["lake", "env", "which", "lean4export"], cwd=tools, text=True).strip()
base_lean_path = subprocess.check_output(["lake", "env", "printenv", "LEAN_PATH"], cwd=tools, text=True).strip()
env = dict(os.environ, LEAN_PATH=f"{build}:{base_lean_path}")

def public_theorems(src: pathlib.Path):
    ns, thms = [], []
    for line in src.read_text().splitlines():
        m_ns = re.match(r'^namespace\s+(\S+)', line)
        m_end = re.match(r'^end\s+(\S+)', line)
        m_thm = re.match(r'^(?:private\s+)?theorem\s+([A-Za-z0-9_.\']+)', line)
        if m_ns:
            ns.append(m_ns.group(1))
        elif m_end and ns and ns[-1] == m_end.group(1):
            ns.pop()
        elif m_thm and not line.startswith("private"):
            thms.append((".".join(ns) + "." if ns else "") + m_thm.group(1))
    return thms

ALLOWED_AXIOMS = {"none", "propext", "Quot.sound", "Classical.choice"}

def check_module(mod: str, src: pathlib.Path, require_zero_axioms: bool, only=None, backends=("gc", "arc", "wasm")):
    olean = build / f"{mod}.olean"
    compiled = subprocess.run(["lean", "-DwarningAsError=true", "-o", str(olean), str(src)], env=env, capture_output=True, text=True)
    if compiled.returncode != 0:
        sys.exit(compiled.stdout + compiled.stderr)
    thms = list(only) if only is not None else public_theorems(src)
    assert thms, f"No public theorems in {src}"

    def export_one(thm):
        nd = build / f"{thm}.ndjson"
        p = subprocess.run([exporter, mod, "--", thm], env=env, capture_output=True, text=True, check=True)
        nd.write_text(p.stdout)
        return thm, nd

    with ThreadPoolExecutor(max_workers=8) as ex:
        exported = list(ex.map(export_one, thms))

    total_replays = 0
    axioms_seen = set()
    for backend in backends:
        def replay_one(item):
            thm, nd = item
            if backend == "wasm":
                c = subprocess.run(
                    ["node", "--stack-size=4096", str(root / "scripts/proof/proof-batch-wasm.mjs"),
                     str(root / "target/proof/openai/check-batch.wasm"), str(build)],
                    input=f"{thm}.ndjson\t{thm}\n", capture_output=True, text=True
                )
            else:
                c = subprocess.run(
                    [str(root / f"target/proof/openai/check-batch.{backend}")],
                    input=f"{nd}\t{thm}\n", capture_output=True, text=True
                )
            out = c.stdout.strip()
            prefix = f"PASS {thm} | axioms: "
            if c.returncode != 0 or not out.startswith(prefix):
                return thm, False, out or c.stderr.strip()
            ax = out[len(prefix):].strip()
            ax_set = {x.strip() for x in ax.split(",") if x.strip()}
            if require_zero_axioms and ax != "none":
                return thm, False, f"expected axioms: none, got: {ax}"
            if not ax_set.issubset(ALLOWED_AXIOMS):
                return thm, False, f"disallowed axiom: {ax}"
            return thm, True, ax

        with ThreadPoolExecutor(max_workers=8) as ex:
            results = list(ex.map(replay_one, exported))
        bad = [r for r in results if not r[1]]
        if bad:
            for thm, _, msg in bad:
                print(f"FAIL [{backend}] {thm}: {msg}", file=sys.stderr)
            sys.exit(1)
        for _, _, ax in results:
            axioms_seen.add(ax)
        total_replays += len(results)
    print(f"PASS {mod:28s}: {len(thms):2d}/{len(thms):2d} theorems x {len(backends)} Osprey kernels ({total_replays:3d} replays) | axioms={sorted(axioms_seen)}")
    return len(thms), total_replays

t0 = time.perf_counter()
total_thms = 0
total_replays = 0

# 1. ErrorModelKernelProofs: 100% axioms: none across gc, arc, wasm
n, r = check_module("ErrorModelKernelProofs", here / "ErrorModelKernelProofs.lean", require_zero_axioms=True)
total_thms += n; total_replays += r

# 2. LossyCounterProofs: 100% across gc, arc, wasm (none / propext)
n, r = check_module("LossyCounterProofs", here / "LossyCounterProofs.lean", require_zero_axioms=False)
total_thms += n; total_replays += r

# 3. Draft7AdversarialProofs: 100% across gc, arc, wasm (none / propext / Quot.sound)
n, r = check_module("Draft7AdversarialProofs", here / "Draft7AdversarialProofs.lean", require_zero_axioms=False)
total_thms += n; total_replays += r

# 4. TrySurfaceProofs headline surface theorems across gc, arc, wasm
n, r = check_module(
    "TrySurfaceProofs",
    here / "TrySurfaceProofs.lean",
    require_zero_axioms=False,
    only=[
        "TrySurface.try_reifies_fault",
        "TrySurface.try_reifies_value",
        "TrySurface.try_never_faults",
        "TrySurface.try_fault_is_not_a_success",
        "TrySurface.try_passes_user_abort",
        "TrySurface.elvis_lazy",
        "TrySurface.try_elvis_passes_user_abort",
        "TrySurface.A_limit_accepted",
        "TrySurface.B_limit_rejected",
        "TrySurface.precedence_dispute_never_runs_wrong",
        "TrySurface.new_case_breaks_every_strict_match",
        "TrySurface.catch_all_takes_the_new_case",
        "TrySurface.strict_match_runs_the_named_arm",
    ],
)
total_thms += n; total_replays += r

# 5. GpuTryProofs headline pure theorems across gc, arc, wasm
n, r = check_module(
    "GpuTryProofs",
    here / "GpuTryProofs.lean",
    require_zero_axioms=False,
    only=[
        "GpuTryProofs.ArithKind.code_bounds",
        "GpuTryProofs.ArithKind.code_injective",
        "GpuTryProofs.gpu_try_never_swallows_user_abort",
        "GpuTryProofs.unpack_pack_roundtrip",
        "GpuTryProofs.reduceAtomicMin_swap",
    ],
)
total_thms += n; total_replays += r

# 6. ResumeAtDeadline: 100% axioms: none across gc, arc, wasm
subprocess.check_call(["lake", "build", "FiberDeadlineService"], cwd=tools, stdout=subprocess.DEVNULL)
n, r = check_module("ResumeAtDeadline", here / "probes/ResumeAtDeadline.lean", require_zero_axioms=True)
total_thms += n; total_replays += r

n, r = check_module(
    "EffectRowSoundness",
    here / "EffectRowSoundness.lean",
    require_zero_axioms=False,
    only=[
        "EffectRows.in_range_iff",
        "EffectRows.each_branch_gets_its_own_result",
        "EffectRows.both_is_accepted",
        "EffectRows.both_keeps_the_failure_and_the_value",
        "EffectRows.sweep_is_accepted",
        "EffectRows.sweep_value",
        "EffectRows.abort_in_branch_stops_the_later_branch",
    ],
)
total_thms += n; total_replays += r

# 7. SpecConsistencyProofs: spec-audit rules, 100% axioms: none across gc, arc, wasm
n, r = check_module("SpecConsistencyProofs", here / "SpecConsistencyProofs.lean", require_zero_axioms=True)
total_thms += n; total_replays += r

# 8. DocAuditProofs: cross-spec doc-audit rules, 100% axioms: none across gc, arc, wasm
n, r = check_module("DocAuditProofs", here / "DocAuditProofs.lean", require_zero_axioms=True)
total_thms += n; total_replays += r

# 9. TryFinallyProofs: `try { body } finally { cleanup }` exact-once cleanup, axioms: none
n, r = check_module("TryFinallyProofs", here / "TryFinallyProofs.lean", require_zero_axioms=True)
total_thms += n; total_replays += r

# 10. GapResolutionProofs: all 6 signed Draft 7 gap resolutions, 100% axioms: none
n, r = check_module("GapResolutionProofs", here / "GapResolutionProofs.lean", require_zero_axioms=True)
total_thms += n; total_replays += r

n, r = check_module("WorkflowProofs", here / "WorkflowProofs.lean", require_zero_axioms=False)
total_thms += n; total_replays += r

# 12. MultiDeferredAndUseProofs: [MULTI-DEFERRED] + [BLOCK-USE] + [EFFECTS-HANDLER-STATE], axioms: none
n, r = check_module("MultiDeferredAndUseProofs", here / "MultiDeferredAndUseProofs.lean", require_zero_axioms=True)
total_thms += n; total_replays += r

# Reject broken mutants of ErrorModelKernelProofs.lean
src_txt = (here / "ErrorModelKernelProofs.lean").read_text()
mutants = [
    ("many-spanning-finally",
     "  | .spanning => false\n  | .inside => true",
     "  | .spanning => true\n  | .inside => true",
     "multishot_finally_accepted_iff_releases_once",
     "a many request spanning finally is accepted"),
    ("many-try-shared",
     "  | .failure e => ⟨.failure e, [true]⟩",
     "  | .failure e => ⟨.failure e, [true, false]⟩",
     "multishot_outer_try_ends_every_branch",
     "outer try lets a later branch run"),
    ("many-resume-escapes",
     "  | .direct => true\n  | .closure => false",
     "  | .direct => true\n  | .closure => true",
     "multishot_accepted_resume_never_outlives_handler",
     "resume captured by a closure is accepted"),
    ("nonsticky-gpu",
     "  | .none => incoming\n  | other => other",
     "  | .none => incoming\n  | _ => incoming",
     "stickySet_preserves_first_arith",
     "GPU overwrites first fault"),
    ("try-swallows-deadline",
     "  | .deadlineExceeded => .deadlineExceeded",
     "  | .deadlineExceeded => onArith .overflow",
     "try_never_swallows_deadline",
     "try catches DeadlineExceeded"),
    ("ownership-allows-many",
     "  | .many => false",
     "  | .many => true",
     "ownership_preserves_linearity",
     "ownership mode allows control many"),
    ("divisor-zero-unsafe",
     "  | 0, _ => 1",
     "  | 0, _ => 0",
     "safeDivisor_never_zero",
     "guarded divisor substitutes 0 instead of 1"),
    ("undated-div-allowed",
     "  | true, .undated => none",
     "  | true, .undated => some .plainValue",
     "undated_div_spawn_rejected",
     "undated spawn accepts diverging div body"),
    ("result-catch-all-allowed",
     "      if failCovered then checkResultArms rest true else false",
     "      if failCovered then checkResultArms rest true else checkResultArms rest true",
     "result_match_rejects_catch_all_reaching_failure",
     "Result match accepts catch-all reaching Failure"),
    ("guarded-failure-discharges",
     "      let coversAllFailures := (!guarded) && (!partialPayload)",
     "      let coversAllFailures := !partialPayload",
     "guarded_failure_does_not_discharge_catch_all",
     "guarded Failure discharges later catch-all"),
]
spec_mutants = [
    ("result-render-collides",
     "  | .failure e => tokFailure :: (re e ++ [tokClose])",
     "  | .failure e => tokSuccess :: (re e ++ [tokClose])",
     "render_injective",
     "Failure renders like Success"),
    ("result-eq-accepted",
     "  | .record | .list | .result => false",
     "  | .record | .list => false\n  | .result => true",
     "eq_rejects_result",
     "== accepts a Result operand"),
    ("fault-keeps-site",
     "  | .some k :: _ => .failure { kind := k }",
     "  | .some k :: rest => .failure { kind := if rest.isEmpty then k else .overflow }",
     "try_fault_forgets_site",
     "a fault depends on its site"),
    ("closed-handle-live",
     "  ({ s with live := fun k => if Nat.beq k h then false else s.live k }, .success 0)",
     "  (s, .success 0)",
     "use_after_close_fails",
     "a closed handle still answers Success"),
    ("input-none-midstream",
     "  | l :: rest => (.some l, rest)",
     "  | _ :: rest => (.none, rest)",
     "input_lines_then_none",
     "input() returns None before EOF"),
    ("abort-resumes",
     "  | .abort t p, _ => .error (t, p)\n  | .handle t body arm, k => bindD",
     "  | .abort _ p, k => k p\n  | .handle t body arm, k => bindD",
     "evalK_eq_bind",
     "abort resumes its continuation"),
    ("handler-catches-all",
     "  | .error (u, p) => if Nat.beq u t then .ok (arm p) else .error (u, p)",
     "  | .error (_, p) => .ok (arm p)",
     "handler_passes_other_abort",
     "a handler catches another effect's abort"),
    ("dead-wait-no-deadline",
     "        | .some 0 => .some (.failure .deadlineExceeded)",
     "        | .some 0 => .none",
     "dead_wait_reaches_deadline",
     "the deadline never fires"),
    ("cancel-stops-early",
     "      let r := unwindChain up .cancelled\n      (fin :: r.1, r.2)",
     "      ([fin], .cancelled)",
     "cancel_reaches_main",
     "cancellation stops before main"),
    ("slash-overflows",
     "  | _ => .none\n\ndef intBeq",
     "  | _ => .some .overflow\n\ndef intBeq",
     "slash_never_overflows",
     "int / reports Overflow"),
    ("python-none-as-unit",
     "  | .noneLit => .identNone",
     "  | .noneLit => .unitBlock",
     "python_none_expr_distinct_from_unit",
     "Python None lowers to Unit instead of Option.None"),
    ("or-default-returns-fallback",
     "  | .success v => v\n  | .failure _ => fallback",
     "  | .success _ => fallback\n  | .failure _ => fallback",
     "orDefault_success",
     "orDefault discards Success value and returns fallback"),
    ("discard-error-drops-ok",
     "  | .success v => .some v\n  | .failure _ => .none",
     "  | .success _ => .none\n  | .failure _ => .none",
     "discardError_success",
     "discardError drops Success to None"),
]
doc_audit_mutants = [
    ("orfail-cross-tag",
     "  | .error (t, e) => if Nat.beq t hTag then .ok (.failure e) else .error (t, e)",
     "  | .error (_, e) => .ok (.failure e)",
     "orFail_isolates_distinct_user_tags",
     "orFail handler catches another user's abort tag"),
    ("static-accepts-once",
     "  | .controlAbort | .controlOnce | .controlMany => false",
     "  | .controlOnce => true\n  | .controlAbort | .controlMany => false",
     "static_only_admits_value",
     "static stage admits control once"),
    ("any-target-accepts-many",
     "  | _, .controlMany => false",
     "  | .wasm32, .controlMany => true\n  | _, .controlMany => false",
     "every_target_rejects_many",
     "wasm32 accepts deferred control many"),
    ("flavor-wildcard-accepted",
     "  | .wildcardReachesFailure | .bareFailureNoPayload => false",
     "  | .wildcardReachesFailure => true\n  | .bareFailureNoPayload => false",
     "wildcard_reaching_failure_always_rejected",
     "wildcard arm reaching Failure is accepted"),
    ("unused-result-allow",
     "def unusedResultDefault : LintLevel := .warn",
     "def unusedResultDefault : LintLevel := .allow",
     "unused_result_defaults_to_warn",
     "unused-result lint defaults to allow"),
    ("gpu-alloc-oom-empty",
     "      | true => .failure .outOfMemory",
     "      | true => .success 0",
     "gpu_alloc_refusal_never_fabricates_empty",
     "GPU OOM returns an empty buffer"),
    ("gpu-kernel-admits-div",
     "  | .dynamicEffect | .controlOnce | .controlMany | .divOp | .finallyClause | .nonScalarAbort => false",
     "  | .divOp => true\n  | .dynamicEffect | .controlOnce | .controlMany | .finallyClause | .nonScalarAbort => false",
     "gpu_kernel_admits_only_safe_ops",
     "GPU kernel admits diverging op"),
    ("c-callback-admits-div",
     "def cCallbackAdmissible : RowEntry → Bool\n  | .pureVal => true\n  | .abortOp | .onceOp | .manyOp | .divOp => false",
     "def cCallbackAdmissible : RowEntry → Bool\n  | .pureVal | .divOp => true\n  | .abortOp | .onceOp | .manyOp => false",
     "c_callback_rejects_control_and_div",
     "C callback admits diverging op"),
    ("strict-double-free-ok",
     "def freeStrict (t : LiveTable) (h : Nat) : LiveTable × Res Nat FreeErr :=\n  match t.live h with\n  | true => (dropHandle t h, .success 0)\n  | false => (t, .failure .invalidOrFreed)",
     "def freeStrict (t : LiveTable) (h : Nat) : LiveTable × Res Nat FreeErr :=\n  (dropHandle t h, .success 0)",
     "strict_double_free_returns_failure",
     "strict handle double-free returns Success"),
    ("spawn-admits-abort",
     "def spawnAdmissible : RowEntry → Bool\n  | .pureVal | .divOp => true\n  | .abortOp | .onceOp | .manyOp => false",
     "def spawnAdmissible : RowEntry → Bool\n  | .pureVal | .divOp | .abortOp => true\n  | .onceOp | .manyOp => false",
     "spawn_rejects_every_control_op",
     "spawn body may perform an unhandled abort"),
    ("finally-admits-div",
     "def finallyAdmissible : RowEntry → Bool\n  | .pureVal => true\n  | .abortOp | .onceOp | .manyOp | .divOp => false",
     "def finallyAdmissible : RowEntry → Bool\n  | .pureVal | .divOp => true\n  | .abortOp | .onceOp | .manyOp => false",
     "admissible_finalizer_is_total",
     "finally admits diverging op"),
]
try_finally_mutants = [
    ("finally-runs-twice",
     "  | true => [.cleanup]\n  | false => []",
     "  | true => [.cleanup, .cleanup]\n  | false => []",
     "cleanup_exactly_once",
     "try-finally cleanup runs twice"),
    ("finally-before-body",
     "  (steps ++ runFinally cleanup, handleArith o)",
     "  (runFinally cleanup ++ steps, handleArith o)",
     "cleanup_runs_last",
     "cleanup runs before the body ends"),
    ("finally-swallows-other-abort",
     "  | .other u => .unwinding u",
     "  | .other _ => .answer (.failure .overflow)",
     "other_abort_passes_through",
     "try-finally catches another effect's abort"),
]
gap_mutants = [
    ("gap1-extern-omitted-total",
     "def externCarriesDiv : ExternRow → Bool\n  | .omitted => true",
     "def externCarriesDiv : ExternRow → Bool\n  | .omitted => false",
     "omitted_extern_carries_div",
     "omitted-row extern treated as total"),
    ("gap2-nonpos-runs-poll",
     "  | .nonpos _ => now",
     "  | .nonpos _ => now + 1",
     "nonpos_budget_expires_at_first_poll",
     "nonpositive deadline budget survives first poll"),
    ("gap2-deadline-wraps",
     "  | true => cap\n  | false => now + d",
     "  | true => 0\n  | false => now + d",
     "pos_budget_never_wraps_below_now",
     "overflowing deadline wraps below now"),
    ("gap3-forged-daemon",
     "  | .forged | .omitted => false",
     "  | .forged => true\n  | .omitted => false",
     "forged_daemon_token_rejected",
     "forged DaemonToken accepted"),
    ("gap5-partial-failure-wild",
     "      if inspected then",
     "      if false then",
     "partial_failure_wildcard_rejected",
     "wildcard accepted beside named Failure case"),
    ("gap6-try-swallows-gpu",
     "  | .backendAbort f => .backendAbort f",
     "  | .backendAbort _ => .successOfArithFail .overflow",
     "backend_abort_crosses_try_untouched",
     "try swallows GpuBackend abort"),
    ("gap7-whole-call-descends",
     "  | .onWhole => false",
     "  | .onWhole => true",
     "descending_arm_finishes",
     "self-call on the whole parameter accepted as descent"),
    ("gap7-per-call-parameter",
     "(shrinks : ∀ a b c, List.Mem c (calls a b) → size c.1 < size a)",
     "(shrinks : ∀ a b c, List.Mem c (calls a b) → size c.1 < size a ∨ size c.2 < size b)",
     "fixed_parameter_descent_terminates",
     "each call may shrink a different parameter"),
    ("gap7-non-strict-guard",
     "  | k + 1, p => match Nat.blt p b with\n    | true => ascend b z k (p + 1)",
     "  | k + 1, p => match Nat.ble p b with\n    | true => ascend b z k (p + 1)",
     "strict_bounded_ascent_terminates",
     "a non-strict guard accepted as bounded ascent"),
    ("gap7-descent-without-step",
     "      | true => descend b z k q\n",
     "      | true => descend b z k (q + 1)\n",
     "strict_bounded_descent_terminates",
     "descent that does not step down accepted"),
    ("gap6-forced-device-retry",
     "        if declined then (0, .backendAbort .kernelDeclined)",
     "        if declined then (1, .ok 0)",
     "forced_device_decline_never_retries_host",
     "forced-device decline silently retries on host"),
    ("gap6-oom-returns-empty",
     "  if oom then (0, .backendAbort .outOfMemory)",
     "  if oom then (0, .ok 0)",
     "gpu_oom_never_fabricates_empty_or_arith",
     "GPU allocation OOM fabricates empty buffer"),
]
workflow_mutants = [
    ("workflow-foreign-settles",
     "    if ticket = owner then",
     "    if true then",
     "foreign_ticket_cannot_settle_probe",
     "foreign ticket settles active probe"),
    ("workflow-stale-gen-settles",
     "        if reported = generation then",
     "        if true then",
     "stale_generation_cannot_settle_probe",
     "stale generation settles active probe"),
    ("workflow-deadline-retries",
     "  if deadline ≤ now then .timeout else",
     "  if deadline < now then .timeout else",
     "failure_at_deadline_times_out",
     "failure at exact deadline retries instead of timing out"),
]
multi_use_mutants = [
    ("shipped-replay-checked-before-many",
     "  | ⟨_, some .many, _, _⟩ => some .manyDeferred\n  | ⟨_, _, true, _⟩ => some .replayableDeferred",
     "  | ⟨_, _, true, _⟩ => some .replayableDeferred\n  | ⟨_, some .many, _, _⟩ => some .manyDeferred",
     "shipped_many_rejected_first",
     "replayable reported before a deferred many"),
    ("shipped-many-row-dropped",
     "  | ⟨_, some .many, _, _⟩ => some .manyDeferred\n",
     "",
     "shipped_many_rejected_first",
     "shipped rule accepts control many"),
    ("shipped-replay-row-dropped",
     "  | ⟨_, _, true, _⟩ => some .replayableDeferred\n",
     "",
     "shipped_replayable_rejected",
     "shipped rule accepts replayable"),
    ("shipped-bare-control-defaults-abort",
     "def effective (d : OpDecl) : Mult := d.declared.getD .once",
     "def effective (d : OpDecl) : Mult := d.declared.getD .abort",
     "shipped_bare_control_is_control_once",
     "bare control defaults to abort"),
    ("abort-result-row-accepts-int",
     "  | some .abort, false => some .abortResultNotNever",
     "  | some .abort, false => none",
     "abort_result_not_never_rejected",
     "abort declared with a non-never result accepted"),
    ("abort-result-before-modifier",
     "  match modifierError d with\n  | some e => some (.modifier e)\n  | none => abortResultError d retNever",
     "  match abortResultError d retNever with\n  | some e => some e\n  | none => (modifierError d).map DeclError.modifier",
     "modifier_errors_take_precedence",
     "abort result checked before the modifier rules"),
    ("never-decides-the-slot",
     "  | .never => some ⟨s.decided, true⟩",
     "  | .never => some ⟨some .never, true⟩",
     "never_decides_nothing",
     "never pins an open variable to never"),
    ("bottom-parameter-settles-never",
     "  | none, true, true => some .never",
     "  | none, true, _ => some .never",
     "bottom_in_a_parameter_generalizes",
     "bottom parameter settled to never instead of generalized"),
    ("never-accepts-values",
     "  | .never, .never | .int, .int | .str, .str => true",
     "  | .never, _ | .int, .int | .str, .str => true",
     "value_into_never_rejected",
     "a value assigned into a never slot"),
    ("link-drops-the-bottom",
     "def link (x y : Slot) : Slot := ⟨y.decided, x.bottom || y.bottom⟩",
     "def link (x y : Slot) : Slot := ⟨y.decided, y.bottom⟩",
     "link_keeps_the_bottom",
     "binding an open variable loses its never lower bound"),
    ("multi-deferred-accepts-many",
     "  | .controlMany => .failure .multishotDeferred",
     "  | .controlMany => .success .controlOnce",
     "control_many_rejected_every_flavor",
     "deferred control many accepted"),
    ("multi-deferred-accepts-replay",
     "  | .replayableControl => .failure .replayableDeferred",
     "  | .replayableControl => .success .controlOnce",
     "replayable_rejected_every_flavor",
     "deferred replayable modifier accepted"),
    ("bare-control-becomes-abort",
     "  | .controlBare => .success .controlOnce",
     "  | .controlBare => .success .controlAbort",
     "bare_control_equals_control_once",
     "bare control lowered to abort instead of once"),
    ("use-accepts-bare-ident",
     "  | .bareIdent | .literalExpr => false",
     "  | .bareIdent => true\n  | .literalExpr => false",
     "use_bare_ident_rejected",
     "use accepts bare non-call identifier"),
    ("use-callback-prepended",
     "def lowerDefaultUse (callee : Nat) (args : List Nat) (binders restId : Nat) : CanonicalCall :=\n  CanonicalCall.mk callee (args.map CallArg.expr ++ [CallArg.callback binders restId])",
     "def lowerDefaultUse (callee : Nat) (args : List Nat) (binders restId : Nat) : CanonicalCall :=\n  CanonicalCall.mk callee (CallArg.callback binders restId :: args.map CallArg.expr)",
     "use_with_args_appends_callback_last",
     "use prepends callback before arguments"),
]
spec_txt = (here / "SpecConsistencyProofs.lean").read_text()
try_finally_txt = (here / "TryFinallyProofs.lean").read_text()
doc_audit_txt = (here / "DocAuditProofs.lean").read_text()
gap_txt = (here / "GapResolutionProofs.lean").read_text()
workflow_txt = (here / "WorkflowProofs.lean").read_text()
multi_use_txt = (here / "MultiDeferredAndUseProofs.lean").read_text()
for src_txt, mname, old, new, theorem, why in (
    [(src_txt, *m) for m in mutants]
    + [(spec_txt, *m) for m in spec_mutants]
    + [(doc_audit_txt, *m) for m in doc_audit_mutants]
    + [(try_finally_txt, *m) for m in try_finally_mutants]
    + [(gap_txt, *m) for m in gap_mutants]
    + [(workflow_txt, *m) for m in workflow_mutants]
    + [(multi_use_txt, *m) for m in multi_use_mutants]
):
    assert old in src_txt, f"mutant needle missing: {mname}"
    mf = build / f"mutant_{mname}.lean"
    mf.write_text(src_txt.replace(old, new, 1))
    result = subprocess.run(["lean", str(mf)], cwd=build, env=env, capture_output=True, text=True)
    log = build / f"{mname}.log"
    log.write_text(result.stdout + result.stderr)
    rejection = subprocess.run(
        ["bash", "-c", 'source "$1"; rejected_at "$2" "$3" "$4"', "verify-mutant",
         str(root / "scripts/proof/replay.sh"), str(mf), theorem, str(log)]
    )
    if result.returncode == 0 or rejection.returncode != 0:
        print(f"FAIL: mutant {mname} did not break {theorem}\n{log.read_text()}", file=sys.stderr)
        sys.exit(1)
    print(f"REJECTED mutant {mname:26s} ({why})")

dt = time.perf_counter() - t0
total_mutants = len(mutants) + len(spec_mutants) + len(doc_audit_mutants) + len(try_finally_mutants) + len(gap_mutants) + len(workflow_mutants) + len(multi_use_mutants)
print(f"PASS verify_osprey_kernel.sh: {total_thms} theorems ({total_replays} Osprey gc/arc/wasm kernel replays) + {total_mutants} mutants rejected in {dt:.1f}s")
PY
