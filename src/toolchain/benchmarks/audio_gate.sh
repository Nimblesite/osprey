#!/usr/bin/env zsh
# [PERF-AUDIO-GATE] (#565) Time the real-time audio cases against their `cc -O2` twins and fail
# when Osprey is slower than a recorded ceiling. Osprey's target is 80% of C's speed, so a
# time ratio of 1.25; audio-ratios.txt holds each case's ceiling and only goes down.
# The twin is built with -ffp-contract=off: Osprey never fuses a multiply and an add
# (docs/specs/language/0004-TypeSystem.md), so the C that computes the same numbers does not either.
#
# Usage: audio_gate.sh [--record]
#   --record  lower each ceiling to today's ratio plus the noise margin.
# Writes target/perf/audio.md. Needs hyperfine, cc and a release `osprey` (`make build`).
set -eu

BENCHDIR=${0:A:h}
ROOT=${BENCHDIR:h:h:h}
OSP=$ROOT/target/release/osprey
RATIOS=$BENCHDIR/audio-ratios.txt
OUT=$ROOT/target/perf
WORK=$OUT/audio-gate
CASES=(audiobiquad audiodelay)
BACKENDS=(gc arc)
# Run-to-run noise on one machine: a ratio may sit this far above its ceiling.
MARGIN=1.05
mkdir -p "$WORK"

mean_ms() { awk -F, 'NR == 2 { printf "%.3f", $2 * 1000 }' "$1" }

time_one() {
  local bin=$1 expected=$2
  [[ "$("$bin")" == "$expected" ]] || { print -u2 "$bin: wrong output"; exit 1 }
  hyperfine -N --warmup 3 --min-runs 15 --export-csv "$bin.csv" "$bin" > /dev/null
  mean_ms "$bin.csv"
}

report=("# Audio performance against C" "" "Time ratio = Osprey / \`cc -O2 -ffp-contract=off\`. Target: 1.25 (80% of C's speed). \`$("$OSP" --version | head -1)\`." ""
        "| Case | Backend | C ms | Osprey ms | Ratio | Ceiling |" "|---|---|---:|---:|---:|---:|")
failed=0
recorded=()
for case in $CASES; do
  dir=$BENCHDIR/cases/$case
  expected=$(<"$dir/expected.txt")
  cc -O2 -ffp-contract=off -o "$WORK/$case-c" "$dir/$case.c" -lm
  c_ms=$(time_one "$WORK/$case-c" "$expected")
  for backend in $BACKENDS; do
    "$OSP" "$dir/$case.osp" --compile --quiet --no-warnings --memory=$backend -o "$WORK/$case-$backend"
    osp_ms=$(time_one "$WORK/$case-$backend" "$expected")
    ratio=$(awk -v o="$osp_ms" -v c="$c_ms" 'BEGIN { printf "%.2f", o / c }')
    ceiling=$(awk -v key="$case-$backend" '$1 == key { print $2 }' "$RATIOS")
    report+=("| $case | $backend | $c_ms | $osp_ms | $ratio | ${ceiling:-none} |")
    recorded+=("$case-$backend $(awk -v r="$ratio" -v c="${ceiling:-999}" -v m="$MARGIN" 'BEGIN { n = r * m; printf "%.2f", (n < c) ? n : c }')")
    if [[ -z "$ceiling" ]] || awk -v r="$ratio" -v c="$ceiling" 'BEGIN { exit !(r > c) }'; then
      print -u2 "$case-$backend: ratio $ratio is above its ceiling ${ceiling:-(none recorded)}"
      failed=1
    fi
  done
done
print -l -- "${report[@]}" > "$OUT/audio.md"
cat "$OUT/audio.md"
if [[ "${1:-}" == --record ]]; then
  print -l -- "${recorded[@]}" > "$RATIOS"
  exit 0
fi
exit $failed
