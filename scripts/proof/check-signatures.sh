#!/usr/bin/env bash
# [PROOF-GUARD-SIGNED] Run it before you push signatures. It does with each new one what a complete run does: it reads the line,
# runs both breaks on their inputs, tries every useless copy of the code, and has the theorem become false each time. It names every signature that a run would reject, with the
# reason, and exits 1. A signature has to be committed, because the commit says who signed.
#   check-signatures.sh            the signatures in HEAD that the branch on GitHub doesn't have
#   check-signatures.sh --all      every signature
#   check-signatures.sh BASE       those that the commit BASE doesn't have
# It works in a copy, so the results of the last complete run stay.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
source "$root/scripts/proof/score-tools.sh"
bash "$root/scripts/proof/score-tools.sh"
list=scripts/proof/proof-guard/signatures.txt tools=src/toolchain/benchmarks/proof/tools
[ -n "${OSPREY_PREBUILT:-}" ] || cargo build --quiet --release --manifest-path "$root/src/toolchain/Cargo.toml" -p osprey-proof-coverage
base=${1:-$(git -C "$root" rev-parse --abbrev-ref '@{upstream}' 2> /dev/null || echo origin/main)}
copy=$(mktemp -d)
trap 'rm -rf "$copy"' EXIT
GIT_LFS_SKIP_SMUDGE=1 git clone -q --shared "$root" "$copy/osprey"
cd "$copy/osprey"
# What main has was checked before it merged [PROOF-GUARD-AUTHORS]. The copy takes its main from this checkout, not from GitHub.
git update-ref -d refs/remotes/origin/main
! git -C "$root" rev-parse -q --verify refs/remotes/origin/main > /dev/null || git update-ref refs/remotes/origin/main "$(git -C "$root" rev-parse refs/remotes/origin/main)"
mkdir -p target
ln -s "$root/target/release" target/release
(cd "$root/$tools" && lake env true)
[ ! -d "$root/$tools/.lake" ] || ln -s "$root/$tools/.lake" "$tools/.lake"

known="$copy/known" lines="$copy/lines"
: > "$known"
[ "$base" = --all ] || git -C "$root" show "$base:$list" > "$known"
grep -vE '^ *(#|$)' "$list" | grep -vxFf "$known" > "$lines" || { echo "No new signatures."; exit 0; }

bash scripts/proof/run-id.sh --start
mapfile -t files < <(cut -d'#' -f1 "$lines" | sort -u)
sources=() gates=()
for file in "${files[@]}"; do
  name=$(basename "$file" .lean)
  if grep -qE "^$file \| proof \| [^|]*\.lean " scripts/proof/proof-guard/manifest.txt; then sources+=("$name")
  else gates+=("$(awk -F' [|] ' -v proof="$name" '!/^#/ && index(" " $5 " ", " " proof " ") {print $1; exit}' scripts/proof/compiled-proofs.txt)"); fi
done
[ ${#sources[@]} -eq 0 ] || bash scripts/proof/source-proof-check.sh "${sources[@]}"
if [ ${#gates[@]} -gt 0 ]; then
  mkdir -p target/proof/compiled
  "$root/target/release/osprey" src/osprey/examples/proof/ir_lean --compile --quiet --no-warnings -o target/proof/compiled/ir_lean
  # A complete run has these from its own steps.
  (cd "$root/$tools" && lake build --quiet LlvmSubset LlvmSubset.Counts LlvmSubset.Words)
  bash scripts/proof/compiled-proofs.sh "$root/target/release/osprey" "$PWD/target/proof/compiled/ir_lean" "${gates[@]}"
  bash scripts/proof/compiled-proofs.sh --break "$PWD/target/proof/compiled/ir_lean" "${gates[@]}"
fi
bash scripts/proof/signed-breaks.sh --lines "$lines"
target/release/proof-coverage --repo "$PWD" check-signatures "$lines"
