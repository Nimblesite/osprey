#!/usr/bin/env bash
# [DEEZL-E2E] Runs every case in src/osprey/packages/deezl/tests/<language>/<case> the way a user does:
#   1. build the language's definition into a compiler;
#   2. give that compiler the case's `program`, and get Osprey back, or a refusal;
#   3. build the Osprey, with the language's support file in front when it has one, and run it on the case's `input`,
#      its `data.json` or the files of its `data` folder.
# Where a language has `view.part` and `view.sed`, the program prints what it understood instead of a picture.
# The output must equal `expected`. Everything runs with warnings as errors, under GC and under ARC.
# Where a case has an `oracle.jq`, jq must also get `expected` from the same data: jq shares no code with Deezl.
# DEEZL_RECORD=1 writes what GC gave as `expected` first, for a person to read before it is committed.
# Usage: scripts/tests/deezl.sh <osprey> [language[/case]]. The last line is "<n> cases, <f> failed".
set -uo pipefail
osprey=$1; only=${2:-}
cd "$(dirname "$0")/../.."
deezl=src/osprey/packages/deezl
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
jobs=${DEEZL_JOBS:-$(getconf _NPROCESSORS_ONLN)}

definition() { # LANGUAGE MEMORY: one program, the library with the definition behind it
  local language=$1 memory=$2 out=$work/$1.$2 file=$deezl/languages/$1
  { cat $deezl/src/[1-9]-*.part "$file.deezl" $deezl/src/main.part
    if [ -f "$file.main" ]; then cat "$file.main"; else echo "print (deezl ($language, readLines []))"; fi; } > "$out.ospml"
  "$osprey" "$out.ospml" --compile --quiet --warnings-as-errors --memory="$memory" -o "$out" > "$out.log" 2>&1 || { echo "FAIL $language does not build under $memory"; head -20 "$out.log"; }
  [ "$memory" = arc ] || replaced "$language"
}

replaced() { # LANGUAGE: a definition that uses a name of the library for something of its own would change the library in silence
  local own; own=$(names "$deezl/languages/$1.deezl")
  names $deezl/src/[1-9]-*.part | grep -Fxf <(echo "$own") | sed "s/^/FAIL $1 replaces the library's /"
}
names() { cat "$@" | grep -oE '^(type )?[A-Za-z_][A-Za-z0-9_]*' | sed 's/^type //' | sort -u; }

run() { # CASE MEMORY: what a user sees, on stdout
  local name=$1 memory=$2 folder=$deezl/tests/$1 support=$deezl/languages/${1%%/*}.support view=$deezl/tests/${1%%/*}/view out
  out=$work/case/${name//\//.}.$memory
  "$work/${name%%/*}.$memory" < "$folder/program" > "$out.ospml" || { echo "the compiler stopped"; return; }
  if head -1 "$out.ospml" | grep -qE '^(Line [0-9]+[:,] |The definition is refused\.)'; then cat "$out.ospml"; return; fi
  [ ! -f "$view.sed" ] || sed -i -f "$view.sed" "$out.ospml"
  { cat "$support.ospml" "$support.part" "$view.part" 2> /dev/null; cat "$out.ospml"; } > "$out.whole" && mv "$out.whole" "$out.ospml"
  "$osprey" "$out.ospml" --compile --quiet --warnings-as-errors --memory="$memory" -o "$out" > "$out.log" 2>&1 || { echo "the Osprey it wrote does not build"; head -20 "$out.log"; return; }
  if [ -f "$folder/input" ]; then "$out" < "$folder/input"; elif [ -f "$folder/data.json" ]; then "$out" < "$folder/data.json"; elif [ -d "$folder/data" ]; then cat "$folder"/data/*.csv | "$out"; else "$out" < /dev/null; fi
}

check() { # CASE: prints one line, and the difference when there is one
  local name=$1 folder=$deezl/tests/$1 memory
  [ -z "${DEEZL_RECORD:-}" ] || run "$name" gc > "$folder/expected" 2>&1
  for memory in gc arc; do
    run "$name" $memory > "$work/case/${name//\//.}.$memory.out" 2>&1
    if ! diff "$folder/expected" "$work/case/${name//\//.}.$memory.out" > "$work/case/diff.${name//\//.}"; then
      echo "FAIL $name ($memory)"; cut -c1-200 "$work/case/diff.${name//\//.}" | head -20; return
    fi
  done
  if [ -f "$folder/oracle.jq" ] && ! diff <(jq -c -f "$folder/oracle.jq" "$folder/data.json") "$folder/expected"; then echo "FAIL $name: jq gets another answer"; return; fi
  echo "ok   $name"
}

mkdir "$work/case"
export -f definition replaced names run check; export osprey deezl work
cases=$(cd $deezl/tests && find . -name program | sed -e 's#^\./##' -e 's#/program$##' | LC_ALL=C sort | grep "^$only" || true)
printf '%s\n' "$cases" | cut -d/ -f1 | sort -u | while read -r language; do echo "$language gc"; echo "$language arc"; done |
  xargs -P "$jobs" -L1 bash -c 'definition "$0" "$1"' | tee "$work/built"
printf '%s\n' "$cases" | xargs -P "$jobs" -I{} bash -c 'check "$1"' _ {} | tee "$work/report" | LC_ALL=C sort -s -k1,1
total=$(printf '%s\n' "$cases" | grep -c .)
failed=$((total - $(grep -c '^ok ' "$work/report")))
echo "$total cases, $failed failed"
[ "$total" -gt 0 ] && [ "$failed" -eq 0 ] && [ ! -s "$work/built" ]
