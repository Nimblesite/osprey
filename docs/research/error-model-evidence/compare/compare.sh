#!/usr/bin/env bash
# [ERR-MODEL-SEVEN-EXAMPLES] Builds and runs `try a * b + intDiv(c, d) ?: 0` as the proposed lowering (C), and as
# Rust, Swift and Go write it today, then times the handler form osprey ships today. Binaries go to a temp dir.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
build="$(mktemp -d "${TMPDIR:-/tmp}/osprey-err-compare.XXXXXX")"
trap 'rm -rf "$build"' EXIT

clang -O2 "$here/try_expr.c" -o "$build/c" && "$build/c"
command -v rustc >/dev/null && rustc -O "$here/try_expr.rs" -o "$build/rs" && "$build/rs"
command -v swiftc >/dev/null && swiftc -O "$here/try_expr.swift" -o "$build/sw" 2>/dev/null && "$build/sw"
command -v go >/dev/null && GOCACHE="$build/gocache" go build -o "$build/go" "$here/try_expr.go" && "$build/go"
osprey "$here/today_handler.osp" --compile -o "$build/today" >/dev/null
start=$(perl -MTime::HiRes=time -e 'print time')
sum="$("$build/today")"
end=$(perl -MTime::HiRes=time -e 'print time')
perl -e 'printf "%-22s %.2f ns/iter  sum=%s\n", "osprey-0.39.2-handler", ($ARGV[1]-$ARGV[0])*10, $ARGV[2]' "$start" "$end" "$sum"
