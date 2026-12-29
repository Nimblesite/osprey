/-!
[MATH-CODE-RUST] [CORRECT-BY-CONSTRUCTION] [ERR-DEADLINE-RECURSION-BOUNDED]
Bounded integer recursion rules for `osprey-types/src/effect_rows/bounded.rs`.

`osprey-types`'s build writes its Rust from this file, and the termination checker's
bounded-descent pass (`bounded.rs`) calls these definitions to decide:
1. `guardRelation`: which strict inequality (`1`: `left < right`, `2`: `left > right`, `0`: none)
   a comparison operator (`1`: `<`, `2`: `<=`, `3`: `>`, `4`: `>=`, other: non-order) establishes
   when it evaluates to `holds`.
2. `stepAllowed`: whether stepping a guarded parameter in direction `up` (`true`: toward a higher
   bound, `false`: toward a lower bound) using an addition (`adds = true`: `+`, `wrapAdd`,
   `satAdd`) or subtraction (`adds = false`: `-`, `wrapSub`, `satSub`) with literal `delta` and
   operand order `commuted` (`false`: `p op delta`, `true`: `delta op p`) is a legal unit step
   toward the bound.

`BoundedRulesProofs.lean` (not counted yet) states both rules against exact integer order,
finite-width checked/wrapping/saturating arithmetic across every Osprey integer width, and
multi-step walk termination.

Not proved here: extracting comparison and step AST nodes in `bounded.rs` (tested by
`bounded-steps` in `evidence.txt`), and the generator that writes the Rust
(`make _test_rust_agrees_with_lean` compares it with Lean on chosen inputs).
-/

namespace types.BoundedRules

/-- Strict inequality established by comparison `op` (`1`: `<`, `2`: `<=`, `3`: `>`, `4`: `>=`)
    when it evaluates to `holds`: `1` means `left < right`, `2` means `left > right`, `0` means none. -/
def guardRelation (op : Int64) (holds : Bool) : Int64 :=
  if holds then
    if op == 1 then 1 else if op == 3 then 2 else 0
  else
    if op == 4 then 1 else if op == 2 then 2 else 0

/-- Whether stepping a guarded integer parameter in direction `up` (`true`: climbing, `false`:
    descending) with an additive (`adds = true`) or subtractive (`adds = false`) operation,
    literal `delta`, and operand order `commuted` (`true`: `delta op p`, `false`: `p op delta`)
    moves strictly toward the bound without overflowing. -/
def stepAllowed (up adds commuted : Bool) (delta : Int64) : Bool :=
  if delta == 1 then
    if up then adds else !adds && !commuted
  else false

end types.BoundedRules
