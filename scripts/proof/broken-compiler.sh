#!/usr/bin/env bash
# [PROOF-GUARD-SIGNED] Builds Osprey's compiler with the break of a signer in it and prints where it is.
#   broken-compiler.sh PATCH
# All breaks share one copy of the source, so cargo compiles again only what a patch reaches, and equal patches share a build.
# The copy is built whole first and has to emit the very IR of the compiler that is measured: whatever a break then changes,
# the patch did. That build is `dev`, which is quicker to make and emits the same IR.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
source "$root/scripts/proof/own-check.sh"
patch=$1 all="$root/target/proof/broken-compiler" sample=src/osprey/examples/proof/safety/checked_arith.osp
copy="$all/copy" shipped="$root/target/release/osprey"
# No debug information: a compiler with it is half a gigabyte, and there is one for each patch.
export CARGO_TARGET_DIR="$all/target" CARGO_PROFILE_DEV_DEBUG=0
mkdir -p "$all"
exec 9> "$all/lock"
flock 9

compile() { cargo build -q --manifest-path "$copy/src/toolchain/Cargo.toml" -p osprey-cli >&2 && cp "$CARGO_TARGET_DIR/debug/osprey" "$1"; }

# The source as it is now. A file that did not change keeps its time, so cargo leaves it alone.
code=$(sha256sum "$shipped" | cut -c1-16)
if [ ! -f "$all/$code/whole" ]; then
  mkdir -p "$copy" "$all/$code"
  git -C "$root" ls-files -z src | rsync -a --checksum --delete-missing-args --from0 --files-from=- "$root/" "$copy/"
  compile "$all/$code/whole.new"
  for target in native wasm32; do
    emit "$shipped" "$all/shipped.ll" "$sample" arc "$target"
    emit "$all/$code/whole.new" "$all/copy.ll" "$sample" arc "$target"
    cmp -s "$all/shipped.ll" "$all/copy.ll" || { echo "error: a compiler built from this source does not emit what the measured one does" >&2; exit 1; }
  done
  rm "$all/$code/whole.new"
  touch "$all/$code/whole"
fi

broken="$all/$code/$(sha256sum "$root/$patch" | cut -c1-16)"
if [ ! -x "$broken" ]; then
  changed=$(git -C "$root" apply --numstat "$root/$patch" | cut -f3)
  # Whatever happens, the copy is whole again afterwards, and newer than the broken build.
  trap 'cp "$root/$changed" "$copy/$changed"' EXIT
  (cd "$copy" && patch -sp1 -F0 < "$root/$patch") >&2 || { echo "error: the break does not apply to the code as it is" >&2; exit 1; }
  compile "$broken"
fi
echo "$broken"
