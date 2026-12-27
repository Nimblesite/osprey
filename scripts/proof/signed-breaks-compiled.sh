#!/usr/bin/env bash
# [PROOF-GUARD-SIGNED] Applies the break of one signature under a theorem about compiled C. The patch goes on a copy of the C
# runtime, the release build's own command compiles the copy, ir_lean translates it, and Lean computes the theorem for it.
#   signed-breaks-compiled.sh PROOF THEOREM FUNCTION PATCH INPUT FOLDER
# prints `false<TAB>hash of the broken code<TAB>types of the parameters`, or why the signature is void.
# It runs after compiled-proofs.sh, which has the shipped code translated, its proofs checked and ir_lean compiled.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
source "$root/scripts/proof/own-check.sh"
source "$root/scripts/proof/release-ir.sh"
proof=$(basename "$1" .lean) theorem=$2 function=$3 patch=$4 input=$5 dir=$6
runtime=src/toolchain/compiler/runtime

void() { echo "$1"; exit 0; }

# The one gate that proves this file: `gate<TAB>module<TAB>object`.
IFS=$'\t' read -r gate module object < <(awk -F' [|] ' -v proof="$proof" '!/^#/ && index(" " $5 " ", " " proof " ") {print $1 "\t" $2 "\t" $3; exit}' \
  "$root/scripts/proof/compiled-proofs.txt") || void "no line of compiled-proofs.txt has this proof"
[[ $object == bin/* ]] || void "it is about one example program, and that counts in no score"
grep -qF -- "about"$'\t'"$theorem"$'\t' "$answers/$proof.answer" || void "the theorem does not pass the tool"

changed=$(git -C "$root" apply --numstat "$root/$patch" 2> /dev/null | cut -f3) || void "its break is no patch"
[[ $changed =~ ^$runtime/[A-Za-z0-9_/]+\.[ch]$ ]] || void "its break has to change one C file of the runtime and nothing else"

# A copy of the compiler's folder in links, with a file of its own where the patch goes.
mkdir -p "$dir/src/toolchain"
cp -rs "$root/src/toolchain/compiler" "$dir/src/toolchain/"
cp --remove-destination "$root/$changed" "$dir/$changed"
(cd "$dir" && patch -sp1 -F0 < "$root/$patch") > "$dir/log" 2>&1 || void "its break does not apply to the code as it is"
release_ir "${OSPREY_PROOF_CLANG:-cc}" "$dir/shipped.ll" "$object" "$dir" 2> "$dir/log" || void "the broken code does not compile: $(why "$dir/log")"

# The types come from the IR: `i1` is a flag. A function that takes nothing has none.
types=$(sed -nE "s/^define .*@$function\((.*)\).*/\1/p" "$dir/shipped.ll" | sed -E 's/\([^()]*\)//g; s/(^|, )([a-z0-9]+)[^,]*/\2 /g')
grep -q "^define .*@$function(" "$dir/shipped.ll" || void "the release build has no function $function"
bash "$root/scripts/proof/compiled-proofs.sh" --translate "$work/ir_lean" "$gate" "$dir/shipped.ll" "$dir/emitted" > "$dir/log" 2>&1 \
  || void "the broken code cannot be translated: $(why "$dir/log")"

# The signer's own numbers come first, then the samples of every run. A run that faults or cannot be computed is not false.
for near in "$input" ""; do
  said=$(LEAN_PATH="$dir/emitted:$work/$gate/emitted:$work:$lean_path" lean --run "$guard/Breaks.lean" ${near:+--near "$near"} \
    "$proof" "$module.«$function»" "$theorem" 2> "$dir/log") || said=
  [ "${said%%$'\t'*}" != false ] || {
    code=$("$root/target/release/proof-coverage" --repo "$root" code-hash "$dir/emitted/$module.lean")
    printf 'false\t%s\t%s\n' "$code" "${types% }"
    exit
  }
done
[ -n "$said" ] || void "the theorem says nothing of $function"
[ "${said%%$'\t'*}" != undecidable ] || void "Lean has no way to compute the theorem for an input"
echo "Lean finds no input for which the theorem is false on the broken code"
