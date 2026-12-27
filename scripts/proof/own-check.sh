#!/usr/bin/env bash
# [PROOF-COVERAGE-OWN-CHECK] What the score tool's two checks share: how it has Lean check a proof, and how it asks the guard's
# auditor what each theorem is about. Source it with `root` set.
tools="$root/src/toolchain/benchmarks/proof/tools"
guard="$root/scripts/proof/proof-guard"
work="$root/target/proof/compiled"
answers="$root/target/proof/answers"
ELAN_TOOLCHAIN=$(cat "$tools/lean-toolchain")
export ELAN_TOOLCHAIN
lean_path=$(cd "$tools" && lake env printenv LEAN_PATH)

# modules KINDS: the names by which a proof can import the manifest's files of these kinds. A `proof` that is held against no
# code, only shown in a document, is `explanatory`.
modules() {
  awk -F' [|] ' -v kinds=" $1 " '!/^#/ && index(kinds, " " ($2 == "proof" && $3 ~ /\.md$/ ? "explanatory" : $2) " ") && $1 ~ /\.lean$/ {
    path = $1; sub(/\.lean$/, "", path); name = ""
    for (i = split(path, part, "/"); i > 0; i--) { name = part[i] (name == "" ? "" : "." name); print name } }' "$guard/manifest.txt" | paste -sd, -
}

# unproven PROOF REASON: this is the answer about the proof file.
unproven() { printf 'failed\t%s\n' "${2//$'\t'/ }" > "$answers/$1.answer"; }

# prove PROOF FOLDER: the proof file and what it imports beside it, checked by Lean with the module in FOLDER that it is about.
prove() {
  local proof=$1 dir=$2 import
  [ ! -f "$dir/$proof.olean" ] || return 0
  while read -r import; do
    if [ -f "$tools/$import.lean" ] && [[ $import != LlvmSubset ]]; then prove "$import" "$dir" || return 1; fi
  done < <(sed -n 's/^import //p' "$tools/$proof.lean")
  (cd "$tools" && LEAN_PATH="$dir:$lean_path" lean -o "$dir/$proof.olean" "$proof.lean")
}

# question PROOF FOLDER MODULE [NOTE]: writes the answer about each theorem of the proof file.
question() {
  local proof=$1 dir=$2 module=$3 note=${4:-} library unfit
  library=$(modules lemmas) unfit=$(modules 'tool fixture condemned explanatory')
  if ! prove "$proof" "$dir" > "$dir/$proof.log" 2>&1; then
    unproven "$proof" "Lean does not accept it for the shipped code: $(why "$dir/$proof.log")$note"
  elif ! LEAN_PATH="$dir:$lean_path" PROOF_GUARD_LEMMAS="$answers" lean --run "$guard/Audit.lean" \
      "proves:$proof:$module:$library:$unfit" > "$dir/$proof.audit" 2>&1; then
    unproven "$proof" "the auditor refuses it: $(head -1 "$dir/$proof.audit")"
  fi
}

# why LOG: the first complaint in it, on one line.
why() { (grep -m1 -E 'error|none of its|REFUSED|FAILED' "$1" || tail -1 "$1") | sed "s|$root/||g"; }

# asked PROOF: the theorems that the auditor found sound and about the code.
asked() { sed -n 's/^about\t\([^\t]*\).*/\1/p' "$answers/$1.answer" | paste -sd' ' -; }
