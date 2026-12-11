#!/usr/bin/env bash
# [ERR-MODEL-SEVEN-EXAMPLES] Builds and runs `try a * b + intDiv(c, d) ?: 0` as the proposed lowering (C), and as
# Rust, Swift and Go write it today, then times the handler form osprey ships today. Binaries go to a temp dir.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
build="$(mktemp -d "${TMPDIR:-/tmp}/osprey-err-compare.XXXXXX")"
trap 'rm -rf "$build"' EXIT

clang -O2 -Wall -Wextra -Werror "$here/try_expr.c" -o "$build/c"
c_output=$("$build/c")
printf '%s\n' "$c_output"
reference=$(printf '%s\n' "$c_output" | awk '/^c-try-lowering / { print $NF, $(NF-1) }')
countdown=$(printf '%s\n' "$c_output" | awk '/^c-try-countdown / { sub(/^sum=/, "", $NF); print $NF }')
: "${reference:?Missing C checked workload result}" "${countdown:?Missing C countdown result}"

check_workload() {
  local output
  output=$("$1")
  printf '%s\n' "$output"
  if [[ $(awk '{ print $NF, $(NF-1) }' <<< "$output") != "$reference" ]]; then
    printf 'Checked workload checksum mismatch: %s\n' "$1" >&2
    return 1
  fi
}

if command -v rustc >/dev/null; then
  rustc -O "$here/try_expr.rs" -o "$build/rs"
  check_workload "$build/rs"
fi
if command -v swiftc >/dev/null; then
  swiftc -O "$here/try_expr.swift" -o "$build/sw"
  check_workload "$build/sw"
fi
if command -v go >/dev/null; then
  GOCACHE="$build/gocache" go build -o "$build/go" "$here/try_expr.go"
  check_workload "$build/go"
fi
osprey "$here/today_handler.osp" --compile -o "$build/today" >/dev/null
start=$(perl -MTime::HiRes=time -e 'print time')
sum="$("$build/today")"
end=$(perl -MTime::HiRes=time -e 'print time')
perl -e 'printf "%-22s %.2f ns/iter  sum=%s\n", "osprey-0.39.2-handler", ($ARGV[1]-$ARGV[0])*10, $ARGV[2]' "$start" "$end" "$sum"
if [[ $sum != "$((countdown + 50000000 * 3))" ]]; then
  printf 'Unexpected countdown checksum: checked fallback=%s, shipped handler=%s\n' "$countdown" "$sum" >&2
  exit 1
fi
printf 'Countdown confirms operand substitution adds 150000000: checked fallback=%s, shipped handler=%s\n' "$countdown" "$sum"
