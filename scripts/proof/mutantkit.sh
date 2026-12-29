#!/usr/bin/env bash
# [PROOF-GUARD-MUTANTKIT] Every proof of the manifest faces MutantKit, from scratch: it breaks the shipped code in every way it knows, and
# each theorem has to notice. The work comes from manifest.txt on every run. No list of files that may stay out, no pass kept from another run.
#   mutantkit.sh OSPREY [N/M | PROOF...]   judges every proof file, one share of them, or these. target/proof/mutantkit gets for each
#                                 PROOF.log (all that MutantKit said) and PROOF.answer (what each theorem says and speaks of)
#   mutantkit.sh --list [N/M]     the proof files of a share
#   mutantkit.sh --verdict        after every share: names what does not count and why, and fails when a proof that counts is refused or
#                                 undecided, lacks two good signatures (check-signatures.sh), or when MutantKit did not judge a file
# A proof file counts until its first lines say that it doesn't [PROOF-GUARD-KIND]. No other document may call that one proved.
# MUTANTKIT is the folder of MutantKit's scripts, with the programs that build-crusher.sh made in MUTANTKIT/kit.
set -euo pipefail
root=${PROOF_ROOT:-$(cd "$(dirname "$0")/../.." && pwd)}
here=$(cd "$(dirname "$0")" && pwd)
source "$here/judge-tools.sh"
gates="$root/scripts/proof/compiled-proofs.txt" ir_lean="$work/ir_lean"

# listed [N/M]: the longest file goes first, each to the share with the fewest lines so far.
listed() {
  local part=${1:-1/1} path
  proof_files | while read -r path; do printf '%s\t%s\n' "$(basename "$path" .lean)" "$(wc -l < "$root/$path")"; done | sort -t$'\t' -k2,2nr -k1,1 | awk -F'\t' -v part="${part%/*}" -v parts="${part#*/}" '
    { least = 1; for (i = 2; i <= parts; i++) if (load[i] < load[least]) least = i
      load[least] += $2; if (least == part) print $1 }'
}

# gate_of PROOF: the line of compiled-proofs.txt that holds a proof about compiled code; empty for one about a Lean source.
gate_of() { rows "$gates" | awk -F' [|] ' -v proof="$1" '{ n = split($5, one, " "); for (i = 1; i <= n; i++) if (one[i] == proof && !seen++) print $1 "\t" $2 }'; }

# row PROOF: its line for MutantKit's judge-list.sh.
row() {
  local path gate source code library reached=""
  path=$(path_of "$1" 1) gate=$(gate_of "$1")
  if [ -n "$gate" ]; then
    source="$work/${gate%%$'\t'*}/emitted/${gate#*$'\t'}.lean" code="${gate#*$'\t'}=$source"
    if [ ! -s "$source" ]; then
      # Judged all the same: a proof about code that is not in the release says nothing about what ships.
      printf 'SOURCE\t%s\tits code is not there to break: %s\n' "$1" "$(head -1 "$work/${gate%%$'\t'*}/emitted/untranslated" 2> /dev/null || echo "it was not translated")" > "$verdicts/$1.log"
      printf '0\t1\t%s\n' "$1" >> "$verdicts/times.untranslated.$1"
      return
    fi
  else
    source=$(path_of "$1" 3)
    code="$(basename "$source" .lean)=$root/$source"
  fi
  library=$( { stands_on "$root/$path"; stands_on "${code#*=}"; } | awk -v code="$code" '$0 != code && !seen[$0]++' | paste -sd, -)
  printf '%s\t%s\t%s\t%s\n' "$1" "$root/$path" "$code" "${library:--}"
}

judge() {
  local osprey=$1 proofs compiled
  shift
  if [ $# -eq 0 ] || [[ $1 == */* ]]; then mapfile -t proofs < <(listed "${1:-}"); else proofs=("$@"); fi
  [ ${#proofs[@]} -gt 0 ] || { echo "mutantkit: no proof to judge" >&2; exit 1; }
  [ -x "$kit/judge-list.sh" ] || { echo "mutantkit: $kit/judge-list.sh is not there: bash scripts/proof/build-mutantkit.sh target/proof/kit" >&2; exit 1; }
  rm -rf "${verdicts:?}"
  mkdir -p "$verdicts" "$work"
  mapfile -t compiled < <(for proof in "${proofs[@]}"; do gate_of "$proof" | cut -f1; done | sort -u)
  if [ ${#compiled[@]} -gt 0 ]; then
    "$osprey" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$ir_lean"
    bash "$here/compiled-proofs.sh" --shipped "$osprey" "$ir_lean" "${compiled[@]}"
  fi
  for proof in "${proofs[@]}"; do row "$proof"; done > "$work/rows"
  [ -s "$work/rows" ] || return 0
  (cd "$root" && MUTANTKIT_CRUSH="$kit/crush.sh" ANSWERS="$verdicts" bash "$kit/judge-list.sh" "$work/rows" "$verdicts" "$(fitting 4)")
  mv "$verdicts/times" "$verdicts/times.${proofs[0]}"
}

# said PROOF: `theorem<TAB>made<TAB>caught<TAB>verdict<TAB>small changes` for each theorem of a file, or `SOURCE` and why MutantKit refuses it whole.
# Nothing when it gave no verdict.
said() {
  local log="$verdicts/$1.log"
  [ -s "$log" ] && awk -F'\t' -v proof="$1" '$3 == proof && ($2 == 0 || $2 == 1) { found = 1 } END { exit !found }' "$verdicts"/times* || return 0
  sed -n 's/^SOURCE\t[^\t]*\t/SOURCE\t0\t0\t/p' "$log"
  sed -n 's/^PROOF\t//p' "$log"
}

# signed_or_why PROOF THEOREM: `good`, or why no two agents vouch for it.
signed_or_why() { awk -F'\t' -v proof="$1" -v t="$2" '$1 == "signed" && $2 == proof && $3 == t && !found++ { print $4 } END { if (!found) print "nobody signed it" }' "$work/signed"; }

# holds PROOF THEOREM: empty when two agents vouch for it, and for each theorem that has to catch a small change in its place; else the reason.
holds() {
  local why other
  why=$(signed_or_why "$1" "$2")
  [ "$why" = good ] || { echo "$why"; return; }
  while read -r other; do
    why=$(signed_or_why "$1" "${2%.*}.${other##*.}")
    [ "$why" = good ] || { echo "it leaves a change to ${other##*.}, which does not count: $why"; return; }
  done < <(sed -n "s/^  LETS \(.*[.]\)\{0,1\}${2##*.}: .*, caught by //p" "$verdicts/$1.log" | sort -u)
}

verdict() {
  local proof path counts failed=0 judged=0 counted=0 passed=0 why
  mkdir -p "$work"
  bash "$here/check-signatures.sh" > "$work/signed" || { echo "::error::the signatures were not checked"; exit 1; }
  while IFS=$'\t' read -r _ path why; do
    echo "::error::authors.txt leaves out $why, who wrote on $path"
    failed=1
  done < <(grep '^authors' "$work/signed" || true)
  while read -r proof; do
    echo "::error::two proof files are called $proof, so nobody can tell which one a verdict is about"
    failed=1
  done < <(alike)
  while read -r path; do
    ! counts "$path" || { echo "::error::$path is held against a document, so it says nothing about code, and its first lines do not say that it does not count"; failed=1; }
  done < <(rows "$guard/manifest.txt" | awk -F' [|] ' '$2 == "proof" && $3 ~ /\.md$/ && $1 ~ /\.lean$/ { print $1 }')
  printf '%-28s %-46s %7s %7s  %-9s %s\n' FILE THEOREM BREAKS CAUGHT SMALL VERDICT
  while read -r proof; do
    said "$proof" > "$work/said"
    if [ ! -s "$work/said" ]; then echo "::error::MutantKit gave no verdict on $proof"; failed=1; continue; fi
    judged=$((judged + 1))
    counts=no
    ! counted_file "$proof" || counts=yes
    while IFS=$'\t' read -r theorem made caught answer small; do
      why=""
      if [ "$answer" = "lemma, names no code" ]; then answer="a step, it names no code"
      elif [ "$answer" != pass ] || [ "$made" = 0 ] || [ "$made" != "$caught" ]; then why="$answer"
      elif [ "$counts" = yes ] && awk -F'\t' -v proof="$proof" -v t="$theorem" '$1 == "private" && $2 == proof && $3 == t { found = 1 } END { exit !found }' "$work/signed"; then answer="pass, a step"
      elif [ "$counts" = yes ]; then
        why=$(holds "$proof" "$theorem")
        if [ -z "$why" ]; then answer="COUNTS"; counted=$((counted + 1)); fi
      fi
      if [ -n "$why" ] && [ "$counts" = yes ]; then echo "::error::$proof counts, and its ${theorem##*.} does not hold up: $why"; failed=1; fi
      if [ "$answer" = pass ] && [ "$counts" = no ]; then passed=$((passed + 1)); answer="pass, not counted yet"; fi
      printf '%-28s %-46s %7s %7s  %-9s %s\n' "$proof" "${theorem##*.}" "$made" "$caught" "${small:--}" "${why:+does not count: }${why:-$answer}"
    done < "$work/said"
  done < <(listed)
  echo "MutantKit judged $judged of $(listed | wc -l) proof files. $counted theorems count: it passes them, and two agents have signed. $passed more pass it and wait for that."
  [ "$counted" -gt 0 ] || { echo "::error::no theorem counts, so this run showed nothing"; failed=1; }
  [ "$failed" = 0 ] || exit 1
}

case "${1:-}" in
  --list) listed "${2:-}" ;;
  --verdict) verdict ;;
  '') sed -n '2,12s/^# *//p' "$0" >&2; exit 2 ;;
  *) judge "$@" ;;
esac
