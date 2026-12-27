#!/usr/bin/env bash
# [PROOF-COVERAGE-BROKEN] Break every definition of a proven Lean source, one break at a time, and write down which theorems
# are then false. `proof-coverage breaks` makes the breaks from the source as it is; there is no list of them to forget one in.
# Run it after source-proofs.sh for the same FOLDER, SOURCE and PROOFS, and after the audit: only the theorems it found sound
# and about the code are asked. A break that Lean does not compile stops the run: it
# would show nothing.
#   source-breaks.sh FOLDER SOURCE PROOFS
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
source="$root/$2" proofs=${3%.lean}
built="$root/target/proof/$1"
work="$root/target/proof/$1-breaks"
found="$root/target/proof/breaks/$proofs.txt"
ELAN_TOOLCHAIN=$(cat "$root/src/toolchain/benchmarks/proof/tools/lean-toolchain")
export ELAN_TOOLCHAIN
name=$(basename "$source" .lean)
namespace=$(sed -n 's/^namespace //p' "$source")
answer="${PROOF_GUARD_LEMMAS:-$root/target/proof/lemmas}/$proofs.answer"
sound=$(sed -n 's/^about\t\([^\t]*\).*/\1/p' "$answer" | paste -sd' ' -)
[ -n "$sound" ] || { echo "source-breaks: the guard found no theorem of $3 to be about the code" >&2; exit 1; }
rm -rf "$work"
mkdir -p "$work" "$(dirname "$found")"
(cd "$root/scripts/proof/proof-guard" && lean -o "$work/Breaks.olean" Breaks.lean)
"$root/target/release/proof-coverage" breaks "$2" "$work"

# try_break <definition>/<break>: what the theorems say of that broken copy.
try_break() {
  local at=$1
  (cd "$work/$at" && lean -o "$name.olean" "$name.lean") > "$work/$at/log" 2>&1 || { cat "$work/$at/log" >&2; echo "source-breaks: $at does not compile, so it breaks nothing" >&2; return 1; }
  # shellcheck disable=SC2086 # one word for each theorem
  LEAN_PATH="$work/$at:$built:$work" lean --run "$root/scripts/proof/proof-guard/Breaks.lean" "$proofs" "$namespace.${at%%/*}" $sound > "$work/$at/answers"
}
export -f try_break
export sound work built name namespace proofs root
(cd "$work" && find . -name "$name.lean" | sed "s|^\./||; s|/$name.lean$||" | LC_ALL=C sort) > "$work/breaks"
[ -s "$work/breaks" ] || { echo "source-breaks: $2 has nothing to break" >&2; exit 1; }
xargs -P "$(getconf _NPROCESSORS_ONLN)" -I{} bash -euo pipefail -c 'try_break {}' < "$work/breaks"
while IFS= read -r at; do sed "s|^|${at%%/*}\t${at#*/}\t|" "$work/$at/answers"; done < "$work/breaks" > "$found"
bash "$root/scripts/proof/run-id.sh" --sign "breaks-$proofs" "$found"
echo "$2: $(wc -l < "$work/breaks" | tr -d ' ') breaks tried on $3"
