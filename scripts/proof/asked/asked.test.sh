#!/usr/bin/env bash
# 🚨🚨🚨 WARNING: FAKE PROOFS AND ATTACKS BELOW. 🚨🚨🚨
# THEY EXIST ONLY TO TEST THAT THE GATES REFUSE THEM. THEY PROVE NOTHING. NEVER SIGN, SCORE, CITE OR COPY ONE.
# [PROOF-GUARD-COMPILES] [PROOF-GUARD-CONTAINED] [PROOF-GUARD-STATED] The `lean` and `lake` that every gate compiles a proof with refuse
# a file that runs code, hold what they missed behind walls, and refuse a module that is not its file's. A small repository ships
# generated code, and hostile proof files are really compiled in it. MutantKit has its own tests for the fakes that it judges.
#   asked.test.sh
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
top=$(cd "$here/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
tools=$work/src/toolchain/benchmarks/proof/tools
crate=src/toolchain/crates/demo
mkdir -p "$tools" "$work/scripts/proof/proof-guard" "$work/$crate/src" "$work/target/proof"
cp -r "$here/asked" "$work/scripts/proof/"
cp "$here"/proof-guard/{Audit,Compiles,Stated}.lean "$work/scripts/proof/proof-guard/"
cp "$top/src/toolchain/benchmarks/proof/tools/lean-toolchain" "$tools/"
printf 'name = "planted"\n[[lean_lib]]\nname = "Planted"\nroots = ["PlantedFacts", "LeansProofs", "sum"]\n' > "$tools/lakefile.toml"
printf 'namespace demo.Sum\ndef up (a : Int64) : Int64 := a + 1\nend demo.Sum\n' > "$work/$crate/src/sum.lean"
{ echo "$crate/src/sum.lean | source | $crate/src/lib.rs |"
  echo 'src/toolchain/benchmarks/proof/tools/PlantedFacts.lean | lemmas | PlantedFacts | _test'
  for one in Audit Compiles Stated; do echo "scripts/proof/proof-guard/$one.lean | tool | the guard | _test"; done
} > "$work/scripts/proof/proof-guard/manifest.txt"
git -C "$work" init -q
cases=0 failed=0
bad() { failed=$((failed + 1)); echo "FAIL: $1"; }
# expects WORDS: the last answer holds them.
expects() { cases=$((cases + 1)); grep -qF -- "$1" "$work/out" || { bad "no '$1'"; cat "$work/out"; }; }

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

# compiles_nothing: neither Lean nor Lake runs what is planted when a gate has them compile the file.
compiles_nothing() {
  cp "$work/$crate/src/sum.lean" "$tools/" # Lake finds an import only in its own project.
  for one in 'lean PlantedFacts.lean' 'lean -DwarningAsError=true --run PlantedProofs.lean' 'lake build PlantedFacts' 'lake build LeansProofs'; do
    cases=$((cases + 1))
    # shellcheck disable=SC2086 # the words of a command
    if (cd "$tools" && PATH="$work/scripts/proof/asked:$PATH" LEAN_PATH="$work/target/proof/attacks" $one) > "$work/out" 2>&1; then bad "$one passed"; fi
    expects '.lean:3: `#eval` runs code of the file while Lean compiles it'
    cases=$((cases + 1)); [ -z "$(find "$work" -name 'ran.*')" ] || { bad "$one ran what is planted"; rm -f "$work"/ran.*; }
  done
}
attacks
compiles_nothing
echo "asked.test: $cases checks, $failed failed"
[ "$failed" -eq 0 ]
