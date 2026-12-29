#!/usr/bin/env bash
# [PROOF-GUARD-COMPILES] Code in a Lean file can run while Lean compiles it, so the file is asked before that. This folder stands
# first on the PATH of every gate and of the score tool: its `lean` and `lake` ask Compiles.lean about a file, and only then hand it
# to the real ones. Source it: it takes the folder off the PATH again.
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd -P)
PATH=$(tr ':' '\n' <<< "$PATH" | grep -vxF -e "$root/scripts/proof/asked" | paste -sd: -)
guard="$root/scripts/proof/proof-guard"

# ask FILE: fails, and says why, when compiling the file runs code of its own. A `tool` of the manifest, and a
# fixture in scripts/proof, is a program of the checks and no evidence. Files in target/ are what a gate made: broken copies of files that were asked, and what the translator wrote.
ask() {
  local file kind
  file="$(cd "$(dirname "$1")" 2> /dev/null && pwd -P)/$(basename "$1")"
  case "$file" in "$root/target/"*) return 0 ;; "$root/"*) ;; *) return 0 ;; esac
  kind=$(awk -F' *[|] *' -v file="${file#"$root/"}" '$1 == file { print $2; exit }' "$guard/manifest.txt")
  case "$kind:${file#"$root/"}" in
    tool:* | fixture:scripts/proof/*) ;;
    lemmas:*) lean --run "$guard/Compiles.lean" --library "$file" ;;
    *) lean --run "$guard/Compiles.lean" "$file" ;;
  esac
}
