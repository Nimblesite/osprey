#!/usr/bin/env bash
# [PROOF-GUARD-SIGNED] Applies the break of one signature under a theorem about compiled code. The patch goes on a copy of the
# code that ships, ir_lean translates the IR of the copy, and Lean computes the theorem for it.
#   C runtime          the release build's own command compiles the broken C
#   language feature   the broken compiler is built, and it emits the program of the gate again. Only for a function that
#                      ir-features.txt ties to a feature: any other theorem about a program is about that program alone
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
name=${function%%(*}
[[ $object == bin/* ]] || awk -F' [|] ' -v tied="$function" -v gate="$gate" '!/^#/ && $(NF - 1) == tied && $NF == gate {found = 1} END {exit !found}' \
  "$root/scripts/proof/ir-features.txt" || void "it is about one example program, and that counts in no score"
grep -qF -- "about"$'\t'"$theorem"$'\t' "$answers/$proof.answer" || void "the theorem does not pass the tool"
changed=$(git -C "$root" apply --numstat "$root/$patch" 2> /dev/null | cut -f3) || void "its break is no patch"
mkdir -p "$dir"

# The broken C runtime: a copy of the compiler's folder in links, with a file of its own where the patch goes.
broken_runtime() {
  [[ $changed =~ ^$runtime/[A-Za-z0-9_/]+\.[ch]$ ]] || void "its break has to change one C file of the runtime and nothing else"
  mkdir -p "$dir/src/toolchain"
  cp -rs "$root/src/toolchain/compiler" "$dir/src/toolchain/"
  cp --remove-destination "$root/$changed" "$dir/$changed"
  (cd "$dir" && patch -sp1 -F0 < "$root/$patch") > "$dir/log" 2>&1 || void "its break does not apply to the code as it is"
  release_ir "${OSPREY_PROOF_CLANG:-cc}" "$dir/shipped.ll" "$object" "$dir" 2> "$dir/log" || void "the broken code does not compile: $(why "$dir/log")"
}

# The IR that the broken compiler emits for the program of the gate.
broken_compiler() {
  local program osprey
  read -ra program <<< "$object"
  [[ $changed =~ ^src/toolchain/crates/[A-Za-z0-9_/-]+\.(rs|lean)$ ]] || void "its break has to change one source file of the compiler and nothing else"
  osprey=$(bash "$root/scripts/proof/broken-compiler.sh" "$patch" 2> "$dir/log") || void "the broken compiler cannot be built: $(why "$dir/log")"
  emit "$osprey" "$dir/shipped.ll" "${program[@]}" 2> "$dir/log" || void "the broken compiler does not compile the program: $(why "$dir/log")"
}
if [[ $object == bin/* ]]; then broken_runtime; else broken_compiler; fi

# The types come from the IR: `i1` is a flag. A function that takes nothing has none.
types=$(sed -nE "s/^define .*@$name\((.*)\).*/\1/p" "$dir/shipped.ll" | sed -E 's/\([^()]*\)//g; s/(^|, )([a-z0-9]+)[^,]*/\2 /g')
grep -q "^define .*@$name(" "$dir/shipped.ll" || void "the broken code has no function $name"
bash "$root/scripts/proof/compiled-proofs.sh" --translate "$work/ir_lean" "$gate" "$dir/shipped.ll" "$dir/emitted" > "$dir/log" 2>&1 \
  || void "the broken code cannot be translated: $(why "$dir/log")"

# Only the signer's own numbers count, as in signed-breaks.sh. A function that takes nothing has no numbers. A run that faults or
# cannot be computed is not false.
said=$(LEAN_PATH="$dir/emitted:$work/$gate/emitted:$work:$lean_path" lean --run "$guard/Breaks.lean" ${input:+--near "$input"} \
  "$proof" "$module.«$function»" "$theorem" 2> "$dir/log") || said=
if [ "${said%%$'\t'*}" = false ]; then
  code=$("$root/target/release/proof-coverage" --repo "$root" code-hash "$dir/emitted/$module.lean")
  printf 'false\t%s\t%s\n' "$code" "${types% }"
  exit
fi
[ -n "$said" ] || void "Lean cannot work out what the theorem says of $function for $input: $(tail -1 "$dir/log")"
[ "${said%%$'\t'*}" != undecidable ] || void "Lean has no way to compute the theorem for an input"
echo "the theorem stays true on the broken code for the signature's own input $input"
