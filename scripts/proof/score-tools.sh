#!/usr/bin/env bash
# [PROOF-COVERAGE-TOOLS] What a complete run of the score needs. Says everything that is missing at once, before any work is
# done, and exits 1. Source it for the paths of the tools it found.
#   score-tools.sh
root=${root:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}
llvm=21
[ -z "${MLIR_BIN:-}" ] && [ -d "/usr/lib/llvm-$llvm/bin" ] && MLIR_BIN="/usr/lib/llvm-$llvm/bin"
[ -z "${MLIR_BIN:-}" ] && MLIR_BIN=$(dirname "$(command -v mlir-translate || echo /missing/mlir-translate)")
OSPREY_PROOF_CLANG=${OSPREY_PROOF_CLANG:-$(command -v "clang-$llvm" || echo "$MLIR_BIN/clang")}
[ -x "$HOME/.elan/bin/lean" ] && PATH="$HOME/.elan/bin:$PATH"
PATH="$root/scripts/proof/asked:$PATH" # [PROOF-GUARD-COMPILES]
ELAN_TOOLCHAIN=$(cat "$root/src/toolchain/benchmarks/proof/tools/lean-toolchain")
export MLIR_BIN OSPREY_PROOF_CLANG PATH ELAN_TOOLCHAIN

# missing_tools: one line for each thing that a complete run needs and this machine lacks.
missing_tools() {
  local tool wanted=${ELAN_TOOLCHAIN##*:v} header
  for tool in git make cargo cc ar awk pkg-config; do command -v "$tool" > /dev/null || echo "$tool"; done
  for tool in "$OSPREY_PROOF_CLANG" "$MLIR_BIN/llvm-extract" "$MLIR_BIN/mlir-translate" "$MLIR_BIN/mlir-opt"; do
    "$tool" --version 2> /dev/null | grep -q "version $llvm\." || echo "$(basename "$tool") of LLVM $llvm (looked for $tool)"
  done
  for tool in lean lake; do
    "$tool" --version 2> /dev/null | grep -qE "version $wanted[, )]" || echo "$tool of Lean $wanted"
  done
  for header in openssl/ssl.h sqlite3.h; do
    echo "#include <$header>" | cc $(pkg-config --cflags openssl 2> /dev/null) -E - > /dev/null 2>&1 || echo "the C header $header"
  done
  [ "$(git -C "$root" rev-parse --is-shallow-repository)" = false ] \
    || echo "the whole git history, which says who signed what (git fetch --unshallow)"
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  set -euo pipefail
  missing=$(missing_tools)
  [ -n "$missing" ] || exit 0
  { echo "This machine can't measure the scores. It lacks:"; sed 's/^/  /' <<< "$missing"
    echo "On Ubuntu, scripts/ci/install-tools.sh compiler proof lean installs the tools; Rust comes from rustup."; } >&2
  exit 1
fi
