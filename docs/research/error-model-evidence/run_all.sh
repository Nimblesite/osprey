#!/usr/bin/env bash
# Master reproducible runner for Osprey [ERR-MODEL-SEVEN] empirical + formal evidence corpus.
# Compiles temporary binaries strictly into $TMPDIR (never inside the git repository).
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
build="$(mktemp -d "${TMPDIR:-/tmp}/osprey-err-evidence.XXXXXX")"
trap 'rm -rf "$build"' EXIT

echo "==================================================================="
echo "Osprey [ERR-MODEL-SEVEN] Reproducible Empirical & Formal Evidence"
echo "Date:     $(date -u '+%Y-%m-%dT%H:%M:%SZ')"
echo "Arch/OS:  $(uname -m) / $(uname -s) $(uname -r)"
echo "Compiler: $(clang --version | head -1)"
echo "Osprey:   $(osprey --version | tr '\n' ' ')"
echo "Lean:     $(lean --version | head -1)"
echo "==================================================================="

echo ""
echo ">>> 1. FORMAL VERIFICATION: Lean 4 kernel proofs (zero sorry, zero custom axioms)"
lean "$here/ErrorModelProofs.lean"
lean "$here/LossyCounterProofs.lean"
lean "$here/Draft7AdversarialProofs.lean"
lean "$here/GpuTryProofs.lean"
lean "$here/TrySurfaceProofs.lean"
lean "$here/ErrorModelKernelProofs.lean"
lean "$here/EffectRowSoundness.lean"
lean "$here/SpecConsistencyProofs.lean"
lean "$here/DocAuditProofs.lean"
lean "$here/TryFinallyProofs.lean"
lean "$here/GapResolutionProofs.lean"
lean "$here/FailurePatternProofs.lean"
lean "$here/RecursionDescentProofs.lean"
lean "$here/KnotProofs.lean"
lean "$here/WorkflowProofs.lean"
lean "$here/MultiDeferredAndUseProofs.lean"
echo "PASS: Lean checked the error model proof files."
bash "$here/rule_coverage.sh"

echo ""
echo ">>> 2. EMPIRICAL BENCHMARK A: gc vs arc vs ownership propagation (bench_memory_modes.c)"
clang -O2 "$here/bench_memory_modes.c" -o "$build/bench_memory_modes"
"$build/bench_memory_modes"

echo ""
echo ">>> 3. EMPIRICAL BENCHMARK B: sticky-polled, pair-return sret, total-arith, direct-jump UB (bench_killers.c)"
clang -O2 "$here/bench_killers.c" -o "$build/bench_killers"
"$build/bench_killers"

echo ""
echo ">>> 3a. EMPIRICAL BENCHMARK B2: deep 12-op try vs #187 Result vs _setjmp + Rule 12 loop poll (bench_elegance_perf.c)"
clang -std=c11 -O2 -Wall -Wextra -Werror "$here/bench_elegance_perf.c" -o "$build/bench_elegance_perf"
"$build/bench_elegance_perf"

echo ""
echo ">>> 3b. EMPIRICAL BENCHMARK C: live wasm32-wasmtime (bench_wasm32.c)"
if [[ -x /opt/homebrew/opt/llvm/bin/clang ]] && command -v wasmtime >/dev/null 2>&1; then
  /opt/homebrew/opt/llvm/bin/clang --target=wasm32 -nostdlib -O2 -Wl,--no-entry -Wl,--export-all \
    "$here/bench_wasm32.c" -o "$build/bench_wasm32.wasm"
  python3 - "$build/bench_wasm32.wasm" <<'PY'
import subprocess, sys, time
wasm = sys.argv[1]
funcs = ["run_today", "run_global_slot", "run_ctxptr", "run_pair_return", "run_pure"]
base = None
for fn in funcs:
    best = 1e9
    out = ""
    for _ in range(3):
        t0 = time.perf_counter()
        out = subprocess.check_output(["wasmtime", "--invoke", fn, wasm, "36"], text=True, stderr=subprocess.DEVNULL).strip()
        dt = time.perf_counter() - t0
        if dt < best: best = dt
    if base is None: base = best
    print(f"wasm32 {fn:18s}: {best:.4f} s ({best/base:.2f}x) res={out}")
PY
else
  echo "SKIP: Homebrew llvm clang or wasmtime not found"
fi

echo ""
echo ">>> 4. LIVE OSPREY PROBES: memory-mode matrix (gc / arc / ownership) & wasm32"
for probe in probe_handler_fakes_value kill_proved_total_intdiv_i8 kill_proved_total_abs_i8 kill_arith_min_rem_neg1 kill_arith_float_rem_zero kill_instance_site_collision kill_fiber_escape_uar kill_gpu_host_metal_split kill_gpu_fault_overwrite kill_rule7_ast_patterns kill_rule7_new_case_missing kill_rule7_new_case_wildcard kill_rule7_new_case_named kill_handler_arm_runs_forever kill_finally_abort_env probe_lossy_bypass probe_ho_abi probe_control_once probe_collect_lost probe_on_lost probe_instance_cap probe_many_arith_outer probe_many_resume_escape; do
  probe_source="$here/probes/$probe.osp"
  case "$probe" in
    kill_rule7_ast_patterns|kill_rule7_new_case_missing|kill_handler_arm_runs_forever)
      probe_source="$here/../../../src/osprey/examples/failscompilation/$probe.ospo"
      ;;
  esac
  echo "--- Probe: ${probe_source##*/} ---"
  case "$probe" in
    probe_handler_fakes_value|kill_proved_total_intdiv_i8|kill_proved_total_abs_i8|kill_arith_min_rem_neg1|kill_arith_float_rem_zero|kill_instance_site_collision|probe_lossy_bypass|kill_rule7_ast_patterns|kill_rule7_new_case_missing|kill_rule7_new_case_wildcard|kill_rule7_new_case_named)
      set +e
      out="$(osprey "$probe_source" --run --memory=arc 2>&1)"
      rc=$?
      set -e
      echo "  [arc --run] rc=$rc :: $out"
      ;;
    kill_handler_arm_runs_forever)
      set +e
      out="$(osprey "$probe_source" --check 2>&1)"
      rc=$?
      set -e
      echo "  [--check] rc=$rc (0.39.2 accepts diverging handler arm without div tracking) :: $out"
      ;;
    kill_gpu_host_metal_split|kill_gpu_fault_overwrite)
      for backend in metal host; do
        set +e
        out="$(OSPREY_GPU="$backend" osprey "$here/probes/$probe.osp" --run 2>&1 | tr '\n' ' ')"
        rc=$?
        set -e
        echo "  [OSPREY_GPU=$backend] rc=$rc :: $out"
      done
      ;;
    kill_finally_abort_env)
      set +e
      out="$(osprey "$here/probes/$probe.osp" --run --memory=arc 2>&1)"
      rc=$?
      ir_has_env_slot="$(osprey "$here/probes/$probe.osp" --llvm --memory=arc 2>&1 | grep -A 25 'define .*@__handler_finally_' | grep -c '%__env' || true)"
      set -e
      echo "  [arc --run] rc=$rc :: $out (LLVM __handler_finally mentions %__env: ${ir_has_env_slot}x; never in owner_frame)"
      ;;
    kill_fiber_escape_uar)
      for mode in gc arc ownership; do
        set +e
        out="$(osprey "$here/probes/$probe.osp" --run --memory="$mode" 2>&1 | tr '\n' ' ')"
        rc=$?
        set -e
        echo "  [--memory=$mode] rc=$rc :: $out"
      done
      ;;
    probe_instance_cap|probe_many_arith_outer|probe_many_resume_escape)
      set +e
      out="$(osprey "$here/probes/$probe.osp" --check 2>&1 | head -2 | tr '\n' ' ')"
      rc=$?
      set -e
      echo "  [--check] rc=$rc :: $out"
      ;;
    *)
      for mode in gc arc ownership; do
        set +e
        out="$(osprey "$here/probes/$probe.osp" --run --memory="$mode" 2>&1)"
        rc=$?
        set -e
        first="$(printf '%s' "$out" | head -1)"
        echo "  [--memory=$mode] rc=$rc :: $first"
      done
      set +e
      wout="$(osprey "$here/probes/$probe.osp" --check --target=wasm32 2>&1)"
      wrc=$?
      set -e
      echo "  [--target=wasm32 --check] rc=$wrc :: $(printf '%s' "$wout" | head -1)"
      ;;
  esac
done

echo "--- Probe: kill_spawn_flavor_syntax.py ---"
set +e
out="$(osprey "$here/probes/kill_spawn_flavor_syntax.py" --check 2>&1 | head -2 | tr '\n' ' ')"
rc=$?
set -e
echo "  [python --check] rc=$rc :: $out"

echo "--- Probe: kill_ts_failure_switch.ts ---"
set +e
out="$(osprey "$here/probes/kill_ts_failure_switch.ts" --run 2>&1 | head -2 | tr '\n' ' ')"
rc=$?
set -e
echo "  [ts --run] rc=$rc :: $out"

for tsprobe in kill_rule7_new_case_missing.ts kill_rule7_new_case_default.ts; do
  echo "--- Probe: $tsprobe ---"
  set +e
  out="$(osprey "$here/probes/$tsprobe" --check 2>&1 | head -2 | tr '\n' ' ')"
  rc=$?
  set -e
  echo "  [ts --check] rc=$rc :: $out"
done

echo "--- Checked multiply/add preserves the failing stage ---"
expected=$'Exact { value: 18 }\nProductOverflow\nTotalOverflow\nTotalOverflow'
for mode in gc arc ownership; do
  actual=$(osprey "$here/probes/multiply_add.osp" --run --memory="$mode")
  [[ $actual == "$expected" ]]
  printf '  [memory=%s] PASS\n' "$mode"
done
if command -v wasmtime >/dev/null 2>&1; then
  actual=$(osprey "$here/probes/multiply_add.osp" --run --target=wasm32)
  [[ $actual == "$expected" ]]
  echo '  [wasm32] PASS'
fi

echo "--- Cross-module exhaustiveness on the release compiler ---"
bash "$here/probes/cross_module_exhaustiveness.sh"

assert_probe_output() {
  local file=$1 expected=$2 option=$3 actual
  actual=$(osprey "$here/probes/$file.osp" --run "$option")
  if [[ $actual != "$expected" ]]; then
    printf '%s (%s): expected %s, got %s\n' "$file" "$option" "$expected" "$actual" >&2
    return 1
  fi
  printf '  %s (%s) PASS: %s\n' "$file" "$option" "$actual"
}

echo "--- Multishot on the release compiler ---"
multishot_modes=(--memory=gc --memory=arc)
if command -v wasmtime >/dev/null 2>&1; then
  multishot_modes+=(--target=wasm32)
else
  echo '  SKIP wasm32 execution: wasmtime not found'
fi
for mode in "${multishot_modes[@]}"; do
  assert_probe_output probe_many_accepted $'[Error(integer overflow), Success(500)]\ntotal=3 acquired=1 released=1' "$mode"
  assert_probe_output probe_control_many '30' "$mode"
  assert_probe_output probe_many_arith_inner 'inner=-95' "$mode"
  assert_probe_output probe_many_finally_twice 'out=15 acquired=1 released=2' "$mode"
done
for probe in probe_many_accepted probe_control_many probe_many_arith_inner probe_many_finally_twice; do
  if out=$(osprey "$here/probes/$probe.osp" --compile --memory=ownership -o "$build/multishot" 2>&1) ||
      [[ $out != *'[MEM-OWNERSHIP-STATIC]'* ]]; then
    printf '%s: expected ownership rejection, got %s\n' "$probe" "$out" >&2
    exit 1
  fi
  printf '  %s (--memory=ownership) PASS: rejected\n' "$probe"
done

echo "--- Probe: verify_gpu_try_metal.metal ---"
if command -v xcrun >/dev/null 2>&1; then
  xcrun -sdk macosx metal -c "$here/probes/verify_gpu_try_metal.metal" -o "$build/verify_gpu_try_metal.air" 2>&1
  echo "  [xcrun metal] PASS: thread-private sticky try + chunked 32-bit atomic_min shader compiled cleanly"
else
  echo "  [xcrun metal] SKIP: macOS xcrun not found"
fi
clang -O2 "$here/bench_gpu_u32_pack.c" -o "$build/bench_gpu_u32_pack"
"$build/bench_gpu_u32_pack"
if [[ "$(uname -s)" == "Darwin" ]]; then
  clang -O2 -fobjc-arc -framework Metal -framework Foundation "$here/bench_gpu_metal_live.m" -o "$build/bench_gpu_metal_live"
  "$build/bench_gpu_metal_live"
fi

echo ""
echo ">>> 5. LIVE OSPREY CONTROL-ONCE PTHREAD COST (--memory=arc)"
cat > "$build/b_ctrl.osp" <<'EOF'
effect Ping { control noop: fn() -> int }
fn one() = {
    handle Ping { noop => 0 }
    1
}
fn go(n, acc) = if n <= 0 { acc } else { go(wrapSub(n, 1), wrapAdd(acc, one())) }
fn main() = print("${go(2000, 0)}")
EOF
osprey "$build/b_ctrl.osp" --compile --memory=arc -o "$build/b_ctrl" >/dev/null
"$build/b_ctrl" >/dev/null # warm dyld
python3 - "$build/b_ctrl" <<'PY'
import subprocess, sys, time
exe = sys.argv[1]
best = 1e9
for _ in range(3):
    t0 = time.perf_counter()
    out = subprocess.check_output([exe], text=True).strip()
    dt = (time.perf_counter() - t0) * 1000.0
    if dt < best: best = dt
print(f"control once (effects_coro pthread, 2000 regions, best of 3): {best:.2f} ms ({best*1000/2000:.2f} us/region, out={out})")
PY

echo ""
echo ">>> 5b. DIFFERENTIAL: proved model == C prototype == osprey-emitted code (20,736 boundary cases)"
bash "$here/differential/run.sh"

echo ""
echo ">>> 6. REPRODUCIBLE CORPUS AUDIT"
bash "$here/corpus_audit.sh"
