#!/usr/bin/env bash
# [DEEZL-E2E] Runs every case in src/osprey/packages/deezl/tests/<language>/<case> the way a user does:
#   1. build the language's definition into a compiler;
#   2. give that compiler the case's `program`, and get Osprey back, or a refusal;
#   3. build the Osprey, with the language's `support.ospml` in front when it has one, and run it on the case's `data.json`
#      or on the files of its `data` folder.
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
  local language=$1 memory=$2 out=$work/$1.$2
  cat $deezl/src/deezl.ospml "$deezl/languages/$language.deezl" $deezl/src/main.part > "$out.ospml"
  "$osprey" "$out.ospml" --compile --warnings-as-errors --memory="$memory" -o "$out" > "$out.log" 2>&1 || { echo "FAIL $language does not build under $memory"; head -20 "$out.log"; }
}

run() { # CASE MEMORY: what a user sees, on stdout
  local name=$1 memory=$2 folder=$deezl/tests/$1 support=$deezl/languages/${1%%/*}.support.ospml out
  out=$work/case/${name//\//.}.$memory
  "$work/${name%%/*}.$memory" < "$folder/program" > "$out.ospml" || { echo "the compiler stopped"; return; }
  if head -1 "$out.ospml" | grep -qE '^(Line [0-9]+[:,] |The definition is refused\.)'; then cat "$out.ospml"; return; fi
  [ ! -f "$support" ] || { cat "$support" "$out.ospml" > "$out.whole" && mv "$out.whole" "$out.ospml"; }
  "$osprey" "$out.ospml" --compile --warnings-as-errors --memory="$memory" -o "$out" > "$out.log" 2>&1 || { echo "the Osprey it wrote does not build"; head -20 "$out.log"; return; }
  if [ -f "$folder/data.json" ]; then "$out" < "$folder/data.json"; elif [ -d "$folder/data" ]; then cat "$folder"/data/*.csv | "$out"; else "$out" < /dev/null; fi
}

check() { # CASE: prints one line, and the difference when there is one
  local name=$1 folder=$deezl/tests/$1 memory
  [ -z "${DEEZL_RECORD:-}" ] || run "$name" gc > "$folder/expected" 2>&1
  for memory in gc arc; do
    run "$name" $memory > "$work/case/${name//\//.}.$memory.out" 2>&1
    if ! diff "$folder/expected" "$work/case/${name//\//.}.$memory.out" > "$work/case/diff.${name//\//.}"; then
      echo "FAIL $name ($memory)"; cat "$work/case/diff.${name//\//.}"; return
    fi
  done
  if [ -f "$folder/oracle.jq" ] && ! diff <(jq -c -f "$folder/oracle.jq" "$folder/data.json") "$folder/expected"; then echo "FAIL $name: jq gets another answer"; return; fi
  echo "ok   $name"
}

mkdir "$work/case"
export -f definition run check; export osprey deezl work
cases=$(cd $deezl/tests && find . -name program | sed -e 's#^\./##' -e 's#/program$##' | LC_ALL=C sort | grep "^$only" || true)
printf '%s\n' "$cases" | cut -d/ -f1 | sort -u | while read -r language; do echo "$language gc"; echo "$language arc"; done |
  xargs -P "$jobs" -L1 bash -c 'definition "$0" "$1"'
printf '%s\n' "$cases" | xargs -P "$jobs" -I{} bash -c 'check "$1"' _ {} | tee "$work/report" | LC_ALL=C sort -s -k1,1
total=$(printf '%s\n' "$cases" | grep -c .)
failed=$((total - $(grep -c '^ok ' "$work/report")))
echo "$total cases, $failed failed"
[ "$total" -gt 0 ] && [ "$failed" -eq 0 ]
