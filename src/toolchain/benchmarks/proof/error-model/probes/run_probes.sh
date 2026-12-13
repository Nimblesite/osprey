#!/usr/bin/env bash
# [ERR-MODEL-SEVEN] Every probe behaves as its `[PROBE-EXPECT]` line specifies on gc, arc, ownership and wasm32.
#   [PROBE-EXPECT] run: <exact stdout, `\n` between lines>   the program builds and prints this
#   [PROBE-EXPECT] reject: <diagnostic text>                  the compiler refuses it with this text
#   [PROBE-EXPECT-WASM32] run|reject: ...                     overrides the line above on wasm32
#   [PROBE-EXPECT-OWNERSHIP] run|reject: ...                  overrides it under --memory=ownership
#   [PROBE-GPU] host metal                                    native runs repeat per GPU backend;
#                                                             metal only where the host has it (macOS)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
compiler=${OSPREY_BIN:-osprey}
limit=${PROBE_TIMEOUT:-120}
failed=0 checked=0

expectation() { grep -m1 -oE "\\[$2\\] (run|reject): .*" "$1" | sed "s/^\\[$2\\] //"; }

# The backend's own override, else the shared expectation.
spec_for() {
  local tag
  case $2 in wasm32) tag=PROBE-EXPECT-WASM32 ;; ownership) tag=PROBE-EXPECT-OWNERSHIP ;; *) tag=PROBE-EXPECT ;; esac
  expectation "$1" "$tag" || expectation "$1" PROBE-EXPECT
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

# Runs one probe on one backend and checks it against its expectation.
check() {
  local probe=$1 backend=$2 gpu=$3 kind=$4 want=$5 out err rc=0
  local -a target=(--memory="$backend")
  [[ $backend == wasm32 ]] && target=(--target=wasm32)
  # A probe that must build is held to check-programs' bar: no warning either ([CI-PROGRAMS-COMPILE]).
  [[ $kind == run ]] && target+=(--warnings-as-errors)
  err=$(mktemp)
  if [[ $gpu == default ]]; then
    out=$(timeout "$limit" "$compiler" "$probe" --run "${target[@]}" 2>"$err") || rc=$?
  else
    out=$(OSPREY_GPU=$gpu timeout "$limit" "$compiler" "$probe" --run "${target[@]}" 2>"$err") || rc=$?
  fi
  local label="${probe##*/} [$backend]"
  [[ $gpu == default ]] || label="${probe##*/} [$backend, OSPREY_GPU=$gpu]"
  checked=$((checked + 1))
  if [[ $kind == run ]]; then
    if [[ $rc -ne 0 || $out != "$(printf '%b' "$want")" ]]; then
      printf 'FAIL %s: expected exit 0 and\n%b\ngot exit %s and\n%s\n%s\n' "$label" "$want" "$rc" "$out" "$(head -5 "$err")" >&2
      failed=$((failed + 1))
    fi
  elif [[ $rc -eq 0 || $(cat "$err") != *"$want"* ]]; then
    printf 'FAIL %s: expected rejection containing %s, got exit %s:\n%s\n' "$label" "$want" "$rc" "$(head -5 "$err")" >&2
    failed=$((failed + 1))
  fi
  rm -f "$err"
}

for probe in "$here"/*.osp "$here"/*.ospml "$here"/*.py "$here"/*.ts; do
  [[ -e $probe ]] || continue
  expectation "$probe" PROBE-EXPECT >/dev/null || { echo "FAIL ${probe##*/}: no [PROBE-EXPECT] line" >&2; failed=$((failed + 1)); continue; }
  for gpu in $(gpus "$probe"); do
    for backend in gc arc ownership; do
      spec=$(spec_for "$probe" "$backend")
      check "$probe" "$backend" "$gpu" "${spec%%: *}" "${spec#*: }"
    done
  done
  spec=$(spec_for "$probe" wasm32)
  check "$probe" wasm32 default "${spec%%: *}" "${spec#*: }"
done

echo "probes: $checked checks, $failed failed"
[[ $failed -eq 0 ]]
