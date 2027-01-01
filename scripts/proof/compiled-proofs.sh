#!/usr/bin/env bash
# [PROOF-GUARD-MUTANTKIT] Every proof of the manifest faces MutantKit, from scratch: it breaks the shipped code in every way it knows, and
# each theorem has to notice. The work comes from manifest.txt on every run. No list of files that may stay out, no pass kept from another run.
#   compiled-proofs.sh --judge OSPREY [N/M | PROOF...]   judges every proof file, one share of them, or these. target/proof/mutantkit gets for
#                      each PROOF.log (all that MutantKit said) and PROOF.answer (what each theorem says and speaks of)
#   compiled-proofs.sh --list [N/M]     the proof files of a share
#   compiled-proofs.sh --verdict        after every share: names what does not count and why, and fails when a proof that counts is refused or
#                      undecided, lacks two good signatures (check-signatures.sh), or when MutantKit did not judge a file
#   compiled-proofs.sh --build FOLDER   the newest MutantKit's judge of proofs [PROOF-GUARD-LATEST]
#   compiled-proofs.sh --shipped OSPREY IR_LEAN GATE...  the code that the proofs of compiled-proofs.txt are about: for each of its lines the shipped
#                      code, compiled, and its IR translated to Lean, in target/proof/compiled/GATE. Code that cannot be translated
#                      leaves the reason in emitted/untranslated, and its proofs fail with it.
# A proof file counts until its first lines say that it doesn't [PROOF-GUARD-KIND]. No other document may call that one proved.
# MUTANTKIT is the folder that --build filled. Other scripts source this one for the helpers at its top.
set -euo pipefail
root=${PROOF_ROOT:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tools="$root/src/toolchain/benchmarks/proof/tools"
guard="$root/scripts/proof/proof-guard"
work="$root/target/proof/compiled"
verdicts="$root/target/proof/mutantkit"
gates="$root/scripts/proof/compiled-proofs.txt"
fakes="$guard/fakes"
kit=${MUTANTKIT:-/opt/mutantkit}
judge_repo=Nimblesite/mutantkit
translator=src/osprey/examples/proof/ir_lean
ELAN_TOOLCHAIN=$(cat "$tools/lean-toolchain")
export ELAN_TOOLCHAIN

# rows FILE: the lines of a list, each field without the spaces around it, joined by ` | `. No comments. Every list is read through this, so that no
# way of writing a line hides it.
rows() { awk -F'|' '/^[ \t]*(#|$)/ { next } { line = ""; for (i = 1; i <= NF; i++) { gsub(/^[ \t\r]+|[ \t\r]+$/, "", $i); line = line (i > 1 ? " | " : "") $i } print line }' "$1"; }

# proof_files: the path of every proof file in the manifest that is held against code. One held against a document counts for nothing, and says so itself.
proof_files() { rows "$guard/manifest.txt" | awk -F' [|] ' '$2 == "proof" && $3 !~ /\.md$/ { print $1 }'; }

# path_of PROOF FIELD: that field of the proof file's line in the manifest: 1 its path, 3 what it is held against. No two proof files share a name (alike).
path_of() { rows "$guard/manifest.txt" | awk -F' [|] ' -v proof="/$1.lean" -v field="$2" '$2 == "proof" && substr("/" $1, length($1) + 2 - length(proof)) == proof && !seen++ { print $field }'; }

# alike: each file name that two proof files have. MutantKit and the signatures know a proof by its name.
alike() { proof_files | sed 's|.*/||' | sort | uniq -d; }

# module_file MODULE: the file of a module of ours; empty for one of Lean's.
module_file() {
  local file=${1//.//}.lean
  if [ -f "$tools/$file" ]; then echo "${tools#"$root/"}/$file"; return; fi
  rows "$guard/manifest.txt" | awk -F' [|] ' -v file="/$file" '($2 == "source" || $2 == "lemmas") && substr($1, length($1) - length(file) + 1) == file && !seen++ { print $1 }'
}

# stands_on FILE: `module=file` for everything of ours that a file imports, each after what it imports itself.
stands_on() {
  local import file
  while read -r import; do
    file=$(module_file "$import")
    if [ -z "$file" ] || [[ " ${reached:-} " == *" $import "* ]]; then continue; fi
    reached="${reached:-} $import"
    stands_on "$root/$file"
    echo "$import=$root/$file"
  done < <(sed -nE 's/^(public )?import +([^ ]+).*/\2/p' "$1")
}

# counts FILE: whether a proof file claims to count [PROOF-GUARD-KIND].
uncounted='FOR EXPLANATORY VALUE ONLY|CONSTRUCTED, NOT YET PROVEN|IR PROOF, NOT COUNTED YET'
counts() { ! head -10 "$root/$1" | grep -E "$uncounted" > /dev/null; }
counted_file() { counts "$(path_of "$1" 1)"; }
# noted FILE: the last name of each theorem of a proof file whose own comment says that it does not count. Two theorems of one name have to say it both.
noted() {
  awk -v note="$uncounted" 'BEGIN { RS = "\001" }
    # past_comment: takes the comment that `rest` starts with off it, those inside it included.
    function past_comment(  deep, all, two) { do { two = substr(rest, 1, 2); if (two == "/-") deep++; else if (two == "-/") deep--
        else two = substr(rest, 1, 1); all = all two; rest = substr(rest, length(two) + 1) } while (deep && rest != ""); return all }
    { rest = $0; doc = ""
      while (match(rest, /\/-|--|theorem[ \n]+[^ ({:\[\n]+/)) {
        before = substr(rest, 1, RSTART - 1); found = substr(rest, RSTART, RLENGTH); rest = substr(rest, RSTART)
        gsub(/@\[[^]]*\]|private|protected|[ \t\r\n]/, "", before); if (before != "") doc = ""
        if (found == "--") { sub(/^[^\n]*/, "", rest); continue }
        if (found == "/-") { plain = substr(rest, 1, 3) != "/--"; text = past_comment(); if (!plain) doc = text; continue }
        sub(/.*[ .\n]/, "", found); all[found]; if (doc !~ note) not_said[found]; doc = ""; rest = substr(rest, RLENGTH + 1) } }
    END { for (one in all) if (!(one in not_said)) print one }' "$root/$1"
}

# fitting GIGABYTES: how many checks that each take so much memory this machine has room for, and never more than its cores.
fitting() {
  local cores fit
  cores=$(getconf _NPROCESSORS_ONLN)
  fit=$(awk -v each="$1" '/^MemAvailable:/ { print int($2 / 1000000 / each) }' /proc/meminfo 2> /dev/null || true)
  [ "${fit:-$cores}" -ge 1 ] || fit=1
  echo $((${fit:-$cores} < cores ? ${fit:-$cores} : cores))
}

# emit OSPREY OUT PROGRAM MEMORY [wasm32]: the IR a compiler makes of an Osprey program, for this machine or for wasm32. TREE is a broken copy to take it from.
emit() { "$1" "${TREE:-$root}/$3" --llvm "--memory=$4" "--target=${5:-native}" > "$2"; }

# fingerprint: one hash of the files that stdin names, of what each holds and of where it is [PROOF-GUARD-MACHINE].
fingerprint() { sort -u | while read -r file; do echo "$file $(git hash-object --no-filters "$root/$file")"; done | git hash-object --stdin; }

# gate_of PROOF: the line of compiled-proofs.txt that holds a proof about compiled code; empty for one about a Lean source.
gate_of() { rows "$gates" | awk -F' [|] ' -v proof="$1" '{ n = split($5, one, " "); for (i = 1; i <= n; i++) if (one[i] == proof && !seen++) print $1 "\t" $2 }'; }

# why LOG: the first complaint in it, on one line.
why() { (grep -m1 -E 'error|REFUSED|FAILED' "$1" || tail -1 "$1") | sed "s|$root/||g"; }

[ "${BASH_SOURCE[0]}" = "$0" ] || return 0
source "$here/release-ir.sh"
source "$here/ir-import.sh"
ir_lean=${IR_LEAN_BIN:-$work/ir_lean} mlir_bin=${MLIR_BIN:-}

# build FOLDER: the newest release of MutantKit, looked up on every run: its archive for this machine, checked by its SHA-256. Never its source. No lookup,
# no archive, a wrong checksum or a release older than 0.5.0, the first that judges proofs: no MutantKit, and the run fails.
build() {
  local folder from tag platform commit
  mkdir -p "$1"
  folder=$(cd "$1" && pwd) from=$(mktemp -d) platform=$(uname -s | tr '[:upper:]' '[:lower:]')-$(uname -m)
  # shellcheck disable=SC2064 # the folder of now
  trap "rm -rf '$from'" EXIT
  tag=$(gh api "repos/$judge_repo/releases/latest" --jq .tag_name) || { echo "compiled-proofs: nobody can tell which MutantKit is the newest" >&2; exit 1; }
  [[ $tag =~ ^v[0-9]+[.][0-9]+[.][0-9]+$ ]] || { echo "compiled-proofs: '$tag' is no release of MutantKit" >&2; exit 1; }
  printf 'v0.5.0\n%s\n' "$tag" | sort -VC || { echo "compiled-proofs: MutantKit $tag does not judge proofs yet" >&2; exit 1; }
  commit=$(git ls-remote "https://github.com/$judge_repo" "refs/tags/$tag" "refs/tags/$tag^{}" | tail -1 | cut -f1)
  [ -n "$commit" ] || { echo "compiled-proofs: nobody can tell which commit MutantKit $tag is" >&2; exit 1; }
  gh release download "$tag" --repo "$judge_repo" --dir "$from" --pattern "mutantkit-crush-*-$platform.tar.gz" --pattern "mutantkit-crush-*-$platform.tar.gz.sha256" ||
    { echo "compiled-proofs: MutantKit $tag has no released judge of proofs for $platform" >&2; exit 1; }
  (cd "$from" && sha256sum --strict -c ./*.sha256) || { echo "compiled-proofs: MutantKit $tag is not what its checksum says" >&2; exit 1; }
  tar -xzf "$from/mutantkit-crush-${tag#v}-$platform.tar.gz" -C "$folder" --strip-components=1
  echo "$commit" > "$folder/COMMIT"
  echo "MutantKit $tag, commit $commit. The newest release is $tag."
}

# field GATE NUMBER: one field of a gate's line.
field() { awk -F' [|] ' -v gate="$1" -v number="$2" '$1 == gate {print $number; found = 1} END {exit !found}' "$gates"; }

# compiled SUBJECT FOLDER: the shipped IR, whole, in shipped.ll.
compiled() {
  local subject=$1 out=$2 words
  read -ra words <<< "$subject"
  if [[ ${words[0]} == bin/* ]]; then
    subject_ir "$out/shipped.ll" "$subject" "${TREE:-$root}"
  else
    emit "$osprey" "$out/shipped.ll" "${words[@]}"
  fi
}

# translate IR FOLDER MODULE FUNCTION...: the Lean of these functions of an IR module.
translate() {
  local ir=$1 dir=$2 module=$3
  shift 3
  mkdir -p "$dir"
  import_ir "$ir" "$dir/ir.mlir" || return 1
  "$ir_lean" "$dir/ir.mlir" "$module" "$@" > "$dir/$module.lean" || return 1
  ! grep -m1 'IR-LEAN-FAILED\|REFUSED' "$dir/$module.lean" >&2
}

# subject GATE IR FOLDER: the functions of the gate that the IR defines, translated. The others are not in what ships.
subject() {
  local gate=$1 ir=$2 dir=$3 module functions name held=()
  module=$(field "$gate" 2)
  read -ra functions <<< "$(field "$gate" 4)"
  if [[ $(field "$gate" 3) != bin/* ]]; then translate "$ir" "$dir" "$module" "${functions[@]}"; return; fi
  mkdir -p "$dir"
  for name in "${functions[@]}"; do
    if grep -qE "^define .*@$name\(" "$ir"; then held+=("--func=$name"); else echo "$name"; fi
  done > "$dir/absent"
  [ ${#held[@]} -gt 0 ] || { echo "none of its functions is in the release build: each is inlined away" >&2; return 1; }
  # What may alias, and how long a slot of the stack is used, are hints: neither changes an answer [IR-LEAN-POISON].
  "${mlir_bin:?MLIR_BIN is not set}/llvm-extract" -S "${held[@]}" "$ir" \
    | sed -E '/call void @llvm\.lifetime\.(start|end)\./d; s/, !tbaa(\.struct)? ![0-9]+//' > "$dir/subject.ll"
  translate "$dir/subject.ll" "$dir" "$module" --allow-declared
}

# shipped GATE: the shipped code of a gate, compiled and translated, in the gate's folder.
shipped() {
  local out="$work/$1" module
  module=$(field "$1" 2)
  rm -rf "${work:?}/$1"
  mkdir -p "$out/emitted"
  compiled "$(field "$1" 3)" "$out" || exit 1
  if ! subject "$1" "$out/shipped.ll" "$out/emitted" > "$out/translated.log" 2>&1; then
    why "$out/translated.log" > "$out/emitted/untranslated"
    return
  fi
}

# program PATH: the files of ours that an Osprey program is made of. A project lists them itself, wherever they are, so the compiler is asked. A file that
# it made of a Lean file stands for that one.
program() {
  local files file
  if [ -d "$root/$1" ]; then
    files=$("$osprey" "$root/$1" --source-graph | jq -r '.sources[]' | sed "s#^$root/##; s#/[.]osprey/math/#/#; s#[.]lean[.]osp[a-z]*\$#.lean#") || return 1
    files="$1/osprey.toml"$'\n'"$files"
  else files=$1; fi
  while read -r file; do
    git -C "$root" ls-files --error-unmatch -- "$file" || { echo "nobody can tell who wrote $file, which $1 is made of" >&2; return 1; }
  done <<< "$files"
}

# object_sources OBJECT [windows]: the files of ours that hold the code of an object: every one that the compiler reads for it, as the compiler names
# them. A header that the build generates stands for the Lean file that it comes from [MATH-CODE-C].
object_sources() {
  local words read name cc=${OSPREY_PROOF_CLANG:-cc} folder=src/toolchain/compiler
  [ "${2:-}" != windows ] || cc=windows_cc
  read=$(runtime_object_command "$1") || return 1
  mapfile -t words <<< "$read"
  read=$(cd "$root/$folder" && "$cc" -MM "${words[@]}") || return 1
  # A file outside this repository, such as the settings that Apple's SDK brings, is none of ours.
  mapfile -t words < <(tr -s ' \\' '\n' <<< "$read" | grep -v ':$' | grep . | awk -v ours="$root/" '!/^\// || index($0, ours) == 1')
  git -C "$root/$folder" ls-files --full-name -- "${words[@]}" || return 1
  while read -r name; do
    [ -n "$name" ] || continue
    read="${name%.h}" read="${read%_gen}.lean"
    git -C "$root" ls-files --error-unmatch -- "$read" || { echo "nothing says what $name is generated from" >&2; return 1; }
  done < <(git -C "$root/$folder" ls-files --full-name --others -- "${words[@]}")
}

# sources SUBJECT: the files of ours that hold the code of a gate. Who wrote on one of them can't sign, and a signer's break changes these and nothing else.
sources() {
  local words files
  read -ra words <<< "$1"
  if [[ ${words[0]} == bin/* ]]; then files=$(object_sources "${words[@]}"); else files=$(program "${words[0]}"); fi || return 1
  sort -u <<< "$files"
}

# rebroken GATE PATCH FOLDER PROOF: the code of a gate once more, from sources with a signer's patch, compiled by the same command and translated. Fails with the reason.
rebroken() {
  local gate=$1 patch=$2 out=$3 subject changed file files runtime=src/toolchain/compiler/runtime
  subject=$(field "$gate" 3)
  mkdir -p "$out/tree" "$out/emitted"
  changed=$(git -C "$root" apply --numstat "$root/$patch" 2> /dev/null | cut -f3)
  files=$(cat "$verdicts/$4.signed/sources")
  if [ -z "$changed" ] || grep -vxFf <(echo "$files") <<< "$changed" > /dev/null; then echo "its break has to apply to the code and to nothing else: ${files//$'\n'/ }"; return 1; fi
  { echo "$files"; [[ $subject != bin/* ]] || (cd "$root" && printf '%s\n' "$runtime"/*.[ch]); } | while read -r file; do
    mkdir -p "$out/tree/$(dirname "$file")"
    cp "$root/$file" "$out/tree/$file"
  done
  (cd "$out/tree" && patch -sp1 -F0 < "$root/$patch") > "$out/log" 2>&1 || { echo "its break does not apply to the code as it is"; return 1; }
  while read -r file; do
    [[ $file != *.lean ]] || make -s --no-print-directory -C "$root" _runtime_header FROM="$out/tree/$file" >> "$out/log" 2>&1 || { echo "the broken $file gives no C: $(why "$out/log")"; return 1; }
  done <<< "$changed"
  (TREE="$out/tree"; compiled "$subject" "$out") >> "$out/log" 2>&1 || { echo "the broken code does not compile"; return 1; }
  (subject "$gate" "$out/shipped.ll" "$out/emitted") >> "$out/log" 2>&1 || { echo "the broken code cannot be translated: $(why "$out/log")"; return 1; }
}

# signed_patch PROOF GATE MODULE PATCH: compile and translate one signer's patch in isolation.
signed_patch() {
  local proof=$1 gate=$2 module=$3 patch=$4 out="$verdicts/$1.signed" name said
  name=$(basename "$patch" .patch)
  [ "$patch" = "scripts/proof/proof-guard/signed-breaks/$name.patch" ] && [ -f "$root/$patch" ] || return 0
  if said=$(rebroken "$gate" "$patch" "$work/signed-code/$proof/$name" "$proof"); then cp "$work/signed-code/$proof/$name/emitted/$module.lean" "$out/$name.lean"; else echo "$said" > "$out/$name.why"; fi
}

# signed_code PROOF: what check-signatures.sh needs of a proof about compiled code, in PROOF.signed, while the compiler is at hand: `sources`, the files that
# hold the code, `translator`, those of the translator, and for each patch NAME.patch that a signature brings NAME.lean, the broken code translated, or NAME.why.
signed_code() {
  local gate patch out="$verdicts/$1.signed" module patches=()
  gate=$(gate_of "$1") module=${gate#*$'\t'} gate=${gate%%$'\t'*}
  [ -n "$gate" ] || return 0
  mkdir -p "$out"
  if ! sources "$(field "$gate" 3)" > "$out/sources" || ! program "$translator" > "$out/translator"; then
    rm -f "$out/sources"
    echo "compiled-proofs: nobody can tell which files the code of $1 comes from, so nobody can sign it" >&2
    return 0
  fi
  while read -r patch; do [ -n "$patch" ] && patches+=("$patch"); done < <(rows "$guard/signatures.txt" | awk -F' [|] ' -v proof="$(path_of "$1" 1)#" 'index($1, proof) == 1 { print $6; sub(/^lazy: */, "", $8); sub(/ .*/, "", $8); print $8 }' | sort -u)
  [ ${#patches[@]} -eq 0 ] || printf '%s\n' "${patches[@]}" | xargs -P "$(fitting 2)" -I{} bash "$0" --signed-patch "$osprey" "$ir_lean" "$1" "$gate" "$module" {}
}

# listed [N/M]: the file that takes longest goes first, each to the share with the least work so far.
listed() {
  local part=${1:-1/1} path
  proof_files | while read -r path; do basename "$path" .lean; done | { cat "$guard/seconds.txt" 2> /dev/null || true; echo files; cat; } | awk '
    /^#/ { next } $1 == "files" && NF == 1 { files = 1; next } !files { took[$1] = $2; next } { print $1 "\t" ($1 in took ? took[$1] : 200) }' |
    sort -t$'\t' -k2,2nr -k1,1 | awk -F'\t' -v part="${part%/*}" -v parts="${part#*/}" '
    { least = 1; for (i = 2; i <= parts; i++) if (load[i] < load[least]) least = i
      load[least] += $2; if (least == part) print $1 }'
}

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

# planted ROWS: the same line for each fake that list.txt has judged with a proof of these rows [PROOF-GUARD-PLANTED].
planted() {
  [ -f "$fakes/list.txt" ] || return 0
  rows "$fakes/list.txt" | awk -F' [|] ' '!seen[$1]++ { print $1 "\t" $2 }' |
    awk -F'\t' -v OFS='\t' -v folder="$fakes" 'NR == FNR { row[$1] = $3 OFS $4; next } $2 in row { print $1, folder "/" $1 ".lean", row[$2] }' "$1" -
}

judge() {
  local osprey=$1 proofs compiled
  shift
  if [ $# -eq 0 ] || [[ $1 == */* ]]; then mapfile -t proofs < <(listed "${1:-}"); else proofs=("$@"); fi
  [ ${#proofs[@]} -gt 0 ] || { echo "mutantkit: no proof to judge" >&2; exit 1; }
  [ -x "$kit/judge-list.sh" ] || { echo "mutantkit: $kit/judge-list.sh is not there: bash scripts/proof/compiled-proofs.sh --build target/proof/kit" >&2; exit 1; }
  rm -rf "${verdicts:?}"
  mkdir -p "$verdicts" "$work"
  mapfile -t compiled < <(for proof in "${proofs[@]}"; do gate_of "$proof" | cut -f1; done | sort -u)
  if [ ${#compiled[@]} -gt 0 ]; then
    # Only CI brings one, built from this commit. One that an earlier run left may be of an older translator.
    [ -n "${IR_LEAN_BIN:-}" ] && [ -x "$ir_lean" ] || "$osprey" "$root/$translator" --compile --quiet --no-warnings -o "$ir_lean"
    bash "$0" --shipped "$osprey" "$ir_lean" "${compiled[@]}"
  fi
  rm -rf "${work:?}/signed-code"
  printf '%s\n' "${proofs[@]}" | xargs -P "$(fitting 3)" -I{} bash "$0" --signed "$osprey" "$ir_lean" {}
  for proof in "${proofs[@]}"; do row "$proof"; done > "$work/rows"
  planted "$work/rows" > "$work/planted"
  cat "$work/planted" >> "$work/rows"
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

# restates PROOF THEOREM: whether MutantKit found that unfolding the code alone proves it: it agrees with whatever mistake the code makes [PROOF-GUARD-RESTATES].
restates() { grep -qxF "restates"$'\t'"$2"$'\t' "$verdicts/$1.answer" 2> /dev/null; }

# a_step PROOF THEOREM: whether it is private, so that nobody counts it and nobody signs it.
a_step() { awk -F'\t' -v proof="$1" -v t="$2" '$1 == "private" && $2 == proof && $3 == t { found = 1 } END { exit !found }' "$work/signed"; }

verdict() {
  local proof path file_counts counts failed=0 judged=0 counted=0 passed=0 why
  mkdir -p "$work"
  bash "$here/check-signatures.sh" > "$work/signed" || { echo "::error::the signatures were not checked"; exit 1; }
  while IFS=$'\t' read -r _ path why; do
    echo "::error::authors.txt leaves out $why, who wrote on $path"
    failed=1
  done < <(grep '^authors' "$work/signed" || true)
  while IFS=$'\t' read -r _ _ why; do
    echo "::error::$why"
    failed=1
  done < <(grep '^session' "$work/signed" || true)
  while read -r proof; do
    echo "::error::two proof files are called $proof, so nobody can tell which one a verdict is about"
    failed=1
  done < <(alike)
  while read -r path; do
    ! counts "$path" || { echo "::error::$path is held against a document, so it says nothing about code, and its first lines do not say that it does not count"; failed=1; }
  done < <(rows "$guard/manifest.txt" | awk -F' [|] ' '$2 == "proof" && $3 ~ /\.md$/ && $1 ~ /\.lean$/ { print $1 }')
  : > "$work/counted"
  printf '%-28s %-46s %7s %7s  %-9s %s\n' FILE THEOREM BREAKS CAUGHT SMALL VERDICT
  while read -r proof; do
    said "$proof" > "$work/said"
    if [ ! -s "$work/said" ]; then echo "::error::MutantKit gave no verdict on $proof"; failed=1; continue; fi
    judged=$((judged + 1))
    file_counts=no
    ! counted_file "$proof" || file_counts=yes
    noted "$(path_of "$proof" 1)" > "$work/noted"
    while IFS=$'\t' read -r theorem made caught answer small; do
      why="" counts=$file_counts
      ! grep -qxF -- "${theorem##*.}" "$work/noted" || counts=no
      if [ "$answer" = "lemma, names no code" ]; then answer="a step, it names no code"
      elif [ "$counts" = yes ] && [[ $answer == "it leaves the code a choice"* ]] && a_step "$proof" "$theorem"; then answer="a step, it counts for nothing"
      elif [ "$answer" != pass ] || [ "$made" = 0 ] || [ "$made" != "$caught" ]; then why="$answer"
      elif ! a_step "$proof" "$theorem" && restates "$proof" "$theorem"; then why="it only repeats the code"
      elif [ "$counts" = yes ] && a_step "$proof" "$theorem"; then answer="pass, a step"
      elif [ "$counts" = yes ]; then
        why=$(holds "$proof" "$theorem")
        if [ -z "$why" ]; then answer="COUNTS"; counted=$((counted + 1)); printf 'owed\t%s\t%s\n' "$proof" "$theorem" >> "$work/counted"; fi
      fi
      if [ -n "$why" ] && [ "$counts" = yes ]; then echo "::error::$proof counts, and its ${theorem##*.} does not hold up: $why"; failed=1; fi
      if [ "$answer" = pass ] && [ "$counts" = no ]; then passed=$((passed + 1)); answer="pass, not counted yet"; fi
      printf '%-28s %-46s %7s %7s  %-9s %s\n' "$proof" "${theorem##*.}" "$made" "$caught" "${small:--}" "${why:+does not count: }${why:-$answer}"
    done < "$work/said"
  done < <(listed)
  echo "MutantKit judged $judged of $(listed | wc -l) proof files. $counted theorems count: it passes them, and two agents have signed. $passed more pass it and wait for that."
  while IFS=$'\t' read -r _ proof why; do
    echo "::error::two agents signed ${why##*.} of $proof, and it left the count without two agents withdrawing it, each with a line \`# withdrawn: $why: why\` of their own in signatures.txt"
    failed=1
  done < <(grep '^owed' "$work/signed" | grep -vxFf "$work/counted" || true)
  [ "$counted" -gt 0 ] || { echo "::error::no theorem counts, so this run showed nothing"; failed=1; }
  [ "$failed" = 0 ] || exit 1
}

case "${1:-}" in
  --judge) judge "${@:2}" ;;
  --list) listed "${2:-}" ;;
  --verdict) verdict ;;
  --build) build "$2" ;;
  --one) osprey=$2 ir_lean=$3; shipped "$4" ;;
  --signed) osprey=$2 ir_lean=$3; signed_code "$4" ;;
  --signed-patch) osprey=$2 ir_lean=$3; signed_patch "$4" "$5" "$6" "$7" ;;
  --shipped)
    osprey=$2 ir_lean=$3
    shift 3
    printf '%s\n' "$@" | xargs -P "$(fitting 3)" -I{} bash "$0" --one "$osprey" "$ir_lean" {} ;;
  *) sed -n '2,16s/^# *//p' "$0" >&2; exit 2 ;;
esac
