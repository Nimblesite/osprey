#!/usr/bin/env bash
# [PROOF-GUARD] Fails the build on a fake proof. The same script sits in every Nimblesite repository.
#
# 1. Every proof file (Lean, SMT, TLA+, Dafny, Muro, Why3, Coq) has a line in proof-guard/manifest.txt,
#    `path | kind | evidence | runner`, that says what ties it to the code users run:
#      source         Lean that IS shipped code, built into the product from this very file. Evidence: a file that uses it.
#      proof          theorems. It is EXPLANATORY until the score tool promotes them, one by one, from zero, on every run
#                     (`proof-coverage kinds`) [PROOF-GUARD-KIND]. Nobody types in that a proof is correct by construction or
#                     about real code. Evidence is what they are held against: a `source` file, the script that emits IR of
#                     shipped code, or, for a file that is held against nothing, the document that shows it. That one says
#                     `FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION` in its first lines, as its document
#                     does, and has no runner: no make, shell or workflow file names it.
#      replays        a model whose answers are compared with the shipped function's. Evidence: `table;test`: the table the
#                     model prints and the test that reads it (a make, shell or workflow file must name the table too: the
#                     diff). Or `script`: a script that runs the model with `lean --run` and compares what it prints; or
#                     `script;Printer.lean`, when another file prints the model's answers.
#      lemmas         a library file: definitions and lemmas that proofs of shipped code stand on. Evidence: its Lean module
#                     name. Its theorems prove nothing about shipped code by themselves, so no document may cite it, and
#                     `proof-guard.sh --used` fails for one that no proof of a tied file rests on.
#      kani           a file of Kani harnesses inside a shipped crate. Evidence: that crate's Cargo.toml.
#      unfinished     like `kani`, but Kani has not finished one harness in it. No document may cite it as a proof.
#      tool           a Lean program or build file. It holds no theorem, and no proof imports it.
#      fixture        test input, not a proof about this repository. Evidence: the test that names it or its folder.
#      condemned      tied to nothing and waiting for deletion. Evidence: why it still exists. Runner: the date (YYYY-MM-DD)
#                     after which the build fails. No document may cite it.
#    Generate shipped code from its Lean wherever that is possible, and tie the theorem to it where it is not. What is worth
#    keeping as documentation stays explanatory; delete the rest. Calling a file "a model" is not a tie. Only Lean and Kani
#    files can be tied, because they are the only ones a tool here can question.
# 2. CI runs each one: the runner (a make target or a script) exists, a workflow names it, and it calls
#    `proof-guard.sh --audit RUNNER [emitted module…]` with the compiled modules on LEAN_PATH. That audits every line of the
#    manifest with that runner: proof-guard/Audit.lean asks Lean what each theorem rests on, whether it is about the shipped
#    code, and whether it still holds with that code taken away; `cargo kani list` says which files hold harnesses. After the
#    last audit CI runs `proof-guard.sh --used`: the audits write down which library lemmas each proof rests on, and one that
#    none of them needs is a proof about a stand-in.
# 3. A line of a document that says proved, theorem, formally verified, machine-checked or the like names the tied proof file
#    behind it, by a path that no other file ends with, or proof-guard/allow.txt says why it is no claim. Naming an
#    `unfinished` or `condemned` file as well does not do. A plain "proves", "verifies" or "verified" counts beside a
#    prover's name.
# 4. What shipped code owes is written down in proof-guard/owed.txt, `name | shipped file | what it has to keep`, and
#    proof-guard/evidence.txt answers each line with a proof, or with a test and the break of shipped code that makes it fail
#    (proof-guard-tested.sh). `proof-guard.sh --missing` fails while one has no answer, and a workflow runs it: the build stays
#    red until the answer exists. A repository that owes nothing has no such file.
#
# Usage: proof-guard.sh [--audit RUNNER [module…] | --used [folder] | --missing | --list]
# PROOF_GUARD_ROOT, PROOF_GUARD_CONFIG and PROOF_GUARD_TODAY override the repository, the lists and the date.
# PROOF_GUARD_LEMMAS is the folder the audits write their lemmas to and `--used` reads (default: target/proof-guard).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=${PROOF_GUARD_ROOT:-$(git -C "$here" rev-parse --show-toplevel 2>/dev/null || dirname "$here")}
config=${PROOF_GUARD_CONFIG:-$here/proof-guard}
# [PROOF-GUARD-CONTAINED] Whatever a file runs while this compiles it, it can't write here.
contained=$here/asked/lean
today=${PROOF_GUARD_TODAY:-$(date -u +%Y-%m-%d)}
manifest=$config/manifest.txt
lists=$(basename "$config")
[ -f "$manifest" ] || { echo "proof-guard: $manifest is missing"; exit 1; }
[ -f "$config/allow.txt" ] || { echo "proof-guard: $config/allow.txt is missing"; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trim() { printf '%s' "$1" | sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//'; }
# fields FILE N: the first N fields of each line, no spaces around them, no comments.
fields() { awk -F'|' -v n="$2" '/^[ \t]*(#|$)/ { next } { for (i = 1; i <= n; i++) { f = $i; gsub(/^[ \t]+|[ \t]+$/, "", f); printf "%s%s", f, i < n ? "|" : "\n" } }' "$1"; }
count() { wc -l < "$1" | tr -d ' '; }
entries=$work/entries
# What a proof is held against follows from its evidence. That only says how to question it, never what it is.
fields "$manifest" 4 | awk -F'|' 'BEGIN { OFS = "|" } $2 == "proof" { $2 = $3 ~ /\.lean$/ ? "proves-source" : $3 ~ /\.md$/ ? "explains" : "proves-ir" } { print }' > "$entries"
typed=$(fields "$manifest" 2 | awk -F'|' '$2 ~ /^(proves-source|proves-ir|explains)$/ { print $1 }')
[ -z "$typed" ] || { echo "proof-guard: nobody types in what a proof is, so write 'proof' in $lists/manifest.txt and let the score tool promote it: $typed"; exit 1; }
owed=$work/owed
due=0
if [ -f "$config/owed.txt" ]; then
  due=$(fields "$config/owed.txt" 1 | grep -c .) || true
  PROOF_GUARD_ROOT=$root PROOF_GUARD_CONFIG=$config bash "$here/proof-guard-tested.sh" > "$owed" || { cat "$owed"; exit 1; }
fi
[ -f "$owed" ] || : > "$owed"
# How the lines that have an answer are answered. A test is never counted as a proof.
answers() {
  [ -f "$config/evidence.txt" ] || { echo "0 of $due proved, 0 tested"; return; }
  fields "$config/evidence.txt" 2 | awk -F'|' -v due="$due" '{ if ($2 == "proved") p[$1] = 1; else t[$1] = 1 }
    END { for (n in p) proved++; for (n in t) if (!(n in p)) tested++; print proved + 0 " of " due " proved, " tested + 0 " tested" }'
}
kind_of() { awk -F'|' -v want="$1" '$1 == want { print $2; exit }' "$entries"; }
# The library's modules, by the names the manifest gives them, for one runner or for all.
library() { awk -F'|' -v runner="${1:-}" '$2 == "lemmas" { called = $4; sub(/.* /, "", called); if (runner == "" || called == runner) print $3 }' "$entries" | paste -sd, -; }
# Every Lean name the files of these kinds could have: a/B.lean is B or a.B.
names_of() {
  awk -F'|' -v kinds=" $1 " 'index(kinds, " " $2 " ") && $1 ~ /\.lean$/ {
    path = $1; sub(/\.lean$/, "", path); name = ""
    for (i = split(path, part, "/"); i > 0; i--) { name = part[i] (name == "" ? "" : "." name); print name } }' "$entries" | paste -sd, -
}
# The Lean name of a file's module.
module() {
  local name
  name=$(basename "$1" .lean)
  case "$name" in *.*) echo "«$name»" ;; *) echo "$name" ;; esac
}

# kani CRATES FILES: Kani finds harnesses in each of these files, and in no file of these crates that the manifest leaves out.
kani() {
  local crate file found failed=0
  while IFS= read -r crate; do
    [ -n "$crate" ] || continue
    rm -f "$work/kani-list.json"
    # It writes its list, with paths from the root of the cargo workspace, to the folder it runs in. Kani's own compiler may
    # not know a lint the crate turns on, and a list needs none.
    if ! (cd "$work" && RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }--cap-lints=warn" cargo kani --manifest-path "$root/$crate" list --format json) > "$work/kani.log" 2>&1 || [ ! -f "$work/kani-list.json" ]; then
      cat "$work/kani.log"; echo "proof-guard: Kani could not list the harnesses of $crate"; return 1
    fi
    while IFS= read -r found; do
      for file in "$found" "$(dirname "$crate")/$found"; do [ ! -f "$root/$file" ] || echo "$file"; done | head -1
    done < <(sed -nE 's/^ +"([^"]+\.rs)": \[$/\1/p' "$work/kani-list.json") >> "$work/harnesses"
  done < <(printf '%s' "$1" | LC_ALL=C sort -u)
  while IFS= read -r file; do
    if grep -qxF -- "$file" "$work/harnesses"; then echo "proof-guard: $file holds Kani harnesses"
    else echo "proof-guard: $file holds no Kani harness"; failed=1; fi
  done < <(printf '%s' "$2")
  while IFS= read -r file; do
    case "$(kind_of "$file")" in kani | unfinished) ;; *) echo "proof-guard: $file holds Kani harnesses and has no 'kani' line in $lists/manifest.txt"; failed=1 ;; esac
  done < <(LC_ALL=C sort -u "$work/harnesses")
  return "$failed"
}

audit() {
  local wanted=$1 jobs=() sources="" crates="" harnessed="" path kind evidence runner job failed=0 library unfit mine printer
  local asked=() stood=()
  shift
  library=$(library); unfit=$(names_of 'tool fixture explains condemned'); mine=$(library "$wanted")
  [ -z "$library" ] || export PROOF_GUARD_LEMMAS="${PROOF_GUARD_LEMMAS:-$root/target/proof-guard}"
  [ -z "$mine" ] || jobs+=("lemmas::$mine::$unfit")
  while IFS='|' read -r path kind evidence runner; do
    [ "${runner##* }" = "$wanted" ] || continue
    case "$kind:$path" in proves-*:*.lean | replays:*.lean | source:*.lean) asked+=("$root/$path") ;; lemmas:*.lean) stood+=("$root/$path") ;; esac
    case "$kind" in
      proves-source) jobs+=("proves:$(module "$path"):$(module "$evidence"):$library:$unfit"); asked+=("$root/$evidence"); sources="$sources$evidence"$'\n' ;;
      proves-ir) jobs+=("proves:$(module "$path"):$(IFS=,; echo "$*"):$library:$unfit") ;;
      replays)
        case "$evidence" in *';'*.lean) printer=$(module "${evidence#*;}") ;; *) printer="" ;; esac
        jobs+=("replays:$(module "$path"):$printer:$library,$(names_of replays):$unfit") ;;
      tool) jobs+=("tool:$(module "$path"):")
        # What the program prints is its own business; what the compiler says matters when it fails.
        # It may import a tool on a line above its own.
        LEAN_PATH="${LEAN_PATH:-}${LEAN_PATH:+:}$work" "$contained" --root="$(dirname "$root/$path")" -o "$work/$(basename "$path" .lean).olean" "$root/$path" > "$work/tool.log" 2>&1 || { cat "$work/tool.log"; return 1; } ;;
      kani | unfinished) crates="$crates$evidence"$'\n'; harnessed="$harnessed$path"$'\n' ;;
    esac
  done < "$entries"
  while IFS= read -r evidence; do
    [ -n "$evidence" ] || continue
    # Proofs of one file can stand in several gates: the last of them has compiled all, and says what no theorem names.
    [ "$(awk -F'|' -v about="$evidence" '$2 == "proves-source" && $3 == about { last = $4 } END { n = split(last, word, " "); print word[n] }' "$entries")" = "$wanted" ] || continue
    jobs+=("covers:$(module "$evidence"):$(awk -F'|' -v about="$evidence" '$2 == "proves-source" && $3 == about { print $1 }' "$entries" | while IFS= read -r path; do module "$path"; done | paste -sd, -)")
  done < <(printf '%s' "$sources" | LC_ALL=C sort -u)
  # [PROOF-GUARD-COMPILES] The compiled modules keep no trace of code that ran while Lean compiled them, so the sources are
  # asked. The gate asked each one before it compiled it (asked/ask.sh). This asks again, about every file that the manifest gives it.
  if [ "${#asked[@]}" -gt 0 ] || [ "${#stood[@]}" -gt 0 ]; then
    # Lean keeps every environment it has imported, 1 to 3 GB for each file, so a few files go to one process.
    local -x LEAN_PATH="${LEAN_PATH:-}${LEAN_PATH:+:}$work"
    [ "${#asked[@]}" -eq 0 ] || printf '%s\0' "${asked[@]}" | xargs -0 -n 2 lean --run "$config/Compiles.lean" || failed=1
    [ "${#stood[@]}" -eq 0 ] || printf '%s\0' "${stood[@]}" | xargs -0 -n 2 lean --run "$config/Compiles.lean" --library || failed=1
  fi
  # One process each, because Lean keeps every library it has loaded in memory.
  for job in ${jobs[@]+"${jobs[@]}"}; do LEAN_PATH="${LEAN_PATH:-}${LEAN_PATH:+:}$work" lean --run "$config/Audit.lean" "$job" || failed=1; done
  [ -z "$crates" ] || kani "$crates" "$harnessed" || failed=1
  if [ "${#jobs[@]}" -gt 0 ]; then :
  elif [ -z "$crates" ]; then echo "proof-guard: no line of $lists/manifest.txt has the runner $wanted"; failed=1; fi
  return "$failed"
}
if [ "${1:-}" = --audit ]; then shift; audit "$@"; exit; fi

# used FOLDER: every library lemma is needed by a proof of shipped code, as the audits wrote it down.
used() {
  local folder=${1:-${PROOF_GUARD_LEMMAS:-$root/target/proof-guard}} path kind evidence runner reports=() silent=()
  while IFS='|' read -r path kind evidence runner; do
    case "$kind" in proves-source | proves-ir | replays) ;; *) continue ;; esac
    if [ -f "$folder/$(module "$path").lemmas" ]; then reports+=("$folder/$(module "$path").lemmas"); else silent+=("$path"); fi
  done < "$entries"
  if [ "${#reports[@]}" -eq 0 ]; then echo "proof-guard: no audit wrote its lemmas to $folder"; return 1; fi
  if ! awk -F'\t' -v library="$(library)" '
    BEGIN { modules = split(library, module, ","); for (i = 1; i <= modules; i++) asked[module[i]] = 1 }
    $1 == "module" { imported[$2] = 1; next }
    # A model that another model imports answers for its own theorems.
    $2 in asked { lemma = $3 " in " $2; held[lemma] = 1; if ($1 == "used") used[lemma] = 1 }
    END {
      for (i = modules; i > 0; i--) if (!(module[i] in imported)) { print "proof-guard: " module[i] " is a library no proof imports"; bad = 1 }
      for (lemma in held) { count++; if (!(lemma in used)) { print "proof-guard: " lemma " is used by no proof of shipped code: use it, or delete it"; bad = 1 } }
      if (!bad) print "proof-guard: proofs of shipped code use every one of the " count + 0 " library theorems"
      exit bad }' "${reports[@]}" > "$work/used"; then
    LC_ALL=C sort "$work/used"
    [ "${#silent[@]}" -eq 0 ] || echo "proof-guard: no lemmas were written down for ${silent[*]}"
    return 1
  fi
  cat "$work/used"
}
if [ "${1:-}" = --used ]; then shift; used "$@"; exit; fi

# missing: fails while shipped code owes something that nothing answers, and says what.
missing() {
  if [ "$due" -eq 0 ]; then echo "proof-guard: no proof is missing"; return 0; fi
  if [ ! -s "$owed" ]; then echo "proof-guard: nothing is missing: $(answers)"; return 0; fi
  echo "proof-guard: $(count "$owed") proofs are missing ($(answers)) [PROOF-GUARD-MISSING]"
  awk -F'|' '$2 != file { file = $2; print "  " file } { print "    - " $1 ": " $3 }' "$owed"
  echo "Answer each in $lists/evidence.txt with a proof, or with a test and the break of shipped code that makes it fail. Nothing else turns this green."
  return 1
}
if [ "${1:-}" = --missing ]; then missing; exit; fi

# list: every proof file under what it is about [PROOF-GUARD-KIND]. The other checks fail when one is not what it is listed as.
list() {
  local kind words
  while IFS='|' read -r kind words; do
    awk -F'|' -v kinds=" $kind " -v words="$words" 'index(kinds, " " $2 " ") { files[++n] = $1 }
      END { printf "%s: %d\n", words, n; for (i = 1; i <= n; i++) print "  " files[i] }' "$entries"
  done <<'EOF'
proves-source|Explanatory until the score tool passes them and two agents have signed them: held against the Lean that shipped code is generated from
proves-ir|Explanatory until the score tool passes them and two agents have signed them: held against the IR that one gate translates
kani|Shipped Rust: harnesses that Kani runs on it
replays|Tests: a model compared with the real thing, in no score
explains condemned unfinished|Explanatory or unfinished: about no real code, in no score and evidence for nothing
EOF
}
if [ "${1:-}" = --list ]; then list; exit; fi

cd "$root"
fail=$work/failures
: > "$fail"
say() { echo "$*" >> "$fail"; }
tracked() { git -c core.quotepath=off ls-files -co --exclude-standard -- "$@"; }
names() { [ -f "$1" ] && grep -qF -- "$2" "$1"; }
# A script or test may name a Lean file by its module, as a word of its own.
banner='FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION'
why_not='Why not yet: [^ ]'
# The notes of a proof file with a theorem that does not count, one for each kind of file [PROOF-GUARD-KIND].
uncounted='FOR EXPLANATORY VALUE ONLY|CONSTRUCTED, NOT YET PROVEN|IR PROOF, NOT COUNTED YET'
# ships_with FILE: the package an explanatory file stands in, when shipped code is built from the Lean files of that package.
ships_with() {
  local dir
  dir=$(dirname "$1")
  while [ "$dir" != . ] && [ "$dir" != / ]; do
    [ ! -f "$dir/osprey.toml" ] || echo "$1: an explanatory file stands in the package $dir, which is built from its Lean files: move it out"
    dir=$(dirname "$dir")
  done
}
# explains_problem FILE DOCUMENT RUNNER: why the file is not plain documentation, or nothing.
explains_problem() {
  local path=$1 document=$2 script
  head -10 "$path" | grep -F -- "$banner" > /dev/null || echo "$path: an explanatory file says '$banner' in its first 10 lines"
  { names_file "$document" "$path" && names "$document" "$banner"; } || echo "$path: '$document' must exist, name this file and say '$banner'"
  head -20 "$path" | grep -E -- "$why_not" > /dev/null || echo "$path: an explanatory file says 'Why not yet: ...' in its first 20 lines: what keeps the code from being generated from it, or its IR from being proved"
  [ -z "$3" ] || echo "$path: an explanatory file has no runner (got '$3')"
  ships_with "$path"
  while IFS= read -r script; do
    if names_file "$script" "$path"; then echo "$path only explains, and $script still runs it"; fi
  done < <(tracked "${makefiles[@]}" '*.sh' '*.mjs' '.github/workflows/*')
}
names_file() { names "$1" "$(basename "$2")" || { [ -f "$1" ] && [ "${2##*.}" = lean ] && grep -qwF -- "$(basename "$2" .lean)" "$1"; }; }
# matches PATTERN FILE…: one of the files holds the extended regular expression.
some_file() {
  local pattern=$1 skip=$2 file
  shift 2
  while IFS= read -r file; do
    if [ -f "$file" ] && [ "$file" != "$skip" ] && grep -qE -- "$pattern" "$file"; then return 0; fi
  done < <(tracked "$@")
  return 1
}
literal() { printf '%s' "$1" | sed 's/[][\\.*^$+?(){}|/]/\\&/g'; }
makefiles=('Makefile' 'GNUmakefile' '*.mk')
# Why CI does not question a proof through this runner, or nothing.
runner_problem() {
  local runner=$1 target=${1##* }
  if [ -z "$runner" ]; then echo "it names no runner"; return; fi
  case "$runner" in
    */*) [ -f "$target" ] || { echo "its runner '$runner' is no file"; return; }
      grep -qE -- 'proof-guard\.sh"? --audit' "$target" || { echo "its runner '$runner' never calls proof-guard.sh --audit"; return; } ;;
    *) some_file "^$(literal "$target"):" '' "${makefiles[@]}" || { echo "its runner '$runner' is no make target"; return; }
      some_file "proof-guard\\.sh\"? --audit $(literal "$target")([^A-Za-z0-9_-]|\$)" '' "${makefiles[@]}" || { echo "no make recipe runs 'proof-guard.sh --audit $target'"; return; } ;;
  esac
  some_file "$(literal "$runner")" '' '.github/workflows/*' || echo "no workflow names its runner '$runner'"
}

files=$work/files
tracked > "$files"
proofs=$work/proofs
tracked '*.lean' '*.lean.*' '*.smt2' '*.smt' '*.tla' '*.dfy' '*.muro' '*.mlw' '*.v' | LC_ALL=C sort -u > "$proofs"
# [PROOF-GUARD-WAITING] Definitions that code can still be generated from wait in one folder. They are in no list.
waiting='(^|/)proof/waiting/'
# Is the file's Lean code a real compile, with each module it imports built from the tracked proofs first?
# cheats FILE: text that proves nothing, sorry or a new axiom. Lean only warns on sorry, so the guard refuses it.
cheats() {
  grep -qE "(^|[^A-Za-z0-9_])sorry([^A-Za-z0-9_]|$)|^[[:space:]]*(axiom|opaque|unsafe|implemented_by|extern)[[:space:]]" "$1"
}
# compiles FILE: 0 when it compiles and its theorems rest on Lean's own axioms only; 1 when it does not compile; 2 when it proves nothing.
compiles() {
  local dir mod src name root=$PWD
  dir=$(mktemp -d) || return 1
  cheats "$1" && { rm -rf "$dir"; return 2; }
  for mod in $(sed -n 's/^import \([A-Za-z0-9_]*\)[[:space:]]*$/\1/p' "$1"); do
    src=$(grep -m1 -E "(^|/)$mod\.lean\$" "$proofs")
    [ -n "$src" ] || continue
    cheats "$root/$src" && { rm -rf "$dir"; return 2; }
    LEAN_PATH=$dir lean --run "$config/Compiles.lean" --library "$root/$src" >/dev/null 2>&1 || { rm -rf "$dir"; return 2; }
    cp "$root/$src" "$dir/$mod.lean" && (cd "$dir" && "$contained" -o "$mod.olean" "$mod.lean" >/dev/null 2>&1) || { rm -rf "$dir"; return 1; }
  done
  # Code that would run while the file compiles is looked for before the file is compiled [PROOF-GUARD-COMPILES].
  LEAN_PATH=$dir lean --run "$config/Compiles.lean" "$root/$1" >/dev/null 2>&1 || { rm -rf "$dir"; return 2; }
  # The module is compiled, then Lean's own audit reads the olean and checks each declaration again in the kernel.
  name=$(basename "$1" .lean)
  cp "$root/$1" "$dir/$name.lean"
  (cd "$dir" && LEAN_PATH=$dir "$contained" -o "$name.olean" "$name.lean" >/dev/null 2>&1) || { rm -rf "$dir"; return 1; }
  LEAN_PATH=$dir lean --run "$config/Audit.lean" "sound:$name:" >/dev/null 2>&1 || { rm -rf "$dir"; return 2; }
  rm -rf "$dir"
  return 0
}
# waiting_check FILE: the banner, a real target that generates nothing yet, and code that compiles.
waiting_check() {
  local file=$1 target token path fn
  head -10 "$file" | grep -qF "FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION" || say "$file waits to generate code, so its first ten lines have to say FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION"
  target=$(sed -n 's/^ *Would generate: \(.*\) -\/$/\1/p; s/^ *Would generate: \([^ ]*\)\( .*\)\?$/\1\2/p' "$file" | head -1)
  if [ -z "$target" ]; then say "$file waits to generate code, and never says which: write 'Would generate: <path>#<function>' or 'Would generate: NOT WRITTEN YET#<function>'"; return; fi
  if [[ $target == 'NOT WRITTEN YET#'* ]]; then
    fn=${target#NOT WRITTEN YET#}; fn=${fn%% *}
    [[ $fn =~ ^[A-Za-z_][A-Za-z0-9_]*$ ]] || say "$file: 'NOT WRITTEN YET#' must name one function, not '$target'"
  else
    token=${target%% *}; path=${token%%#*}; fn=${token#*#}
    if [ "$path" = "$token" ] || [ -z "$fn" ]; then say "$file: 'Would generate: $target' must be <path>#<function>, or NOT WRITTEN YET#<function>"; return; fi
    grep -qxF -- "$path" "$files" && [ -f "$path" ] || { say "$file: 'Would generate' names $path, which is not a tracked file"; return; }
    defined=$( { grep -nE "(^|[^A-Za-z0-9_])fn[[:space:]]+$fn[[:space:]]*[(<]|^[[:space:]]*[A-Za-z_][A-Za-z0-9_]*([[:space:]]+\**[A-Za-z_][A-Za-z0-9_]*)*[[:space:]]*\**$fn[[:space:]]*\(" "$path" || true; } | grep -vE "^[0-9]+:[[:space:]]*(//|/\*|\*|#|return|let|if|else|while|for|match|case|use|mod)" || true)
    [ -n "$defined" ] || { say "$file: $path has no definition of $fn, so there is nothing for $file to generate"; return; }
    if grep -lE "^[[:space:]]*(partial |noncomputable )?def $fn([^A-Za-z0-9_]|\$)" $(grep -vE "$waiting" "$proofs") >/dev/null 2>&1; then say "$file: $fn is already generated from a Lean definition, so it is not waiting: delete $file"; return; fi
  fi
  local compiled=0; compiles "$file" || compiled=$?
  [ "$compiled" -eq 0 ] || say "$file waits to generate code, and $( [ "$compiled" -eq 2 ] && echo 'proves nothing: its theorems rest on sorry, a non-standard axiom or a refusal by the kernel' || echo 'does not compile: lean rejects it' )"
}
while IFS= read -r file; do
  if [[ $file =~ $waiting ]]; then waiting_check "$file"
  elif [ -f "$file" ] && [ -z "$(kind_of "$file")" ]; then say "$file is a proof file with no line in $lists/manifest.txt: say what shipped code it is tied to, or delete it"; fi
done < "$proofs"
# [PROOF-GUARD-WAITING] No score reads the waiting folder or walks the proof folder above it. Only the score table counts its files, for display.
manifest_ok='^[0-9]+: *(///.*|pub const WAITING: &str = "src/toolchain/benchmarks/proof/waiting/";|pub fn waiting\(repo: &Path\) -> usize \{|let files = std::fs::read_dir\(repo\.join\(WAITING\)\);|\(Some\(path\), _, _\) if path\.starts_with\(WAITING\) => Err.*)$'
table_ok='^[0-9]+: *(use crate::manifest::\{waiting, PROVES_SOURCE\};|"In no score: waiting to generate code: \{\} files",|waiting\(repo\)|//.*)$'
while IFS= read -r file; do
  case "$file" in
    */osprey-proof-coverage/src/manifest.rs) reads=$(grep -nE 'waiting\(|WAITING|waiting/|"[^"]*waiting[^"]*"' "$file" | grep -vE "$manifest_ok" || true) ;;
    */osprey-proof-coverage/src/table.rs) reads=$(grep -nE 'waiting\(|WAITING|waiting/|"[^"]*waiting[^"]*"' "$file" | grep -vE "$table_ok" || true) ;;
    *) reads=$(grep -nE 'waiting\(|WAITING|waiting/|"[^"]*waiting[^"]*"' "$file" || true) ;;
  esac
  [ -z "$reads" ] || say "$file reads the waiting folder: no score may, and only the score table may count its files"
  grep -qE 'benchmarks/proof/?"' "$file" && say "$file walks the proof folder above the waiting folder: no score may"
done < <(tracked '*osprey-proof-coverage/src/*.rs' '*score*.sh')
dups=$(cut -d'|' -f1 "$entries" | LC_ALL=C sort | uniq -d | tr '\n' ' ')
[ -z "$dups" ] || say "$lists/manifest.txt lists a file twice: $dups"
tied=$work/tied
idle=$work/idle
condemned=$work/condemned
explained=$work/explained
libraries=$work/libraries
: > "$libraries"
: > "$tied"
: > "$idle"
: > "$condemned"
: > "$explained"
noted=$work/noted
: > "$noted"
while IFS='|' read -r path kind evidence runner; do
  if [[ $path =~ $waiting ]]; then say "$path waits to generate code, so $lists/manifest.txt may not list it: move it to the code it generates first"; continue; fi
  if ! grep -qxF -- "$path" "$files" || [ ! -f "$path" ]; then say "$lists/manifest.txt names $path, which is not a tracked file"; continue; fi
  case "$kind:$path" in
    source:*.lean | proves-source:*.lean | proves-ir:*.lean | replays:*.lean | lemmas:*.lean | tool:*.lean | kani:*.rs | unfinished:*.rs | fixture:* | explains:* | condemned:*) ;;
    source:* | proves-source:* | proves-ir:* | replays:* | lemmas:* | tool:* | kani:* | unfinished:*) say "$path: '$(sed -E 's/^(proves-source|proves-ir|explains)$/proof/' <<< "$kind")' is for Lean files (and 'kani' or 'unfinished' for Rust): nothing here can question any other proof"; continue ;;
    *) say "$path: unknown kind '$kind' (source, proof, replays, lemmas, kani, unfinished, tool, fixture, condemned)"; continue ;;
  esac
  case "$kind" in
    source) names "$evidence" "$(basename "$path" .lean)" || say "$path: '$evidence' never uses this file, so nothing shows it is shipped code" ;;
    proves-source) [ "$(kind_of "$evidence")" = source ] || say "$path: '$evidence' is not a 'source' line of the manifest, so these theorems are about no shipped code" ;;
    proves-ir) names_file "$evidence" "$path" || say "$path: '$evidence' must exist and name $(basename "$path"): the script that emits the IR and checks these theorems on it" ;;
    replays)
      table=${evidence%%;*}; replay=${evidence#*;}; printer=$path
      case "$evidence" in *';'*.lean) printer=$replay ;; esac
      if [ "$table" = "$evidence" ] || [ "$printer" != "$path" ]; then
        if [ ! -f "$printer" ] || ! names "$table" "$(basename "$printer")" || ! names "$table" '--run'; then
          say "$path: evidence must be 'table;test', two files that exist, or a script that runs $(basename "$printer") with lean --run and compares its answers (got '$evidence')"; continue; fi
        [ "${runner##* }" = "$table" ] || some_file "$(literal "$table")" '' "${makefiles[@]}" '.github/workflows/*' || say "$path: no make or workflow file runs $table, so nothing compares the model with the shipped code"
      elif [ ! -f "$table" ] || [ ! -f "$replay" ]; then say "$path: evidence must be 'table;test', two files that exist (got '$evidence')"; continue
      else
        names "$replay" "$(basename "$table")" || say "$path: $replay never reads $table, so nothing replays the model on the shipped code"
        some_file "$(literal "$(basename "$table")")" "$replay" "${makefiles[@]}" '*.sh' '.github/workflows/*' \
          || say "$path: no make, shell or workflow file regenerates $table from the model, so the table can drift from it"
      fi ;;
    lemmas)
      case "/$path" in */"$(tr . / <<< "$evidence")".lean) ;; *) say "$path: evidence must be the file's Lean module name (got '$evidence')" ;; esac
      echo "$path" >> "$libraries" ;;
    kani | unfinished)
      crate=$(dirname "$evidence")
      case "$evidence" in */Cargo.toml | Cargo.toml) [ -f "$evidence" ] || say "$path: $evidence does not exist" ;; *) say "$path: evidence must be the Cargo.toml of the shipped crate (got '$evidence')" ;; esac
      case "$path" in "$crate"/*) ;; *) [ "$crate" = . ] || say "$path is not inside the crate of $evidence" ;; esac ;;
    fixture) names_file "$evidence" "$path" || names "$evidence" "$(dirname "$path")" || say "$path: '$evidence' must exist and name this fixture or its folder" ;;
    explains) explains_problem "$path" "$evidence" "$runner" >> "$fail"; echo "$path" >> "$explained" ;;
    condemned)
      [ -n "$evidence" ] || say "$path: a condemned file says why it still exists"
      if ! grep -qE '^[0-9]{4}-[0-9]{2}-[0-9]{2}$' <<< "$runner"; then say "$path: a condemned file names its deadline as YYYY-MM-DD (got '$runner')"
      elif [ "$today" \> "$runner" ]; then say "$path was condemned until $runner and is still here: delete it"; fi
      echo "$path (until $runner)" >> "$condemned" ;;
  esac
  case "$kind" in
    # Nothing in it counts until the score tool passes a theorem and two agents have signed it [PROOF-GUARD-SIGNED].
    proves-source | proves-ir | replays) if head -10 "$path" | grep -E -- "$uncounted" > /dev/null; then echo "$path" >> "$idle"; echo "$path" >> "$noted"; else echo "$path" >> "$tied"; fi ;;
    kani) echo "$path" >> "$tied" ;;
    unfinished | explains | condemned) echo "$path" >> "$idle" ;;
  esac
  case "$kind" in
    proves-source | proves-ir | replays | lemmas | kani | unfinished | tool)
      problem=$(runner_problem "$runner")
      [ -z "$problem" ] || say "$path: CI never questions it: $problem"
      [ -f "$config/Audit.lean" ] || [ "${path##*.}" = rs ] || say "$path: $lists/Audit.lean is missing: copy it from another Nimblesite repository" ;;
  esac
done < "$entries"
if [ "$due" -gt 0 ] && ! some_file 'proof-guard\.sh"? --missing' '' '.github/workflows/*'; then
  say "$lists/owed.txt lists what shipped code owes, and no workflow runs 'proof-guard.sh --missing': nothing fails for it"
fi
if [ -s "$libraries" ] && ! some_file 'proof-guard\.sh"? --used' '' '.github/workflows/*'; then
  say "$lists/manifest.txt lists library files, and no workflow runs 'proof-guard.sh --used': nothing shows that a proof of shipped code needs their theorems"
fi

claims='formally[ -]verif|formal verification|formal proof|formally prov|machine[- ]checked|kernel[- ]checked|mechani[sz]ed proof|(^|[^A-Za-z])(proved|proven|theorems?|QED)([^A-Za-z]|$)'
# near VERBS PROVERS: one of each on a line, in either order.
near() { printf '%s' "(^|[^a-z])$1([^a-z].*)?[^a-z]$2([^a-z]|\$)|(^|[^a-z])$2([^a-z].*)?[^a-z]$1([^a-z]|\$)"; }
provers='lean|z3|smt|kani|muro|dafny|coq|rocq|tla|isabelle|agda'
claims="$claims|$(near proves "($provers|kernel|solver|formal|formally|axioms?)")|$(near '(verifies|verified)' "($provers)")"
hits=$work/hits
documents=('*.md' '*.mdx' '*.markdown' '*.html' '*.htm' '*.njk' '*.liquid' '*.astro' '*.rst' '*.adoc' 'llms*.txt' '**/llms*.txt')
tracked "${documents[@]}" | LC_ALL=C sort -u | while IFS= read -r doc; do
  if [ -f "$doc" ]; then grep -nHiE -- "$claims" "$doc" || [ $? -eq 1 ]; fi
done > "$hits"
# [PROOF-GUARD-NOTED] A document or doc comment may name a file whose note says it does not count only on a line that says so.
# No list of words for "proved" can be complete, and allow.txt excuses none of these.
disclaimed='not yet proven|not counted yet|(does|do) not count|counts? for nothing|for explanatory value only'
while IFS= read -r path; do
  file=${path##*/}
  word="(^|[^A-Za-z0-9_])${file%.lean}([^A-Za-z0-9_]|\$)"
  # grep's status is 1 when no line matches, which is the good answer here.
  {
    tracked "${documents[@]}" | xargs -r -d '\n' grep -snHE -- "$word" || true
    tracked '*.rs' | xargs -r -d '\n' grep -snHE -- "^[[:space:]]*//[/!].*$word" || true
  } | { grep -viE -- "$disclaimed" || true; } | while IFS= read -r line; do
    echo "$line <- names $path, whose note says that it counts for nothing: say so on this line, or do not name it"
  done >> "$fail"
done < "$noted"
awk -v claims="$claims" -v allow="$config/allow.txt" -v tied="$tied" -v idle="$idle" -v files="$files" -v fault='claims a proof and names no tied proof file: cite the file or fix the sentence' \
  -f "$here/proof-guard/explain.awk" "$hits" >> "$fail" || say "the scan of claims crashed"

if [ -s "$fail" ]; then
  echo "proof-guard: FAILED [PROOF-GUARD]"
  sed 's/^/  /' "$fail"
  exit 1
fi
echo "proof-guard: $(count "$tied") proofs tied to shipped code, $(count "$proofs") proof files, $(count "$hits") claim lines checked"
if [ -s "$explained" ]; then echo "proof-guard: $(count "$explained") files only explain and are evidence for nothing"; fi
if [ -s "$condemned" ]; then
  echo "proof-guard: $(count "$condemned") condemned files prove nothing about shipped code and must be deleted:"
  sed 's/^/  /' "$condemned"
fi
if [ -s "$owed" ]; then echo "proof-guard: $(count "$owed") proofs are missing ($(answers)): proof-guard.sh --missing lists them and fails"; fi
