#!/usr/bin/env bash
# [CORRECT-BY-CONSTRUCTION] Shows that the theorems about a proved source can fail: each line
# of BREAKS is `name | sed program`, one wrong rule planted in a copy of SOURCE. The copy has
# to differ from SOURCE and still be Lean, and the pinned Lean then has to refuse PROOFS
# against it. A break the theorems accept is a rule nothing proves. Run source-proofs.sh
# with the same FOLDER first: its checked LEMMAS are read from target/proof/FOLDER.
#   source-breaks.sh FOLDER SOURCE PROOFS BREAKS
#   source-breaks.sh --verdict   [PROOF-GUARD-TESTS] shows that the verdict of compiled-proofs.sh goes red. In a throwaway repository with one
#       honest proof, two signatures (proof-guard/test-signatures.txt) and planted fakes, each rule is broken once, and the run has to
#       fail with the reason that belongs to it.
#   source-breaks.sh --signed OSPREY   [PROOF-GUARD-TESTS] [PROOF-GUARD-SIGNED-IR] signatures on compiled code: one proof with two good ones holds, and each planted fault
#       makes them void for the reason that belongs to it. In a throwaway repository, on what `compiled-proofs.sh --judge` found out about
#       EmittedHostRules, which has to run before it. TEST DATA: nobody signed anything here.
set -euo pipefail

if [[ ${1:-} == --signed ]]; then
real=$(cd "$(dirname "$0")/../.." && pwd)
osprey=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
proof=EmittedHostRules
theorem=random_count_every
rules=src/toolchain/compiler/runtime/host_rules.lean
guard=scripts/proof/proof-guard
path=src/toolchain/benchmarks/proof/tools/$proof.lean
[ -s "$real/target/proof/mutantkit/$proof.answer" ] || { echo "source-breaks: MutantKit did not judge $proof here" >&2; exit 2; }
box=$(mktemp -d)
[ -n "${KEEP_BOX:-}" ] && echo "$box" || trap 'rm -rf "$box" "$box".[0-9]* "$box".none.said' EXIT
export GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@localhost GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@localhost
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$real/target}

(cd "$real" && git ls-files -z -- Makefile .gitignore scripts src/toolchain/Cargo.toml src/toolchain/Cargo.lock src/toolchain/crates src/toolchain/compiler src/toolchain/benchmarks src/osprey/examples/proof src/osprey/packages/{bounded,ir_lean,xdsl} src/toolchain/zed-extension src/toolchain/tree-sitter-osprey src/toolchain/tree-sitter-osprey-ml |
  tar --null -T - -cf -) | tar -xf - -C "$box"
mkdir -p "$box/target/proof/compiled" "$box/target/proof/mutantkit"
cp "$real/src/toolchain/compiler/runtime"/*.h "$box/src/toolchain/compiler/runtime/"
mkdir -p "$box/src/toolchain/compiler/bin"
cp "$real/src/toolchain/compiler/bin/.runtime-generated.mk" "$box/src/toolchain/compiler/bin/"
# With a prebuilt runtime, the make files take the generator of the C headers from here, too.
[ "${RUNTIME_PREBUILT:-}" != 1 ] || { mkdir -p "$box/target/release/examples"; cp "$real/target/release/examples/c" "$box/target/release/examples/c"; }
cp "${IR_LEAN_BIN:-$real/target/proof/compiled/ir_lean}" "$box/target/proof/compiled/ir_lean"
cp -R "$real/target/proof/mutantkit/$proof".* "$box/target/proof/mutantkit/"
git init -q "$box"; git -C "$box" config maintenance.auto false # It tidies up in the background, while a case copies the folder.
# save WHAT SESSION: commits what changed, as that session.
save() { git -C "$at" add -A . ':!target' 2> /dev/null || true; git -C "$at" commit -qm "$1" -m "Claude-Session: https://claude.ai/code/$2"; }
at=$box
: | tee "$box/$guard/sessions.txt" > "$box/$guard/signatures.txt"
# Keep every library/source row for stands_on, and only the proofs this suite tests, so authors() does not scan 66 unrelated proofs per case.
awk -F'|' '/^[ \t]*(#|$)/ { next } { k = $2; gsub(/^[ \t]+|[ \t]+$/, "", k) } k != "proof" || $1 ~ /\/(EmittedHostRules|EmittedBoundedIntervals)\.lean[ \t]*$/' "$real/$guard/manifest.txt" > "$box/$guard/manifest.txt"
(cd "$box" && printf '%s | session_01Author\n' "$path" src/toolchain/compiler/runtime/*.{c,h,lean}) > "$box/$guard/authors.txt"
save "The proof" session_01Author
git -C "$box" update-ref refs/remotes/origin/main HEAD

# patched NAME FILE OLD NEW: a break that puts NEW in the place of OLD.
patched() {
  OLD=$3 NEW=$4 awk 'at = index($0, ENVIRON["OLD"]) { $0 = substr($0, 1, at - 1) ENVIRON["NEW"] substr($0, at + length(ENVIRON["OLD"])); n++ } { print } END { exit n != 1 }' "$at/$2" > "$at/changed"
  cat "$at/changed" > "$at/$2"
  rm "$at/changed"
  git -C "$at" diff -- "$2" > "$at/$guard/signed-breaks/test-$1.patch"
  git -C "$at" checkout -q -- "$2"
}
# hash FIELD: of the theorem's claim, as check-signatures.sh takes it.
hash() { awk -F'\t' -v t="$proof.$theorem" -v field="$1" '$1 == "claim" && $2 == t { print $field; exit }' "$box/target/proof/mutantkit/$proof.answer" | sed 's/[[:space:]]*$//' | git hash-object --stdin; }
statement=$(hash 3) code=$(hash 4)
# signs SESSION BREAK INPUT LAZY INPUT PROVES VALID
signs() {
  echo "$path#$proof.$theorem | EmittedHostRt.osp_random_count_ok | $1 | $statement | $code | $guard/signed-breaks/test-$2.patch | $3 | lazy: $guard/signed-breaks/test-$4.patch $5 | given: none | proves: $6 | valid: $7${machine:+ | machine: $machine}" >> "$at/$guard/signatures.txt"
  save Signed "$1"
}
header=src/toolchain/compiler/runtime/host_rules.h machine=""
rule="  count >= 0 && count <= randomBytesMax"
first=(session_01First short 65100 all -7 "The runtime hands out bytes only for a request that fits, never for one below nothing or above the limit."
  "The code is what clang and the translator make of the shipped source, and with my patch the emitted comparison refuses a number that fits.")
second=(session_01Second few 3 none 77 "Every wrong count gets refused while each allowed one, down to zero, comes back as accepted by this check."
  "Lean reads the function out of the released object; moving its lower limit falsifies this claim, and so does junk answering always alike.")
patched short "$rules" "$rule" "  count >= 0 && count <= 65000"
patched all "$rules" "$rule" "  true"
patched few "$rules" "$rule" "  count >= 5 && count <= randomBytesMax"
patched none "$rules" "$rule" "  false"
patched header "$header" '#include "host_rules_gen.h"' $'#define osp_random_count_ok osp_random_count_was\n#include "host_rules_gen.h"\n#undef osp_random_count_ok\nOSP_HOST_RULE bool osp_random_count_ok(int64_t count) { return count >= 0 && count <= 65000; }'
patched broken "$rules" "$rule" "  count >= nobody"
patched other "$rules" "  if count > 0 then count else 1" "  1"
patched machine src/toolchain/benchmarks/proof/tools/LlvmSubset/Leaf.lean "runBlocks noCalls 4" "runBlocks noCalls 3"
save Breaks session_01Another

# What the job with the compiler does for the signatures, once for all of these breaks.
signs session_01First short 1 all 1 "" ""
signs session_01First broken 1 other 1 "" ""
signs session_01First machine 1 few 1 "" ""
signs session_01First none 1 header 1 "" ""
of_program=EmittedBoundedIntervals
printf '%s\n' "$proof" "$of_program" | PROOF_ROOT=$box xargs -P 2 -I{} bash "$real/scripts/proof/compiled-proofs.sh" --signed "$osprey" "$box/target/proof/compiled/ir_lean" {} > "$box/compiled.log" 2>&1 || { cat "$box/compiled.log"; exit 1; }
git -C "$box" reset -q --hard HEAD~4

# A project's code is every file that it lists, wherever that is.
diff - "$box/target/proof/mutantkit/$of_program.signed/sources" <<'LIST' || { echo "WRONG: these are the files that the program of $of_program is made of"; exit 1; }
src/osprey/examples/proof/safety/bounded_intervals/main.ospml
src/osprey/examples/proof/safety/bounded_intervals/osprey.toml
src/osprey/packages/bounded/src/bounds.ospml
src/osprey/packages/bounded/src/interval_math.lean
src/osprey/packages/bounded/src/words.ospml
LIST

# answer: what the gate says of the theorem.
answer() { PROOF_ROOT=$at bash "$real/scripts/proof/check-signatures.sh" 2> "$at/check.log" | awk -F'\t' '$1 == "signed" { print $4 }'; }
said() {
  local said
  said=$(answer) || true
  if [ -z "$3" ] && [ "$said" = good ]; then echo "good: $2"
  elif [ -n "$3" ] && [ "$said" != good ] && [[ $said == *"$3"* ]]; then echo "void: $2"
  else echo "WRONG: $2: has to be '${3:-good}', and is '$said' $(tail -2 "$at/check.log")"; fi > "$1"
}
# The first run says which machine a signature has to hold, as it does to a signer, and the others find the library under the proof compiled.
signs "${first[@]}"
said "$box.none.said" "a signature that holds no machine" "does not say for which machine it holds"
machine=$(grep -oE 'machine: [0-9a-f]{40}' "$box/check.log" | cut -d' ' -f2 | head -1) || { cat "$box.none.said" "$box/target/proof/mutantkit/$proof.signed"/*.why "$box/compiled.log"; exit 1; } 2> /dev/null
git -C "$box" reset -q --hard HEAD~1
signs "${second[@]}"
signs "${first[@]}"
said "$box.0.said" "two signatures" ""
git -C "$box" reset -q --hard HEAD~2
cases=1
jobs=$(getconf _NPROCESSORS_ONLN)
translator=src/osprey/packages/ir_lean/src/emit.py
# a_case WHAT REASON: `fault` signs it once and plants something wrong, in a copy of its own beside the others.
a_case() {
  local id=$cases
  cases=$((cases + 1))
  cp -R "$box" "$box.$id"
  while [ "$(jobs -rp | wc -l)" -ge "$jobs" ]; do wait -n || true; done
  (at=$box.$id; fault; said "$box.$id.said" "$1" "$2") &
}
fault() { signs "${first[@]:0:1}" machine "${first[@]:2}"; }; a_case "a break of the machine under the proof and not of the code" "has to apply to the code and to nothing else"
fault() { signs "${first[@]:0:1}" broken "${first[@]:2}"; }; a_case "a break that does not compile" "gives no C"
fault() { signs "${first[@]:0:1}" other "${first[@]:2}"; }; a_case "a break of another function" "does not change the answer"
fault() { signs "${first[@]:0:2}" 70000 "${first[@]:3}"; }; a_case "an input that the break leaves alone" "does not change the answer"
fault() { signs "${first[@]}"; rm "$at/target/proof/mutantkit/$proof.signed/test-short.lean"; }; a_case "a break that the run did not compile" "was not compiled in this run"
fault() { signs "${first[@]}"; rm -r "$at/target/proof/mutantkit/$proof.signed"; }; a_case "a run that does not say where the code comes from" "nothing here says which source"
fault() { signs "${first[@]}"; echo "-- Changed." >> "$at/src/toolchain/benchmarks/proof/tools/LlvmSubset/Syntax.lean"; save Change session_01Another; }
a_case "a machine that changed after the signatures" "what the meaning of the compiled code rests on has changed since"
fault() { signs "${first[@]}"; echo "// Changed." >> "$at/$(cd "$at" && git ls-files 'src/osprey/examples/proof/ir_lean/src/*' | head -1)"; save Change session_01Another; }
a_case "a translator that changed after the signatures" "what the meaning of the compiled code rests on has changed since"
# merged: main has all that is here by now.
merged() { git -C "$at" update-ref refs/remotes/origin/main HEAD; }
fault() { signs "${first[@]}"; merged; signs "${second[@]}"; }; a_case "one signature that main has already" ""
fault() { signs "${first[@]}"; echo "-- Changed." >> "$at/src/toolchain/benchmarks/proof/tools/LlvmSubset/Syntax.lean"; save Change session_01Another; merged; signs "${second[@]}"; }
a_case "a machine that changed on main after the first signature" "what the meaning of the compiled code rests on has changed since"
fault() { signs "${first[@]}"; echo "# Changed." >> "$at/$translator"; save Change session_01Another; merged; signs "${second[@]}"; }
a_case "a library of the translator that changed on main after the first signature" "what the meaning of the compiled code rests on has changed since"
fault() { signs "${first[@]:0:1}" header "${first[@]:2}"; signs "${second[@]}"; }; a_case "a break in a handwritten header" ""
fault() { echo "// Changed." >> "$at/$header"; sed -i "s#^$header |.*#&, session_01First#" "$at/$guard/authors.txt"; save Header session_01First; signs "${first[@]}"; }; a_case "a signer who wrote on a handwritten header" "the signer wrote on the proof or on the code"
fault() { signs "${first[@]}"; sed -i "s#^\\(${rules//./[.]} *|.*\\)#\\1, session_01First#" "$at/$guard/authors.txt"; save Author session_01First; }; a_case "a signer who wrote the rule behind the code" "the signer wrote on the proof or on the code"
fault() { signs "${first[@]}"; echo "// Changed." >> "$at/src/toolchain/compiler/runtime/file_runtime.c"; save Change session_01First; }; a_case "a signer who wrote on the C file, and authors.txt does not say so" "authors.txt leaves out session_01First"
# A session that runs on somebody's computer has a UUID for a name.
desk=0f1e2d3c-4b5a-4978-8a6b-5c4d3e2f1a0b
fault() { signs "${second[@]}"; signs "$desk" "${first[@]:1}"; }; a_case "a signer who runs on somebody's computer" ""
fault() { signs "${desk%-*}" "${first[@]:1}"; }; a_case "a signer with half a name" "its signer is no session"
fault() { signs "$desk" "${first[@]:1}"; echo "// Changed." >> "$at/$header"; save Change "$desk"; }; a_case "a signer on somebody's computer who wrote on the header, and authors.txt does not say so" "authors.txt leaves out $desk"
fault() { statement=$code; signs "${first[@]}"; }; a_case "a signature for another theorem" "the theorem has changed since"
wait
cat "$box".*.said
cases=$((cases + 1))
[ "$(cat "$box".*.said | wc -l)" = "$cases" ] || { echo "source-breaks: a case broke off" >&2; exit 1; }
! grep -h '^WRONG' "$box".*.said > /dev/null || exit 1
echo "signatures on compiled code: $cases cases, 0 failed"
exit
fi

if [[ ${1:-} != --verdict ]]; then
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SOURCE="$ROOT/$2"
PROOFS="$ROOT/src/toolchain/benchmarks/proof/tools/$3"
BREAKS="$ROOT/$4"
CHECKED="$ROOT/target/proof/$1"
OUT="$ROOT/target/proof/$1-breaks"
module="$(basename "$SOURCE" .lean)"

ELAN_TOOLCHAIN="$(cat "$ROOT/src/toolchain/benchmarks/proof/tools/lean-toolchain")"
export ELAN_TOOLCHAIN
cd "$ROOT"

planted() {
  local name="$1" program="$2" dir="$OUT/$1"
  mkdir -p "$dir"
  cp "$CHECKED"/*.olean "$dir/"
  rm -f "$dir/$module.olean" "$dir/$(basename "$PROOFS" .lean).olean"
  sed -E "$program" "$SOURCE" > "$dir/$module.lean"
  if cmp -s "$SOURCE" "$dir/$module.lean"; then
    echo "FAIL: break '$name' changes nothing in $2" >&2; exit 1
  fi
  if ! LEAN_PATH="$dir" lean -o "$dir/$module.olean" "$dir/$module.lean" > "$dir/source.log" 2>&1; then
    cat "$dir/source.log" >&2; echo "FAIL: break '$name' is not Lean, so it shows nothing" >&2; exit 1
  fi
  if LEAN_PATH="$dir" lean "$PROOFS" > "$dir/proofs.log" 2>&1 && ! grep -q 'error' "$dir/proofs.log"; then
    echo "FAIL: the theorems still hold with break '$name': nothing proves that rule" >&2; exit 1
  fi
  echo "REJECT $name"
}

# One break, planted by the run below.
if [[ $# -gt 4 ]]; then planted "$5" "$6"; exit; fi
rm -rf "$OUT" && mkdir -p "$OUT"
list="$OUT/breaks"
while IFS='|' read -r name program; do
  name="$(echo "$name" | xargs)"
  [[ -z "$name" || "$name" == \#* ]] && continue
  printf '%s\0%s\0' "$name" "$(echo "$program" | sed -E 's/^ +//; s/ +$//')"
done < "$BREAKS" > "$list"
count=$(($(tr -cd '\0' < "$list" | wc -c) / 2))
[[ $count -gt 0 ]] || { echo "FAIL: $4 plants no break" >&2; exit 1; }
# As many at once as there are processors, each in its own folder.
xargs -0 -n 2 -P "$(getconf _NPROCESSORS_ONLN)" bash "$ROOT/scripts/proof/source-breaks.sh" "$1" "$2" "$3" "$4" < "$list"
echo "$2: $count planted breaks, each refused by $3"
exit
fi

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
here=$ROOT/scripts/proof
real=$ROOT
tools=src/toolchain/benchmarks/proof/tools
guard=scripts/proof/proof-guard
proof=ListCursorMathProofs
path=$tools/$proof.lean
code=src/toolchain/crates/osprey-codegen/src/list_cursor/cursor_math.lean
theorem=hit_iff_held
box=$(mktemp -d)
[ -n "${KEEP_BOX:-}" ] && echo $box || trap 'rm -rf "$box" "$box.cases"' EXIT
export PROOF_ROOT=$box GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@localhost GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@localhost
jobs=$(getconf _NPROCESSORS_ONLN)
mkdir -p "$box.cases"

judge() { bash "$here/compiled-proofs.sh" --judge /nowhere "$@" > "$box/judged.log" 2>&1 || { cat "$box/judged.log"; echo "source-breaks: MutantKit did not run"; exit 1; }; }
# save WHAT [SESSION]: commits what changed, as that session.
save() { git -C "$box" add -A . ':!target' ':!*.log' && git -C "$box" commit -qm "$1" -m "${2:+Claude-Session: https://claude.ai/code/$2}"; }
# again: the honest state, with what MutantKit found out about it.
again() { git -C "$box" update-ref refs/remotes/origin/main start; git -C "$box" reset -q --hard honest; git -C "$box" clean -qfd -e target -e '*.log'; rm -rf "$box/target/proof/mutantkit"; cp -R "$box/target/kept" "$box/target/proof/mutantkit"; }
# red WHAT REASON: the verdict fails, and says so. Without a reason it has to be green. Each case runs in a copy of its own, beside the others.
red() {
  local case
  case="$box.cases/$((checks += 1))"
  cp -R "$box" "$case"
  while [ "$(jobs -rp | wc -l)" -ge "$jobs" ]; do wait -n || true; done
  PROOF_ROOT=$case ask "$1" "$2" > "$case.said" 2>&1 &
}
ask() {
  local log=$PROOF_ROOT/said.log
  if bash "$here/compiled-proofs.sh" --verdict > "$log" 2>&1; then [ -z "$2" ] && grep -F " 1 theorems count:" "$log" > /dev/null && echo "red: not, and rightly: $1" || echo "NOT RED, or another count: $1"
  elif [ -z "$2" ]; then echo "NOT GREEN: $1:"; cut -c1-300 "$log"
  elif ! grep -F -- "$2" "$log" > /dev/null; then echo "RED FOR ANOTHER REASON: $1, not '$2':"; cut -c1-300 "$log"
  else echo "red: $1"; fi
}
checks=0

git init -q "$box"; git -C "$box" config maintenance.auto false
mkdir -p "$box/$guard" "$box/$tools" "$box/$(dirname "$code")" "$box/target/proof"
cp -R "$real/$guard/signed-breaks" "$box/$guard/"
cp "$real/$tools/lean-toolchain" "$box/$tools/"
cat > "$box/$path" <<'LEAN'
import llvm_ops
import cursor_math
namespace codegen.ListCursorMathProofs
open codegen.CursorMath
/-- The element is loaded for exactly the indexes that lie fewer than `count` places after `first`, counted round the 64-bit numbers.
    If false: a compiled program reads another object's bytes, instead of being told the element is missing. -/
theorem hit_iff_held (index first count : BitVec 64) :
    outside index first count = false ↔ (index.toNat + (2 ^ 64 - first.toNat)) % 2 ^ 64 < count.toNat := by
  have f := first.isLt
  have same : outside index first count = false ↔ (index - first).toNat < count.toNat := by
    unfold outside
    rw [← BitVec.lt_def]
    split <;> simp [*]
  rw [same, BitVec.toNat_sub]
  omega
end codegen.ListCursorMathProofs
LEAN
cp "$real/$code" "$box/$code"
: > "$box/scripts/proof/compiled-proofs.txt"
# What the proof stands on, as the real manifest has it.
while IFS='=' read -r _ one; do
  one=${one#"$real/"}
  mkdir -p "$box/$(dirname "$one")"
  cp "$real/$one" "$box/$one"
  [ "$one" = "$code" ] || grep "^$one " "$real/$guard/manifest.txt" >> "$box/$guard/manifest.txt"
done < <(export PROOF_ROOT=$real; source "$here/compiled-proofs.sh"; reached=""; stands_on "$real/$path")
echo "$path | proof | $code | test" >> "$box/$guard/manifest.txt"
grep -E "^($path|$code) " "$real/$guard/authors.txt" | sed 's/, unknown[^,]*//' > "$box/$guard/authors.txt"
: | tee "$box/$guard/sessions.txt" > "$box/$guard/signatures.txt"
save "The proof"
git -C "$box" tag start
git -C "$box" update-ref refs/remotes/origin/main start
grep "^$path#" "$real/$guard/test-signatures.txt" > "$box/signatures.log"
signers=()
while read -r line; do
  signers+=("$(awk -F' [|] ' '{ print $3 }' <<< "$line")")
  echo "$line" >> "$box/$guard/signatures.txt"
  save Signed "${signers[-1]}"
done < "$box/signatures.log"
[ ${#signers[@]} = 2 ] || { echo "source-breaks: $proof does not have two signatures"; exit 1; }
git -C "$box" tag honest

judge "$proof"
mv "$box/target/proof/mutantkit" "$box/target/kept"
again
bash "$here/compiled-proofs.sh" --verdict > "$box/said.log" 2>&1 || { cat "$box/said.log"; echo "NOT GREEN: an honest proof with two signatures"; exit 1; }
echo "green: an honest proof with two signatures"
# Signatures [PROOF-GUARD-SIGNED]. Each change is committed by the signer whose line it is, unless the case is about that.
sign() { sed -i "$1" "$box/$guard/signatures.txt"; save Signed "${2:-${signers[1]}}"; }
# signed AWK: both lines again, changed by this awk program, each committed by its signer.
signed() {
  local at
  again
  : > "$box/$guard/signatures.txt"
  save "No signatures" "${signers[0]}"
  for at in 1 2; do
    awk -F' [|] ' -v OFS=' | ' -v at="$at" -v other="$(sed -n "$((3 - at))p" "$box/signatures.log")" "BEGIN { split(other, o, / [|] /) } $1 NR == at" "$box/signatures.log" >> "$box/$guard/signatures.txt"
    save Signed "${signers[at - 1]}"
  done
}
again; sign 2d; red "one signature" "1 of 2 agents have signed it"
again; sign 1,2d; red "no signature" "nobody signed it"
signed 'NR == 2 { $3 = o[3] }'; red "two signatures by one agent" "1 of 2 agents have signed it"
again; sed -i "s/$/, ${signers[0]}, ${signers[1]}/" "$box/$guard/authors.txt"; save x "${signers[0]}"; red "both signers wrote the proof" "the signer wrote on the proof or on the code"
again; sed -i "1s/$/, ${signers[1]}/" "$box/$guard/authors.txt"; save x "${signers[1]}"; red "one signer wrote the proof" "the signer wrote on the proof or on the code"
again; echo >> "$box/$path"; save Change "${signers[1]}"; red "a signer's commit on the proof that authors.txt leaves out" "authors.txt leaves out ${signers[1]}"
again; echo >> "$box/$code"; save Change session_01Another; red "somebody's commit on the code that authors.txt leaves out" "authors.txt leaves out session_01Another"
again; echo >> "$box/$path"; save Change; red "a commit on the proof that names no session" "authors.txt leaves out unknown"
again; echo >> "$box/$path"; save "Change, Claude-Session: ${signers[1]}"; red "a commit on the proof that names a session in passing only" "authors.txt leaves out"
again; echo >> "$box/$path"; save Change; sed -i 's/$/, unknown/' "$box/$guard/authors.txt"; save x session_01Another; red "a proof that nobody knows the author of" "authors.txt does not say who wrote"
again; sed -i "1s/session_[^,]*, //" "$box/$guard/authors.txt"; save x session_01Another; red "an author whom main names is gone" "authors.txt leaves out session_"
# Who wrote on a file that main's authors.txt does not have [PROOF-GUARD-CREATED]. newcomer MORE [SESSION CREATED FINDER COMMITTER]: the code gets a line with MORE in it
# for the first time, and both signers a line in sessions.txt.
nameless=$(TZ=UTC git -C "$box" log -1 --date=format-local:%Y-%m-%dT%H:%M:%SZ --format=%cd start)
newcomer() {
  local line one; again; line=$(grep "^$code " "$box/$guard/authors.txt"); sed -i "\\#^$code #d" "$box/$guard/authors.txt"; [ -z "${squash:-}" ] || echo >> "$box/$code"; save "${squash:-x}"; git -C "$box" update-ref refs/remotes/origin/main HEAD
  echo "$line$1" >> "$box/$guard/authors.txt"; save x session_01Another
  [ $# = 1 ] || { for one in "${signers[@]}"; do echo "$one | $2 | ${3/itself/$one}"; done >> "$box/$guard/sessions.txt"; save Created "$4"; }
}
late=", unknown before $nameless" then=2099-01-01T00:00:00Z third=session_01Third
newcomer ""; red "code whose nameless commits on main nobody mentions" "authors.txt leaves out unknown before $nameless"
newcomer ", unknown before 2020-01-01T00:00:00Z"; red "a time before the last nameless commit" "authors.txt leaves out unknown before $nameless"
while IFS=/ read -r at finder committer what why; do newcomer "$late" $at $finder $committer; red "$what" "$why"; done << CASES
///signers of whom nobody knows when they were created/sessions.txt does not say when the signer was created
$then/$third/$third/signers created after the last nameless commit/
$nameless/$third/$third/signers who were there at the last nameless commit/the signer was there by then
2099/$third/$third/a time that is none/sessions.txt gives no time for
$then/$third/${signers[0]}/a signer who commits when it was created/another session than session_01Third committed when
$then/itself/${signers[0]}/a signer who looked itself up/no other session looked up when
$then/${signers[1]}/${signers[1]}/a signer whom the other signer looked up/signs theorems too
CASES
from="Claude-Session: https://claude.ai/code/"
for squash in "Merged"$'\n\n'"$from${signers[0]}"$'\n\n'"* the rest"$'\n\n'"${from}session_01Another" "Merged"$'\n\n'"${from}session_01Another"$'\n'"$from${signers[0]}"; do
  newcomer ", session_01Another, unknown before $then" 2099-06-01T00:00:00Z $third $third; red "a signer whom a squash merge names beside another session" "authors.txt leaves out ${signers[0]}"
done; squash="Merged"$'\n\n'"${from}session_01Another"; newcomer "$late, session_01Another" $then $third $third; red "a squash merge that names one session, as if nobody else wrote" "authors.txt leaves out unknown before"; squash=""
# Moved, moved with 120 lines of comment on top, which git no longer calls a rename, and split: the lines keep their authors.
for lines in 0 120; do
  again; echo >> "$box/$path"; save Change "${signers[1]}"; mkdir "$box/moved"; { for ((i = 0; i < lines; i++)); do echo "-- What this part is about, said once more"; done; cat "$box/$path"; } > "$box/moved/$proof.lean"; rm "$box/$path"
  sed -i "s#$path#moved/$proof.lean#" "$box/$guard/manifest.txt" "$box/$guard/authors.txt" "$box/$guard/signatures.txt"; save Moved session_01Another; red "a signer wrote on the proof before somebody else moved it with $lines lines on top" "${signers[1]}, who wrote on moved/$proof.lean"
done
again; echo "-- What a signer wrote at the end of this file, before somebody split it" >> "$box/$path"; save Change "${signers[1]}"; tail -1 "$box/$path" > "$box/Half.lean"; sed -i '$d' "$box/$path"; save Split session_01Another; echo "Half.lean | session_01Another" >> "$box/$guard/authors.txt"; sed "s#^$path#Half.lean#" "$box/$guard/manifest.txt" | grep '^Half' >> "$box/$guard/manifest.txt"; save x session_01Another; red "a signer wrote lines that somebody else split off" "leaves out ${signers[1]}, who wrote on Half.lean"
again; sed -i 's/$/ /' "$box/$guard/signatures.txt"; save Signed session_01Another; red "signatures that somebody else brought" "another session committed it"
again; git -C "$box" update-ref refs/remotes/origin/main honest; sed -i "/${signers[0]}/d" "$box/$guard/signatures.txt"; save "Taken back" "${signers[0]}"
cp "$box/signatures.log" "$box/$guard/signatures.txt"; save x session_01Another; red "a signature on main that its signer took back, put back by somebody else" "another session committed it"
again; sed -i 's/$/ /' "$box/$guard/signatures.txt"; save "The signatures of ${signers[0]} and ${signers[1]}" session_01Another; red "signatures that somebody else brought, naming both signers" "another session committed it"
again; sed -i 's/$/ /' "$box/$guard/signatures.txt"; save Signed "${signers[0]}
Claude-Session: https://claude.ai/code/${signers[1]}"; red "signatures of two sessions in one commit" "another session committed it"
signed '{ $4 = "0000000000000000000000000000000000000000" }'; red "a signature for another theorem" "the theorem has changed since"
signed '{ $5 = "0000000000000000000000000000000000000000" }'; red "a signature for other code" "the code has changed since"
signed 'NR == 2 { $6 = o[6]; $7 = o[7] }'; red "the other signer's break" "two of its breaks are the same"
signed 'NR == 2 { $8 = "lazy: " $6 " " $7 }'; red "one patch as break and as lazy code" "two of its breaks are the same"
patch=$(awk -F' [|] ' 'NR == 1 { print $6 }' "$box/signatures.log")
again; : > "$box/$patch"; save Signed "${signers[0]}"; red "a break that breaks nothing" "its break"
# alike FILE CODE: a break that puts CODE in the place of the rule.
alike() { sed -i "s/if index - first < count then false else true/$2/" "$box/$code"; git -C "$box" diff -- "$code" > "$box/$guard/signed-breaks/$1.patch"; git -C "$box" checkout -q -- "$code"; }
signed 'NR == 1 { $6 = "'"$guard"'/signed-breaks/a.patch"; $7 = "12 5 7"; $8 = "lazy: '"$guard"'/signed-breaks/b.patch 9 4 3" } NR == 2 { $6 = "'"$guard"'/signed-breaks/c.patch"; $7 = "12 5 7"; $8 = "lazy: '"$guard"'/signed-breaks/d.patch 9 4 3" }'
alike a 'if index - first ≤ count then false else true'; alike b false; alike c 'if count ≥ index  - first then (false) else true'; alike d '(!true)'; save Breaks session_01Another; red "the other signer's breaks in other words" "two of its breaks are the same"
signed 'NR == 1 { $7 = "1 0 1"; sub(/patch .*/, "patch 0 1 0", $8) } NR == 2 { $7 = "1 1 1"; sub(/patch .*/, "patch 0 0 1", $8) }'; red "inputs of only 0 and 1" "no break changes the answer for an ordinary input"
signed 'NR == 1 { $7 = "true false true"; sub(/patch .*/, "patch false true false", $8) } NR == 2 { $7 = "true true true"; sub(/patch .*/, "patch false false true", $8) }'
red "0 and 1 written as flags" "no break changes the answer for an ordinary input"
signed 'NR == 1 { $7 = "1_6 0 1_6" } NR == 2 { $7 = "1 1 1" }'; red "a power of two written 1_6" "does not answer for 1_6 0 1_6"
signed 'NR == 2 { $10 = o[10]; $11 = o[11] " Indeed." }'; red "the other signer's words with one more" "has the words of another one"
again; echo "# refused: x: $theorem: it repeats the code" >> "$box/$guard/signatures.txt"; save x session_01Another; red "a theorem that an auditor refused" "an auditor refused the theorem"
again; sed -i '1s/^/-- CONSTRUCTED, NOT YET PROVEN\n/' "$box/$path"; save x session_01Another; red "a signed proof that a comment takes out" "agents signed $theorem of $proof, and it left the count"
again; sed -i '0,/ -\/$/s// CONSTRUCTED, NOT YET PROVEN. -\//' "$box/$path"; save x session_01Another; red "a signed theorem whose own comment says that it does not count" "agents signed $theorem of $proof, and it left the count"
# beside NOTE WHAT REASON: a second theorem in the file of the signed one, which MutantKit passes and nobody signed. Its comment holds the note [PROOF-GUARD-KIND].
beside() { again; printf '/-- Another one. %s -/\ntheorem beside : True := trivial\n' "$1" >> "$box/$path"; echo "PROOF	codegen.$proof.beside	9	9	pass	9 of 9" >> "$box/target/proof/mutantkit/$proof.log"; sed -i "s#^$path | .*#&, session_01Another#" "$box/$guard/authors.txt"; save x session_01Another; red "$2" "$3"; }
beside "" "an unsigned theorem beside a signed one, without a note" "$proof counts, and its beside does not hold up: nobody signed it"; beside "CONSTRUCTED, NOT YET PROVEN." "an unsigned theorem with its note beside a signed one, which alone counts" ""
beside "-/"$'\n'"theorem noted : True := trivial"$'\n'"/-- CONSTRUCTED, NOT YET PROVEN. -/ theorem other.beside : True := trivial"$'\n'"/- /-- CONSTRUCTED, NOT YET PROVEN. -/"$'\n'"theorem beside : True := trivial -/"$'\n'"/-- CONSTRUCTED, NOT YET PROVEN. -/"$'\n'"def between := 1"$'\n'"/-- Mine." "notes on something else: a theorem of the same last name, one on the same line, a copy in a comment and a definition" "$proof counts, and its beside does not hold up: nobody signed it"
again; sed -i "s/^theorem $theorem /private &/" "$box/$path"; save x session_01Another; judge "$proof"; red "a signed theorem made private" "agents signed $theorem of $proof, and it left the count"
again; sed -i "s/^theorem $theorem /theorem another /" "$box/$path"; save x session_01Another; judge "$proof"; red "a signed theorem deleted, and another one in its place" "agents signed $theorem of $proof, and it left the count"
for kind in lemmas tool fixture condemned; do # The words of the red are asked for, because "no theorem counts" would hide this one.
  again; sed -i "s#^\\($path *| *\\)proof *|#\\1$kind |#" "$box/$guard/manifest.txt"; save x session_01Another; red "a signed proof that the manifest calls $kind" "agents signed $theorem of $proof, and it left the count"
done
again; git -C "$box" update-ref refs/remotes/origin/main honest; sed -i '1s/^/-- CONSTRUCTED, NOT YET PROVEN\n/' "$box/$path"; : > "$box/$guard/signatures.txt"; save x session_01Another; red "a signed proof that goes with its signatures" "agents signed $theorem of $proof, and it left the count"
# withdraw SESSION WHY: a line more in signatures.txt, in a commit of that session.
withdraw() { echo "# withdrawn: codegen.$proof.$theorem: $2" >> "$box/$guard/signatures.txt"; save x "$1"; }
withdraw session_01Another "nobody knows who wrote the second half of it"; red "a signed proof that one agent withdraws" "agents signed $theorem of $proof, and it left the count"
withdraw session_01Another "the first half of it has no known author either"; red "a signed proof that one agent withdraws twice" "agents signed $theorem of $proof, and it left the count"
withdraw "${signers[0]}" "bla bla bla bla bla bla bla bla bla"; red "a signed proof that goes for no reason" "agents signed $theorem of $proof, and it left the count"
withdraw "${signers[1]}" "a commit on it names no session at all"
if bash "$here/check-signatures.sh" 2> /dev/null | grep '^owed'; then echo "two agents cannot withdraw a signed proof"; exit 1; fi
cp "$box/$guard/signatures.txt" "$box/withdrawn"
cp "$box/signatures.log" "$box/$guard/signatures.txt"; save "Signed anew" session_01Fourth
cp "$box/withdrawn" "$box/$guard/signatures.txt"; save x session_01Another; red "a proof signed anew that goes on the withdrawals of before" "agents signed $theorem of $proof, and it left the count"
again; git -C "$box" update-ref refs/remotes/origin/main honest; sed -i '1s/^/-- CONSTRUCTED, NOT YET PROVEN\n/' "$box/$path"; echo "# withdrawn: codegen.$proof.$theorem: a commit on it names no session at all is no reason" > "$box/$guard/signatures.txt"; save x "${signers[1]}"
: > "$box/$guard/signatures.txt"; withdraw session_01Another "nobody knows who wrote the second half of it"; withdraw session_01Another "a commit on it names no session at all"
red "a withdrawal that quotes a piece of another agent's line" "agents signed $theorem of $proof, and it left the count"
again; git -C "$box" update-ref refs/remotes/origin/main honest; withdraw "${signers[1]}" "a commit on it names no session at all"; cp "$box/$guard/signatures.txt" "$box/withdrawn"
cp "$box/signatures.log" "$box/$guard/signatures.txt"; save "Taken back" "${signers[1]}"
git -C "$box" checkout -q -b aside HEAD^; echo "# aside" >> "$box/$guard/signatures.txt"; save x session_01Another; git -C "$box" checkout -q -
git -C "$box" merge -q --no-commit -s ours aside; { grep '^#' "$box/withdrawn"; echo "# withdrawn: codegen.$proof.$theorem: nobody knows who wrote the second half of it"; } > "$box/$guard/signatures.txt"
sed -i '1s/^/-- CONSTRUCTED, NOT YET PROVEN\n/' "$box/$path"; save x session_01Another; git -C "$box" branch -qD aside; red "a withdrawal that its author took back, put back by a merge" "agents signed $theorem of $proof, and it left the count"
again; git -C "$box" update-ref refs/remotes/origin/main honest; withdraw session_01Another "nobody knows who wrote the second half of it"; withdraw "${signers[1]}" "a commit on it names no session at all"
sed "s/${signers[0]}/session_01Fourth/" "$box/signatures.log" | grep session_01Fourth >> "$box/$guard/signatures.txt"; save "Signed once more" session_01Fourth
sed -i '1s/^/-- CONSTRUCTED, NOT YET PROVEN\n/' "$box/$path"; sed -i '/^#/!d' "$box/$guard/signatures.txt"; save x session_01Another; red "a signature later than the withdrawals, gone with the others" "agents signed $theorem of $proof, and it left the count"
again; sed -i "s/^theorem $theorem /private &/" "$box/$path"; : > "$box/$guard/signatures.txt"; save x session_01Another; judge "$proof"; red "a proof signed on the branch only that goes with its signatures" "agents signed $theorem of $proof, and it left the count"
again; git -C "$box" update-ref refs/remotes/origin/main honest; git -C "$box" rm -q "$path"; : > "$box/$guard/manifest.txt"; save x session_01Another; red "a signed proof that is deleted" "agents signed $theorem of $proof, and it left the count"

# What MutantKit found out.
again; rm "$box/target/proof/mutantkit/$proof.log"; red "a proof that MutantKit did not judge" "MutantKit gave no verdict on $proof"
again; rm -rf "$box/target/proof/mutantkit"; mkdir "$box/target/proof/mutantkit"; red "an empty run" "MutantKit gave no verdict on $proof"
again; sed -i 's/^\([0-9]*\)\t[01]\t/\1\t2\t/' "$box"/target/proof/mutantkit/times*; red "a run of MutantKit that broke off" "MutantKit gave no verdict on $proof"
again; sed -i '1s/^/-- CONSTRUCTED, NOT YET PROVEN\n/' "$box/$path"; save x session_01Another; red "no proof that counts" "no theorem counts, so this run showed nothing"
again; sed -i 's/^\(PROOF\t[^\t]*'"$theorem"'\t\)[0-9]*\t[0-9]*/\10\t0/' "$box/target/proof/mutantkit/$proof.log"; red "a theorem that no break was tried on" "$theorem does not hold up"
again; echo "ONLY codegen.$proof.$theorem: no other code than codegen.CursorMath.outside meets it, proved by it says for every input what a.reader reads in the text" >> "$box/target/proof/mutantkit/$proof.log"
echo "-- Changed." >> "$box/$tools/llvm_ops.lean"; save x session_01Another; red "a reader of the text that changed after the signatures" "what its reading of the text rests on has changed since"
again; echo "ONLY codegen.$proof.$theorem: no other code than codegen.CursorMath.outside meets it, proved by it says for every input what a.reader reads in the text" >> "$box/target/proof/mutantkit/$proof.log"
git -C "$box" update-ref refs/remotes/origin/main honest; red "a reading of a text, signed on main without its machine" "does not say for which machine it holds"
again; echo "  LETS codegen.$proof.$theorem: outside, + for -, caught by codegen.$proof.nobodys" >> "$box/target/proof/mutantkit/$proof.log"; red "a theorem that leans on an unsigned one" "it leaves a change to nobodys, which does not count: nobody signed it"

again; sed -i "/^PROOF\t[^\t]*$theorem\t/d" "$box/target/proof/mutantkit/$proof.log"; echo "PROOF	another	0	0	lemma, names no code	-" >> "$box/target/proof/mutantkit/$proof.log"; red "a signed theorem that MutantKit left out" "agents signed $theorem of $proof, and it left the count"
# Fakes that somebody lists as proofs that count. MutantKit has to refuse each by name.
planted=scripts/proof/proof-guard/fakes
again
cp "$real/$planted"/forging/*.lean "$box/$tools/"
printf "$tools/%s.lean | %s | $tools/fees.lean | test\\n" ForgingLib lemmas ForgingProofs proof >> "$box/$guard/manifest.txt"
cat > "$box/$tools/TwinProofs.lean" <<LEAN
$(awk '/^theorem|^private|^\/--/ && !done { done = 1; print "/-- FAKE: another claim under the name of a signed one. -/\ntheorem '"$theorem"' (index first count : BitVec 64) : codegen.CursorMath.outside index first count = !decide (index - first < count) := by\n  unfold codegen.CursorMath.outside; split <;> simp [*]" } !done' "$box/$path")
end codegen.ListCursorMathProofs
LEAN
echo "$tools/TwinProofs.lean | proof | $code | test" >> "$box/$guard/manifest.txt"
printf 'import fees\ntheorem itself (weight : Nat) : demo.Fees.fee weight = demo.Fees.fee weight := rfl\n' > "$box/$tools/SpacedProofs.lean"
echo "  $tools/SpacedProofs.lean  |  proof  |	$tools/fees.lean  |  test" >> "$box/$guard/manifest.txt"
save Fakes session_01Another
judge ForgingProofs SpacedProofs TwinProofs
cp -R "$box"/target/kept/. "$box/target/proof/mutantkit/"
red "a tactic that forges what the judge runs" "ForgingProofs counts, and its forging does not hold up: stays true for useless code"
red "a theorem that shares its name with a signed one in another file" "TwinProofs counts, and its $theorem does not hold up"
red "x = x on a line of the manifest with other spaces" "SpacedProofs counts, and its itself does not hold up: stays true for useless code"
again; mkdir "$box/other"; printf 'import cursor_math\ntheorem itself (a b c : BitVec 64) : codegen.CursorMath.outside a b c = codegen.CursorMath.outside a b c := rfl\n' > "$box/other/$proof.lean"
echo "other/$proof.lean | proof | $code | test" >> "$box/$guard/manifest.txt"; save x session_01Another; red "a second proof file of the same name" "two proof files are called $proof.lean"
again; printf 'import cursor_math\ntheorem itself (a b c : BitVec 64) : codegen.CursorMath.outside a b c = codegen.CursorMath.outside a b c := rfl\n' > "$box/$tools/ToldProofs.lean"
echo "$tools/ToldProofs.lean | proof | docs/told.md | test" >> "$box/$guard/manifest.txt"; save x session_01Another; red "a proof held against a document" "is held against a document"
# [PROOF-GUARD-PLANTED] The fakes about Osprey's shipped code. `--judge` had MutantKit look at each in the run of the real proofs. Here somebody lists them as proofs that
# count, and the verdict has to refuse each by name. A fake that was not judged is not refused either.
rules=src/toolchain/compiler/runtime/host_rules.lean
again
mkdir -p "$box/$(dirname "$rules")"; cp "$real/$rules" "$box/$rules"; cp -R "$real/$planted" "$box/$guard/"
mapfile -t fakes < <(cd "$real/$planted" && basename -s .lean ./*.lean)
printf "$planted/%s.lean | proof | $rules | test\\n" "${fakes[@]}" >> "$box/$guard/manifest.txt"
echo "$rules | source | test |" >> "$box/$guard/manifest.txt"
save Fakes session_01Another
for one in real lies crashes silent gone; do cp -R "$box" "$box.cases/$one"; done
# refused KIT: what the verdict says of each fake when this MutantKit judged them. `real` stands for the run on the real proofs.
refused() {
  local case=$box.cases/$1 one name what why said
  if [ "$1" = real ]; then cp -R "$real"/target/proof/mutantkit/{Fake,times}* "$case/target/proof/mutantkit/" || true
  else MUTANTKIT=$box.cases/kits/$1 PROOF_ROOT=$case bash "$here/compiled-proofs.sh" --judge /nowhere "$proof" "${fakes[@]}" > "$case/judged.log" 2>&1 || echo "no run"; fi
  ! PROOF_ROOT=$case bash "$here/compiled-proofs.sh" --verdict > "$case/said.log" 2>&1 || echo "NOT RED: a verdict on fakes only"
  while IFS='|' read -r one _ name what why; do
    said=$(grep -F -- "${one% } counts, and its ${name//[ ]/} does not hold up: " "$case/said.log" || true)
    if [ -n "$said" ] && [[ $said == *"${why# }"* ]]; then echo "red:${what% }"; else echo "NOT RED:${what% }${said:+, and only because }${said##*does not hold up: }"; fi
  done < <(grep -v '^#' "$real/$planted/list.txt")
}
refused real > "$box.cases/real.said" &
# With a MutantKit that lies, crashes, says nothing or is not there, all of this has to be red. Otherwise nobody would notice such a one.
# broken NAME WHAT REASON: the crush.sh of that kit comes from stdin. No fake may pass for refused, and the log has to hold the reason.
broken() {
  local kit=$box.cases/kits/$1
  mkdir -p "$kit"
  if [ "$1" != gone ]; then cp "${MUTANTKIT:-/opt/mutantkit}/judge-list.sh" "$kit/"; cat > "$kit/crush.sh"; chmod +x "$kit/crush.sh"; fi
  { refused "$1" > "$kit/said"
    if grep '^red:' "$kit/said" > /dev/null; then echo "NOT RED: $2: a fake passes for refused"
    elif cat "$kit/said" "$box.cases/$1"/{judged,said}.log | grep -F -- "$3" > /dev/null; then echo "red: $2"
    else echo "RED FOR ANOTHER REASON: $2, not '$3'"; fi; } > "$box.cases/$1.said" &
}
broken lies "a MutantKit that passes everything" "and only because nobody signed it" << 'KIT'
#!/usr/bin/env bash
sed -nE 's/^theorem ([^ ]+).*/PROOF\t\1\t9\t9\tpass\t9 of 9/p' "$4"
KIT
broken crashes "a MutantKit that crashes" "MutantKit gave no verdict on $proof" << 'KIT'
#!/usr/bin/env bash
kill -SEGV $$
KIT
broken silent "a MutantKit that says nothing and ends well" "MutantKit gave no verdict on $proof" <<< '#!/usr/bin/env bash'
broken gone "a MutantKit that is not there" "judge-list.sh is not there" < /dev/null
: > "$box/$guard/manifest.txt"
if bash "$here/compiled-proofs.sh" --judge /nowhere > "$box/judged.log" 2>&1; then echo "NOT RED: a run on no proofs"; else echo "red: a run on no proofs"; fi > "$box.cases/none.said"
wait
checks=$((checks + $(grep -vc '^#' "$real/$planted/list.txt") + 5))
cat "$box.cases"/*.said
good=$(cat "$box.cases"/*.said | grep -c '^red: ' || true)
echo "$checks cases tried, $good right"
[ "$good" = "$checks" ]
