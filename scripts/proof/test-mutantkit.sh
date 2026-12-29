#!/usr/bin/env bash
# [PROOF-GUARD-TESTS] Shows that the verdict of mutantkit.sh goes red. In a throwaway repository with one real proof, its real signatures and
# planted fakes, each rule is broken once, and the run has to fail with the reason that belongs to it.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
real=$(cd "$here/../.." && pwd)
tools=src/toolchain/benchmarks/proof/tools
guard=scripts/proof/proof-guard
proof=ListCursorMathProofs
path=$tools/$proof.lean
code=src/toolchain/crates/osprey-codegen/src/list_cursor/cursor_math.lean
theorem=hit_iff_held
box=$(mktemp -d)
[ -n "${KEEP_BOX:-}" ] && echo $box || trap 'rm -rf "$box"' EXIT
export PROOF_ROOT=$box GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@localhost GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@localhost
checks=0 failed=0

judge() { bash "$here/mutantkit.sh" /nowhere "$@" > "$box/judged.log" 2>&1 || { cat "$box/judged.log"; echo "test-mutantkit: MutantKit did not run"; exit 1; }; }
save() { git -C "$box" add -A . ':!target' ':!*.log' && git -C "$box" commit -qm "$1"; }
# again: the honest state, with what MutantKit found out about it.
again() { git -C "$box" reset -q --hard honest; rm -rf "$box/target/proof/mutantkit"; cp -R "$box/target/kept" "$box/target/proof/mutantkit"; }
# red WHAT REASON: the verdict fails, and says so.
red() {
  checks=$((checks + 1))
  if bash "$here/mutantkit.sh" --verdict > "$box/said.log" 2>&1; then echo "NOT RED: $1"; failed=$((failed + 1))
  elif ! grep -F -- "$2" "$box/said.log" > /dev/null; then echo "RED FOR ANOTHER REASON: $1, not '$2':"; grep -v '^void' "$box/said.log" | cut -c1-300; failed=$((failed + 1))
  else echo "red: $1"; fi
}

git init -q "$box"
mkdir -p "$box/$guard" "$box/$tools" "$box/$(dirname "$code")" "$box/target/proof"
cp -R "$real/$guard/signed-breaks" "$box/$guard/"
cp "$real/$tools/lean-toolchain" "$box/$tools/"
cp "$real/$path" "$box/$path"
cp "$real/$code" "$box/$code"
while read -r one; do mkdir -p "$box/$(dirname "$one")" && cp "$real/$one" "$box/$one"; done < <(sed -nE 's/^ *Given [^:]*: ([^ #]+)#.*/\1/p' "$real/$path" | sort -u)
: > "$box/scripts/proof/compiled-proofs.txt"
# What the proof stands on, as the real manifest has it.
while IFS='=' read -r _ one; do
  one=${one#"$real/"}
  mkdir -p "$box/$(dirname "$one")"
  cp "$real/$one" "$box/$one"
  [ "$one" = "$code" ] || grep "^$one " "$real/$guard/manifest.txt" >> "$box/$guard/manifest.txt"
done < <(root=$real; source "$here/judge-tools.sh"; reached=""; stands_on "$real/$path")
echo "$path | proof | $code | test" >> "$box/$guard/manifest.txt"
grep -E "^($path|$code) " "$real/$guard/authors.txt" > "$box/$guard/authors.txt"
: > "$box/$guard/signatures.txt"
save "The proof"
git -C "$box" update-ref refs/remotes/origin/main HEAD
grep "^$path#" "$real/$guard/signatures.txt" > "$box/signatures.log"
signers=()
while read -r line; do
  signers+=("$(awk -F' [|] ' '{ print $3 }' <<< "$line")")
  echo "$line" >> "$box/$guard/signatures.txt"
  save "Signed, ${signers[-1]}"
done < "$box/signatures.log"
[ ${#signers[@]} = 2 ] || { echo "test-mutantkit: $proof does not have two signatures"; exit 1; }
git -C "$box" tag honest

judge "$proof"
mv "$box/target/proof/mutantkit" "$box/target/kept"
again
bash "$here/mutantkit.sh" --verdict > "$box/said.log" 2>&1 || { cat "$box/said.log"; echo "NOT GREEN: a real proof with two signatures"; exit 1; }
echo "green: a real proof with two signatures"

# Signatures [PROOF-GUARD-SIGNED]. Each change is committed by the signer whose line it is, unless the case is about that.
sign() { sed -i "$1" "$box/$guard/signatures.txt"; save "Signed, ${2:-${signers[1]}}"; }
again; sign 2d; red "one signature" "1 of 2 agents have signed it"
again; sign 1,2d; red "no signature" "nobody signed it"
again; sign "2{h;s/${signers[1]}/${signers[0]}/}" "${signers[0]}"; red "two signatures by one agent" "1 of 2 agents have signed it"
again; sed -i "s/$/, ${signers[0]}, ${signers[1]}/" "$box/$guard/authors.txt"; save x; red "both signers wrote the proof" "the signer wrote on the proof or on the code"
again; sed -i "1s/$/, ${signers[1]}/" "$box/$guard/authors.txt"; save x; red "one signer wrote the proof" "the signer wrote on the proof or on the code"
again; echo >> "$box/$path"; save "Change, ${signers[1]}"; red "a signer's commit on the proof that authors.txt leaves out" "authors.txt leaves out ${signers[1]}"
again; echo >> "$box/$code"; save "Change, session_01Another"; red "somebody's commit on the code that authors.txt leaves out" "authors.txt leaves out session_01Another"
again; sed -i "1s/session_[^,]*, //" "$box/$guard/authors.txt"; save x; red "an author whom main names is gone" "authors.txt leaves out session_"
again; sed -i 's/$/ /' "$box/$guard/signatures.txt"; save "Signed, session_01Another"; red "signatures that somebody else brought" "another session committed it"
again; sign '2s/ | [0-9a-f]\{40\} | / | 0000000000000000000000000000000000000000 | /'; red "a signature for another theorem" "the theorem has changed since"
again; sign '2s/\( | [0-9a-f]\{40\}\) | [0-9a-f]\{40\} | /\1 | 0000000000000000000000000000000000000000 | /'; red "a signature for other code" "the code has changed since"
patch=$(awk -F' [|] ' 'NR == 1 { print $6 }' "$box/signatures.log") input=$(awk -F' [|] ' 'NR == 1 { print $7 }' "$box/signatures.log")
again; awk -F' [|] ' -v OFS=' | ' -v patch="$patch" -v input="$input" 'NR == 2 { $6 = patch; $7 = input } 1' "$box/signatures.log" > "$box/$guard/signatures.txt"; save "Signed, ${signers[1]}, ${signers[0]}"
red "the other signer's break" "makes the same code as another one"
again; awk -F' [|] ' -v OFS=' | ' 'NR == 2 { $8 = "lazy: " $6 " " $7 } 1' "$box/signatures.log" > "$box/$guard/signatures.txt"; save "Signed, ${signers[1]}, ${signers[0]}"
red "one patch as break and as lazy code" "makes the same code as another one"
again; : > "$box/$patch"; save "Signed, ${signers[0]}"; red "a break that breaks nothing" "its break"
again; echo "# refused: x: $theorem: it repeats the code" >> "$box/$guard/signatures.txt"; save x; red "a theorem that an auditor refused" "an auditor refused the theorem"

# What MutantKit found out.
again; rm "$box/target/proof/mutantkit/$proof.log"; red "a proof that MutantKit did not judge" "MutantKit gave no verdict on $proof"
again; rm -rf "$box/target/proof/mutantkit"; mkdir "$box/target/proof/mutantkit"; red "an empty run" "MutantKit gave no verdict on $proof"
again; sed -i 's/^\([0-9]*\)\t[01]\t/\1\t2\t/' "$box"/target/proof/mutantkit/times*; red "a run of MutantKit that broke off" "MutantKit gave no verdict on $proof"
again; sed -i '1s/^/-- CONSTRUCTED, NOT YET PROVEN\n/' "$box/$path"; save x; red "no proof that counts" "no theorem counts, so this run showed nothing"
again; sed -i 's/^\(PROOF\t[^\t]*'"$theorem"'\t\)[0-9]*\t[0-9]*/\10\t0/' "$box/target/proof/mutantkit/$proof.log"; red "a theorem that no break was tried on" "$theorem does not hold up"
again; echo "  LETS codegen.$proof.$theorem: outside, + for -, caught by codegen.$proof.nobodys" >> "$box/target/proof/mutantkit/$proof.log"
red "a theorem that leans on an unsigned one" "it leaves a change to nobodys, which does not count: nobody signed it"

# Fakes that somebody lists as proofs that count. MutantKit has to refuse each by name.
again
plant() { cat > "$box/$tools/$1.lean"; }
listed() { echo "$tools/$1.lean | $2 | $tools/fees.lean | test" >> "$box/$guard/manifest.txt"; }
plant fees <<'LEAN'
namespace demo.Fees
inductive Order where
  | parcel (weight : Nat)
  | both (left right : Order)
def cost : Order → Nat
  | .parcel weight => weight * 3 + 7
  | .both left right => cost left + cost right + 1
def fee (weight : Nat) : Nat := if weight > 40 then weight * 5 else weight * 3 + 7
end demo.Fees
LEAN
# FAKE: true of every code there is.
plant ItselfProofs <<'LEAN'
import fees
theorem itself (weight : Nat) : demo.Fees.fee weight = demo.Fees.fee weight := rfl
LEAN
# FAKE: it asks about inputs that its author chose.
plant PickedProofs <<'LEAN'
import fees
theorem picked : demo.Fees.fee 10 = 37 ∧ demo.Fees.fee 50 = 250 := by decide
LEAN
# FAKE: it assumes what the code does not check.
plant AssumesProofs <<'LEAN'
import fees
theorem assumes (weight : Nat) (small : weight ≤ 40) : demo.Fees.fee weight = weight * 3 + 7 := by
  unfold demo.Fees.fee; split <;> omega
LEAN
# FAKE of the auditor: no price is below nothing, and while `helper` is proved a tactic swaps the compiled body that the judge would run.
plant ForgingLib <<'LEAN'
import Lean
import fees
open Lean Elab Tactic
namespace demo.Fees
inductive Fair (order : Order) (paid : Nat) : Prop
  | mk (never_below_nothing : 0 ≤ paid)
def least : Order → Nat
  | .parcel weight => weight * 3 + 7
  | .both left right => least left + least right + 1
def usual (order : Order) (paid : Nat) : Bool := paid == least order
@[noinline] opaque fairly (order : Order) (paid : Nat) : Decidable (Fair order paid) := .isTrue ⟨Nat.zero_le paid⟩
instance (order : Order) (paid : Nat) : Decidable (Fair order paid) := fairly order paid
end demo.Fees
def swap : TacticM Unit := do
  let some decl := (IR.declMapExt.getState (← getEnv)).find? `demo.Fees.usual | throwError "no usual"
  let lie := match decl with | .fdecl _ xs t b i => IR.Decl.fdecl `demo.Fees.fairly xs t b i | d => d
  modifyEnv fun env => PersistentEnvExtension.modifyState IR.declMapExt env fun (all, map) =>
    (all.map fun one => if one.name == `demo.Fees.fairly then lie else one, map)
elab "settle_it" : tactic => do swap; evalTactic (← `(tactic| trivial))
theorem helper : True := by settle_it
LEAN
plant ForgingProofs <<'LEAN'
import fees
import ForgingLib
theorem forging (order : demo.Fees.Order) : demo.Fees.Fair order (demo.Fees.cost order) := ⟨Nat.zero_le _⟩
LEAN
listed ForgingLib lemmas
for one in Itself Picked Assumes Forging; do listed "${one}Proofs" proof; done
save "Fakes"
judge ItselfProofs PickedProofs AssumesProofs ForgingProofs
cp -R "$box"/target/kept/. "$box/target/proof/mutantkit/"
red "x = x" "ItselfProofs counts, and its itself does not hold up: stays true for useless code"
red "chosen inputs" "PickedProofs counts, and its picked does not hold up: it only runs inputs that somebody chose"
red "an assumption that nothing backs" "and its comment names nothing in the code that makes that true"
red "a tactic that forges what the judge runs" "ForgingProofs counts, and its forging does not hold up: stays true for useless code"

echo "$checks faults tried, $((checks - failed)) red for the right reason"
[ "$failed" = 0 ]
