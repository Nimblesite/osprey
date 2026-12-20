#!/usr/bin/env bash
# [ERR-MODEL-SEVEN] Replay error-model Lean proofs directly in Osprey's own proof
# kernel (`check-batch.gc`, `check-batch.arc`, `check-batch.wasm`) and reject
# broken mutants. Compiles temporary .olean/.ndjson strictly into $TMPDIR.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../../../.." && pwd)"
tools="$root/src/toolchain/benchmarks/proof/tools"
build="$(mktemp -d "${TMPDIR:-/tmp}/osprey-kernel-replay.XXXXXX")"
trap 'rm -rf "$build"' EXIT

for bin in check-batch.gc check-batch.arc check-batch.wasm; do
  if [[ ! -f "$root/target/proof/openai/$bin" ]] || [[ -n "$(find "$root/src/osprey/examples/proof/kernel/src" "$root/src/osprey/examples/proof/batch/src" -name '*.ospml' -newer "$root/target/proof/openai/$bin" 2>/dev/null | head -n 1)" ]]; then
    echo "Building proof batch checkers ($bin missing or stale)..."
    make -C "$root" -j3 _test_proof_batch_gc _test_proof_batch_arc _test_proof_batch_wasm >/dev/null
    break
  fi
done

python3 -u - "$root" "$tools" "$here" "$build" <<'PY'
import concurrent.futures, os, re, subprocess, sys, pathlib, time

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

def replay_backend(mod: str, certificate: pathlib.Path, thms: list[str], require_zero_axioms: bool, backend: str):
    if backend == "wasm":
        command = ["node", "--stack-size=4096", str(root / "scripts/proof/proof-batch-wasm.mjs"),
                   str(root / "target/proof/openai/check-batch.wasm"), str(build)]
        path = certificate.name
    else:
        command = [str(root / f"target/proof/openai/check-batch.{backend}")]
        path = certificate
    request = f"batch\t{path}\t{','.join(thms)}\n"
    t_b = time.perf_counter()
    try:
        completed = subprocess.run(command, input=request, capture_output=True, text=True, timeout=300)
    except subprocess.TimeoutExpired:
        raise RuntimeError(f"FAIL [{backend}] {mod}: proof replay exceeded 300 seconds")
    dt_b = time.perf_counter() - t_b
    lines = completed.stdout.splitlines()
    if completed.returncode != 0 or len(lines) != len(thms):
        raise RuntimeError(f"FAIL [{backend}] {mod}: expected {len(thms)} theorem results, got {len(lines)}\n"
                           f"{completed.stdout}{completed.stderr}")
    axioms_seen = set()
    for thm, line in zip(thms, lines, strict=True):
        prefix = f"PASS {thm} | axioms: "
        if not line.startswith(prefix):
            raise RuntimeError(f"FAIL [{backend}] {thm}: {line}")
        axioms = line[len(prefix):]
        if require_zero_axioms and axioms != "none":
            raise RuntimeError(f"FAIL [{backend}] {thm}: expected axioms: none, got: {axioms}")
        if not set(axioms.split(", ")).issubset(ALLOWED_AXIOMS):
            raise RuntimeError(f"FAIL [{backend}] {thm}: disallowed axiom: {axioms}")
        axioms_seen.add(axioms)
    return backend, dt_b, completed.stdout, axioms_seen

def check_module(mod: str, src: pathlib.Path, require_zero_axioms: bool, backends=("gc", "arc", "wasm")):
    olean = build / f"{mod}.olean"
    t_l = time.perf_counter()
    compiled = subprocess.run(["lean", "-DwarningAsError=true", "-o", str(olean), str(src)], env=env, capture_output=True, text=True)
    if compiled.returncode != 0:
        raise RuntimeError(compiled.stdout + compiled.stderr)
    dt_lean = time.perf_counter() - t_l
    thms = public_theorems(src)
    assert thms, f"No public theorems in {src}"

    certificate = build / f"{mod}.ndjson"
    t_e = time.perf_counter()
    with certificate.open("w") as output:
        subprocess.run([exporter, mod, "--", *thms], env=env, stdout=output, check=True, timeout=300)
    dt_exp = time.perf_counter() - t_e

    axioms_seen, outputs, btimes = set(), {}, {}
    with concurrent.futures.ThreadPoolExecutor(max_workers=len(backends)) as bpool:
        for backend, dt_b, out_txt, ax in bpool.map(lambda b: replay_backend(mod, certificate, thms, require_zero_axioms, b), backends):
            btimes[backend] = dt_b
            outputs[backend] = out_txt
            axioms_seen.update(ax)
    if len(set(outputs.values())) != 1:
        raise RuntimeError(f"FAIL {mod}: GC/ARC/Wasm kernel outputs diverged")
    total_replays = len(thms) * len(backends)
    msg = (f"PASS {mod:28s}: {len(thms):2d}/{len(thms):2d} theorems x {len(backends)} Osprey kernels ({total_replays:3d} replays)"
           f" | lean={dt_lean:.2f}s exp={dt_exp:.2f}s gc={btimes['gc']:.2f}s arc={btimes['arc']:.2f}s wasm={btimes['wasm']:.2f}s | axioms={sorted(axioms_seen)}")
    return len(thms), total_replays, msg, dt_lean, dt_exp, btimes

t0 = time.perf_counter()
total_thms = 0
total_replays = 0

# Every public theorem of every proof file replays in all three kernels: no
# lists, no skips. The bool says the file must need no axioms at all.
MODULES = [
    ("ErrorModelKernelProofs", True),
    ("ErrorModelProofs", False),
    ("LossyCounterProofs", False),
    ("Draft7AdversarialProofs", False),
    ("TrySurfaceProofs", False),
    ("GpuTryProofs", False),
    ("probes/ResumeAtDeadline", True),
    ("EffectRowSoundness", False),
    ("SpecConsistencyProofs", True),
    ("DocAuditProofs", True),
    ("TryFinallyProofs", True),
    ("GapResolutionProofs", True),
    ("FailurePatternProofs", True),
    ("RecursionDescentProofs", True),
    ("WorkflowProofs", False),
    ("MultiDeferredAndUseProofs", True),
    ("Positivity", True),
    ("ServerDeadline", True),
    ("LogicalTurn", True),
    ("LiteralCopyProofs", True),
    ("KnotProofs", True),
    ("TraitProofs", False),
    ("FfiStructAbiProofs", False),
]
on_disk = {str(p.relative_to(here))[:-5] for p in [*here.glob("*.lean"), *here.glob("probes/*.lean")]}
missing = on_disk - {path for path, _ in MODULES}
if missing:
    sys.exit(f"Proof files the kernel replay does not check: {sorted(missing)}. Add them to MODULES.")
subprocess.check_call(["lake", "build", "FiberDeadlineService"], cwd=tools, stdout=subprocess.DEVNULL)
workers = max(1, min(4, os.cpu_count() or 2))
t_mods = time.perf_counter()
sum_lean = sum_exp = sum_gc = sum_arc = sum_wasm = 0.0
try:
    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as mpool:
        futs = [mpool.submit(check_module, path.rsplit("/", 1)[-1], here / f"{path}.lean", zero_axioms) for path, zero_axioms in MODULES]
        for fut in futs:
            n, r, msg, dl, de, bt = fut.result()
            print(msg)
            total_thms += n; total_replays += r
            sum_lean += dl; sum_exp += de
            sum_gc += bt["gc"]; sum_arc += bt["arc"]; sum_wasm += bt["wasm"]
except RuntimeError as err:
    sys.exit(str(err))
dt_mods = time.perf_counter() - t_mods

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
     "Result match accepts catch-all reaching Error"),
    ("guarded-failure-discharges",
     "      let coversAllFailures := (!guarded) && (!partialPayload)",
     "      let coversAllFailures := !partialPayload",
     "guarded_failure_does_not_discharge_catch_all",
     "guarded Error discharges later catch-all"),
]
spec_mutants = [
    ("result-render-collides",
     "  | .failure e => tokFailure :: (re e ++ [tokClose])",
     "  | .failure e => tokSuccess :: (re e ++ [tokClose])",
     "render_injective",
     "Error renders like Success"),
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
    ("python-return-none-under-none-as-option",
     "  | .emptyTuple | .bareReturn | .returnNoneUnderNoneAnn => .unitBlock",
     "  | .emptyTuple | .bareReturn => .unitBlock\n  | .returnNoneUnderNoneAnn => .identNone",
     "python_return_none_under_none_is_unit",
     "return None under -> None lowers to Option.None instead of Unit"),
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
     "wildcard arm reaching Error is accepted"),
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
    ("wasm-parent-drops-pending-abort",
     "  | some pending => .unwinding pending",
     "  | some _ => .answer (.success result.value)",
     "wasm_empty_frame_tail_return",
     "parent reads the ignored return value instead of the pending abort"),
    ("wasm-worker-overwrites-parent-target",
     "  ⟨saved.targetGlobal, saved.memoryFields⟩",
     "  ⟨_worker.targetGlobal, saved.memoryFields⟩",
     "wasm_split_restores_parent_record",
     "worker leaves its own target in the restored parent context"),
    ("wasm-unguarded-primitive-drops-pending",
     "  | some value => observeWasmReturn ⟨value, incoming⟩",
     "  | some value => observeWasmReturn ⟨value, none⟩",
     "wasm_unguarded_primitive_preserves_pending",
     "primitive success discards an unchecked parent abort"),
    ("wasm-zero-trip-remainder-checks-pending",
     "def observeWasmRemainderFirst (clear : Bool) (pending value : Nat) : List Nat → Seen\n"
     "  | [] => .answer (.success value)",
     "def observeWasmRemainderFirst (clear : Bool) (pending value : Nat) : List Nat → Seen\n"
     "  | [] => .unwinding pending",
     "wasm_remainder_guard_first_taken",
     "a zero-trip remainder loop observes an unrelated pending abort"),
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
    ("gap6-try-swallows-gpu",
     "  | .backendAbort f => .backendAbort f",
     "  | .backendAbort _ => .successOfArithFail .overflow",
     "backend_abort_crosses_try_untouched",
     "try swallows GpuBackend abort"),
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
pattern_mutants = [
    ("gap5-partial-failure-wild",
     "      if inspected then",
     "      if false then",
     "partial_failure_wildcard_rejected",
     "wildcard accepted beside named Error case"),
    ("gap5-wildcard-activates",
     "  | .topWild :: rest => namesResultCtor rest",
     "  | .topWild :: _ => true",
     "wildcard_only_match_is_inactive",
     "a wildcard-only match activates the Error check"),
    ("gap5-check-always-active",
     "  if namesResultCtor arms then checkGap5Match arms else true",
     "  checkGap5Match arms",
     "whole_result_forwarding_accepted",
     "forwarding a whole Result is rejected"),
]
recursion_mutants = [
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
positivity_mutants = [
    ("positivity-ignores-arrow-dom",
     "  | .arrow d c => atoms d ++ negStep env prev c",
     "  | .arrow _ c => negStep env prev c",
     "value_call_field_dom_lowers_typeRank",
     "negStep drops arrow domain"),
    ("positivity-skips-div-call",
     "def callCarriesDiv (env : Env) (named : Bool) (callee : Ty) : Bool :=\n  !named && (atoms callee).any fun a =>",
     "def callCarriesDiv (env : Env) (named : Bool) (callee : Ty) : Bool :=\n  false && !named && (atoms callee).any fun a =>",
     "value_call_field_dom_lowers_typeRank",
     "callCarriesDiv skips non-positive check"),
    ("positivity-bad-rank-stride",
     "  typeRank env (s / (numFns + 1)) * (numFns + 1) + graphRank callAdj numFns (s % (numFns + 1))",
     "  typeRank env (s / (numFns + 1)) * numFns + graphRank callAdj numFns (s % (numFns + 1))",
     "checker_establishes_rank",
     "checkerRank stride too small for callRank"),
]
spec_txt = (here / "SpecConsistencyProofs.lean").read_text()
try_finally_txt = (here / "TryFinallyProofs.lean").read_text()
doc_audit_txt = (here / "DocAuditProofs.lean").read_text()
gap_txt = (here / "GapResolutionProofs.lean").read_text()
pattern_txt = (here / "FailurePatternProofs.lean").read_text()
recursion_txt = (here / "RecursionDescentProofs.lean").read_text()
workflow_txt = (here / "WorkflowProofs.lean").read_text()
multi_use_txt = (here / "MultiDeferredAndUseProofs.lean").read_text()
positivity_txt = (here / "Positivity.lean").read_text()
server_txt = (here / "ServerDeadline.lean").read_text()
literal_copy_txt = (here / "LiteralCopyProofs.lean").read_text()
server_mutants = [
    ("server-early-release",
     "w.phase = .done exit → ServerStep K C d",
     "w.phase = w.phase → ServerStep K C d",
     "server_step_keeps_safe",
     "release before the worker is done"),
    ("server-unbounded-handoff",
     "ready.clock ≤ w.clock + handoff →",
     "ready.clock ≤ ready.clock + handoff →",
     "expired_request_answers_within_bounded_handoff",
     "handoff no longer has an elapsed bound"),
    ("server-clock-grants-extra-budget",
     "if start = 0 then 0 else if now < start then 0",
     "if start = 0 then budget + 1 else if now < start then 0",
     "response_poll_stays_within_budget",
     "missing clock grants more than the configured write budget"),
    ("server-polls-after-progress",
     "if wouldBlock then responseWriteRemaining start now budget else 0",
     "if wouldBlock then responseWriteRemaining start now budget else budget",
     "response_progress_skips_poll",
     "a writable response requests an unnecessary wait"),
]
mutant_cases = (
    [(src_txt, *m) for m in mutants]
    + [(spec_txt, *m) for m in spec_mutants]
    + [(doc_audit_txt, *m) for m in doc_audit_mutants]
    + [(try_finally_txt, *m) for m in try_finally_mutants]
    + [(gap_txt, *m) for m in gap_mutants]
    + [(pattern_txt, *m) for m in pattern_mutants]
    + [(recursion_txt, *m) for m in recursion_mutants]
    + [(workflow_txt, *m) for m in workflow_mutants]
    + [(multi_use_txt, *m) for m in multi_use_mutants]
    + [(positivity_txt, *m) for m in positivity_mutants]
    + [(server_txt, *m) for m in server_mutants]
    + [((here / "LogicalTurn.lean").read_text(), "turn-admits-foreign-owner",
        "then some (owner, depth + 1) else none",
        "then some (owner, depth + 1) else some (caller, 0)",
        "independent_waits", "an independent caller overwrites a held turn")]
    + [((here / "LogicalTurn.lean").read_text(), "resume-drops-turn-owner",
        "| some owner => some owner", "| some owner => none",
        "resume_carries_driver_owner", "a resumed body loses the logical owner")]
    + [((here / "Draft7AdversarialProofs.lean").read_text(), "capability-drops-forwarding",
        "  marked candidate || (forwards candidate downstream && marked downstream)",
        "  marked candidate",
        "escape_propagates_through_two_helpers", "a helper can lose a forwarding edge")]
    + [(literal_copy_txt, "literal-copy-drops-suffix",
        "| [], rest => front ++ rest", "| [], _ => front",
        "sequential_stores_equal_copy", "the copy discards untouched slots")]
    + [((here / "FfiStructAbiProofs.lean").read_text(), "ffi-alignup-skips-pad",
        "if rem = 0 then offset else offset + (align - rem)",
        "if rem = 0 then offset else offset",
        "alignUp_mod_zero", "alignUp forgets padding bytes")]
    + [((here / "FfiStructAbiProofs.lean").read_text(), "ffi-placed-overlaps",
        "(off, sz, al) :: placedFields (off + sz) rest",
        "(off, sz, al) :: placedFields off rest",
        "placedFields_no_overlap", "placedFields omits field size and overlaps")]
    + [((here / "FfiStructAbiProofs.lean").read_text(), "ffi-total-drops-tail-pad",
        "alignUp (layoutEndOffset 0 fields) (layoutMaxAlign 1 fields)",
        "layoutEndOffset 0 fields",
        "layoutTotalSize_mod_align_zero", "layoutTotalSize omits tail alignment padding")]
    + [((here / "FfiStructAbiProofs.lean").read_text(), "ffi-tsnode-passed-direct",
        "else if totalSize <= 16 then .direct\n    else .indirectCopy",
        "else if totalSize <= 16 then .direct\n    else .direct",
        "ts_node_never_direct_param", "ARM64 passes >16B TSNode directly instead of indirect copy")]
    + [((here / "FfiStructAbiProofs.lean").read_text(), "ffi-arm64-slot-underalloc",
        "else if totalSize <= 8 then 8",
        "else if totalSize <= 8 then totalSize",
        "arm64_slot_covers_small_and_medium", "ARM64 small struct slot under-allocates i64 read")]
    + [((here / "FfiStructAbiProofs.lean").read_text(), "ffi-nested-empty-allowed",
        "    | .record [] => false",
        "    | .record [] => true",
        "nonC_field_rejected_everywhere", "nested empty record accepted as FFI value field")]
    + [((here / "FfiStructAbiProofs.lean").read_text(), "ffi-nested-string-allowed",
        "    | .string | .closure | .list | .union | .generic | .recursive => false",
        "    | .string => true\n    | .closure | .list | .union | .generic | .recursive => false",
        "string_field_rejected", "string field accepted inside FFI record")]
    + [((here / "FfiStructAbiProofs.lean").read_text(), "ffi-win64-allows-odd3",
        "sz == 1 || sz == 2 || sz == 4 || sz == 8",
        "sz == 1 || sz == 2 || sz == 3 || sz == 4 || sz == 8",
        "win64_param_direct_iff", "Windows x64 passes non-power-of-two 3-byte struct directly")]
    + [((here / "FfiStructAbiProofs.lean").read_text(), "ffi-sysv-ignores-sse",
        "decide (priorGp + needGp ≤ maxGp) && decide (priorSse + needSse ≤ 8)",
        "decide (priorGp + needGp ≤ maxGp)",
        "sysv_sse_exhaustion_spills_byval", "SysV x86-64 ignores SSE register exhaustion")]
    + [((here / "FfiStructAbiProofs.lean").read_text(), "ffi-nested-rebase-drops-base",
        "flattenField (base + off) ptrBytes f",
        "flattenField off ptrBytes f",
        "deep_nested_padded_exact", "nested leaf flattening drops outer base offset")]
    + [((here / "FfiStructAbiProofs.lean").read_text(), "ffi-nested-drops-tail-pad",
        "def nestedTotalSize (ptrBytes : Nat) (fs : List FieldTy) : Nat :=\n  alignUp (nestedEndOffset 0 ptrBytes fs) (nestedMaxAlign 1 ptrBytes fs)",
        "def nestedTotalSize (ptrBytes : Nat) (fs : List FieldTy) : Nat :=\n  nestedEndOffset 0 ptrBytes fs",
        "nested_totalSize_mod_align_zero", "nested record totalSize omits tail alignment padding")]
)
def check_mutant(item):
    src_txt, mname, old, new, theorem, why = item
    assert old in src_txt, f"mutant needle missing: {mname}"
    mdir = build / f"mut_{mname}"
    mdir.mkdir(exist_ok=True)
    mf = mdir / f"mutant_{mname}.lean"
    mf.write_text(src_txt.replace(old, new, 1))
    result = subprocess.run(["lean", str(mf)], cwd=mdir, env=env, capture_output=True, text=True)
    log = mdir / f"{mname}.log"
    log.write_text(result.stdout + result.stderr)
    rejection = subprocess.run(
        ["bash", "-c", 'source "$1"; rejected_at "$2" "$3" "$4"', "verify-mutant",
         str(root / "scripts/proof/replay.sh"), str(mf), theorem, str(log)]
    )
    if result.returncode == 0 or rejection.returncode != 0:
        raise RuntimeError(f"FAIL: mutant {mname} did not break {theorem}\n{log.read_text()}")
    return f"REJECTED mutant {mname:26s} ({why})"

t_mut = time.perf_counter()
mut_workers = max(1, min(6, os.cpu_count() or 2))
try:
    with concurrent.futures.ThreadPoolExecutor(max_workers=mut_workers) as pool:
        for msg in pool.map(check_mutant, mutant_cases):
            print(msg)
except RuntimeError as err:
    print(str(err), file=sys.stderr)
    sys.exit(1)
dt_mut = time.perf_counter() - t_mut

dt = time.perf_counter() - t0
print(f"TIMING phases: replay_wall={dt_mods:.1f}s (cpu lean={sum_lean:.1f}s exp={sum_exp:.1f}s gc={sum_gc:.1f}s arc={sum_arc:.1f}s wasm={sum_wasm:.1f}s) mutants_wall={dt_mut:.1f}s")
print(f"PASS verify_osprey_kernel.sh: {total_thms} theorems ({total_replays} Osprey gc/arc/wasm kernel replays) + {len(mutant_cases)} mutants rejected in {dt:.1f}s")
PY
