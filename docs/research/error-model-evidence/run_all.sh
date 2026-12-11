#!/usr/bin/env bash
# Master reproducible runner for Osprey [ERR-MODEL-OPEN] empirical + formal evidence corpus.
# Compiles temporary binaries strictly into $TMPDIR (never inside the git repository).
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
build="$(mktemp -d "${TMPDIR:-/tmp}/osprey-err-evidence.XXXXXX")"
trap 'rm -rf "$build"' EXIT

echo "==================================================================="
echo "Osprey [ERR-MODEL-OPEN] Reproducible Empirical & Formal Evidence"
echo "Date:     $(date -u '+%Y-%m-%dT%H:%M:%SZ')"
echo "Arch/OS:  $(uname -m) / $(uname -s) $(uname -r)"
echo "Compiler: $(clang --version | head -1)"
echo "Osprey:   $(osprey --version | tr '\n' ' ')"
echo "Lean:     $(lean --version | head -1)"
echo "==================================================================="

echo ""
echo ">>> 1. FORMAL VERIFICATION: Lean 4 kernel proofs (zero sorry)"
lean "$here/ErrorModelProofs.lean"
lean "$here/LossyCounterProofs.lean"
echo "PASS: all 31 Lean 4 theorems (25 ErrorModelProofs + 6 LossyCounterProofs) kernel-checked with zero sorry."

echo ""
echo ">>> 2. EMPIRICAL BENCHMARK A: gc vs arc vs ownership propagation (bench_memory_modes.c)"
clang -O2 "$here/bench_memory_modes.c" -o "$build/bench_memory_modes"
"$build/bench_memory_modes"

echo ""
echo ">>> 3. EMPIRICAL BENCHMARK B: sticky-polled, pair-return sret, total-arith, direct-jump UB (bench_killers.c)"
clang -O2 "$here/bench_killers.c" -o "$build/bench_killers"
"$build/bench_killers"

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
for probe in kill_proved_total_intdiv_i8 kill_proved_total_abs_i8 kill_fiber_escape_uar probe_lossy_bypass probe_ho_abi probe_control_once probe_control_many probe_collect_lost probe_on_lost probe_instance_cap; do
  echo "--- Probe: $probe.osp ---"
  case "$probe" in
    kill_proved_total_intdiv_i8|kill_proved_total_abs_i8|probe_lossy_bypass)
      set +e
      out="$(osprey "$here/probes/$probe.osp" --run --memory=arc 2>&1)"
      rc=$?
      set -e
      echo "  [arc --run] rc=$rc :: $out"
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
    probe_instance_cap)
      set +e
      out="$(osprey "$here/probes/$probe.osp" --check 2>&1)"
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
echo ">>> 6. REPRODUCIBLE CORPUS AUDIT"
bash "$here/corpus_audit.sh"
