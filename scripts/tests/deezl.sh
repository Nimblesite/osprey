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
# [DEEZL-SEEDED] DEEZL_SEED=7 runs programs that no one has seen instead, DEEZL_COUNT of each language that has `seeded/generate`. Its
# `expected` comes from code or a tool that shares nothing with Deezl; tests/seeded.py lists the forms it can take.
# Where numbers are compared, or wording is free, the language's `same EXPECTED GOT` decides.
# Usage: scripts/tests/deezl.sh <osprey> [language[/case]]. The last line is "<n> cases, <f> failed".
set -uo pipefail
osprey=$1; only=${2:-}
cd "$(dirname "$0")/../.."
deezl=src/osprey/packages/deezl
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
tests=$deezl/tests
limit=60 # seconds for each step: a program that hangs is a failure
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

refusal='^(Line [0-9]+[:,] |The definition is refused\.)'
broke='^(the compiler stopped|the Osprey it wrote does not build|the program stopped)'
run() { # CASE MEMORY: what a user sees, on stdout
  local name=$1 memory=$2 folder=$tests/$1 support=$deezl/languages/${1%%/*}.support view=$deezl/tests/${1%%/*}/view out given=/dev/null
  out=$work/case/${name//\//.}.$memory
  timeout $limit "$work/${name%%/*}.$memory" < "$folder/program" > "$out.ospml" || { echo "the compiler stopped with $?"; return; }
  if head -1 "$out.ospml" | grep -qaE "$refusal"; then cat "$out.ospml"; return; fi
  [ ! -f "$view.sed" ] || sed -i -f "$view.sed" "$out.ospml"
  { cat "$support.ospml" "$support.part" "$view.part" 2> /dev/null; cat "$out.ospml"; } > "$out.whole" && mv "$out.whole" "$out.ospml"
  timeout $limit "$osprey" "$out.ospml" --compile --quiet --warnings-as-errors --memory="$memory" -o "$out" > "$out.log" 2>&1 || { echo "the Osprey it wrote does not build"; head -20 "$out.log"; return; }
  if [ -f "$folder/input" ]; then given=$folder/input; elif [ -f "$folder/data.json" ]; then given=$folder/data.json; elif [ -d "$folder/data" ]; then given=$out.data; cat "$folder"/data/*.csv > "$given"; fi
  timeout $limit "$out" < "$given" || echo "the program stopped with $?"
}

agrees() { # LANGUAGE EXPECTED GOT: prints the difference when there is one
  local same=$deezl/tests/$1/same sentence
  if head -1 "$3" | grep -qaE "$broke"; then head -8 "$3"; return 1; fi
  case $(head -1 "$2" | tr -d '\0') in
    refused | "refused exactly" | "refused or finished") ;;
    *) if [ -x "$same" ] && ! head -1 "$3" | grep -qaE "$refusal"; then "$same" "$2" "$3"; else diff -a "$2" "$3"; fi; return ;;
  esac
  if [ "$(head -1 "$2")" = "refused or finished" ]; then return; fi
  head -1 "$3" | grep -qaE "$refusal" || { echo "accepted, and it should be refused:"; head -3 "$3"; return 1; }
  if [ "$(head -1 "$2")" = "refused exactly" ]; then diff <(tail -n +2 "$2" | sort) <(grep '^Line ' "$3" | sort); return; fi
  while read -r sentence; do grep -qiF -- "$sentence" "$3" || { echo "the refusal does not say: $sentence"; head -3 "$3"; return 1; }; done < <(tail -n +2 "$2")
}

check() { # CASE: prints one line, and the difference when there is one
  local name=$1 folder=$tests/$1 memory got
  [ -z "${DEEZL_RECORD:-}" ] || run "$name" gc > "$folder/expected" 2>&1
  for memory in gc arc; do
    got=$work/case/${name//\//.}.$memory
    run "$name" $memory > "$got.out" 2>&1
    if ! agrees "${name%%/*}" "$folder/expected" "$got.out" > "$got.diff"; then
      echo "FAIL $name ($memory, $(wc -c < "$folder/program") characters)"; cut -c1-200 "$got.diff" | head -20; return
    fi
    rm -f "$got" "$got".*
  done
  if [ -f "$folder/oracle.jq" ] && ! diff <(jq -c -f "$folder/oracle.jq" "$folder/data.json") "$folder/expected"; then echo "FAIL $name: jq gets another answer"; return; fi
  echo "ok   $name"
}

mkdir "$work/case"
export -f definition replaced names run agrees check; export osprey deezl tests work limit refusal broke
if [ -n "${DEEZL_SEED:-}" ]; then
  unset DEEZL_RECORD; tests=$work/seeded
  for generate in $deezl/tests/*/seeded/generate; do
    language=$(basename "${generate%/seeded/generate}")
    [ "${only%%/*}" != "" ] && [ "${only%%/*}" != "$language" ] || "$generate" "$DEEZL_SEED" "${DEEZL_COUNT:-12}" "$tests/$language" || echo "FAIL $language: no programs from its generator" >> "$work/built"
  done
fi
cases=$(cd "$tests" && find . -name program | sed -e 's#^\./##' -e 's#/program$##' | LC_ALL=C sort | grep "^$only" || true)
printf '%s\n' "$cases" | cut -d/ -f1 | sort -u | while read -r language; do echo "$language gc"; echo "$language arc"; done |
  xargs -P "$jobs" -L1 bash -c 'definition "$0" "$1"' | tee -a "$work/built"
[ ! -s "$work/built" ] || exit 1
printf '%s\n' "$cases" | xargs -P "$jobs" -I{} bash -c 'check "$1"' _ {} | tee "$work/report"
total=$(printf '%s\n' "$cases" | grep -c .)
failed=$((total - $(grep -c '^ok ' "$work/report")))
echo "$total cases, $failed failed"
[ "$total" -gt 0 ] && [ "$failed" -eq 0 ]
