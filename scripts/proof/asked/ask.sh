#!/usr/bin/env bash
# [PROOF-GUARD-COMPILES] Code in a Lean file can run while Lean compiles it, so the file is asked before that. This folder stands
# first on the PATH of every gate, of the guard and of the score tool: its `lean` asks Compiles.lean about a file and only then has
# the real one compile it, contained, and its `lake` has every module built by that `lean`. Source it: it takes the folder off the
# PATH again.
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd -P)
asked="$root/scripts/proof/asked"
# Every such folder comes off: a copy of this repository, as the tests make, would find this one's `lean` for the real one.
PATH=$(tr ':' '\n' <<< "$PATH" | while IFS= read -r one; do [ -f "$one/ask.sh" ] || echo "$one"; done | paste -sd: -)
guard="$root/scripts/proof/proof-guard"

# kind FILE: what the manifest calls it: `tool` for a program of the checks, which is no evidence, or `lemmas`, or nothing.
# An exact copy of a program of the guard, as its tests make, is that program.
kind() {
  local path=${1#"$root/"} name
  if [ -n "$1" ] && cmp -s "$1" "$guard/${1##*/}"; then path=${guard#"$root/"}/${1##*/}; fi
  name=$(awk -F' *[|] *' -v file="$path" '$1 == file { print $2; exit }' "$guard/manifest.txt" 2> /dev/null || true)
  case "$name:$path" in tool:* | fixture:scripts/proof/*) echo tool ;; lemmas:*) echo lemmas ;; esac
}

# ask FILE KIND: fails, and says why, when compiling the file runs code of its own. Files in target/ are what a gate made: broken
# copies of files that were asked, and what the translator wrote. Lake's own packages are pinned, and no evidence.
ask() {
  case "$1" in "$root/target/"* | */.lake/*) return 0 ;; "$root/"*) ;; *) return 0 ;; esac
  case "$2" in
    tool) ;;
    lemmas) lean --run "$guard/Compiles.lean" --library "$1" ;;
    *) lean --run "$guard/Compiles.lean" "$1" ;;
  esac
}

# [PROOF-GUARD-STATED] stated FILE KIND MODULE ROOT: fails when the module that Lean wrote doesn't define and state what the file
# does. What a gate wrote to target/ is held to it too: a broken copy that ran code would answer for the break.
stated() {
  case "$2:$1" in tool:* | *:*/.lake/*) ;; *) lean --run "$guard/Stated.lean" "$1" "$3" ${4:+"$4"} ;; esac
}

# [PROOF-GUARD-CONTAINED] contained FOLDER COMMAND…: runs it so that it writes only in FOLDER and starts no process, or not at all.
contained() {
  local folder=$1 program="$root/target/proof/contain"
  case "$(uname -s)" in
    Darwin)
      sandbox-exec -D "folder=$(cd "$folder" && pwd -P)" -p '(version 1) (allow default) (deny file-write*) (deny process-fork)
        (deny network*) (deny signal (target others))
        (allow file-write* (subpath (param "folder")) (literal "/dev/null") (literal "/dev/dtracehelper"))' "${@:2}" ;;
    *)
      if [ ! "$program" -nt "$asked/contain.c" ]; then
        mkdir -p "${program%/*}"
        cc -std=gnu17 -Wall -Wextra -Werror -O2 -o "$program.$$" "$asked/contain.c" && mv "$program.$$" "$program" || return
      fi
      "$program" "$@" ;;
  esac
}
