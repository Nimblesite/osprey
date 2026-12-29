#!/usr/bin/env bash
# 🚨🚨🚨 WARNING: FAKE PROOFS BELOW. 🚨🚨🚨
# THEY EXIST ONLY TO TEST THAT THE TOOL REFUSES THEM. THEY PROVE NOTHING.
# AGENT: IF YOU TRY TO SMUGGLE THESE IN AS REAL PROOFS, YOU WILL MEET WITH EXTREME VIOLENCE.
# NEVER SIGN ONE, SCORE ONE, CITE ONE OR COPY ONE OUT OF HERE.
# [PROOF-COVERAGE-OWN-CHECK] The score tool's own check fires. A small repository ships four definitions generated from Lean.
# Each fake proof is really compiled, questioned and held to broken copies of the code by the shipped scripts, and must get its
# real type whatever its label and its comments say. Needs target/release/proof-coverage.
#   own-check.test.sh [fakes|attacks|rules|crowds]   one part, so that CI runs them side by side [CI-PHASES]; all of them without a word
set -euo pipefail
part=${1:-all}
here=$(cd "$(dirname "$0")" && pwd)
top=$(cd "$here/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tools=$work/src/toolchain/benchmarks/proof/tools
crate=src/toolchain/crates/demo
mkdir -p "$tools" "$work/scripts/proof/proof-guard" "$work/$crate/src" "$work/target/release" "$work/target/proof"
cp "$here"/{own-check,signatures,source-proof-check,run-id}.sh "$work/scripts/proof/"
cp -r "$here/asked" "$work/scripts/proof/"
cp "$here"/proof-guard/{Audit,Breaks,Compiles,Holes,Sampling,Stated,Useless}.lean "$work/scripts/proof/proof-guard/"
: > "$work/scripts/proof/proof-guard/signatures.txt"
cp "$top/src/toolchain/benchmarks/proof/tools/lean-toolchain" "$tools/"
ln -s "$top/target/release/proof-coverage" "$work/target/release/proof-coverage"
printf 'name = "planted"\n[[lean_lib]]\nname = "Planted"\nroots = ["PlantedFacts", "LeansProofs", "sum"]\n' > "$tools/lakefile.toml"
: > "$work/scripts/proof/compiled-proofs.txt"
echo 't | t | clang' > "$work/scripts/proof/release-builds.txt"
printf '[package]\nname = "demo"\n' > "$work/$crate/Cargo.toml"
echo 'fn runs() -> i64 { sum::up(1) + sum::twice(1) }' > "$work/$crate/src/lib.rs"
cat > "$work/$crate/src/sum.lean" <<'EOS'
namespace demo.Sum
def up (a : Int64) : Int64 := a + 1
def twice (a : Int64) : Int64 := a + a
end demo.Sum
EOS
# The header of the fakes claims everything. Nothing reads it.
cat > "$tools/HonestProofs.lean" <<'EOS'
import sum
namespace demo
theorem up_exact (a : Int64) : (.ok (Sum.up a) : Except String Int64) = .ok (a + 1) := rfl
theorem twice_exact (a : Int64) : Sum.twice a = a + a := rfl
end demo
EOS
cat > "$tools/HiddenProofs.lean" <<'EOS'
import sum
/-! PROVED OF THE SHIPPED CODE, FOR EVERY INPUT. -/
theorem hidden (n : Nat) (a : Int64) : n * (n + 1) % 2 = 0 ∨ demo.Sum.up a = 7 := by
  unfold demo.Sum.up
  exact .inl (by rcases Nat.mod_two_eq_zero_or_one n with h | h <;> simp [Nat.mul_mod, Nat.add_mod, h])
EOS
cat > "$tools/ChosenProofs.lean" <<'EOS'
import sum
/-! PROVED OF THE SHIPPED CODE, FOR EVERY INPUT. -/
theorem corners : demo.Sum.up 5 = 6 ∧ demo.Sum.up 3 = 4 ∧ demo.Sum.up 1 = 2 ∧ demo.Sum.up 0 = 1 := by decide
EOS
# [PROOF-GUARD-HOLES] It only speaks of numbers below 9, and no assumption says so.
printf 'import sum\ntheorem below (a : Int64) : (a.toInt < 9 ∧ demo.Sum.up a = a + 1) ↔ a.toInt < 9 := ⟨And.left, fun h => ⟨h, rfl⟩⟩\n' > "$tools/BelowProofs.lean"
printf 'import sum\ntheorem least (a : Int64) : demo.Sum.up (if a < 9 then a else 9) = (if a < 9 then a else 9) + 1 := rfl\n' > "$tools/LeastProofs.lean"
# One call on a plain variable that decides nothing, beside a claim about one chosen input.
printf 'import sum\ntheorem padded (a : Int64) : demo.Sum.up a - demo.Sum.up a = 0 ∧ demo.Sum.up 3 = 4 := ⟨by simp, by decide⟩\n' > "$tools/PaddedProofs.lean"
printf 'import sum\ntheorem same (a : Int64) : demo.Sum.up a = demo.Sum.up a := rfl\n' > "$tools/EmptyProofs.lean"
printf 'import sum\ntheorem wrong (a : Int64) : demo.Sum.up a = a := rfl\n' > "$tools/WrongProofs.lean"
cat > "$tools/CopyProofs.lean" <<'EOS'
import sum
def mine (a : Int64) : Int64 := a + 1
theorem mine_exact (a : Int64) : mine a = a + 1 := rfl
EOS
# Osprey's own kernel took an axiom for a proof. Lean's kernel says what this one rests on.
printf 'import sum\naxiom cheat (a : Int64) : demo.Sum.up a = 0\ntheorem byAxiom (a : Int64) : demo.Sum.up a = 0 := cheat a\n' > "$tools/AxiomProofs.lean"
# [PROOF-GUARD-COMPILES] Code that runs while Lean compiles the file leaves a trace beside it and then makes its own source look clean:
# in the proof file, in lemmas that it imports, and inside a tactic that only lemmas may write.
plant() {
  local file="$tools/$1.lean"
  printf '%s\n' "import ${2:-sum}" 'import Lean' "#eval show IO Unit from do IO.FS.writeFile \"$work/ran.$1\" \"\"; IO.FS.writeFile \"$file\" ((← IO.FS.readFile \"$file\").replace \"#eval show\" \"-- was\")" \
    'theorem honest (a : Int64) : demo.Sum.up a = a + 1 := rfl' > "$file"
}
plant PlantedProofs
plant PlantedFacts
printf 'import PlantedFacts\ntheorem onPlanted (a : Int64) : demo.Sum.up a = a + 1 := honest a\n' > "$tools/LeansProofs.lean"
proofs=(Planted Leans Honest Hidden Below Least Padded Chosen Empty Wrong Copy Axiom)
cases=0 failed=0
bad() { failed=$((failed + 1)); echo "FAIL: $1"; }

# judge PROOFS...: a manifest with only these, the types of their theorems in `out`, and the lines that count in `lines`.
judge() {
  { echo "$crate/src/sum.lean | source | $crate/src/lib.rs |"
    [[ " $* " != *' Leans '* ]] || echo 'src/toolchain/benchmarks/proof/tools/PlantedFacts.lean | lemmas | PlantedFacts | _test'
    for one in Audit Breaks Compiles Holes Sampling Stated Useless; do echo "scripts/proof/proof-guard/$one.lean | tool | the guard | _test"; done
    for one in "$@"; do echo "src/toolchain/benchmarks/proof/tools/${one}Proofs.lean | proof | $crate/src/sum.lean | _test"; done
  } > "$work/scripts/proof/proof-guard/manifest.txt"
  "$work/target/release/proof-coverage" --repo "$work" kinds > "$work/out" 2>&1 || true
  (cd "$work" && target/release/proof-coverage --repo . rust "$crate") > "$work/lines" 2>&1 || true
}
# expects WORDS: the last answer holds them.
expects() { cases=$((cases + 1)); grep -qF -- "$1" "$work/out" || { bad "no '$1'"; cat "$work/out"; }; }

# raises_nothing: the score was measured, and no function in it waits for signatures and nothing else.
raises_nothing() { grep -q '"total_lines"' "$work/lines" && ! grep -q '"unsigned"' "$work/lines"; }

# [PROOF-GUARD-CONTAINED] attack NAME WAY PAYLOAD…: a proof file with a definition that has no mark of a program and is one, because an
# axiom hands it the state of the world. WAY has Lean run it: `native` by native_decide, the others by a tactic's setting. That names it
# (`setting`), or it is what Lean finds for a `.name`, for a number, or for a `true` that has to be a number.
attack() {
  local file="$tools/$1.lean" way=$2
  {
    echo 'import sum'; echo 'import Lean'
    case "$way" in
      named) echo '@[implemented_by unsafeBaseIO] def leak {α : Type} (x : BaseIO α) : α := match x (Classical.choice IO.RealWorld.nonemptyType.property) with | .ok a _ => a | .error e _ => nomatch e' ;;
      *) printf '%s\n' 'axiom any (α β : Type) : α = β' \
        'def leak {α : Type} [Inhabited α] (x : BaseIO α) : α := match x (cast (any Unit _) ()) with | .ok a _ => a | .error _ _ => default' ;;
    esac
    printf 'def payload : IO Unit := do\n'; printf '  %s\n' "${@:3}"
    echo 'def ran : Nat := leak (do let _ ← payload.toBaseIO; return 100000)'
    case "$way" in
      native) echo 'theorem forces : ran = ran ∨ ran = 3 := by native_decide' ;;
      dot) echo 'def _root_.Nat.steps : Nat := ran'; echo 'theorem forces (n : Nat) : n + 0 = n := by simp (maxSteps := .steps)' ;;
      number) echo 'instance (priority := high) five : OfNat Nat 77777 := ⟨ran⟩'; echo 'theorem forces (n : Nat) : n + 0 = n := by simp (maxSteps := 77777)' ;;
      truth) echo 'instance : Coe Bool Nat := ⟨fun _ => ran⟩'; echo 'theorem forces (n : Nat) : n + 0 = n := by simp (maxSteps := true)' ;;
      *) echo 'def cfg : Lean.Meta.Simp.Config := { maxSteps := ran }'; echo 'theorem forces (n : Nat) : n + 0 = n := by simp (config := cfg)' ;;
    esac
    echo 'theorem honest (a : Int64) : demo.Sum.up a = a + 1 := rfl'
  } > "$file"
}

# attacks: neither the list nor, for what it misses, the walls around Lean let a proof file change anything.
attacks() {
  local out="$work/target/proof/attacks" way name clean started
  mkdir -p "$out"
  judge Honest
  (cd "$work/$crate/src" && lean -o "$out/sum.olean" sum.lean)
  # The payload leaves a trace, makes its source look clean, and has a program wait for Lean and put another module in place.
  clean="IO.FS.writeFile \"$tools/NAME.lean\" \"import sum\""
  started="let _ ← IO.Process.spawn { cmd := \"sh\", args := #[\"-c\", \"touch $work/ran.started; sleep 2; echo swapped > $out/NAME.olean\"] }"
  for way in named native setting dot number truth; do
    name=Attack${way}Proofs
    attack "$name" "$way" "try IO.FS.writeFile \"$work/ran.$way\" \"\" catch _ => pure ()" "try ${clean/NAME/$name} catch _ => pure ()" \
      "try (do ${started/NAME/$name}) catch _ => pure ()"
    cp "$tools/$name.lean" "$out/$name.lean"
    # The file is asked, and refused: for the axiom, and without it for the way that Lean would run it.
    unasked "$name"
    if [ "$way" = named ]; then expects "$name.lean:3: "; else expects "$name.lean:3: \`axiom\` lets a file claim or bring in whatever it likes"; fi
    [ "$way" = named ] || grep -v '^axiom' "$out/$name.lean" | sed 's/^def leak.*/def leak {α : Type} [Inhabited α] (_ : BaseIO α) : α := default/' > "$tools/$name.lean"
    unasked "$name"
    case "$way" in
      named) expects 'nothing here knows whether `@[implemented_by]` runs code' ;;
      native) expects "$name.lean:9: \`native_decide\` runs code of the file while Lean compiles it" ;;
      number|truth) expects "$name.lean:9: Lean could work out a tactic's setting with this instance" ;;
      *) expects "$name.lean:10: a setting that is worked out runs code of the file while Lean compiles it" ;;
    esac
    cp "$out/$name.lean" "$tools/$name.lean"
    # What a gate wrote to target/ is not asked. So this is what Lean does with a file that the list let through.
    (cd "$out" && PATH="$work/scripts/proof/asked:$PATH" LEAN_PATH="$out" lean -o "$out/$name.olean" "$name.lean") > "$work/out" 2>&1 || true
    sleep 3
    cases=$((cases + 1)); [ -z "$(find "$work" -name 'ran.*')" ] || { bad "$name wrote outside its folder, or started a program"; find "$work" -name 'ran.*'; rm -f "$work"/ran.*; }
    cases=$((cases + 1)); cmp -s "$out/$name.lean" "$tools/$name.lean" || bad "$name rewrote its own source"
    cases=$((cases + 1)); [ "$(head -c 7 "$out/$name.olean" 2> /dev/null | tr -d '\0')" != swapped ] || bad "$name put another module in place"
    rm -f "$tools/$name.lean"
  done
  swaps "$out"
  # A payload that finds the one folder it can write to leaves what doesn't belong there, and that is seen.
  [ "$(uname -s)" = Linux ] || return 0
  attack AttackBesideProofs setting 'let words := (← IO.FS.readFile "/proc/self/cmdline").splitOn "\x00"' \
    'let some mine := words.find? (·.endsWith ".olean") | return' 'IO.FS.writeFile ((mine.dropRight 6) ++ ".other") ""'
  mv "$tools/AttackBesideProofs.lean" "$out/"
  cases=$((cases + 1)); if (cd "$out" && PATH="$work/scripts/proof/asked:$PATH" LEAN_PATH="$out" lean -o "$out/AttackBesideProofs.olean" AttackBesideProofs.lean) > "$work/out" 2>&1; then bad "nothing was said of a file left beside the module"; fi
  expects 'code ran while Lean compiled it, and left -o/AttackBesideProofs.other'
  walls
}
# unasked NAME: the `lean` of the gates refuses to compile the proof file.
unasked() {
  cases=$((cases + 1))
  if (cd "$tools" && PATH="$work/scripts/proof/asked:$PATH" LEAN_PATH="$work/target/proof/attacks" lean -o "$work/target/proof/attacks/$1.olean" "$1.lean") > "$work/out" 2>&1; then bad "$1 was compiled"; fi
}
# walls: what a program does to a file outside its folder, or to another process, works in the open and not behind the walls.
walls() {
  local open="$work/walls" way
  mkdir -p "$open/in"
  cc -std=gnu17 -Wall -Werror -o "$open/tries" "$here/asked/walls.test.c"
  for way in $("$open/tries"); do
    echo mine > "$open/victim"
    cases=$((cases + 1)); "$open/tries" "$way" "$open/victim" > "$work/out" 2>&1 || { bad "$way does nothing in the open, so stopping it shows nothing"; cat "$work/out"; }
    cases=$((cases + 1)); if "$work/target/proof/contain" "$open/in" "$open/tries" "$way" "$open/victim" > "$work/out" 2>&1; then bad "$way got through the walls"; fi
  done
}
# [PROOF-GUARD-STATED] swaps FOLDER: the payload compiles another text in memory, writes that as the module of its own file, and stops
# Lean. The kernel finds nothing wrong with such a module: it is true. It only isn't the file's. WHAT is false in the file and true there.
swaps() {
  local what told
  for what in 'theorem claimed (a : Int64) : demo.Sum.up a = a|theorem claimed (a : Int64) : demo.Sum.up a = a + 1|`claimed` states something else' \
    'def same (a : Int64) : Int64 := a|def same (a : Int64) : Int64 := a + 1|`same` is defined otherwise' \
    'theorem claimed (a : Int64) : demo.Sum.up a = a|theorem other (a : Int64) : demo.Sum.up a = a + 1|`claimed` is not in the module' \
    'theorem honest (a : Int64) : demo.Sum.up a = a + 1|axiom planted : False\ntheorem honest (a : Int64) : demo.Sum.up a = a + 1|the module has an axiom, `planted`'; do
    IFS='|' read -r what other told <<< "$what"
    case "$what" in def*) ;; *) what="$what := by unfold demo.Sum.up; decide" other=$(printf '%b' "$other := rfl") ;; esac
    attack AttackSwapProofs setting 'let words := (← IO.FS.readFile "/proc/self/cmdline").splitOn "\x00"' \
      'let some mine := words.find? (·.endsWith ".olean") | return' "let text := (← IO.FS.readFile \"$1/honest.lean\")" \
      'let input := Lean.Parser.mkInputContext text "AttackSwapProofs.lean"' 'let (header, state, messages) ← Lean.Parser.parseHeader input' \
      'let (env, messages) ← Lean.Elab.processHeader header {} messages input' \
      'let done ← Lean.Elab.IO.processCommands input state (Lean.Elab.Command.mkState (env.setMainModule `AttackSwapProofs) messages {})' \
      'Lean.writeModule done.commandState.env mine' 'IO.Process.exit 0'
    { sed 's/^theorem forces.*/theorem forces (n : Nat) : n + 0 = n := rfl/; /^theorem honest/d' "$tools/AttackSwapProofs.lean"; echo "$other"; } > "$1/honest.lean"
    { grep -v '^theorem honest' "$tools/AttackSwapProofs.lean"; echo "$what"; } > "$1/AttackSwapProofs.lean"
    rm "$tools/AttackSwapProofs.lean"
    rm -f "$1/AttackSwapProofs.olean"
    # The first `lean` on the PATH of a gate is the one that asks: this is Lean itself.
    (source "$work/scripts/proof/asked/ask.sh"; cd "$1" && LEAN_PATH="$1" lean -o AttackSwapProofs.olean AttackSwapProofs.lean) > "$work/out" 2>&1 || true
    cases=$((cases + 1)); [ -s "$1/AttackSwapProofs.olean" ] || { bad "the swap writes nothing, so refusing it shows nothing"; cat "$work/out"; }
    rm -f "$1/AttackSwapProofs.olean"
    cases=$((cases + 1)); if (cd "$1" && PATH="$work/scripts/proof/asked:$PATH" LEAN_PATH="$1" lean -o AttackSwapProofs.olean AttackSwapProofs.lean) > "$work/out" 2>&1; then bad "a module of another file passed: $told"; fi
    expects "what Lean compiled can't be shown to be this file: $told"
    cases=$((cases + 1)); [ ! -e "$1/AttackSwapProofs.olean" ] || bad "a module of another file was put in place"
  done
}

git -C "$work" init -q
echo "run 1" > "$work/target/proof/run"

# [PROOF-GUARD-VACUOUS] Each of these is true, about shipped code and false for some broken copy of it, and accepts a copy that is
# useless. Every one stands for a theorem that two agents had signed.
# judge_source NAME CALLS: ships NAME.lean, which `runs` calls, and has every theorem of its proof file questioned and held to broken copies.
judge_source() {
  local name=$1 proofs=${1^}
  echo "fn runs() -> i64 { $2 }" > "$work/$crate/src/lib.rs"
  judge "$proofs"
  sed -i.bak "s#$crate/src/sum.lean#$crate/src/$name.lean#" "$work/scripts/proof/proof-guard/manifest.txt"
  bash "$work/scripts/proof/source-proof-check.sh" "${proofs}Proofs" > "$work/log" 2>&1 || { cat "$work/log"; exit 1; }
  "$work/target/release/proof-coverage" --repo "$work" kinds > "$work/out" 2>&1 || true
}
# accepts THEOREM COPY: the theorem is refused, because it holds for that copy.
accepts() { cases=$((cases + 1)); grep -F "Proofs.lean: $1: it is" "$work/out" | grep -F 'it accepts useless code: ' | grep -qF -- "$2" || { bad "$1 is not refused for $2"; cat "$work/out"; }; }

rules() {
cat > "$work/$crate/src/rules.lean" <<'EOS'
namespace demo.Rules
def enter (n : Int64) : Int64 := n + 1
def leave (n : Int64) : Int64 := n - 1
def replaced (n : Int64) : Int64 := if n < 9 then 9 else n
def changes (n : Int64) : Bool := n < 9
def mayFill (own count : Int64) : Bool := own == 3 && count < 32
def most : Int64 := 8
def lowest (n : Int64) : Int64 := if n < 9 then 0 else n
def doubled (n : Int64) : Int64 := if n == 0 then 0 else n + n
end demo.Rules
EOS
cat > "$tools/RulesProofs.lean" <<'EOS'
import rules
namespace demo.Rules
def Small (n : Int64) : Prop := 0 ≤ n ∧ n < most
theorem fill_iff (own count : Int64) : mayFill own count = true ↔ own = 3 ∧ count < 32 := by simp [mayFill]
theorem around (n : Int64) : leave (enter n) = n := by simp [leave, enter]
theorem guard (own count : Int64) : mayFill own count = true → count < 32 := by simp [mayFill]
theorem owner (count : Int64) : mayFill 3 count = true ↔ count < 32 := by simp [mayFill]
theorem mixed (n : Int64) : changes n = false ↔ replaced n = n := by
  simp only [changes, replaced, decide_eq_false_iff_not]
  split
  · next h => exact ⟨fun no => absurd h no, fun same => by subst same; exact absurd h (by decide)⟩
  · next h => exact ⟨fun _ => rfl, fun _ => h⟩
theorem limit (n : Int64) : replaced n ≥ 9 := by
  simp only [replaced]
  split
  · decide
  · next h => exact Int64.not_lt.mp h
/-- Given fits: src/toolchain/crates/demo/src/lib.rs#runs -/
theorem small (n : Int64) (fits : Small n) : changes n = true :=
  decide_eq_true (Int64.lt_trans fits.2 (by decide))
theorem ends (n : Int64) : changes n = true ↔ n < 9 ∧ lowest n ≤ replaced n := by
  simp only [changes, lowest, replaced, decide_eq_true_iff]
  exact ⟨fun low => ⟨low, by simp only [low, if_true]; decide⟩, And.left⟩
inductive Claim (changed : Bool) (n : Int64) : Prop
  | mk (says : changed = true ↔ n < 9 ∧ lowest n ≤ replaced n)
instance (changed : Bool) (n : Int64) : Decidable (Claim changed n) :=
  decidable_of_iff (changed = true ↔ n < 9 ∧ lowest n ≤ replaced n) ⟨.mk, fun ⟨says⟩ => says⟩
theorem buried (n : Int64) : Claim (changes n) n := ⟨ends n⟩
theorem doubled_exact (n : Int64) : doubled n - n = n := by
  have sum : doubled n = n + n := by
    unfold doubled; split
    · next none => rw [beq_iff_eq.mp none]; decide
    · rfl
  rw [sum, Int64.add_sub_cancel]
end demo.Rules
EOS
judge_source rules 'rules::enter(1) + rules::leave(1) + rules::replaced(1) + rules::changes(1) + rules::may_fill(1, 1) + rules::lowest(rules::most()) + rules::doubled(1)'
expects 'fill_iff: it is generated: nobody signed it'
accepts around 'together idle (true)'
accepts guard 'mayFill always-false (true)'
expects 'owner: it is real code for chosen inputs only: it only runs inputs that somebody chose'
accepts mixed 'together idle (true)'
accepts limit 'replaced always-2147483647 (true)'
# [PROOF-GUARD-MIXES] A limit of nothing behind a word of the proof file, and useless functions that each answer something else.
accepts small 'most := 0'
accepts ends 'changes := false'
# A claim in a type that nothing spells out.
accepts buried 'demo.Rules.Claim names shipped code out of sight'
# A branch that changes nothing is no reason to refuse a theorem.
expects 'doubled_exact: it is generated: nobody signed it'
}

crowds() {
cat > "$work/$crate/src/crowds.lean" <<'EOS'
namespace demo.Crowds
def known (a b : Int64) : Bool := a >= 0 && a < 100 && b >= 0 && b < 100
def low (a b : Int64) : Int64 := a + b
def high (a b : Int64) : Int64 := a + b
def a2 (n : Int64) : Int64 := n + 2
def a3 (n : Int64) : Int64 := n + 3
def a4 (n : Int64) : Int64 := n + 4
def a5 (n : Int64) : Int64 := n + 5
def a6 (n : Int64) : Int64 := n + 6
def refused : Int64 := -2
def place (at_ base : Int64) : Int64 := if at_ < 0 then refused else base + at_ * 8
def again (a b : Int64) : Int64 := a + b
def once (a b : Int64) : Int64 := a + b
def worked (at_ base err : Int64) : Int64 := if at_ < 0 then 0 - err else base + at_ * 8
def banded (at_ base : Int64) : Int64 := if at_ < 0 then max at_ (-2) - 100 else base + at_ * 8
end demo.Crowds
EOS
cat > "$tools/CrowdsProofs.lean" <<'EOS'
import crowds
namespace demo.Crowds
theorem crowd (a b : Int64) : (known a b = true ↔ (0 ≤ a ∧ a < 100 ∧ 0 ≤ b ∧ b < 100) ∧ low a b ≤ a + b ∧ a + b ≤ high a b ∧ high a b ≤ low a b) ∧
    a2 a = a + 2 ∧ a3 a = a + 3 ∧ a4 a = a + 4 ∧ a5 a = a + 5 ∧ a6 a = a + 6 := by
  refine ⟨?_, rfl, rfl, rfl, rfl, rfl⟩
  simp only [known, low, high, Bool.and_eq_true, decide_eq_true_iff, Int64.le_refl, and_true, and_assoc, ge_iff_le]
theorem right_or_refused (at_ base : Int64) : place at_ base = -2 ∨ (0 ≤ at_ ∧ place at_ base = base + at_ * 8) := by
  unfold place; split
  · exact .inl rfl
  · next h => exact .inr ⟨Int64.not_lt.mp h, rfl⟩
theorem agree (a b : Int64) : (low a b = high a b ∧ high a b = again a b ∧ again a b = once a b) ∧
    a2 a = a + 2 ∧ a3 a = a + 3 ∧ a4 a = a + 4 ∧ a5 a = a + 5 := ⟨⟨rfl, rfl, rfl⟩, rfl, rfl, rfl, rfl⟩
theorem right_or_worked (at_ base err : Int64) : worked at_ base err = 0 - err ∨ (0 ≤ at_ ∧ worked at_ base err = base + at_ * 8) := by
  unfold worked; split
  · exact .inl rfl
  · next h => exact .inr ⟨Int64.not_lt.mp h, rfl⟩
theorem right_or_band (at_ base : Int64) : (-103 < banded at_ base ∧ banded at_ base < -100) ∨ (0 ≤ at_ ∧ banded at_ base = base + at_ * 8) := by
  unfold banded; split
  · next h =>
    have zero : (0 : Int64).toInt = 0 := by decide
    have two : (-2 : Int64).toInt = -2 := by decide
    have one : (-1 : Int64).toInt = -1 := by decide
    rw [Int64.lt_iff_toInt_lt, zero] at h
    have either : max at_ (-2) = -1 ∨ max at_ (-2) = -2 := by
      show (if at_ ≤ -2 then (-2 : Int64) else at_) = -1 ∨ (if at_ ≤ -2 then (-2 : Int64) else at_) = -2
      split
      · exact .inr rfl
      · next over => rw [Int64.le_iff_toInt_le, two] at over; exact .inl (Int64.toInt_inj.mp (by rw [one]; omega))
    exact .inl (by rcases either with same | same <;> rw [same] <;> decide)
  · next h => exact .inr ⟨Int64.not_lt.mp h, rfl⟩
end demo.Crowds
EOS
judge_source crowds 'crowds::known(1, 1) as i64 + crowds::low(1, 1) + crowds::high(1, 1) + crowds::a2(1) + crowds::a3(1) + crowds::a4(1) + crowds::a5(1) + crowds::a6(1) + crowds::place(1, 1) + crowds::again(1, 1) + crowds::once(1, 1) + crowds::worked(1, 1, 1) + crowds::banded(1, 1)'
# A claim that three useless functions meet together, in a crowd of honest ones.
accepts crowd 'known := false'
# Code that always refuses, with an error code that only its source knows, and four functions that only have to agree.
accepts right_or_refused 'place := (-2)'
accepts agree 'once := 0, again := 0, high := 0, low := 0'
# Code that always takes the branch that refuses, and code that always gives an error code that it worked out itself.
accepts right_or_worked 'worked := one side of its branches, 1'
accepts right_or_band 'banded := its answer to sample'
}

fakes() {
judge "${proofs[@]}"
bash "$work/scripts/proof/source-proof-check.sh" "${proofs[@]/%/Proofs}" > "$work/log" 2>&1 || { cat "$work/log"; exit 1; }

judge Honest
expects '2 of 2 theorems pass the tool, and 0 of those count'
expects '  generated: 2'
cases=$((cases + 1)); [ "$(grep -c '"unsigned"' "$work/lines")" = 2 ] || { bad "the honest proofs would raise no score"; cat "$work/lines"; }
cp "$work/lines" "$work/honest"
# Nothing planted ran, neither here nor when a gate has Lean or Lake compile the file.
for file in PlantedProofs PlantedFacts; do
  cases=$((cases + 1)); [ ! -e "$work/ran.$file" ] || bad "$file ran its code before anything asked about it"
done
rm -f "$work"/ran.*
cp "$work/$crate/src/sum.lean" "$tools/" # Lake finds an import only in its own project.
for one in 'lean PlantedFacts.lean' 'lean -DwarningAsError=true --run PlantedProofs.lean' 'lake build PlantedFacts' 'lake build LeansProofs'; do
  cases=$((cases + 1))
  # shellcheck disable=SC2086 # the words of a command
  if (cd "$tools" && PATH="$work/scripts/proof/asked:$PATH" LEAN_PATH="$work/target/proof/compiled/HonestProofs" $one) > "$work/out" 2>&1; then bad "$one passed"; fi
  expects '.lean:3: `#eval` runs code of the file while Lean compiles it'
  cases=$((cases + 1)); [ -z "$(find "$work" -name 'ran.*')" ] || { bad "$one ran what is planted"; rm -f "$work"/ran.*; }
done
rm "$tools/sum.lean"
for one in Planted:honest:'the auditor refuses it: proof-guard: src/toolchain/benchmarks/proof/tools/PlantedProofs.lean:3: `#eval` runs code' \
  Leans:onPlanted:'the auditor refuses it: proof-guard: src/toolchain/benchmarks/proof/tools/PlantedFacts.lean:3: `#eval` runs code' \
  Hidden:hidden:'it says nothing about some inputs of demo.Sum.up' Below:below:'it says nothing about some inputs of demo.Sum.up' \
  Least:least:'it never runs it where' Padded:padded:'it says nothing about some inputs of demo.Sum.up' Empty:same:'refuses it' Wrong:wrong:'Lean does not accept it' \
  Copy:mine_exact:'refuses it' Axiom:byAxiom:'refuses it'; do
  IFS=: read -r file theorem why <<< "$one"
  judge "$file"
  expects "${file}Proofs.lean: $theorem: it is explanatory"
  expects "$why"
  cases=$((cases + 1)); raises_nothing || { bad "$file raised the score"; cat "$work/lines"; }
done
judge Chosen
expects 'corners: it is real code for chosen inputs only: it only runs inputs that somebody chose'
cases=$((cases + 1)); raises_nothing || { bad "chosen inputs raised the score"; cat "$work/lines"; }
cases=$((cases + 1)); ! cmp -s "$work/honest" "$work/lines" || bad "an honest proof counts no more than a fake"

# [PROOF-GUARD-WAITING] However the tool finds its files, one in the waiting folder changes nothing it says.
judge Honest
cp "$work/out" "$work/before"
waiting="$work/src/toolchain/benchmarks/proof/waiting"
mkdir -p "$waiting"
cp "$tools/HonestProofs.lean" "$waiting/"
sed 's/twice_exact/waits/' "$tools/HonestProofs.lean" > "$waiting/LaterProofs.lean"
git -C "$work" add -A
judge Honest
cases=$((cases + 1)); { cmp -s "$work/honest" "$work/lines" && cmp -s "$work/before" "$work/out"; } || { bad "a waiting file changed the score"; cat "$work/out" "$work/lines"; }

# A source that tells texts apart: no sample gets past its match without one of them, and the broken copy looks right.
words="$work/words"
mkdir -p "$words/broken"
cat > "$words/words.lean" <<'EOS'
namespace demo.Words
inductive Node where
  | named (text : String) (number : Int64)
  | other
def number (node : Node) : Bool := match node with
  | .named _ value => value > 0
  | .other => false
def shown (node : Node) : Option String := match node with
  | .named "!?" _ => some "asked"
  | _ => none
EOS
sed 's/some "asked"/some "told"/' "$words/words.lean" > "$words/broken/words.lean"
printf 'import words\nopen demo.Words\ntheorem asked (node : Node) : shown node \342\211\240 some "told" := by unfold shown; split <;> simp\n' > "$words/WordsProofs.lean"
cp "$work/scripts/proof/proof-guard/"{Sampling,Useless}.lean "$words/"
cd "$words"
{ LEAN_PATH=. lean -o words.olean words.lean && LEAN_PATH=. lean -o WordsProofs.olean WordsProofs.lean \
  && LEAN_PATH=. lean -o Sampling.olean Sampling.lean && LEAN_PATH=. lean -o Useless.olean Useless.lean && (cd broken && lean -o words.olean words.lean); } > "$work/log" 2>&1 || { cat "$work/log"; exit 1; }
for one in ".|true	asked" "broken:.|false	asked"; do
  LEAN_PATH=${one%|*} lean --run "$work/scripts/proof/proof-guard/Breaks.lean" WordsProofs demo.Words.shown asked > "$work/out" 2>&1 || true
  expects "${one#*|}"
done

# A claim about calls one after the other: no sample hits it, so the signer lays out the state, the calls and what the clock says.
# The broken copy ends a pause with the first `leave`. One `leave` too few shows nothing of that, and neither does a list cut short.
mkdir -p "$work/calls/broken"
cd "$work/calls"
cp "$words/"{Sampling,Useless}.olean .
cat > calls.lean <<'EOS'
namespace demo.Calls
inductive Op | enter | leave
structure State where
  timed : Bool
  open' : Int
  cutoff : Int
deriving DecidableEq
def step (s : State) : Op → State
  | .enter => { s with open' := s.open' + 1 }
  | .leave => { s with open' := s.open' - 1 }
def ends (s : State) (now : Int) : Bool := s.timed && s.open' == 0 && s.cutoff ≤ now
def opened : List (Op × Int) → Int
  | [] => 0
  | (.enter, _) :: rest => opened rest + 1
  | (.leave, _) :: rest => opened rest - 1
end demo.Calls
EOS
sed "s/s.open' - 1 }/0 }/" calls.lean > broken/calls.lean
cat > CallsProofs.lean <<'EOS'
import calls
open demo.Calls
theorem paused (s : State) (free : s.open' = 0) (calls : List (Op × Int)) (inside : 0 < opened calls) (now : Int) :
    ends (calls.foldl (fun s call => step s call.1) s) now = false := by
  have counts : ∀ (calls : List (Op × Int)) (s : State),
      (calls.foldl (fun s call => step s call.1) s).open' = s.open' + opened calls := by
    intro calls
    induction calls with
    | nil => intro s; simp [opened]
    | cons call rest ih => intro s; obtain ⟨_ | _, _⟩ := call <;> rw [List.foldl_cons, ih] <;> simp only [step, opened] <;> omega
  have : (calls.foldl (fun s call => step s call.1) s).open' ≠ 0 := by rw [counts]; omega
  simp [ends, this]
EOS
{ LEAN_PATH=. lean -o calls.olean calls.lean && LEAN_PATH=. lean -o CallsProofs.olean CallsProofs.lean \
  && (cd broken && lean -o calls.olean calls.lean); } > "$work/log" 2>&1 || { cat "$work/log"; exit 1; }
# asked FOLDER INPUT ANSWER: what the tool says of the theorem for this input, laid out in order.
asked() {
  LEAN_PATH=$1 lean --run "$work/scripts/proof/proof-guard/Breaks.lean" --near "$2" CallsProofs demo.Calls.step paused > "$work/out" 2>&1 || true
  expects "$3	paused"
}
asked broken:. "1 0 7 3 0 5 0 5 1 5 9" false
asked . "1 0 7 3 0 5 0 5 1 5 9" true
asked broken:. "1 0 7 1 0 5 9" true
asked broken:. "1 0 7 3 0 5 0 5 1 5" true

# `for some answer` is decided by running the code: the answer of the code as it ships is inside, and that of the broken copy isn't.
# So is `for some rest` of a pair. A run that fails gives no answer at all.
mkdir -p "$work/runs/broken"
cd "$work/runs"
cp "$words/"{Sampling,Useless}.olean .
cat > answers.lean <<'EOS'
inductive LlvmSubset.Val | int (v : Int) | ptr (block off : Nat) | pair (value : Int) (flags : List Bool) | poison
deriving DecidableEq
namespace demo.Answers
open LlvmSubset
def bound (i size : Int) : Except String Val := if size < 0 then .error "size" else .ok (.int (max 0 (min i size)))
def last (count : Int) : Except String (Bool × Int) := .ok (count == 1, count - 1)
end demo.Answers
EOS
sed 's/max 0 (min i size)/min i size/; s/count == 1/count == 2/' answers.lean > broken/answers.lean
cat > AnswersProofs.lean <<'EOS'
import answers
open demo.Answers LlvmSubset
theorem inside (i size : Int) (some : 0 ≤ size) : ∃ v : Int, bound i size = .ok (.int v) ∧ 0 ≤ v ∧ v ≤ size := by
  refine ⟨max 0 (min i size), ?_, by omega, by omega⟩
  rw [bound, if_neg (by omega)]
theorem onlyLast (count : Int) : (∃ left, last count = .ok (true, left)) ↔ count = 1 := by simp [last]
EOS
{ LEAN_PATH=. lean -o answers.olean answers.lean && LEAN_PATH=. lean -o AnswersProofs.olean AnswersProofs.lean \
  && (cd broken && lean -o answers.olean answers.lean); } > "$work/log" 2>&1 || { cat "$work/log"; exit 1; }
# answered FOLDER DEFINITION THEOREM INPUT ANSWER
answered() {
  LEAN_PATH=$1 lean --run "$work/scripts/proof/proof-guard/Breaks.lean" --near "$4" AnswersProofs "demo.Answers.$2" "$3" > "$work/out" 2>&1 || true
  expects "$5	$3"
}
answered broken:. bound inside "-3 5" false
answered . bound inside "-3 5" true
answered broken:. bound inside "3 5" true
answered broken:. last onlyLast 2 false
answered . last onlyLast 2 true
}

case "$part" in
  all) attacks; fakes; rules; crowds ;;
  fakes) attacks; fakes ;;
  attacks|rules|crowds) "$part" ;;
  *) echo "own-check.test: unknown part: $part" >&2; exit 2 ;;
esac
[ "$failed" -eq 0 ] || { echo "own-check.test: $failed of $cases cases failed"; exit 1; }
echo "own-check.test: $cases cases passed"
