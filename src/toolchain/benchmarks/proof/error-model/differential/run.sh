#!/usr/bin/env bash
# [ERR-MODEL-SEVEN] Differential test of `try a * b + intDiv(c, d)` over 20,736 boundary
# cases: exact integer arithmetic (exact.py) and the code osprey emits
# (GC and ARC) must give one checksum.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
want=$(python3 "$here/exact.py")
echo "exact checksum=$want"
for mode in gc arc; do
  got=$("${OSPREY_BIN:-osprey}" "$here/try_today.osp" --run --memory="$mode" --warnings-as-errors | tail -1)
  echo "osprey --memory=$mode checksum=$got"
  [[ "$got" == "$want" ]] || { echo "FAIL: osprey --memory=$mode differs from exact arithmetic" >&2; exit 1; }
done
echo "PASS differential: exact arithmetic == osprey gc == osprey arc on 20736 boundary cases"
