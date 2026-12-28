#!/usr/bin/env bash
set -euo pipefail

ROOT=$(cd -- "$(dirname -- "$0")/../.." && pwd)
TEST_DIR=$(mktemp -d "${TMPDIR:-/tmp}/osprey-arc32-ownership.XXXXXX")
trap 'rm -rf -- "$TEST_DIR"' EXIT

compile_ownership() {
  local name=$1
  shift
  # The sysroot's libc needs __multi3, which the Osprey runtime supplies.
  "${WASM_CC:-clang}" --target=wasm32-wasip1 --sysroot="${WASI_SYSROOT:?WASI_SYSROOT is required}" \
    -O2 -std=c11 -Wall -Wextra -Werror -nodefaultlibs -lc "$@" \
    -I"$ROOT/src/toolchain/compiler/runtime" \
    "$ROOT/src/toolchain/compiler/runtime/memory_arc_ownership_wasm_tests.c" \
    "$ROOT/src/toolchain/compiler/runtime/wasm_builtins_runtime.c" \
    "$ROOT/src/toolchain/compiler/runtime/memory_arc.c" -o "$TEST_DIR/$name.wasm"
}

check_ownership() {
  local name=$1
  compile_ownership "$@"
  node "$ROOT/scripts/wasm/wasm-smoke.mjs" "$TEST_DIR/$name.wasm"
}

# [MEM-REFUSED-STOP] A bookkeeping block the heap refuses ends the run with status 71 and
# exactly one line, which names what asked and for how many bytes. The host prints the
# program's output, then its errors, then the status, so the whole log is compared.
check_refused() {
  local name=$1 site=$2 bytes=$3 printed=$4
  shift 4
  compile_ownership "$name" "$@"
  if NODE_NO_WARNINGS=1 node "$ROOT/scripts/wasm/wasm-smoke.mjs" "$TEST_DIR/$name.wasm" > "$TEST_DIR/$name.out" 2> "$TEST_DIR/$name.err"; then
    echo "The run went on after a refused block: $name" >&2
    return 1
  fi
  printf '%s' "$printed" | diff - "$TEST_DIR/$name.out" >&2 || return 1
  printf 'osprey: allocation refused: %s request_bytes=%s\nFAIL: module exited with code 71\n' "$site" "$bytes" |
    diff - "$TEST_DIR/$name.err" >&2 || return 1
  echo "refused as expected: $name ($site, $bytes bytes)"
}

check_ownership ownership

# Worked out from the 32-bit layout [MEM-ARC-REGISTRY]: a node is 2^14 leaf pointers of 4
# bytes, a leaf is one bit for each 8 bytes of 1 MiB, and the worklist starts at 256
# addresses of 4 bytes. The third page is asked for after the first two checks have run.
NODE_BYTES=$((16384 * 4))
LEAF_BYTES=$((1048576 / 8 / 8))
WORKLIST_BYTES=$((256 * 4))
FIRST_CHECKS='unrelated scalar target reference count: expected=2 actual=2
pointer list children: expected=1,1,2 actual=1,1,2
'

status=0
check_page() {
  check_refused "registry-page-$1" 'block registry' "$2" "$3" \
    -DOSP_ARC_TEST_PAGE_OOM="$1" -Wl,--wrap=calloc || status=1
}
check_page 1 "$NODE_BYTES" ''
check_page 2 "$LEAF_BYTES" ''
check_page 3 "$LEAF_BYTES" "$FIRST_CHECKS"
check_refused worklist 'release worklist' "$WORKLIST_BYTES" '' \
  -DOSP_ARC_TEST_WORKLIST_OOM -Wl,--wrap=realloc || status=1
exit "$status"
