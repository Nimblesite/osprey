#!/usr/bin/env bash
# [PROOF-GUARD-TESTED] What shipped code owes, and the evidence that it keeps it. Two lists beside proof-guard.sh:
#
#   proof-guard/owed.txt      `name | shipped file | what it has to keep`. A line never goes: it is answered.
#   proof-guard/evidence.txt  the answers, any number for each name:
#      `name | proved | proof file`            a proof file that manifest.txt ties to this very file, not to code near it.
#      `name | tested | runner | test | break` a test, and a patch of shipped code that makes that very test fail.
#
# A test shows cases and not all of them, so what it answers is counted as tested and never as proved. It counts at all
# because its break shows that it can fail. The runner is one of
#      cargo PACKAGE lib|TARGET  the test is its full name in Rust: module::name.
#      c SUITE                   a suite of scripts/make/tests.mk; the test is the file and function its assertion names.
#      osprey FILE               an Osprey suite, or one file of the project beside it; the test is its title.
#
# Usage: proof-guard-tested.sh [--run GROUP]
#   no argument  the lists agree with the repository, and every break still applies.
#   --run GROUP  for each `tested` line whose runner starts with GROUP: the test passes, the break is applied, the test fails
#                by name, and the break is taken back. A break that does not compile shows nothing, and fails.
# PROOF_GUARD_ROOT and PROOF_GUARD_CONFIG are those of proof-guard.sh. OSPREY is the compiler that runs Osprey suites.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=${PROOF_GUARD_ROOT:-$(git -C "$here" rev-parse --show-toplevel)}
config=${PROOF_GUARD_CONFIG:-$here/proof-guard}
osprey=${OSPREY:-$root/target/release/osprey}
work=$(mktemp -d)
broken=
# Whatever stops this script, shipped code is whole again.
restore() { if [ -n "$broken" ]; then git -C "$root" apply -R "$broken"; broken=; fi; }
trap 'restore; rm -rf "$work"' EXIT
trap 'exit 130' INT TERM
cd "$root"
fields() { if [ -f "$1" ]; then awk -F'|' -v n="$2" '/^[ \t]*(#|$)/ { next } { for (i = 1; i <= n; i++) { f = $i; gsub(/^[ \t]+|[ \t]+$/, "", f); printf "%s%s", f, i < n ? "|" : "\n" } }' "$1"; fi; }
fields "$config/owed.txt" 3 > "$work/owed"
fields "$config/evidence.txt" 5 > "$work/evidence"
fields "$config/manifest.txt" 3 > "$work/manifest"
: > "$work/failures"
say() { echo "$*" >> "$work/failures"; }
tracked() { [ -f "$1" ] && [ -n "$(git ls-files -co --exclude-standard -- "$1")" ]; }
file_of() { awk -F'|' -v name="$1" '$1 == name { print $2; exit }' "$work/owed"; }
touched() { sed -nE 's/^(---|\+\+\+) [ab]\/(.*)$/\2/p' "$1" | LC_ALL=C sort -u; }

owed_lines() {
  local name file property
  while IFS='|' read -r name file property; do
    [[ $name =~ ^[a-z][a-z0-9-]+$ ]] || say "owed.txt: '$name' is no name (small letters, digits and hyphens)"
    tracked "$file" || say "owed.txt names $file, which is not a tracked file"
    [ "${#property}" -ge 20 ] || say "owed.txt does not say what $file has to keep"
  done < "$work/owed"
  name=$(cut -d'|' -f1 "$work/owed" | LC_ALL=C sort | uniq -d | tr '\n' ' ')
  [ -z "$name" ] || say "owed.txt gives a name twice: $name"
}

# Where a runner's test is written: files that must hold its name, and the name to look for.
test_is_written() {
  local kind subject target
  read -r kind subject target <<< "$1"
  case "$kind" in
    cargo) git grep --untracked -qE "fn ${2##*::}\(" -- "*/$subject/*.rs" ;;
    c) grep -qE "^C_TEST_SUITES|^C_SRC_$subject " scripts/make/tests.mk && git grep --untracked -qF "${2##* }(" -- "*/${2%% *}" ;;
    osprey) tracked "$subject" && grep -qF -- "\"$2\"" "$subject" ;;
    *) return 1 ;;
  esac
}

# A workflow runs the breaks of this runner: it names the runner's first words, or all of them. A comment runs nothing.
runs_group() {
  local group
  cat .github/workflows/*.yml 2> /dev/null | grep -v '^ *#' | grep -oE 'proof-guard-tested\.sh --run .*' | sed -E 's/.* --run //; s/"//g; s/ +$//' > "$work/groups"
  while IFS= read -r group; do
    case "$1 " in "$group "*) return 0 ;; esac
  done < "$work/groups"
  return 1
}

tested_line() {
  local name=$1 runner=$2 test=$3 patch=$4 path
  test_is_written "$runner" "$test" || say "$name: the runner '$runner' has no test '$test'"
  if [ -z "$patch" ] || ! tracked "$patch"; then say "$name: its break '$patch' is not a tracked file"; return; fi
  touched "$patch" > "$work/touched"
  while IFS= read -r path; do
    case "$path" in
      *test* | *.md | *.txt) say "$name: $patch changes $path, which is no shipped code" ;;
      *) tracked "$path" || say "$name: $patch changes $path, which is not a tracked file" ;;
    esac
  done < "$work/touched"
  git apply --check "$patch" 2> /dev/null || say "$name: $patch no longer applies: write the break again"
  runs_group "$runner" || say "$name: no workflow runs 'proof-guard-tested.sh --run $runner', or its first words"
  if grep -qxF -- "$(file_of "$name")" "$work/touched"; then echo "$name" >> "$work/answered"; else echo "$name" >> "$work/beside"; fi
}

# A proof answers for the code it is about and for nothing around it: the Lean that ships, or the program or C file whose IR
# its gate translates. The hand-written code that calls it, and the compiler that emitted it, need an answer of their own.
proof_is_about() {
  local file evidence
  file=$(file_of "$1")
  evidence=$(awk -F'|' -v path="$2" '$1 == path { print $3; exit }' "$work/manifest")
  [ "$evidence" = "$file" ] && return
  case "$evidence" in *.sh) if grep -qF -- "/$(basename "$file")\"" "$evidence"; then return 0; fi ;; esac
  say "$1: $2 is about $evidence and says nothing of $file"
  return 1
}

evidence_lines() {
  local name kind a b c
  : > "$work/answered"; : > "$work/beside"
  while IFS='|' read -r name kind a b c; do
    if [ -z "$(file_of "$name")" ]; then say "evidence.txt answers '$name', which owed.txt does not have"; continue; fi
    case "$kind" in
      proved) if head -10 "$a" 2> /dev/null | grep -E 'FOR EXPLANATORY VALUE ONLY|CONSTRUCTED, NOT YET PROVEN|IR PROOF, NOT COUNTED YET' > /dev/null; then say "$name: $a says that it only explains, so it answers for nothing"; continue; fi
        case "$(awk -F'|' -v path="$a" '$1 == path { print ($2 == "proof" && $3 ~ /\.md$/ ? "shown" : $2); exit }' "$work/manifest")" in
          proof | replays | kani) if proof_is_about "$name" "$a"; then echo "$name" >> "$work/answered"; fi ;;
          *) say "$name: manifest.txt ties no proof '$a' to shipped code" ;; esac ;;
      tested) tested_line "$name" "$a" "$b" "$c" ;;
      *) say "$name: evidence is 'proved' or 'tested' (got '$kind')" ;;
    esac
  done < "$work/evidence"
  LC_ALL=C sort -u "$work/beside" | while IFS= read -r name; do
    grep -qxF -- "$name" "$work/answered" || say "$name: no break changes $(file_of "$name"), so its tests say nothing about that file"
  done
}

# run RUNNER TEST: `pass`, `fail` when the test fails by its name, or `other`: it did not build, crashed or did not run.
# A log is searched to its end: `grep -q` stops at its first match, and pipefail would call the match before it a failure.
run() {
  local kind subject target log=$work/log status=0
  read -r kind subject target <<< "$1"
  case "$kind" in
    cargo)
      if [ "$target" = lib ]; then target=--lib; else target="--test=$target"; fi
      cargo test --manifest-path src/toolchain/Cargo.toml -p "$subject" "$target" -- --exact "$2" > "$log" 2>&1 < /dev/null || true
      if grep -qxF "test $2 ... ok" "$log"; then echo pass; elif grep -qxF "test $2 ... FAILED" "$log"; then echo fail; else echo other; fi ;;
    c)
      if ! make "_build_c_suite_$subject" > "$log" 2>&1 < /dev/null; then echo other; return; fi
      make "_test_c_suite_$subject" > "$log" 2>&1 < /dev/null || status=$?
      # assert(3) says `file:line: function: Assertion` on Linux and `(function), function f, file name, line n` on macOS.
      if [ "$status" = 0 ]; then echo pass
      elif grep -i 'assertion' "$log" | grep -F "${2%% *}" | grep -wF -- "${2##* }" > /dev/null; then echo fail; else echo other; fi ;;
    osprey)
      if [ -f "$(dirname "$subject")/osprey.toml" ]; then subject=$(dirname "$subject"); fi
      "$osprey" "$subject" --run --no-warnings > "$log" 2>&1 < /dev/null || true
      if grep -E "^not ok [0-9]+ - " "$log" | grep -F -- " - $2" > /dev/null; then echo fail
      elif grep -E "^ok [0-9]+ - " "$log" | grep -F -- " - $2" > /dev/null; then echo pass; else echo other; fi ;;
  esac
}

expect() {
  local wanted=$1 got
  got=$(run "$3" "$4")
  [ "$got" = "$wanted" ] && return
  echo "proof-guard-tested: $2: '$4' should $wanted and did not ($got):"; tail -40 "$work/log"
  return 1
}

# Every test runs on the code as shipped first, in one build. Then each break has a build of its own.
run_group() {
  local group=$1 name kind runner test patch ran=0 failed=0
  while IFS='|' read -r name kind runner test patch; do
    case "$kind|$runner " in "tested|$group "*) echo "$name|$runner|$test|$patch" ;; esac
  done < "$work/evidence" > "$work/group"
  : > "$work/passed"
  while IFS='|' read -r name runner test patch <&3; do
    ran=$((ran + 1))
    if expect pass "$name as shipped" "$runner" "$test"; then echo "$runner|$test" >> "$work/passed"; else failed=1; fi
  done 3< <(awk -F'|' '!seen[$2, $3]++' "$work/group")
  [ "$ran" -gt 0 ] || { echo "proof-guard-tested: evidence.txt has no test with the runner '$group'"; return 1; }
  while IFS='|' read -r name runner test patch <&3; do
    grep -qxF -- "$runner|$test" "$work/passed" || continue
    git apply "$patch"; broken=$patch
    if expect fail "$name with $patch" "$runner" "$test"; then echo "proof-guard-tested: $name: '$test' fails with $(basename "$patch")"; else failed=1; fi
    restore
  done 3< "$work/group"
  [ "$failed" -eq 0 ] && echo "proof-guard-tested: $(wc -l < "$work/group") breaks of shipped code were caught by the test that answers for them"
}

if [ "${1:-}" = --run ]; then run_group "$2"; exit; fi
owed_lines
evidence_lines
if [ -s "$work/failures" ]; then echo "proof-guard-tested: FAILED [PROOF-GUARD-TESTED]"; sed 's/^/  /' "$work/failures"; exit 1; fi
# What proof-guard.sh reads: the owed lines that nothing answers, then the counts.
LC_ALL=C sort -u "$work/answered" > "$work/done"
awk -F'|' -v done="$work/done" 'BEGIN { while ((getline name < done) > 0) ok[name] = 1 } !($1 in ok)' "$work/owed"
