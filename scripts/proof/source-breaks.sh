#!/usr/bin/env bash
# [CORRECT-BY-CONSTRUCTION] Shows that the theorems about a proved source can fail: each line
# of BREAKS is `name | sed program`, one wrong rule planted in a copy of SOURCE. The copy has
# to differ from SOURCE and still be Lean, and the pinned Lean then has to refuse PROOFS
# against it. A break the theorems accept is a rule nothing proves. Run source-proofs.sh
# with the same FOLDER first: its checked LEMMAS are read from target/proof/FOLDER.
#   source-breaks.sh FOLDER SOURCE PROOFS BREAKS
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SOURCE="$ROOT/$2"
PROOFS="$ROOT/src/toolchain/benchmarks/proof/tools/$3"
BREAKS="$ROOT/$4"
CHECKED="$ROOT/target/proof/$1"
OUT="$ROOT/target/proof/$1-breaks"
module="$(basename "$SOURCE" .lean)"

ELAN_TOOLCHAIN="$(cat "$ROOT/src/toolchain/benchmarks/proof/tools/lean-toolchain")"
export ELAN_TOOLCHAIN
cd "$ROOT"

planted() {
  local name="$1" program="$2" dir="$OUT/$1"
  mkdir -p "$dir"
  cp "$CHECKED"/*.olean "$dir/"
  rm -f "$dir/$module.olean" "$dir/$(basename "$PROOFS" .lean).olean"
  sed -E "$program" "$SOURCE" > "$dir/$module.lean"
  if cmp -s "$SOURCE" "$dir/$module.lean"; then
    echo "FAIL: break '$name' changes nothing in $2" >&2; exit 1
  fi
  if ! LEAN_PATH="$dir" lean -o "$dir/$module.olean" "$dir/$module.lean" > "$dir/source.log" 2>&1; then
    cat "$dir/source.log" >&2; echo "FAIL: break '$name' is not Lean, so it shows nothing" >&2; exit 1
  fi
  if LEAN_PATH="$dir" lean "$PROOFS" > "$dir/proofs.log" 2>&1 && ! grep -q 'error' "$dir/proofs.log"; then
    echo "FAIL: the theorems still hold with break '$name': nothing proves that rule" >&2; exit 1
  fi
  echo "REJECT $name"
}

# One break, planted by the run below.
if [[ $# -gt 4 ]]; then planted "$5" "$6"; exit; fi

rm -rf "$OUT" && mkdir -p "$OUT"
list="$OUT/breaks"
while IFS='|' read -r name program; do
  name="$(echo "$name" | xargs)"
  [[ -z "$name" || "$name" == \#* ]] && continue
  printf '%s\0%s\0' "$name" "$(echo "$program" | sed -E 's/^ +//; s/ +$//')"
done < "$BREAKS" > "$list"
count=$(($(tr -cd '\0' < "$list" | wc -c) / 2))
[[ $count -gt 0 ]] || { echo "FAIL: $4 plants no break" >&2; exit 1; }
# As many at once as there are processors, each in its own folder.
xargs -0 -n 2 -P "$(getconf _NPROCESSORS_ONLN)" bash "$ROOT/scripts/proof/source-breaks.sh" "$1" "$2" "$3" "$4" < "$list"
echo "$2: $count planted breaks, each refused by $3"
