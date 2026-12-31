#!/usr/bin/env bash
# [DEEZL-E2E] Runs every case in src/osprey/packages/deezl/tests/<language>/<case> the way a user does:
#   1. build the language's definition into a compiler;
#   2. give that compiler the case's `program`, and get Osprey back, or a refusal;
#   3. build the Osprey, with the language's support file in front when it has one, and run it on the case's `input`,
#      its `data.json` or the files of its `data` folder.
# Where a language has `view.part` and `view.sed`, the program prints what it understood instead of a picture.
# The output must equal `expected`. Everything runs with warnings as errors, under GC and under ARC.
# [DEEZL-READER] A definition without rules of logic also becomes a reader of its own, one program for every file of the language. It gets
# the same cases, as a file and through a pipe, and must give the same answers.
# Where a case has an `oracle.jq`, jq must also get `expected` from the same data: jq shares no code with Deezl.
# [DEEZL-RECORDED] Where a language has `batch.py`, that runs thousands of small programs, each with the recorded answer of the original
# tool, against the reader.
# DEEZL_RECORD=1 writes what GC gave as `expected` first, for a person to read before it is committed.
# [DEEZL-SEEDED] DEEZL_SEED=7 runs programs that no one has seen instead, DEEZL_COUNT of each language that has `seeded/generate`. Its
# `expected` comes from code or a tool that shares nothing with Deezl; tests/seeded.py lists the forms it can take.
# A definition in tests/refused-definitions must be refused with the sentences of its `.expected`.
# Where numbers are compared, or wording is free, the language's `same.py EXPECTED GOT` decides: it prints what differs.
# Where a language writes files, `files.py READER PROGRAM FOLDER` prints what they hold, and that must be the same.
# These helpers are programs in Osprey's Python flavor, built once. An older language may still have a script `same` without an ending.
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
  if [ -f "$file.main" ]; then cat $deezl/src/[1-9]-*.part "$file.deezl" $deezl/src/main.part "$file.main"
  else cat $deezl/src/[1-9]-*.part $deezl/src/reader/[1-9]-*.part "$file.deezl" $deezl/src/main.part; echo "print (if (listGet (args (), 0) ?: \"\") == \"--reader\" => readerFor $language else deezl ($language, readLines []))"; fi > "$out.ospml"
  "$osprey" "$out.ospml" --compile --quiet --warnings-as-errors --memory="$memory" -o "$out" > "$out.log" 2>&1 || { echo "FAIL $language does not build under $memory"; head -20 "$out.log"; return; }
  [ "$memory" = arc ] || replaced "$language"
  [ -f "$file.main" ] || reader "$language" "$memory"
}

reader() { # LANGUAGE MEMORY: the language's own reader, when its definition can have one
  local language=$1 memory=$2 out=$work/$1.$2
  timeout $limit "$out" --reader > "$out.tables" || { echo "FAIL $language: writing its reader stopped with $?"; return; }
  if head -1 "$out.tables" | grep -q '^The definition needs the general reader\.'; then return; fi
  program "$language" "$out.tables" $deezl/src/reader/driver.part > "$out.reader.ospml"
  "$osprey" "$out.reader.ospml" --compile --quiet --warnings-as-errors --memory="$memory" -o "$out.reader" > "$out.log" 2>&1 || { echo "FAIL the reader of $language does not build under $memory"; head -20 "$out.log"; }
}

helper() { # FILE: one of the programs in Osprey that judge a language, as $work/<language>.<name>
  local language name out; language=$(basename "$(dirname "$1")"); name=$(basename "$1" .py); out=$work/$language.$name
  "$osprey" "$1" --compile --quiet --warnings-as-errors -o "$out" > "$out.log" 2>&1 || { echo "FAIL $1 does not build"; head -20 "$out.log"; }
}

program() { # LANGUAGE WRITTEN [MORE]: what Deezl wrote, with all that it needs at run time in front
  local support=$deezl/languages/$1.support view=$deezl/tests/$1/view written=$2
  cat "$support.ospml" "$support.part" "$support".[1-9]-*.part "$view.part" 2> /dev/null
  if [ -f "$view.sed" ]; then sed -f "$view.sed" "$written"; else cat "$written"; fi
  shift 2; cat "$@" < /dev/null
}

replaced() { # LANGUAGE: a definition that uses a name of the library for something of its own would change the library in silence
  local own; own=$(names "$deezl/languages/$1.deezl")
  names $deezl/src/[1-9]-*.part $deezl/src/reader/[1-9]-*.part | grep -Fxf <(echo "$own") | sed "s/^/FAIL $1 replaces the library's /"
}
names() { cat "$@" | grep -oE '^(type )?[A-Za-z_][A-Za-z0-9_]*' | sed 's/^type //' | sort -u; }

# built FILE MEMORY PROGRAM: without a warning, but for a formula with many brackets in the user's program, which has as many in the
# Osprey that comes out: that is advice for people who write Osprey by hand
built() {
  timeout $limit "$osprey" "$1" --compile --quiet --memory="$2" -o "$3" > "$3.log" 2>&1 || return
  [ ! -s "$3.log" ] || tail -1 "$3.log" | grep -qE '^[0-9]+ warnings? \(closing-run\)$'
}
refusal='^(Line [0-9]+[:,] |The definition is refused\.)'
broke='^(the compiler stopped|the Osprey it wrote does not build|the program stopped)'
run() { # CASE MEMORY: what a user sees, on stdout
  local name=$1 memory=$2 folder=$tests/$1 language=${1%%/*} out given=/dev/null
  out=$work/case/${name//\//.}.$memory
  timeout $limit "$work/$language.$memory" < "$folder/program" > "$out.written" || { echo "the compiler stopped with $?"; return; }
  if head -1 "$out.written" | grep -qaE "$refusal"; then cat "$out.written"; return; fi
  program "$language" "$out.written" > "$out.ospml"
  built "$out.ospml" "$memory" "$out" || { echo "the Osprey it wrote does not build"; head -20 "$out.log"; return; }
  if [ -f "$folder/input" ]; then given=$folder/input; elif [ -f "$folder/data.json" ]; then given=$folder/data.json; elif [ -d "$folder/data" ]; then given=$out.data; cat "$folder"/data/*.csv > "$given"; fi
  timeout $limit "$out" < "$given" || echo "the program stopped with $?"
}
runReader() { # CASE MEMORY: the same from the language's own reader
  local given=$tests/$1/input; [ -f "$given" ] || given=/dev/null
  timeout $limit "$work/${1%%/*}.$2.reader" "$tests/$1/program" < "$given" || echo "the program stopped with $?"
}
runPiped() { cat "$tests/$1/program" | timeout $limit "$work/${1%%/*}.$2.reader" || echo "the program stopped with $?"; }
runFiles() { # CASE MEMORY: what the files that the program writes hold
  local folder; folder=$(mktemp -d "$work/files.XXXXXX")
  timeout $limit "$work/${1%%/*}.files" "$work/${1%%/*}.$2.reader" "$(realpath "$tests/$1/program")" "$folder" || echo "the program stopped with $?"
  rm -rf "$folder"
}

compared() { # LANGUAGE EXPECTED GOT: by the language's own rule where it has one
  local said
  if [ -x "$work/$1.same" ]; then said=$("$work/$1.same" "$2" "$3" 2>&1) && [ -z "$said" ] || { echo "$said"; return 1; }
  elif [ -x "$deezl/tests/$1/same" ]; then "$deezl/tests/$1/same" "$2" "$3"
  else diff -a "$2" "$3"; fi
}
agrees() { # LANGUAGE EXPECTED GOT: prints the difference when there is one
  local sentence
  if head -1 "$3" | grep -qaE "$broke"; then head -8 "$3"; return 1; fi
  case $(head -1 "$2" | tr -d '\0') in
    refused | "refused exactly" | "refused or finished") ;;
    "no such "*) compared "$@"; return ;; # it may also be refused as a text
    *) if head -1 "$3" | grep -qaE "$refusal"; then diff -a "$2" "$3"; else compared "$@"; fi; return ;;
  esac
  if [ "$(head -1 "$2")" = "refused or finished" ]; then return; fi
  head -1 "$3" | grep -qaE "$refusal" || { echo "accepted, and it should be refused:"; head -3 "$3"; return 1; }
  if [ "$(head -1 "$2")" = "refused exactly" ]; then diff <(tail -n +2 "$2" | sort) <(grep '^Line ' "$3" | sort); return; fi
  while read -r sentence; do grep -qiF -- "$sentence" "$3" || { echo "the refusal does not say: $sentence"; head -3 "$3"; return 1; }; done < <(tail -n +2 "$2")
}

check() { # CASE: prints one line, and the difference when there is one
  local name=$1 folder=$tests/$1 memory got way ways
  [ -z "${DEEZL_RECORD:-}" ] || run "$name" gc > "$folder/expected" 2>&1
  for memory in gc arc; do
    got=$work/case/${name//\//.}.$memory
    ways=run; [ ! -x "$work/${name%%/*}.$memory.reader" ] || ways="run runReader"; [ ! -x "$work/${name%%/*}.$memory.reader" ] || [ -f "$folder/input" ] || ways="$ways runPiped"
    [ ! -x "$work/${name%%/*}.files" ] || ways="$ways runFiles"
    for way in $ways; do
      $way "$name" $memory > "$got.out" 2>&1
      if ! agrees "${name%%/*}" "$folder/expected" "$got.out" > "$got.diff"; then
        echo "FAIL $name ($way, $memory, $(wc -c < "$folder/program") characters)"; cut -c1-200 "$got.diff" | head -20; return
      fi
    done
    rm -f "$got" "$got".*
  done
  if [ -f "$folder/oracle.jq" ] && ! diff <(jq -c -f "$folder/oracle.jq" "$folder/data.json") "$folder/expected"; then echo "FAIL $name: jq gets another answer"; return; fi
  echo "ok   $name"
}

batch() { # LANGUAGE MEMORY: the many small programs of [DEEZL-RECORDED], each with the answer of the original tool
  local out=$work/$1.$2.batch
  mkdir "$out.files"
  if timeout 300 "$work/$1.batch" "$work/$1.$2.reader" "$(realpath "$deezl/tests/$1")" "$out.files" > "$out" 2>&1 && tail -1 "$out" | grep -q ' checks, 0 failed$'; then echo "ok   $1 ($2): $(tail -1 "$out")"; else echo "FAIL $1 ($2)"; cut -c1-200 "$out" | tail -40; fi
}

refusedDefinition() { # NAME: a definition that must be refused, and what the refusal has to say
  local from=$deezl/tests/refused-definitions/$1 out=$work/$1 sentence
  { cat $deezl/src/[1-9]-*.part $deezl/src/reader/[1-9]-*.part "$from.deezl" $deezl/src/main.part; echo 'print (deezl (it, readLines []))'; } > "$out.ospml"
  timeout $limit "$osprey" "$out.ospml" --run --quiet --warnings-as-errors < /dev/null > "$out.got" 2>&1
  while read -r sentence; do grep -qF -- "$sentence" "$out.got" || { echo "FAIL $1: the refusal does not say: $sentence"; head -5 "$out.got"; return; }; done < "$from.expected"
}

mkdir "$work/case"
export -f definition reader program replaced names helper built run runReader runPiped runFiles compared agrees check batch; export osprey deezl tests work limit refusal broke
if [ -n "${DEEZL_SEED:-}" ]; then
  unset DEEZL_RECORD; tests=$work/seeded
  for generate in $deezl/tests/*/seeded/generate; do
    language=$(basename "${generate%/seeded/generate}")
    [ "${only%%/*}" != "" ] && [ "${only%%/*}" != "$language" ] || "$generate" "$DEEZL_SEED" "${DEEZL_COUNT:-12}" "$tests/$language" || echo "FAIL $language: no programs from its generator" >> "$work/built"
  done
fi
cases=$(cd "$tests" && find . -name program | sed -e 's#^\./##' -e 's#/program$##' | LC_ALL=C sort | grep "^$only" || true)
batches=$([ -n "${DEEZL_SEED:-}" ] || [ "$only" != "${only%%/*}" ] || for one in $deezl/tests/${only:-*}/batch.py; do [ ! -f "$one" ] || basename "$(dirname "$one")"; done)
printf '%s\n' "$cases" $batches | cut -d/ -f1 | grep . | sort -u | while read -r language; do echo "$language gc"; echo "$language arc"; done |
  xargs -P "$jobs" -L1 bash -c 'definition "$0" "$1"' | tee -a "$work/built"
grep -lx '# osprey: flavor=python' "$deezl"/tests/*/*.py | grep "/tests/${only%%/*}" | xargs -r -P "$jobs" -I{} bash -c 'helper "$1"' _ {} | tee -a "$work/built"
[ -n "$only" ] || for one in $deezl/tests/refused-definitions/*.deezl; do refusedDefinition "$(basename "$one" .deezl)"; done | tee -a "$work/built"
[ ! -s "$work/built" ] || exit 1
printf '%s\n' "$cases" | grep . | xargs -P "$jobs" -I{} bash -c 'check "$1"' _ {} | tee "$work/report"
[ -z "$batches" ] || for memory in gc arc; do printf '%s\n' $batches | sed "s/$/ $memory/"; done | xargs -P "$jobs" -L1 bash -c 'batch "$0" "$1"' | tee -a "$work/report"
total=$(printf '%s\n' "$cases" $batches $batches | grep -c .)
failed=$((total - $(grep -c '^ok ' "$work/report")))
echo "$total cases, $failed failed"
[ "$total" -gt 0 ] && [ "$failed" -eq 0 ]
