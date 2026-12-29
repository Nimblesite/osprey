#!/usr/bin/env bash
# [ERR-MODEL-SEVEN] Every probe behaves as its `[PROBE-EXPECT]` line specifies on
# gc, arc, ownership, wasm32 (arc) and wasm32-ownership, asserting zero live
# objects on every counted backend (`arc`, `ownership`, `wasm32`, `wasm32-ownership`).
#   [PROBE-EXPECT] run: <exact stdout, `\n` between lines>   the program builds and prints this
#   [PROBE-EXPECT] reject: <diagnostic text>                  the compiler refuses it with this text
#                                                             (`.ospo` when it doesn't even parse)
#   [PROBE-EXPECT-WASM32] run|reject: ...                     overrides the line above on wasm32
#   [PROBE-EXPECT-OWNERSHIP] run|reject: ...                  overrides it under --memory=ownership
#   [PROBE-STDIN] <text, `\n` between lines>                 what the program reads; without it, nothing
#   [PROBE-GPU] host metal                                    native runs repeat per GPU backend;
#                                                             metal only where the host has it (macOS)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../../../../.." && pwd)"
smoke="$root/scripts/wasm/wasm-smoke.mjs"
[[ -f $smoke ]] || { echo "FAIL: missing $smoke" >&2; exit 1; }
compiler=${OSPREY_BIN:-osprey}
limit=${PROBE_TIMEOUT:-120}
jobs=${PROBE_JOBS:-8}
work=$(mktemp -d "${TMPDIR:-/tmp}/osprey-probes.XXXXXX")
trap 'rm -rf "$work"' EXIT

expectation() { grep -m1 -oE "\\[$2\\] (run|reject): .*" "$1" | sed "s/^\\[$2\\] //"; }

# The backend's own override, else the shared expectation.
spec_for() {
  local probe=$1 backend=$2 w o
  case $backend in
    wasm32) expectation "$probe" PROBE-EXPECT-WASM32 || expectation "$probe" PROBE-EXPECT ;;
    ownership) expectation "$probe" PROBE-EXPECT-OWNERSHIP || expectation "$probe" PROBE-EXPECT ;;
    wasm32-ownership)
      w=$(expectation "$probe" PROBE-EXPECT-WASM32 || true)
      o=$(expectation "$probe" PROBE-EXPECT-OWNERSHIP || true)
      if [[ $w == reject:* ]]; then printf '%s\n' "$w"
      elif [[ $o == reject:* ]]; then printf '%s\n' "$o"
      elif [[ -n $w ]]; then printf '%s\n' "$w"
      elif [[ -n $o ]]; then printf '%s\n' "$o"
      else expectation "$probe" PROBE-EXPECT
      fi
      ;;
    *) expectation "$probe" PROBE-EXPECT ;;
  esac
}

gpus() {
  local listed
  listed=$(grep -m1 -oE '\[PROBE-GPU\] .*' "$1" | sed 's/^\[PROBE-GPU\] //' || true)
  [[ -z $listed ]] && { echo default; return; }
  for gpu in $listed; do
    [[ $gpu == metal && $(uname -s) != Darwin ]] && continue
    echo "$gpu"
  done
}

# Assert one `[osp-<mem>] exit: 0 live objects,...` sentinel on counted backends.
check_zero_live() {
  local mem=$1 err=$2 label=$3 matches count
  matches=$(sed -n "s/^\[osp-$mem\] exit: \([0-9]*\) live objects.*/\1/p" "$err")
  count=$(printf '%s\n' "$matches" | grep -c '^[0-9]' || true)
  if [[ $count -ne 1 || $matches != 0 ]]; then
    printf 'FAIL %s: expected one [osp-%s] exit: 0 live objects sentinel, got count=%s live=%s:\n%s\n' \
      "$label" "$mem" "$count" "${matches:-<none>}" "$(tail -8 "$err")" >&2
    return 1
  fi
}

# Runs one probe on one backend and records pass/fail into `$work/$id`.
check() {
  local id=$1 probe=$2 backend=$3 gpu=$4 kind=$5 want=$6 out="" err wasm="" rc=0 mem="" ok=1
  err="$work/$id.err"
  local label="${probe##*/} [$backend]" typed
  typed=$(grep -m1 -oE '\[PROBE-STDIN\] .*' "$probe" | sed 's/^\[PROBE-STDIN\] //' || true)
  [[ $gpu == default ]] || label="${probe##*/} [$backend, OSPREY_GPU=$gpu]"

  if [[ $backend == wasm32 || $backend == wasm32-ownership ]]; then
    mem=arc
    [[ $backend == wasm32-ownership ]] && mem=ownership
    wasm="$work/$id.wasm"
    local -a cflags=(--compile --target=wasm32 --memory="$mem" -o "$wasm")
    [[ $kind == run ]] && cflags+=(--warnings-as-errors)
    timeout "$limit" "$compiler" "$probe" "${cflags[@]}" >/dev/null 2>"$err" || rc=$?
    if [[ $kind == run && $rc -eq 0 ]]; then
      out=$(OSPREY_ARC_DEBUG=1 OSPREY_OWNERSHIP_DEBUG=1 timeout "$limit" node "$smoke" "$wasm" 2>>"$err") || rc=$?
    fi
  else
    [[ $backend == arc || $backend == ownership ]] && mem=$backend
    local -a target=(--memory="$backend")
    # A probe that must build is held to check-programs' bar: no warning either ([CI-PROGRAMS-COMPILE]).
    [[ $kind == run ]] && target+=(--warnings-as-errors)
    if [[ $gpu == default ]]; then
      out=$(OSPREY_ARC_DEBUG=1 OSPREY_OWNERSHIP_DEBUG=1 timeout "$limit" "$compiler" "$probe" --run "${target[@]}" 2>"$err" < <(printf '%b' "$typed")) || rc=$?
    else
      out=$(OSPREY_GPU=$gpu OSPREY_ARC_DEBUG=1 OSPREY_OWNERSHIP_DEBUG=1 timeout "$limit" "$compiler" "$probe" --run "${target[@]}" 2>"$err" < <(printf '%b' "$typed")) || rc=$?
    fi
  fi

  if [[ $kind == run ]]; then
    if [[ $rc -ne 0 || $out != "$(printf '%b' "$want")" ]]; then
      printf 'FAIL %s: expected exit 0 and\n%b\ngot exit %s and\n%s\n%s\n' "$label" "$want" "$rc" "$out" "$(head -8 "$err")" >&2
      ok=0
    elif [[ -n $mem ]] && ! check_zero_live "$mem" "$err" "$label"; then
      ok=0
    fi
  elif [[ $rc -eq 0 || $(cat "$err") != *"$want"* ]]; then
    printf 'FAIL %s: expected rejection containing %s, got exit %s:\n%s\n' "$label" "$want" "$rc" "$(head -8 "$err")" >&2
    ok=0
  fi
  printf '%s\n' "$ok" > "$work/$id.status"
}

run_one_probe() {
  local probe=$1 base=$2 idx=0 gpu backend spec
  for gpu in $(gpus "$probe"); do
    for backend in gc arc ownership; do
      spec=$(spec_for "$probe" "$backend")
      idx=$((idx + 1))
      check "${base}_${idx}" "$probe" "$backend" "$gpu" "${spec%%: *}" "${spec#*: }"
    done
  done
  for backend in wasm32 wasm32-ownership; do
    spec=$(spec_for "$probe" "$backend")
    idx=$((idx + 1))
    check "${base}_${idx}" "$probe" "$backend" default "${spec%%: *}" "${spec#*: }"
  done
}

missing=0 probe_idx=0
pids=()
for probe in "$here"/*.osp "$here"/*.ospo "$here"/*.ospml "$here"/*.py "$root"/src/osprey/tests/flavors/operators/flavor_try.ts; do
  [[ -e $probe ]] || continue
  if ! expectation "$probe" PROBE-EXPECT >/dev/null; then
    echo "FAIL ${probe##*/}: no [PROBE-EXPECT] line" >&2
    missing=$((missing + 1))
    continue
  fi
  probe_idx=$((probe_idx + 1))
  run_one_probe "$probe" "p${probe_idx}" &
  pids+=($!)
  if (( ${#pids[@]} >= jobs )); then
    wait "${pids[0]}" || true
    pids=("${pids[@]:1}")
  fi
done
for pid in "${pids[@]}"; do
  wait "$pid" || true
done

checked=0 failed=$missing
for status_file in "$work"/*.status; do
  [[ -e $status_file ]] || continue
  checked=$((checked + 1))
  [[ $(cat "$status_file") == 1 ]] || failed=$((failed + 1))
done

echo "probes: $checked checks, $failed failed"
[[ $failed -eq 0 ]]
