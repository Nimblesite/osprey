#!/usr/bin/env bash
# [PROOF-COVERAGE-OWN-CHECK] What the score tool's two checks share: how it has Lean check a proof, and how it asks the guard's
# auditor what each theorem is about. Source it with `root` set.
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/signatures.sh"
work="$root/target/proof/compiled"
answers="$root/target/proof/answers"
ELAN_TOOLCHAIN=$(cat "$tools/lean-toolchain")
export ELAN_TOOLCHAIN
# [PROOF-GUARD-COMPILES] From here on `lean` and `lake` ask what a file of ours runs before they compile it.
PATH="$root/scripts/proof/asked:$PATH"
lean_path=$(cd "$tools" && lake env printenv LEAN_PATH)

# fitting GIGABYTES: how many checks that each take so much memory this machine has room for, and never more than its cores. The
# system kills what doesn't fit. PROOF_JOBS sets the number.
fitting() {
  local cores fit
  [ -z "${PROOF_JOBS:-}" ] || { echo "$PROOF_JOBS"; return; }
  cores=$(getconf _NPROCESSORS_ONLN)
  fit=$(awk -v each="$1" '/^MemAvailable:/ {print int($2 / 1000000 / each)}' /proc/meminfo 2> /dev/null || true)
  [ "${fit:-$cores}" -ge 1 ] || fit=1
  echo $((${fit:-$cores} < cores ? ${fit:-$cores} : cores))
}

# emit OSPREY OUT PROGRAM MEMORY [wasm32]: the IR a compiler makes of an Osprey program, for this machine or for wasm32.
emit() { "$1" "$root/$3" --llvm "--memory=$4" "--target=${5:-native}" > "$2"; }

# modules KINDS: the names by which a proof can import the manifest's files of these kinds. A `proof` that is held against no
# code, only shown in a document, is `explanatory`.
modules() {
  awk -F' [|] ' -v kinds=" $1 " '!/^#/ && index(kinds, " " ($2 == "proof" && $3 ~ /\.md$/ ? "explanatory" : $2) " ") && $1 ~ /\.lean$/ {
    path = $1; sub(/\.lean$/, "", path); name = ""
    for (i = split(path, part, "/"); i > 0; i--) { name = part[i] (name == "" ? "" : "." name); print name } }' "$guard/manifest.txt" | paste -sd, -
}

# only_explains PROOF: this is a run for the score, and no theorem of the file has two signatures. Then nothing in it can count
# [PROOF-GUARD-SIGNED], so the run neither checks nor breaks it: it is explanatory. Its own gate still has Lean check it.
only_explains() {
  [ -n "${SCORE_RUN:-}" ] || return 1
  ! twice_signed "$1" || return 1
  unproven "$1" "no theorem in this file has two signatures"
}

# unproven PROOF REASON: this is the answer about the proof file.
unproven() { printf 'failed\t%s\n' "${2//$'\t'/ }" > "$answers/$1.answer"; }

# source_of MODULE: the Lean source of shipped code by that name, or of lemmas that one imports, if the manifest has one.
source_of() { awk -F' [|] ' -v file="/$1.lean" '($2 == "source" || $2 == "lemmas") && substr($1, length($1) - length(file) + 1) == file { print $1; exit }' "$guard/manifest.txt"; }

# compile_guard FOLDER: what Breaks.lean and Holes.lean import, compiled once and not for each question.
compile_guard() {
  local one
  for one in Sampling Useless; do (cd "$guard" && LEAN_PATH="$1" lean -o "$1/$one.olean" "$one.lean") || return; done
}

# prove MODULE FOLDER: a proof file or a source, after everything of ours that it imports, checked by Lean with the modules in FOLDER.
prove() {
  local module=$1 dir=$2 file import
  [ ! -f "$dir/$module.olean" ] || return 0
  file="$tools/$module.lean"
  [ -f "$file" ] || file="$root/$(source_of "$module")"
  while read -r import; do
    if [[ $import != LlvmSubset ]] && { [ -f "$tools/$import.lean" ] || [ -n "$(source_of "$import")" ]; }; then prove "$import" "$dir" || return; fi
  done < <(sed -n 's/^import //p' "$file")
  (cd "$(dirname "$file")" && LEAN_PATH="$dir:$lean_path" lean -o "$dir/$module.olean" "$module.lean")
}

# question PROOF FOLDER MODULE [NOTE]: writes the answer about each theorem of the proof file.
question() {
  local proof=$1 dir=$2 module=$3 note=${4:-} library unfit status=0
  library=$(modules lemmas) unfit=$(modules 'tool fixture condemned explanatory')
  prove "$proof" "$dir" > "$dir/$proof.log" 2>&1 || status=$?
  [ "$status" -le 128 ] || killed "$proof"
  if [ "$status" -ne 0 ]; then unproven "$proof" "$(refusal "$dir/$proof.log" "Lean does not accept it for the shipped code")$note"; return; fi
  LEAN_PATH="$dir:$lean_path" PROOF_GUARD_LEMMAS="$answers" lean --run "$guard/Audit.lean" \
    "proves:$proof:$module:$library:$unfit" > "$dir/$proof.audit" 2>&1 || status=$?
  [ "$status" -le 128 ] || killed "$proof"
  [ "$status" -eq 0 ] || unproven "$proof" "the auditor refuses it: $(head -1 "$dir/$proof.audit")"
}

# killed PROOF: a tool that the system stopped, for lack of memory say, has answered nothing. So there is no score.
killed() { echo "own-check: Lean was stopped while it checked $1, so this run says nothing about it" >&2; exit 1; }

# why LOG: the first complaint in it, on one line.
why() { (grep -m1 -E 'error|none of its|REFUSED|FAILED' "$1" || tail -1 "$1") | sed "s|$root/||g"; }

# refusal LOG REASON: why nothing was compiled: a file of ours runs code of its own while Lean compiles it, or else the reason.
refusal() { if grep -q '^proof-guard: ' "$1"; then echo "the auditor refuses it: $(grep -m1 '^proof-guard: ' "$1" | sed "s|$root/||g")"; else echo "$2: $(why "$1")"; fi; }

# asked PROOF: the theorems that the auditor found sound and about the code.
asked() { sed -n 's/^about\t\([^\t]*\).*/\1/p' "$answers/$1.answer" | paste -sd' ' -; }
