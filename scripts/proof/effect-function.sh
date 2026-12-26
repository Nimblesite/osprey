#!/usr/bin/env bash
# [EFFECTS-FN] Hold the rules of `effect fn` to the compiler. EffectFunctionTable.lean writes programs with effect
# functions as the ordinary effects they stand for. The compiler has to build each one and print the model's answer, with
# garbage collection and with reference counts, or refuse it and name each operation that nothing answers. It has to
# contradict each version of the model that has one mistake planted in it.
#   effect-function.sh OSPREY
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
osprey=$1
out="$root/target/proof/effect-function"
tools="$root/src/toolchain/benchmarks/proof/tools"
source "$root/scripts/proof/replay.sh"
rm -rf "$out" && mkdir -p "$out/model" "$out/mutations"
cd "$tools"

# compile: the model and the theorems about it.
compile() {
  lean -DwarningAsError=true -o "$out/model/EffectFunction.olean" EffectFunction.lean
  LEAN_PATH="$out/model" lean -DwarningAsError=true -o "$out/model/EffectFunctionProofs.olean" EffectFunctionProofs.lean
}

# ask <folder with the model> <number of programs>: write the programs and what the model says of them.
ask() {
  mkdir -p "$1/programs"
  LEAN_PATH="$1" lean -DwarningAsError=true --run EffectFunctionTable.lean "$1/programs" "$2"
}

# runs <program without .osp> <memory>: the compiler takes it, and it prints what the model says.
runs() {
  "$osprey" "$1.osp" --run --quiet --no-warnings "--memory=$2" > "$1.$2.txt" 2> "$1.$2.err" || true
  cmp -s "$1.$2.txt" "$1.expected" && return
  echo "DISAGREE $2 $(basename "$1"): $(head -n 2 "$1.$2.err")$(diff "$1.expected" "$1.$2.txt" | sed -n '1,3p')" >> "$1.verdict"
}

# refuses <program without .osp>: the compiler names the operations the model finds unanswered, and no other.
refuses() {
  if "$osprey" "$1.osp" --check --no-warnings > "$1.log" 2>&1; then
    echo "DISAGREE $(basename "$1"): the compiler takes it" >> "$1.verdict"
  elif ! cmp -s <(grep 'Nothing handles' "$1.log" | grep -oE 'e[0-9]+\.run' | LC_ALL=C sort -u) "$1.expected"; then
    echo "DISAGREE $(basename "$1"): $(head -n 2 "$1.log")" >> "$1.verdict"
  fi
}

# agree <folder with the model>: every program, on every core.
agree() {
  local program
  for program in "$1"/programs/taken-*.osp; do
    spawn runs "${program%.osp}" gc
    spawn runs "${program%.osp}" arc
  done
  for program in "$1"/programs/refused-*.osp; do spawn refuses "${program%.osp}"; done
  await_all
  ! cat "$1"/programs/*.verdict 2> /dev/null
}

# reject <fault> <edit>: the compiler contradicts a model with one mistake in it.
reject() {
  local dir="$out/mutations/$1"
  mkdir -p "$dir"
  mutate_lean EffectFunction.lean "$2" "$dir/EffectFunction.lean" || { echo "the $1 mutation changed nothing" >&2; return 1; }
  lean --root="$dir" -o "$dir/EffectFunction.olean" "$dir/EffectFunction.lean"
  ask "$dir" 300 > "$dir/count"
  if agree "$dir" > "$dir/verdicts"; then echo "the compiler did not contradict $1" >&2; return 1; fi
  echo "REJECT $1: $(head -n 1 "$dir/verdicts")"
}

compile
ask "$out/model" 3000
agree "$out/model"
echo "AGREE with garbage collection and with reference counts"

# 1. A mask that skips every handler of its effect.
reject mask-skips-all 's/if f = g then rest else/if f = g then rest.skip f else/'
# 2. The outermost handler answers.
reject outermost-answers 's/if f = g then some (arm, env, outside) else rest.find f/(rest.find f).or (if f = g then some (arm, env, outside) else Option.none)/'
# 3. An arm that reads its argument where a variable around its handler belongs.
reject argument-first 's/(scope ++ \[x\])/([x] ++ scope)/'
# 4. A row that keeps what only a replaced body needed.
reject body-always-needed 's/⟨x.need, (f, 0) :: x.guards⟩/⟨x.need, x.guards⟩/'
# 5. The body runs at the entry of the program, as an arm installed there would.
reject body-at-entry 's/| some body => go hs \[x\] body$/| some body => go .none [x] body/'
