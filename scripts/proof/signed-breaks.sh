#!/usr/bin/env bash
# [PROOF-GUARD-SIGNED] Applies the break of every signature to the code that ships, in this run, and writes down whether the
# theorem that was signed is then false. A signature is worth nothing without this: nobody's word is taken.
#   signed-breaks.sh      reads signatures.txt and writes target/proof/breaks/signed.txt, a line for each signature:
#                         `proof file#theorem<TAB>signer<TAB>false<TAB>hash of the broken code<TAB>types of the parameters`,
#                         or in place of the last three why the signature is void.
#   signed-breaks.sh --lines FILE   only the signatures that FILE holds, for check-signatures.sh
# It runs after source-proof-check.sh, which has the proofs checked and Sampling.lean compiled.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
source "$root/scripts/proof/own-check.sh"
list="$guard/signatures.txt"
found="$root/target/proof/breaks/signed.txt"

# asks FOLDER OPTION...: Breaks.lean, with the code in FOLDER in front of the code as it ships.
asks() { local dir=$1; shift; LEAN_PATH="$dir:$shipped:$work:$lean_path" lean --run "$guard/Breaks.lean" "$@"; }

# broken FOLDER: applies the patch to a copy of the source, compiles it and asks. Prints what the line above says.
broken() {
  local dir=$1 module before after said
  shipped="$work/$(basename "$proof" .lean)" module=$(basename "$source" .lean)
  mkdir -p "$dir/$(dirname "$source")"
  [ "$(git -C "$root" apply --numstat "$patch" 2> /dev/null | cut -f3)" = "$source" ] || { echo "its break has to change $source and nothing else"; return; }
  "$root/target/release/proof-coverage" --repo "$root" apply-break "$source" "$patch" "$function" > "$dir/$source" 2> "$dir/log" || { tail -1 "$dir/log"; return; }
  (cd "$dir" && LEAN_PATH="$shipped:$lean_path" lean -o "$module.olean" "$source") > "$dir/log" 2>&1 || { echo "the broken code does not compile"; return; }
  before=$(asks "$shipped" --answer "$input" "$module" "$function" 2> "$dir/log") || { echo "$function does not answer for $input: $(tail -1 "$dir/log")"; return; }
  after=$(asks "$dir" --answer "$input" "$module" "$function" 2> "$dir/log") || { echo "the broken $function does not answer for $input: $(tail -1 "$dir/log")"; return; }
  [ "$before" != "$after" ] || { echo "its break does not change the answer of $function for $input"; return; }
  # Only the signer's own numbers count. A sample could make a theorem false that says nothing for an ordinary one, such as one
  # about 5 alone, and hide that behind the ordinary number of the signature.
  said=$(asks "$dir" ${input:+--near "$input"} "$(basename "$proof" .lean)" "$function" "$theorem" 2> "$dir/log") || said=
  [ "${said%%$'\t'*}" != false ] || { printf 'false\t%s\t%s\n' "$("$root/target/release/proof-coverage" --repo "$root" code-hash "$dir/$source")" "${after%%$'\t'*}"; return; }
  [ -n "$said" ] || { echo "Lean cannot work out what the theorem says of $function for $input: $(tail -1 "$dir/log")"; return; }
  echo "the theorem stays true on the broken code for the signature's own input $input"
}

# one NUMBER: the signature on that line of the list.
one() {
  local line signer dir answer
  line=$(sed -n "$1p" "$list")
  IFS='|' read -r name function signer _ _ patch input _ <<< "${line// | /|}"
  proof=${name%%#*} theorem=${name#*#}
  source=$(awk -F' [|] ' -v path="$proof" '$1 == path && $2 == "proof" {print $3; exit}' "$guard/manifest.txt")
  dir="$work/signed/$1"
  case "$source" in
    *.lean) if grep -qF -- "about"$'\t'"$theorem"$'\t' "$answers/$(basename "$proof" .lean).answer"; then answer=$(broken "$dir"); else answer="the theorem does not pass the tool"; fi ;;
    '') answer="the manifest has no such proof" ;;
    *) answer=$(bash "$root/scripts/proof/signed-breaks-compiled.sh" "$proof" "$theorem" "$function" "$patch" "$input" "$dir") ;;
  esac
  printf '%s\t%s\t%s\n' "$name" "$signer" "$answer" > "$dir.txt"
}

if [ "${1:-}" = --one ]; then one "$2"; exit; fi
only=$list
[ "${1:-}" != --lines ] || only=$2
rm -rf "$work/signed"
mkdir -p "$work/signed" "$(dirname "$found")"
{ grep -nxFf <(grep -vE '^ *(#|$)' "$only") "$list" || [ $? -eq 1 ]; } | cut -d: -f1 > "$work/signed/lines"
xargs -r -P "$(fitting 3)" -L1 bash "$0" --one < "$work/signed/lines"
while IFS= read -r number; do cat "$work/signed/$number.txt"; done < "$work/signed/lines" > "$found"
bash "$root/scripts/proof/run-id.sh" --sign signed-breaks "$found"
echo "$(wc -l < "$found" | tr -d ' ') signatures, $(cut -f3 "$found" | grep -cx false || true) with a break that kills the theorem"
