#!/usr/bin/env bash
# [PROOF-GUARD-SIGNED] Whether two agents vouch for each theorem that counts. Nobody's word is taken: for each signature in signatures.txt this
# run breaks the shipped code with the signer's two patches again, and the theorem has to be false on both.
#   check-signatures.sh     prints `signed<TAB>theorem<TAB>good`, or in place of `good` why it isn't signed twice, for each theorem that somebody signed;
#                           `private<TAB>theorem` for each step that stands in a counted file. On stderr, why a signature is void.
#                           `authors<TAB>file<TAB>sessions` where authors.txt leaves out who wrote on a proof file or its code.
#   check-signatures.sh --one NUMBER   the signature on that line of signatures.txt: `ok<TAB>hash<TAB>hash<TAB>ordinary|flags|chosen<TAB>lazy input`, or why it is void
# It runs after mutantkit.sh has judged the proofs, on what that run found out: it needs their .answer files and .clean modules, and the history of the branch.
set -euo pipefail
root=${PROOF_ROOT:-$(cd "$(dirname "$0")/../.." && pwd)}
here=$(cd "$(dirname "$0")" && pwd)
source "$here/judge-tools.sh"
list="$guard/signatures.txt" signed="$work/signatures"
base=$(git -C "$root" merge-base refs/remotes/origin/main HEAD) || { echo "check-signatures: without origin/main nobody can tell who signed" >&2; exit 2; }

void() { echo "$1"; exit 0; }
# hash TEXT: what a signature holds of it, without blank lines and spaces at the end of a line.
hash() { printf '%s\n' "$1" | sed 's/[[:space:]]*$//' | { grep -v '^$' || true; } | git hash-object --stdin; }
# without_comments FILE
without_comments() {
  awk 'BEGIN { RS = "\001" } { rest = $0; deep = 0; out = ""
    while (length(rest)) { two = substr(rest, 1, 2)
      if (two == "/-") { deep++; rest = substr(rest, 3) } else if (deep && two == "-/") { deep--; rest = substr(rest, 3) }
      else if (!deep && two == "--") { at = index(rest, "\n"); rest = at ? substr(rest, at) : "" }
      else { if (!deep || substr(rest, 1, 1) == "\n") out = out substr(rest, 1, 1); rest = substr(rest, 2) } }
    printf "%s", out }' "$1"
}
sessions() { grep -oE 'session_[A-Za-z0-9]+' | sort -u; }
# listed_for FILE < authors.txt: the sessions it names for the file, one on a line. `unknown` is one of them.
listed_for() { awk -F' [|] ' -v file="$1" '$1 == file { gsub(/[ ,]+/, "\n", $2); print $2; exit }' | sort -u; }
# left_out FILE: every session that main's authors.txt names for the file, or that a commit of this branch on it names, and that authors.txt doesn't.
# After the squash those commits are gone, so this has to be asked while the pull request is open [PROOF-GUARD-AUTHORS].
left_out() {
  comm -13 <(listed_for "$1" < "$guard/authors.txt") \
    <({ { git -C "$root" show "$base:scripts/proof/proof-guard/authors.txt" 2> /dev/null || true; } | listed_for "$1"
        git -C "$root" log --format=%B "$base..HEAD" -- "$1" | sessions || true; } | sort -u)
}
# wrote FILE: every session that wrote on it. Fails with the reason when that is not known.
wrote() {
  local known gone
  known=$(listed_for "$1" < "$guard/authors.txt")
  [ -n "$known" ] && [[ $known != *unknown* ]] || { echo "authors.txt does not say who wrote $1"; return 1; }
  gone=$(left_out "$1")
  [ -z "$gone" ] || { echo "authors.txt leaves out ${gone//$'\n'/, }, who wrote on $1"; return 1; }
  echo "$known"
}
# authors: `authors<TAB>file<TAB>who is left out` for every proof file and its code where authors.txt leaves somebody out.
authors() {
  local path gone
  { proof_files; awk -F' [|] ' '!/^#/ && $2 == "proof" && $3 !~ /\.md$/ { print $3 }' "$guard/manifest.txt"; } | tr ',' '\n' | sed 's/^ *//; s/[ #].*//' | sort -u | while read -r path; do
    [ -f "$root/$path" ] || continue
    gone=$(left_out "$path")
    [ -z "$gone" ] || printf 'authors\t%s\t%s\n' "$path" "${gone//$'\n'/, }"
  done
}
# ordinary INPUT: whether it has no number that rules turn on: 0, 1, -1, a power of two or the end of a type.
ordinary() {
  local word size
  for word in $1; do
    [[ $word =~ ^-?[0-9]+$ ]] || continue
    size=${word#-}
    [ "$(BC_LINE_LENGTH=0 bc <<< "n = $size; p = 1; while (p < n) p = p * 2; r = 1; if (n < 2) r = 0; if (p == n) r = 0; if (n > 100) if (p == n + 1) r = 0; r")" = 1 ] || return 1
  done
}
asks() { LEAN_SYSROOT=$sysroot LD_LIBRARY_PATH=$sysroot/lib/lean LEAN_PATH="$1:$kit/lib" "$kit/bin/breaks" "${@:2}"; }

# broken PATCH INPUT FOLDER: the shipped source with the patch, compiled behind walls beside the proof. Prints the hash of that code; fails with the reason.
broken() {
  local patch=$1 input=$2 dir=$3 module before after said
  module=$(basename "$source" .lean)
  case "$patch" in scripts/proof/proof-guard/signed-breaks/*..*) ;; scripts/proof/proof-guard/signed-breaks/*.patch) said=yes ;; esac
  [ "${said:-}" = yes ] && [ -f "$root/$patch" ] || { echo "its break is no patch in signed-breaks/"; return 1; }
  mkdir -p "$dir/tree/$(dirname "$source")"
  cp "$root/$source" "$dir/tree/$source"
  [ "$(git -C "$root" apply --numstat "$root/$patch" 2> /dev/null | cut -f3)" = "$source" ] || { echo "its break has to apply to $source and to nothing else"; return 1; }
  (cd "$dir/tree" && patch -sp1 -F0 < "$root/$patch") > "$dir/log" 2>&1 || { echo "its break does not apply to the code as it is"; return 1; }
  "$kit/rebuild.sh" "$dir/built" 1 "$module=$dir/tree/$source" "${beside[@]}" > "$dir/modules" 2> "$dir/log" || { echo "the broken code does not compile"; return 1; }
  # The proof as its source says it, over the broken code: the theorem is asked again, not proved again.
  cp -R "$shipped" "$dir/on"
  cp --remove-destination "$(awk -F'\t' -v module="$module" '$1 == module { print $2 }' "$dir/modules")" "$dir/on/${module//.//}.olean"
  before=$(asks "$shipped" --answer "$input" "$module" "$function" 2> "$dir/log") || { echo "$function does not answer for $input"; return 1; }
  after=$(asks "$dir/on" --answer "$input" "$module" "$function" 2> "$dir/log") || { echo "the broken $function does not answer for $input"; return 1; }
  [ "$before" != "$after" ] || { echo "its break does not change the answer of $function for $input"; return 1; }
  said=$(asks "$dir/on" ${input:+--near "$input"} "$proof_name" "$function" "$theorem" 2> "$dir/log") || { echo "Lean cannot work out the theorem on the broken code: $(tail -1 "$dir/log")"; return 1; }
  [ "${said%%$'\t'*}" = false ] || { echo "the theorem stays true on the broken code for the signature's own input $input"; return 1; }
  hash "$(without_comments "$dir/tree/$source")"
}

one() {
  local line claim dir gave authors code lazy_code kind other
  line=$(sed -n "$1p" "$list")
  [ "$(awk -F' [|] ' '{ print NF }' <<< "$line")" -ge 11 ] || void "its line does not have every field"
  IFS=$'\t' read -r name function signer proof_hash code_hash patch input lazy given proves valid adds < <(sed 's/ | /\t/g; s/\t\t/\t \t/g' <<< "$line")
  input=$(xargs <<< "$input")
  proof=${name%%#*} theorem=${name#*#} proof_name=$(basename "${name%%#*}" .lean) dir="$signed/$1"
  answer="$verdicts/$proof_name.answer"
  [[ $signer =~ ^session_[A-Za-z0-9]+$ ]] || void "its signer is no session"
  ! grep -E '^# refused:' "$list" | grep -wF -- "${theorem##*.}" > /dev/null || void "an auditor refused the theorem"
  [ -s "$answer" ] || void "MutantKit did not judge $proof_name in this run"
  claim=$(awk -F'\t' -v t="$theorem" '$1 == "claim" && $2 == t { print; exit }' "$answer")
  [ -n "$claim" ] || void "the proof file has no such theorem"
  [ "$proof_hash" = "$(hash "$(cut -f3 <<< "$claim")")" ] || void "the theorem has changed since"
  [ "$code_hash" = "$(hash "$(cut -f4 <<< "$claim")")" ] || void "the code has changed since"
  ! grep -qxF "unexplained"$'\t'"$theorem"$'\t' "$answer" || void "the comment of the theorem does not say what goes wrong for a user if it is false"
  ! grep -qxF "restates"$'\t'"$theorem"$'\t' "$answer" || [[ $adds == adds:?* ]] || void "the theorem looks like its definition written again, and the signature does not say what it adds"
  given=${given#given:} given=$(tr ',' '\n' <<< "${given// /}" | sed '/^$/d; /^none$/d' | sort)
  gave=$(awk -F'\t' -v t="$theorem" '$1 == "assumes" && $2 == t { split($6, by, " "); print $3 "=" by[1] }' "$answer" | tr -d ' ' | sort)
  [ "$given" = "$gave" ] || void "it does not name what makes each assumption true"
  [ "$(wc -w <<< "${proves#proves:}")" -ge 8 ] && [ "$(wc -w <<< "${valid#valid:}")" -ge 8 ] || void "its comment explains nothing"
  source=$(path_of "$proof_name" 3)
  [[ $source == *.lean ]] || void "nothing here can break compiled code again yet, so no signature about it holds"
  authors=$(wrote "$proof") || void "$authors"
  other=$(wrote "$source") || void "$other"
  [[ "$authors $other" != *"$signer"* ]] || void "the signer wrote on the proof or on the code"
  # Who brought the line: what main has was checked before it merged.
  git -C "$root" show "$base:scripts/proof/proof-guard/signatures.txt" 2> /dev/null | grep -xF -- "$line" > /dev/null \
    || git -C "$root" log --reverse --format=%B%x00 -S "$line" "$base..HEAD" -- scripts/proof/proof-guard/signatures.txt | { head -z -n 1; cat > /dev/null; } | tr -d '\0' | sessions | grep -xF "$signer" > /dev/null \
    || void "another session committed it, or nobody did"
  sysroot=$(lean --print-prefix)
  ulimit -s 512000 2> /dev/null || true
  rm -rf "$dir"
  mkdir -p "$dir"
  mapfile -t beside < <(reached=""; stands_on "$root/$source")
  shipped="$verdicts/$proof_name.clean"
  code=$(broken "$patch" "$input" "$dir/break") || void "$code"
  lazy=${lazy#lazy: }
  lazy_code=$(broken "${lazy%% *}" "$([[ $lazy != *' '* ]] || echo "${lazy#* }")" "$dir/lazy") || void "its lazy code: $lazy_code"
  # No number is ordinary for a function of flags alone: its breaks have to change different answers, counting the lazy ones.
  if [[ $input =~ ^((true|false)\ ?)+$ ]]; then kind=flags; elif ordinary "$input"; then kind=ordinary; else kind=chosen; fi
  printf 'ok\t%s\t%s\t%s\t%s\n' "$code" "$lazy_code" "$kind" "$([[ $lazy != *' '* ]] || xargs <<< "${lazy#* }")"
}

if [ "${1:-}" = --one ]; then one "$2"; exit; fi
rm -rf "${signed:?}"
mkdir -p "$signed"
{ grep -nE '^[^#[:space:]]' "$list" || true; } | cut -d: -f1 > "$signed/lines"
xargs -r -P "$(fitting 3)" -I{} bash -c '"$0" --one {} > "$1/{}.said" 2> "$1/{}.err" || echo "the check of it broke off: $(tail -1 "$1/{}.err")" > "$1/{}.said"' "$here/check-signatures.sh" "$signed" < "$signed/lines"
while read -r number; do
  IFS='|' read -r name _ signer _ _ _ input _ _ proves valid < <(sed -n "${number}p" "$list" | sed 's/ | /|/g')
  printf '%s\t%s\t%s\t%s\t%s\n' "${name#*#}" "$signer" "$(xargs <<< "$input")" "$proves $valid" "$(cat "$signed/$number.said")"
done < "$signed/lines" > "$signed/all"
awk -F'\t' '
  { theorem = $1; if (!(theorem in at)) { at[theorem] = ++count; name[count] = theorem } }
  $5 != "ok" { print "void: " $1 " by " $2 ": " $5 > "/dev/stderr"; why[theorem] = why[theorem] "; the signature of " $2 " is void: " $5; next }
  (theorem, $4) in words { why[theorem] = why[theorem] "; the signature of " $2 " has the words of another one"; next }
  (theorem, $2) in signer { next }
  ((theorem, $6) in code) || ((theorem, $7) in code) || $6 == $7 { why[theorem] = why[theorem] "; a break of " $2 " makes the same code as another one"; next }
  { words[theorem, $4]; signer[theorem, $2]; code[theorem, $6]; code[theorem, $7]; good[theorem]++
    if ($8 == "ordinary") ordinary[theorem] = 1
    if ($8 == "flags") for (i = 3; i <= 9; i += 6) if (!((theorem, $i) in input)) { input[theorem, $i]; inputs[theorem]++ } }
  END { for (i = 1; i <= count; i++) { theorem = name[i]
      if (good[theorem] < 2) said = good[theorem] + 0 " of 2 agents have signed it" why[theorem]
      else if (!ordinary[theorem] && inputs[theorem] < 2) said = "no break changes the answer for an ordinary input"
      else said = "good"
      print "signed\t" theorem "\t" said } }' "$signed/all"
proof_files | while read -r path; do
  proof=$(basename "$path" .lean)
  if counted_file "$proof" && [ -s "$verdicts/$proof.answer" ]; then sed -n 's/^private\t/private\t/p' "$verdicts/$proof.answer"; fi
done
authors
