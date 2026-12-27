#!/usr/bin/env bash
# [IR-LEAN-LIFETIME] [IR-LEAN-POISON] What clang writes and the compiler does not, from LLVM IR through
# MLIR and ir_lean to the answer LlvmSubset gives (translator-cases.ll). Each answer is stated here, and
# LLVM's optimiser is asked where it has one. No theorem about shipped code is made here.
#   translator-cases.sh <osprey>
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/translator-cases"
source "$root/scripts/proof/ir-import.sh"
mlir_bin=${MLIR_BIN:-$(dirname "$(command -v mlir-translate || echo /opt/homebrew/opt/llvm/bin/mlir-translate)")}
ir="$root/scripts/proof/translator-cases.ll"
rm -rf "$out" && mkdir -p "$out"
"$1" "$root/src/osprey/examples/proof/ir_lean" --compile --quiet --no-warnings -o "$out/ir_lean"
import_ir "$ir" "$out/cases.mlir"
"$out/ir_lean" "$out/cases.mlir" TranslatorCases > "$out/TranslatorCases.lean"
grep -q 'Translated 6 of 6' "$out/TranslatorCases.lean"
grep -qF 'ASSUMED, not checked (scripts/proof/ir-import.sh): loops_end, one_thread, strict_aliasing.' "$out/TranslatorCases.lean"
cat > "$out/Answers.lean" <<'LEAN'
import LlvmSubset
import TranslatorCases
open LlvmSubset TranslatorCases

/-- The thread-local word of the cases, holding 5. -/
def threads : St :=
  { St.empty with mem := [⟨true, false, 8, 0, [(0, .int 5)], .global, 1, false, [(0, 8)]⟩] }

def answer (index : Nat) (args : List Val) (start : St := St.empty) : Except Fault Val :=
  (runFn TranslatorCases.module 8 index args start).map (·.1)

example : answer «nneg» [.int 23456] = .ok (.int 23456) := by kernel_rfl
example : answer «nneg» [.int 0] = .ok (.int 0) := by kernel_rfl
example : answer «nneg» [.int (-23456)] = .ok .poison := by kernel_rfl
example : answer «alive» [] = .ok (.int 7) := by kernel_rfl
example : answer «ended» [] = .error .outOfBounds := by kernel_rfl
example : answer «started_again» [] = .error .uninitialised := by kernel_rfl
example : answer «of_thread» [] threads = .ok (.int 5) := by kernel_rfl
example : answer «count» [.int 3] = .ok (.int 3) := by kernel_rfl
LEAN
cd "$root/src/toolchain/benchmarks/proof/tools"
lake build LlvmSubset
LEAN_PATH="$out:$(lake env printenv LEAN_PATH)" lake env sh -c '
  cd "$1" && LEAN_PATH="$1:$LEAN_PATH" lean -DwarningAsError=true --root=. -o TranslatorCases.olean TranslatorCases.lean &&
    LEAN_PATH="$1:$LEAN_PATH" lean -DwarningAsError=true Answers.lean' sh "$out"
# LLVM's own reading. A slot started again holds nothing to it either, and `zext nneg` of a word that is not
# negative is the plain extension. Of a negative one LLVM's answer is poison, which its folder may refine to
# any value, so it has nothing to say there.
"$mlir_bin/opt" -S -passes=newgvn "$ir" | awk '/^define i64 @started_again/,/^}/' | grep -qx '  ret i64 undef'
printf 'define i64 @n() {\n  %%1 = zext nneg i8 127 to i64\n  ret i64 %%1\n}\n' |
  "$mlir_bin/opt" -S -passes=instsimplify | grep -qx '  ret i64 127'
echo "translator cases: 8 answers, 6 functions"
