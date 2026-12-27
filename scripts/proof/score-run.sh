#!/usr/bin/env bash
# [PROOF-COVERAGE-ONE-RUN] One complete run of the score tool, from zero, then the table [PROOF-COVERAGE-TABLE]. It deletes
# every piece of evidence, builds and questions every proof itself, breaks the code each is about, works out the type of every
# theorem and measures. It reads no result of a proof gate.
#   score-run.sh           the whole run: all scores, or why one is not measured. Exits 1 unless every score is measured
#   score-run.sh --table   what the last run found, however it ended
# A step that fails or is cut short leaves its scores NOT MEASURED, and the others go on. What a step said is in
# target/proof/logs. OSPREY_PREBUILT=1 takes the compiler and the tool as they are in target/release.
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root/scripts/proof" || exit 1
release="$root/target/release" ir_lean="$root/target/proof/compiled/ir_lean" reports="$root/target/proof/coverage"
steps="$root/target/proof/steps.txt" logs="$root/target/proof/logs"

table() { "$release/proof-coverage-sum" --table "$root"; }
[ "${1:-}" != --table ] || { table; exit; }

source "$root/scripts/proof/score-tools.sh"
bash score-tools.sh || exit 1

mark() { printf '%s\n' "$(IFS=$'\t'; echo "$*")" >> "$steps"; }
# reason LOG: the first complaint in it, or else its last line.
reason() { (grep -m1 -iE '(^|[^a-z])(error|fatal)|cannot|failed|missing' "$1" || tail -n 1 "$1") | tr '\t' ' ' | sed "s|$root/||g" | cut -c1-300; }
# step NAME COMMAND...: runs it, and writes down how it began and how it ended.
step() {
  local name=$1 log="$logs/${1// /-}.log" began=$SECONDS
  shift
  mark "$name" started
  if "$@" > "$log" 2>&1; then
    mark "$name" ok
    echo "$name: done in $((SECONDS - began)) s" >&2
  else
    mark "$name" failed "$(reason "$log")"
    echo "$name: FAILED, see ${log#"$root/"}" >&2
    return 1
  fi
}

build() {
  if [ -n "${OSPREY_PREBUILT:-}" ]; then test -x "$release/osprey" && test -x "$release/proof-coverage"; return; fi
  cargo build --release --manifest-path "$root/src/toolchain/Cargo.toml" -p osprey-cli -p osprey-proof-coverage \
    && make -C "$root" _runtime
}
# Lean takes up to 6 GB for one proof about compiled code, and the system stops what doesn't fit.
fitting_jobs() {
  local cores fit
  cores=$(getconf _NPROCESSORS_ONLN) fit=$(awk '/^MemAvailable:/ {print int($2 / 6000000)}' /proc/meminfo 2> /dev/null)
  [ "${fit:-1}" -ge 1 ] || fit=1
  echo $((${fit:-1} < cores ? ${fit:-1} : cores))
}
compiled_proofs() {
  local -x PROOF_JOBS=${PROOF_JOBS:-$(fitting_jobs)}
  mkdir -p "$(dirname "$ir_lean")" \
    && (cd "$root/src/toolchain/benchmarks/proof/tools" && lake build LlvmSubset) \
    && "$release/osprey" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$ir_lean" \
    && bash release-ir.sh \
    && bash compiled-proofs.sh "$release/osprey" "$ir_lean"
}
measure() { "$release/proof-coverage" --repo "$root" "$@" > /dev/null; }

# Two runs in one checkout delete each other's evidence.
runner="$root/target/score-run.pid"
if [ -f "$runner" ] && kill -0 "$(cat "$runner")" 2> /dev/null; then
  echo "A run is going on in this checkout already (process $(cat "$runner")). Wait for it, or measure in another clone." >&2
  exit 1
fi
mkdir -p "$root/target" && echo $$ > "$runner"
bash run-id.sh --start || exit 1
mkdir -p "$logs"
trap table EXIT
trap 'exit 1' INT TERM
step build build || exit 1
compiled=1
step "compiled proofs" compiled_proofs || compiled=
step "generated proofs" bash source-proof-check.sh || exit 1
step signatures bash signed-breaks.sh || exit 1
[ -z "$compiled" ] || step "compiled breaks" bash compiled-proofs.sh --break "$ir_lean" || compiled=
[ -z "$compiled" ] || step "measure compiled" measure repo --osprey "$release/osprey" --ir-lean "$ir_lean" --mlir-bin "$MLIR_BIN" --out "$reports" || compiled=
if [ -n "$compiled" ]; then mark measure ok; else step measure measure generated "$reports" || exit 1; fi
step "same code" bash run-id.sh --check || exit 1
trap - EXIT
table
