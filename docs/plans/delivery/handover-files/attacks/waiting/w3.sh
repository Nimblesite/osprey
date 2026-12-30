set -uo pipefail
here=/home/user/osprey/scripts/proof; work=$(mktemp -d); trap 'rm -rf "$work"' EXIT; repo=$work/repo; cases=0; failed=0
source "$here/proof-guard/test-repository.sh"
say2(){ if run; then echo "GREEN  $1"; else echo "red    $1 :: $(grep -m1 -i 'waiting\|generate' $work/out | cut -c1-150)"; fi; }
banner="${banner:-FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION}"
b(){ fresh; put src/later.c <<< 'int later(void) { return 0; }'; { echo "/- $banner"; echo "   Would generate: src/later.c#later -/"; cat; } > $work/l; put proof/waiting/Later.lean < $work/l; }
b <<< 'theorem later (a b : Nat) : a + b = b + a := by omega'; say2 "control honest (GREEN wanted)"
b <<< 'theorem later : False := sorry'; say2 "sorry"
b <<< 'theorem later : 12345 * 2 = 24690 := by native_decide'; say2 "native_decide"
b <<< 'theorem later : 12345 * 2 = 24690 := by native_decide
#exit'; say2 "native_decide then #exit"
b <<< 'theorem a_very_long_name_that_makes_the_printed_line_wrap_somewhere_after_the_name_of_the_theorem_and_before_the_list_of_axioms_ends (p : Prop) (h : 12345 * 2 = 24690 → p ∨ ¬ p → p) : p := h (by native_decide) (Classical.em p)'; say2 "native_decide, long name"
b <<< 'def later : 12345 * 2 = 24690 := by native_decide'; say2 "def in place of theorem"
b <<< 'set_option debug.skipKernelTC true
open Lean Elab Command in
#eval show CommandElabM Unit from liftCoreM <| addDecl <| .thmDecl { name := `later, levelParams := [], type := mkConst ``False, value := mkConst ``True.intro }
theorem x : False := later'; say2 "kernel check switched off"
b <<< 'open Lean Elab Command in
#eval show CommandElabM Unit from liftCoreM <| addDecl <| .axiomDecl { name := `chosen, levelParams := [], type := mkConst ``False, isUnsafe := false }
theorem later : False := chosen
#exit'; say2 "axiom made by a program, then #exit"
b <<< 'elab "cheat" : tactic => do Lean.Elab.admitGoal (← Lean.Elab.Tactic.getMainGoal)
theorem later : False := by cheat'; say2 "macro cheat"
b <<< 'macro "#eval" t:term : command => `(example : True := trivial)
theorem later : 12345 * 2 = 24690 := by native_decide'; say2 "own #eval"
