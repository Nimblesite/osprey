#!/usr/bin/env bash
# [PROOF-GUARD-SIGNED] Whether two agents vouch for each theorem that counts. Nobody's word is taken: for each signature in signatures.txt this
# run breaks the shipped code with the signer's two patches again, and the theorem has to be false on both.
#   check-signatures.sh     prints `signed<TAB>proof<TAB>theorem<TAB>good`, or in place of `good` why it isn't signed twice, for each theorem that somebody signed;
#                           `private<TAB>proof<TAB>theorem` for each step that stands in a counted file. On stderr, why a signature is void.
#                           `authors<TAB>file<TAB>sessions` where authors.txt leaves out somebody who wrote on a proof file or its code.
#                           `session<TAB>session<TAB>why` for a line of sessions.txt that nobody can rely on.
#   check-signatures.sh --one NUMBER   the signature on that line of signatures.txt: `ok<TAB>hash<TAB>hash<TAB>ordinary|flags|chosen<TAB>lazy input`, or why it is void
#                           `owed<TAB>proof<TAB>theorem` for each theorem that two agents signed and no two agents withdrew: the verdict has to count it.
# It runs after compiled-proofs.sh has judged the proofs, on what that run found out: it needs their .answer files and .clean modules, and the history of the branch.
set -euo pipefail
root=${PROOF_ROOT:-$(cd "$(dirname "$0")/../.." && pwd)}
here=$(cd "$(dirname "$0")" && pwd)
source "$here/compiled-proofs.sh"
signatures=scripts/proof/proof-guard/signatures.txt created=scripts/proof/proof-guard/sessions.txt list="$guard/signatures.txt" signed="$work/signatures"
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
# A session's name is the id of a cloud session, or the UUID of one that runs on somebody's computer. Without `{4}`, which not every awk knows.
hex='[0-9a-f]' && hex=$hex$hex$hex$hex
session="(session_[A-Za-z0-9]+|$hex$hex-$hex-$hex-$hex-$hex$hex$hex)"
sessions() { grep -oE "$session" | sort -u; }
# by COMMIT: the session that made it, from its Claude-Session line. Nothing when it has none or names two. Any other mention of a session says nothing.
by() { git -C "$root" log -1 --format='%(trailers:key=Claude-Session,valueonly)' "$1" | sessions | awk '{ one = $0 } END { if (NR == 1) print one }'; }
# history FILE: every commit of this branch on signatures.txt or sessions.txt, oldest first, as `@commit parents`, and under it the lines that the file has there, each after a
# space. The commits that the branch started from come first, as `@- commit`.
history() {
  local commit parents order
  order=$(git -C "$root" rev-list --reverse --topo-order --full-history --parents "$base..HEAD" -- "$1")
  { echo "- $base"; awk 'NF { own[$1]; for (i = 2; i <= NF; i++) all[$i] } END { for (one in all) if (!(one in own)) print "- " one }' <<< "$order"; echo "$order"; } |
    while read -r commit parents; do
      [ -n "$commit" ] || continue
      echo "@$commit $parents"
      { git -C "$root" show "$([ "$commit" = - ] && echo "$parents" || echo "$commit"):$1" 2> /dev/null || true; } | sed 's/^/ /'
    done
}
# turns LINE [HISTORY]: every commit of this branch that brought the line into signatures.txt, or into the file of that history, newest first. A merge brought it when no parent has it, and also when
# a parent lacks it that had it before: that agent put back what was taken out.
turns() {
  line=" $1" awk '
    function brought(  i, kept, back) {
      for (i = first; i <= n; i++) { if (parent[i] in has) kept = 1; else if (parent[i] in had) back = 1; if (parent[i] in had) had[id] }
      if (id in has) { had[id]; if (first == 2 && (!kept || back)) print id } }
    /^@/ { if (n) brought(); n = split(substr($0, 2), parent, " "); first = 2; id = parent[1]; if (id == "-") { id = parent[2]; first = n + 1 }; next }
    $0 == ENVIRON["line"] { has[id] }
    END { brought() }' "${2:-$signed/history}" | tac
}
# changes: `commit<TAB>file<TAB>earlier name` for every file that each commit of this branch changed, a merge only where it differs from all its parents.
changes() {
  git -C "$root" log -M -c --name-status --format=@%H "$base..HEAD" |
    awk -F'\t' '/^@/ { commit = substr($1, 2); next } NF { print commit "\t" $NF "\t" ($1 ~ /^R/ ? $2 : "") }'
}
# main_changes: the same for every commit of main itself, and after each its time there and all sessions that its message names, joined by commas.
main_changes() {
  TZ=UTC git -C "$root" log --first-parent -m -M --name-status --date=format-local:%Y-%m-%dT%H:%M:%SZ --format='@%H%x09%cd%n%B%n@@OSPREY_MAIN_CHANGES_FILES@@' "$base" |
    awk -F'\t' -v session="$session" '
      /^@[0-9a-f]+\t20[0-9]{2}-/ { commit = substr($1, 2); time = $2; body = 1; named = ""; delete told; next }
      $0 == "@@OSPREY_MAIN_CHANGES_FILES@@" { body = 0; next }
      body { s = $0; while (match(s, session)) { m = substr(s, RSTART, RLENGTH); if (!told[m]++) named = (named == "" ? "" : named ",") m; s = substr(s, RSTART + RLENGTH) }; next }
      NF { print commit "\t" $NF "\t" ($1 ~ /^R/ ? $2 : "") "\t" time "\t" named }'
}
# names FILE [CHANGES]: the file, and every earlier name of it on this branch, or in the changes of main.
names() {
  awk -F'\t' -v file="$1" '$3 != "" { was[$2] = was[$2] "\t" $3 } END { list[n = 1] = file; seen[file]
    for (i = 1; i <= n; i++) { print list[i]; m = split(was[list[i]], old, "\t"); for (j = 2; j <= m; j++) if (!(old[j] in seen)) { seen[old[j]]; list[++n] = old[j] } } }' "${2:-$signed/changes}"
}
# on_main FILE: `time<TAB>sessions` for every commit of main on it, under any of its names.
on_main() {
  local name
  awk -F'\t' 'NR == FNR { on[$1]; next } $2 in on { print $4 "\t" $5 }' <(names "$1" | while read -r name; do names "$name" "$signed/main"; done) "$signed/main" | sort -u
}
# touched FILE: every commit of this branch on it, under any of its names.
touched() { awk -F'\t' 'NR == FNR { on[$1]; next } $2 in on { print $1 }' <(names "$1") "$signed/changes" | sort -u; }
# listed_for FILE < authors.txt: the sessions it names for the file, one on a line. `unknown` and `unknown before <time>` are such lines too.
listed_for() { rows - | awk -F' [|] ' -v file="$1" '$1 == file { gsub(/ *, */, "\n", $2); print $2 }' | sort -u; }
# told COMMIT: every session that a commit of this branch names, and `unknown` when it does not say which one made it.
told() {
  git -C "$root" log -1 --format=%B "$1" | sessions || true
  [ -n "$(by "$1")" ] || echo unknown
}
# from_main FILE: who wrote on it before this branch: those that main's authors.txt has. On main the time of the last change closes what is unknown.
# A file that main's authors.txt does not have was never asked about, so all commits of main on it are. Such a commit is a merged pull request. Whom it
# names wrote on it, and who else did is unknown: its trailer tells who merged.
from_main() {
  local name listed
  listed=$(while read -r name; do { git -C "$root" show "$base:scripts/proof/proof-guard/authors.txt" 2> /dev/null || true; } | listed_for "$name"; done < <(names "$1"))
  if [ -n "$listed" ]; then sed "s/^unknown\$/$(on_main "$1" | awk -F'\t' '{ last = $1 } END { print "unknown" (NR ? " before " last : "") }')/" <<< "$listed"
  else on_main "$1" | awk -F'\t' '{ last = $1; n = split($2, named, ","); for (i = 1; i <= n; i++) print named[i] } END { if (last) print "unknown before " last }'; fi
}
# everywhere: the lines that ten proof files of main have, such as the options at their top. Whoever puts one into a file takes nothing from anybody.
everywhere() {
  { git -C "$root" grep -h '[[:alnum:]]' "$base" -- src/toolchain/benchmarks/proof/tools || true; } | sed 's/[[:space:]]*$//' | sort | uniq -c | awk '$1 >= 10 { sub(/^ *[0-9]+ /, ""); print }'
}
# lines_of_others FILE: `commit<TAB>file` for each commit that wrote lines of it in another file, `-` for main, and `*` in place
# of the commit for each file that ten of its lines come from. A file that is moved and padded, split or copied keeps the authors of its lines, and with ten
# lines all authors of the file they come from: who took something out or put it in other words wrote there too [PROOF-GUARD-AUTHORS]. git finds the lines, wherever in the tree they stood before.
lines_of_others() {
  [ -f "$root/$1" ] && [ -n "$(touched "$1")" ] || return 0
  git -C "$root" blame -w -C -C -C --line-porcelain "$base..HEAD" -- "$1" | awk '
    FILENAME == ARGV[1] { own[$0]; next } FILENAME == ARGV[2] { common[$0]; next }
    /^\t/ { line = substr($0, 2); sub(/[ \t\r]+$/, "", line); if (line ~ /[[:alnum:]]/ && !(file in own) && !(line in common)) { print (old ? "-" : commit) "\t" file; if (++from[file] == 10) print "*\t" file }; start = 1; next }
    start || !commit { commit = $1; old = start = 0; next } $1 == "boundary" { old = 1 } $1 == "filename" { file = substr($0, 10) }' <(names "$1") "$signed/everywhere" - | sort -u
}
# writers FILE: who authors.txt has to name for the file: every session that a commit of this branch on it names, and those that main's authors.txt has.
# A commit that does not say which one session made it was made by `unknown`, and with that nobody can sign. After the squash those commits are gone, so
# this has to be asked while the pull request is open [PROOF-GUARD-AUTHORS].
# One run asks once for each file: git takes seconds to find where its lines came from, and every signature on it needs the answer.
writers() {
  local kept="$signed/writers/$1" mine=$BASHPID
  if [ ! -f "$kept" ]; then
    mkdir -p "$(dirname "$kept")"
    found_writers "$1" | sort -u > "$kept.$mine"
    mv "$kept.$mine" "$kept"
  fi
  cat "$kept"
}
found_writers() {
  local commit file
  { printf '*\t%s\n' "$1"; lines_of_others "$1"; } | while IFS=$'\t' read -r commit file; do
    case "$commit" in '*') touched "$file" | sed 's/$/\t/'; echo -$'\t'"$file" ;; *) echo "$commit"$'\t'"$file" ;; esac
  done | sort -u | while IFS=$'\t' read -r commit file; do
    if [ "$commit" = - ]; then from_main "$file"; elif [ -n "$commit" ]; then told "$commit"; fi
  done
}
# left_out FILE: which of them authors.txt leaves out. A later time covers an earlier one, and `unknown` covers every time.
left_out() {
  { listed_for "$1" < "$guard/authors.txt"; echo; writers "$1"; } | awk '
    !asked && $0 == "" { asked = 1; next } !asked { known[$0]; if (sub(/^unknown before /, "") && $0 > last) last = $0; next } $0 in known { next }
    /^unknown before / && ("unknown" in known || substr($0, 16) <= last) { next } $0 != "" { print }'
}
# wrote FILE SIGNER: every session that wrote on it. Fails with the reason when that is not known, unless nobody unknown wrote after the signer was created.
wrote() {
  local known gone last start
  known=$(listed_for "$1" < "$guard/authors.txt")
  [ -n "$known" ] && ! grep -qx unknown <<< "$known" || { echo "authors.txt does not say who wrote $1"; return 1; }
  gone=$(left_out "$1")
  [ -z "$gone" ] || { echo "authors.txt leaves out ${gone//$'\n'/, }, who wrote on $1"; return 1; }
  last=$(sed -n 's/^unknown before //p' <<< "$known" | sort | tail -1)
  if [ -n "$last" ]; then
    start=$(rows "$root/$created" | awk -F' [|] ' -v session="$2" '$1 == session { print $2 }')
    [ -n "$start" ] || { echo "nobody knows who wrote on $1 before $last, and sessions.txt does not say when the signer was created"; return 1; }
    [[ $start > $last ]] || { echo "nobody knows who wrote on $1 before $last, and the signer was there by then"; return 1; }
    start=$(unsure "$2")
    [ -z "$start" ] || { echo "$start"; return 1; }
  fi
  echo "$known"
}
# unsure SESSION: why its line in sessions.txt shows nothing [PROOF-GUARD-CREATED]. Empty when a third session brought it.
unsure() {
  local line start finder brought
  line=$(awk -F'|' -v session="$1" '/^[ \t]*#/ { next } { one = $1; gsub(/[ \t]/, "", one) } one == session' "$root/$created")
  [ "$(wc -l <<< "$line")" -eq 1 ] || { echo "sessions.txt has two lines for $1"; return; }
  IFS=$'\t' read -r start finder < <(rows - <<< "$line" | awk -F' [|] ' '{ print $2 "\t" $3 }')
  [[ $start =~ ^20[0-9]{2}-[01][0-9]-[0-3][0-9]T[0-2][0-9]:[0-5][0-9]:[0-5][0-9]Z$ ]] || { echo "sessions.txt gives no time for $1"; return; }
  [[ $finder =~ ^$session$ && $finder != "$1" ]] || { echo "no other session looked up when $1 was created"; return; }
  ! rows "$list" | awk -F' [|] ' -v finder="$finder" '$3 == finder { found = 1 } END { exit !found }' || { echo "$finder, who looked up when $1 was created, signs theorems too"; return; }
  brought=$(turns "$line" "$signed/created" | head -1)
  if [ -n "$brought" ]; then [ "$(by "$brought")" = "$finder" ] || echo "another session than $finder committed when $1 was created"
  else git -C "$root" show "$base:$created" 2> /dev/null | grep -xF -- "$line" > /dev/null || echo "nobody committed when $1 was created"; fi
}
# created_lines: `session<TAB>session<TAB>why` for each line of sessions.txt that nobody can rely on. Red, so that it never gets to main.
created_lines() {
  local one why
  rows "$root/$created" | cut -d' ' -f1 | sort -u | while read -r one; do
    why=$(unsure "$one")
    [ -z "$why" ] || printf 'session\t%s\t%s\n' "$one" "$why"
  done
}
# authors: `authors<TAB>file<TAB>who is left out` for every proof file and its code where authors.txt leaves somebody out.
authors() {
  { proof_files; cat "$verdicts"/*.signed/sources 2> /dev/null || true; rows "$guard/manifest.txt" | awk -F' [|] ' '$2 == "proof" && $3 !~ /\.md$/ { print $3 }' | tr ',' '\n' | sed 's/^ *//; s/[ #].*//'; } | sort -u |
    xargs -r -P "$(fitting 1)" -I{} bash "$here/check-signatures.sh" --authors {}
}
# ordinary INPUT: whether it is numbers only, and none that rules turn on: 0, 1, -1, a power of two or the end of a type. A flag is 0 or 1.
ordinary() {
  local word size
  [ -n "$1" ] || return 1
  for word in $1; do
    [[ $word =~ ^-?[0-9]+$ ]] || return 1
    size=${word#-}
    [ "$(BC_LINE_LENGTH=0 bc <<< "n = $size; p = 1; while (p < n) p = p * 2; r = 1; if (n < 2) r = 0; if (p == n) r = 0; if (n > 100) if (p == n + 1) r = 0; r")" = 1 ] || return 1
  done
}
[ -n "$(command -v bc)" ] || { echo "check-signatures: bc is not installed, so no input can be judged" >&2; exit 1; }
asks() { LEAN_SYSROOT=$sysroot LD_LIBRARY_PATH=$sysroot/lib/lean LEAN_PATH="$1:$kit/lib" "$kit/bin/breaks" "${@:2}"; }

# broken PATCH INPUT FOLDER: the shipped code with the patch, compiled behind walls beside the proof. Prints the hash of that code; fails with the reason.
# Compiled code comes from signed_code in compiled-proofs.sh, which had the compiler: the patched source, compiled as the release is and translated.
broken() {
  local patch=$1 input=$2 dir=$3 code="$3/tree/$source" before after said
  case "$patch" in scripts/proof/proof-guard/signed-breaks/*..*) ;; scripts/proof/proof-guard/signed-breaks/*.patch) said=yes ;; esac
  [ "${said:-}" = yes ] && [ -f "$root/$patch" ] || { echo "its break is no patch in signed-breaks/"; return 1; }
  mkdir -p "$dir/tree/$(dirname "$source")"
  if [ -n "$gate" ]; then
    said="$verdicts/$proof_name.signed/$(basename "$patch" .patch)" code="$dir/tree/$module.lean"
    [ -s "$said.lean" ] || { cat "$said.why" 2> /dev/null || echo "its break was not compiled in this run"; return 1; }
    cp "$said.lean" "$code"
  else
    cp "$root/$source" "$code"
    [ "$(git -C "$root" apply --numstat "$root/$patch" 2> /dev/null | cut -f3)" = "$source" ] || { echo "its break has to apply to $source and to nothing else"; return 1; }
    (cd "$dir/tree" && patch -sp1 -F0 < "$root/$patch") > "$dir/log" 2>&1 || { echo "its break does not apply to the code as it is"; return 1; }
  fi
  "$kit/rebuild.sh" "$work/rebuilt" 1 "$module=$code" "${beside[@]}" > "$dir/modules" 2> "$dir/log" || { echo "the broken code does not compile"; return 1; }
  # The proof as its source says it, over the broken code: the theorem is asked again, not proved again.
  cp -Rl "$shipped" "$dir/on" 2> /dev/null || cp -R "$shipped" "$dir/on"
  cp --remove-destination "$(awk -F'\t' -v module="$module" '$1 == module { print $2 }' "$dir/modules")" "$dir/on/${module//.//}.olean"
  local base_key base_cache
  base_key=$(printf '%s\t%s\t%s\t%s' "$proof_name" "$module" "$function" "$input" | git hash-object --stdin)
  base_cache="$signed/shipped/$base_key"
  if [ -s "$base_cache" ]; then
    before=$(cat "$base_cache")
  else
    mkdir -p "$signed/shipped"
    before=$(asks "$shipped" --answer "$input" "$module" "$function" 2> "$dir/log") || { echo "$function does not answer for $input"; return 1; }
    printf '%s\n' "$before" > "$base_cache.$BASHPID" && mv "$base_cache.$BASHPID" "$base_cache"
  fi
  cut -f1 <<< "$before" > "$dir/types"
  after=$(asks "$dir/on" --answer "$input" "$module" "$function" 2> "$dir/log") || { echo "the broken $function does not answer for $input"; return 1; }
  [ "$before" != "$after" ] || { echo "its break does not change the answer of $function for $input"; return 1; }
  mkdir -p "$dir/answers"
  printf '%s\n' "$after" > "$dir/answers/$function $input"
  said=$(asks "$dir/on" ${input:+--near "$input"} "$proof_name" "$function" "$theorem" 2> "$dir/log") || { echo "Lean cannot work out the theorem on the broken code: $(tail -1 "$dir/log")"; return 1; }
  [ -n "$said" ] || { echo "the theorem does not name $function"; return 1; }
  [ "${said%%$'\t'*}" = false ] || { echo "the theorem stays true on the broken code for the signature's own input $input"; return 1; }
  hash "$(without_comments "$code")"
}

# extra NAME < FIELDS: what a signature says after its eleven fields under `NAME:`.
extra() { awk -F' [|] ' -v name="$1:" '{ for (i = 12; i <= NF; i++) if (index($i, name) == 1) { $0 = substr($i, length(name) + 1); gsub(/^ +| +$/, ""); print; exit } }'; }
# same_machine WHAT MACHINE BROUGHT < FILES: whether the signer vouched for these files as they are now: the signature holds their fingerprint. Without
# one, only the commit that brought the line tells what they were, and a squash loses it.
same_machine() {
  local files now
  files=$(sort -u) now=$(fingerprint <<< "$files")
  if [ -n "$2" ]; then [ "$2" = "$now" ] || void "$1 has changed since: its machine is $2, and here it is $now"
  elif [ -z "$gate" ] && [ -n "$3" ]; then
    while read -r file; do git -C "$root" diff --quiet "$3" -- "$file" || void "$1 has changed since: $file"; done <<< "$files"
  else void "it does not say for which machine it holds. Here that is \`machine: $now\`"; fi
}

one() {
  local line fields claim dir machine authors code lazy_code kind other brought gate module sources=()
  line=$(sed -n "$1p" "$list") fields=$(rows - <<< "$line")
  [ "$(awk -F' [|] ' '{ print NF }' <<< "$fields")" -ge 11 ] || void "its line does not have every field"
  IFS=$'\t' read -r name function signer proof_hash code_hash patch input lazy given proves valid _ < <(sed 's/ | /\t/g; s/\t\t/\t \t/g' <<< "$fields")
  input=$(xargs <<< "$input")
  machine=$(extra machine <<< "$fields")
  proof=${name%%#*} theorem=${name#*#} proof_name=$(basename "${name%%#*}" .lean) dir="$signed/$1"
  answer="$verdicts/$proof_name.answer"
  [[ $signer =~ ^$session$ ]] || void "its signer is no session"
  ! grep -E '^[[:space:]]*#[[:space:]]*refused:' "$list" | grep -wF -- "${theorem##*.}" > /dev/null || void "an auditor refused the theorem"
  [ "$proof" = "$(path_of "$proof_name" 1)" ] || void "the manifest has no proof file $proof"
  [ -s "$answer" ] || void "MutantKit did not judge $proof_name in this run"
  claim=$(awk -F'\t' -v t="$theorem" '$1 == "claim" && $2 == t { print; exit }' "$answer")
  [ -n "$claim" ] || void "the proof file has no such theorem"
  [ "$proof_hash" = "$(hash "$(cut -f3 <<< "$claim")")" ] || void "the theorem has changed since"
  [ "$code_hash" = "$(hash "$(cut -f4 <<< "$claim")")" ] || void "the code has changed since"
  ! grep -qxF "unexplained"$'\t'"$theorem"$'\t' "$answer" || void "the comment of the theorem does not say what goes wrong for a user if it is false"
  ! grep -qxF "restates"$'\t'"$theorem"$'\t' "$answer" || void "it only repeats the code"
  [ "$(xargs <<< "${given#given:}")" = none ] || void "it names something that the theorem assumes, and a theorem that counts assumes nothing"
  [ "$(wc -w <<< "${proves#proves:}")" -ge 8 ] && [ "$(wc -w <<< "${valid#valid:}")" -ge 8 ] || void "its comment explains nothing"
  gate=$(gate_of "$proof_name")
  if [ -n "$gate" ]; then
    module=${gate#*$'\t'}
    [ ! -s "$verdicts/$proof_name.signed/sources" ] || mapfile -t sources < "$verdicts/$proof_name.signed/sources"
    source=${sources[0]:-}
  else
    source=$(path_of "$proof_name" 3)
    [[ $source != *.lean ]] || sources=("$source")
    module=$(basename "$source" .lean)
  fi
  [ ${#sources[@]} -gt 0 ] || void "nothing here says which source its code comes from"
  authors=$(wrote "$proof" "$signer") || void "$authors"
  for other in "${sources[@]}"; do
    other=$(wrote "$other" "$signer") || void "$other"
    authors="$authors $other"
  done
  [[ $authors != *"$signer"* ]] || void "the signer wrote on the proof or on the code"
  # Who brought the line: the newest commit of this branch that did, or else main, where that was checked before it merged.
  brought=$(turns "$line" | head -1)
  if [ -n "$brought" ]; then [ "$(by "$brought")" = "$signer" ] || void "another session committed it"
  else git -C "$root" show "$base:$signatures" 2> /dev/null | grep -xF -- "$line" > /dev/null || void "nobody committed it"; fi
  # A claim about a text that the code writes says what a library reads in it. The signer vouches for that reader as it was then [PROOF-GUARD-READER].
  if grep "^ONLY $theorem: .* reads in the text$" "$verdicts/$proof_name.log" > /dev/null; then
    same_machine "what its reading of the text rests on" "$machine" "$brought" < <(reached=""; stands_on "$root/$proof" | sed "s#^[^=]*=$root/##" | grep -vxF "$source")
  fi
  # What compiled code means is what the library under the proof says each instruction does, and what the translator makes of it. The signer vouched for both
  # as they were then [PROOF-GUARD-MACHINE].
  if [ -n "$gate" ]; then
    mapfile -t beside < <(reached=""; stands_on "$verdicts/$proof_name.signed/$(basename "$patch" .patch).lean" 2> /dev/null)
    [ -s "$verdicts/$proof_name.signed/translator" ] || void "nothing here says what translated its code"
    [ ! -s "$verdicts/$proof_name.signed/$(basename "$patch" .patch).lean" ] || same_machine "what the meaning of the compiled code rests on" "$machine" "$brought" < <(cat "$verdicts/$proof_name.signed/translator"; printf '%s\n' "${beside[@]#*="$root/"}" | grep .)
  else mapfile -t beside < <(reached=""; stands_on "$root/$source"); fi
  ulimit -s 512000 2> /dev/null || true
  rm -rf "${dir:?}"
  mkdir -p "$dir"
  echo "$module" > "$dir/module"
  shipped="$verdicts/$proof_name.clean"
  code=$(broken "$patch" "$input" "$dir/break") || void "$code"
  lazy=${lazy#lazy: }
  local lazy_input=""
  [[ $lazy != *' '* ]] || lazy_input=$(xargs <<< "${lazy#* }")
  lazy_code=$(broken "${lazy%% *}" "$lazy_input" "$dir/lazy") || void "its lazy code: $lazy_code"
  # No number is ordinary for a function of flags alone: its breaks have to change different answers, counting the lazy ones.
  if [[ $(cat "$dir/break/types") =~ ^(Bool|i1)( (Bool|i1))*$ ]]; then kind=flags; elif ordinary "$input"; then kind=ordinary; else kind=chosen; fi
  printf 'ok\t%s\t%s\t%s\t%s\n' "$code" "$lazy_code" "$kind" "$lazy_input"
}

# said BUILD FUNCTION INPUT: what the broken code BUILD (`LINE/break` or `LINE/lazy`) answers.
said() { asks "$signed/$1/on" --answer "$3" "$(cat "$signed/${1%/*}/module")" "$2" 2> /dev/null || echo "no answer"; }
# around INPUT: the input, and then the same with one of its numbers replaced by a neighbour, a small number or a large one.
around() {
  local words at other
  read -ra words <<< "$1"
  echo "$1"
  for at in "${!words[@]}"; do for other in 0 1 23 100003 $([[ ! ${words[at]} =~ ^[0-9]{1,17}$ ]] || echo $((words[at] + 1))); do
    echo "${words[*]:0:at} $other ${words[*]:at+1}" | xargs
  done; done
}
# twins LINE...: the good signatures of one theorem. Two of their broken codes are one break written twice, whatever their text looks like, when they give
# the same answers to every input that a signer names and to the ones around those, which are asked last. Prints each such pair.
twins() {
  local one function input lazy builds=() first second
  for one in "$@"; do
    IFS=$'\t' read -r function input lazy < <(sed -n "${one}p" "$list" | rows - | awk -F' [|] ' -v OFS='\t' '{ sub(/^lazy: */, "", $8); sub(/^[^ ]+ */, "", $8); print $2, $7, $8 }')
    for input in "$(xargs <<< "$input")" "$(xargs <<< "$lazy")"; do around "$input" | sed "1s/^/1\t$function\t/; 2,\$s/^/2\t$function\t/"; done
  done | sort -s -t$'\t' -k1,1n | cut -f2- | awk '!seen[$0]++' > "$signed/$1/cells"
  for one in "$@"; do builds+=("$one/break" "$one/lazy"); done
  for first in "${!builds[@]}"; do for ((second = first + 1; second < ${#builds[@]}; second++)); do
    while IFS=$'\t' read -r function input; do
      [ "$(remembered "${builds[first]}" "$function" "$input")" = "$(remembered "${builds[second]}" "$function" "$input")" ] || continue 2
    done < "$signed/$1/cells"
    echo "${builds[first]} ${builds[second]}"
  done; done
}
# remembered BUILD FUNCTION INPUT: said, asked once.
remembered() {
  local kept
  kept="$signed/$1/answers/$2 $3"
  mkdir -p "$signed/$1/answers"
  [ -f "$kept" ] || said "$@" > "$kept"
  cat "$kept"
}
# copied LINE LINE: whether one signature has the words of the other: more than three in ten runs of three words are the same.
copied() {
  local one
  for one in "$1" "$2"; do sed -n "${one}p" "$list" | rows - | awk -F' [|] ' '{ print tolower($10 " " $11 " " ($12 ~ /^machine:/ ? "" : $12)) }' | sed 's/proves:\|valid://g' | grep -oE '[[:alnum:]]+' | awk 'NR > 2 { print a, b, $0 } { a = b; b = $0 }' | sort -u; echo =; done |
    awk '$0 == "=" { part++; next } { count[part + 0]++; if (part) { if ($0 in seen) same++ } else seen[$0] } END { least = count[0] < count[1] ? count[0] : count[1]; exit !(least == 0 || same * 10 > least * 3) }'
}

mkdir -p "$signed"
sysroot=${LEAN_SYSROOT_CACHED:-$(lean --print-prefix)}
export LEAN_SYSROOT_CACHED=$sysroot
# gather: what all the checks read of git's history.
gather() {
  local pids=() fail=0 pid
  changes > "$signed/changes" & pids+=($!)
  main_changes > "$signed/main" & pids+=($!)
  everywhere > "$signed/everywhere" & pids+=($!)
  history "$created" > "$signed/created" & pids+=($!)
  history "$signatures" > "$signed/history" & pids+=($!)
  for pid in "${pids[@]}"; do wait "$pid" || fail=1; done
  return "$fail"
}
[ -z "${1:-}" ] || [ -f "$signed/history" ] || gather
case "${1:-}" in
  --one) one "$2"; exit ;;
  --authors) [ ! -f "$root/$2" ] || { gone=$(left_out "$2"); [ -z "$gone" ] || printf 'authors\t%s\t%s\n' "$2" "${gone//$'\n'/, }"; }; exit ;;
  --twins) twins "${@:2}"; exit ;;
esac
rm -rf "${signed:?}"
mkdir -p "$signed"
gather
authors > "$signed/authors"
{ grep -nE '^[[:space:]]*[^#[:space:]]' "$list" || true; } | cut -d: -f1 > "$signed/lines"
xargs -r -P "$(fitting 2)" -I{} bash -c '"$0" --one {} > "$1/{}.said" 2> "$1/{}.err" || echo "the check of it broke off: $(tail -1 "$1/{}.err")" > "$1/{}.said"' "$here/check-signatures.sh" "$signed" < "$signed/lines"
while read -r number; do
  IFS=$'\t' read -r name signer input < <(sed -n "${number}p" "$list" | rows - | awk -F' [|] ' -v OFS='\t' '{ print $1, $3, $7 }')
  path=${name%%#*} said=$(cat "$signed/$number.said")
  [ "${said%%$'\t'*}" = ok ] || echo "void: ${name#*#} by $signer: $said" >&2
  printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$(basename "$path" .lean)" "${name#*#}" "$number" "$signer" "$(xargs <<< "$input")" "$said"
done < "$signed/lines" > "$signed/all"

# vouched PROOF THEOREM: `good`, or why no two agents vouch for it.
vouched() {
  local proof theorem number signer input said code lazy_code kind lazy_input why="" good=() signers=" " ordinary="" inputs one
  while IFS=$'\t' read -r proof theorem number signer input said code lazy_code kind lazy_input; do
    if [ "$said" != ok ]; then why="$why; the signature of $signer is void: $said"; continue; fi
    [[ $signers != *" $signer "* ]] || continue
    for one in ${good[@]+"${good[@]}"}; do
      if copied "$one" "$number"; then why="$why; the signature of $signer has the words of another one"; continue 2; fi
    done
    signers="$signers$signer " good+=("$number")
    [ "$kind" != ordinary ] || ordinary=yes
    [ "$kind" != flags ] || inputs="${inputs:-}$input"$'\n'"$lazy_input"$'\n'
  done < <(awk -F'\t' -v proof="$1" -v theorem="$2" '$1 == proof && $2 == theorem' "$signed/all")
  if [ ${#good[@]} -lt 2 ]; then echo "${#good[@]} of 2 agents have signed it$why"
  elif [ -n "$("$BASH" "$here/check-signatures.sh" --twins "${good[@]}")" ]; then echo "two of its breaks are the same: the broken codes answer alike for every input that was tried"
  elif [ -z "$ordinary" ] && [ "$(sort -u <<< "${inputs:-}" | grep -c .)" -lt 2 ]; then echo "no break changes the answer for an ordinary input"
  else echo good; fi
}
# withdrawn PATH THEOREM: whether two sessions took it out, each in a commit of its own with a line `# withdrawn: THEOREM: why` in at least eight
# different words. Two agents signed, so one agent does not undo it. Such a line answers only for signatures older than itself: one more signature,
# whatever became of it, and both have to withdraw anew.
withdrawn() {
  local line commit signing signings
  signings=$(sed -n 's/^ //p' "$signed/history" | awk -F'|' -v name="$1#$2" '{ first = $1; gsub(/^[ \t]+|[ \t]+$/, "", first) } first == name && !seen[$0]++' | while IFS= read -r line; do turns "$line"; done)
  [ "$({ grep -F "# withdrawn: $2: " "$list" || true; } | while IFS= read -r line; do
    [ "$(tr -cs '[:alnum:]' '\n' <<< "${line#"# withdrawn: $2: "}" | sort -fu | grep -c .)" -ge 8 ] || continue
    commit=$(turns "$line" | head -1)
    [ -n "$commit" ] || continue
    for signing in $signings; do [ "$commit" != "$signing" ] && git -C "$root" merge-base --is-ancestor "$signing" "$commit" || continue 2; done
    by "$commit"
  done | sort -u | grep -c .)" -ge 2 ]
}
# owed: each theorem that two agents signed, on main, here, or in any commit in between. It has to count in this run: whatever takes it out, a
# comment, the manifest, `private`, a deletion or a lost line, is red until two agents withdraw it and its signature lines are gone.
owed() {
  local path theorem
  { cat "$signed/history"; echo "@"; cat "$list"; } | rows - | awk -F' [|] ' '/^@/ { commit++ } NF > 2 { if (!seen[commit, $1, $3]++ && ++n[commit, $1] == 2 && !told[$1]++) { sub(/#/, "\t", $1); print $1 } }' | sort |
    while IFS=$'\t' read -r path theorem; do
      ! rows "$list" | awk -F' [|] ' -v name="$path#$theorem" '$1 == name { found = 1 } END { exit !found }' || { printf 'owed\t%s\t%s\n' "$(basename "$path" .lean)" "$theorem"; continue; }
      withdrawn "$path" "$theorem" || printf 'owed\t%s\t%s\n' "$(basename "$path" .lean)" "$theorem"
    done
}
export -f vouched copied rows
export signed here list
cut -f1,2 "$signed/all" | awk '!seen[$0]++' | tr '\t' '\n' | tr '\n' '\0' | xargs -0 -r -n 2 -P "$(fitting 1)" bash -c 'printf "signed\t%s\t%s\t%s\n" "$1" "$2" "$(vouched "$1" "$2")"' vouched
proof_files | while read -r path; do
  proof=$(basename "$path" .lean)
  if counts "$path" && [ -s "$verdicts/$proof.answer" ]; then sed -n "s/^private\t/private\t$proof\t/p" "$verdicts/$proof.answer"; fi
done
cat "$signed/authors"
created_lines
owed
