#!/usr/bin/env bash
# [ERR-MODEL-SEVEN] Differential test of `try a * b + intDiv(c, d)` over 20,736 boundary
# cases: the evaluator EffectRowSoundness.lean proves sound, the C prototype of the
# lowering, and code osprey emits today (GC and ARC) must give one checksum.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
build="$(mktemp -d "${TMPDIR:-/tmp}/osprey-err-diff.XXXXXX")"
trap 'rm -rf "$build"' EXIT

lean -o "$build/EffectRowSoundness.olean" "$here/../EffectRowSoundness.lean" > /dev/null
model=$(LEAN_PATH="$build" lean "$here/TryDifferential.lean" | tr -d '"')
clang -O2 -Wall -Wextra -Werror "$here/try_proto.c" -o "$build/proto"
proto=$("$build/proto")
echo "$model"
echo "$proto"
want=${model#model checksum=}
want=${want%% *}
[[ "${model#model }" == "${proto#proto }" ]] || { echo "FAIL: prototype differs from the model" >&2; exit 1; }
for mode in gc arc; do
  got=$("${OSPREY_BIN:-osprey}" "$here/try_today.osp" --run --memory="$mode" --no-warnings | tail -1)
  echo "osprey --memory=$mode checksum=$got"
  [[ "$got" == "$want" ]] || { echo "FAIL: osprey --memory=$mode differs from the model" >&2; exit 1; }
done
echo "PASS differential: model == prototype == osprey gc == osprey arc on 20736 boundary cases"
