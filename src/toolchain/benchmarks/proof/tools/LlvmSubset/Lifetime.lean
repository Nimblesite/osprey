/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: it holds only steps of proofs, and no proof that two agents have signed stands on them
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-LIFETIME] `llvm.lifetime.start` and `.end` of a stack slot.

   After either, the slot holds nothing: a load faults until a store. After
   `end` it has no size, so a load or a store faults until the next `start`.
   Address arithmetic past the start of a slot that has ended is poison here and
   not in LLVM: a run can fault for that where the real code does not, never the
   other way. -/
import LlvmSubset.Memory
namespace LlvmSubset
open OwnershipLedger

/-- Empty the live stack slot `b` of `size` bytes, and give it `size` bytes if
    it `starts`, none if it ends. A slot of another size is not modelled. -/
def relive (b size : Nat) (starts : Bool) : M Unit :=
  fun ⟨mem, log, emptyList, rodata, room⟩ =>
    match getBlk mem b with
    | none => .error .badPointer
    | some ⟨live, heap, size0, layout, _, obj, rc, immortal, _⟩ =>
      if heap then .error .unsupported
      else if live then
        if Nat.beq size0 size || Nat.beq size0 0 then
          .ok ((), ⟨setBlk mem b ⟨live, heap, if starts then size else 0, layout, [], obj, rc, immortal, []⟩,
            (b, .read b) :: log, emptyList, rodata, room⟩)
        else .error .unsupported
      else .error .useAfterFree

theorem relive_preserves (b size : Nat) (starts : Bool) : Preserves (relive b size starts) := by
  refine ⟨?_, by
    apply Metered.blind
    intro s n n'
    obtain ⟨mem, log, emptyList, rodata, room⟩ := s
    simp only [St.withRoom, relive]
    cases getBlk mem b with
    | none => trivial
    | some blk =>
      obtain ⟨live, heap, size0, _, _, _, _, _, _⟩ := blk
      dsimp only
      generalize (Nat.beq size0 size || Nat.beq size0 0) = same
      cases heap <;> cases live <;> cases same <;> simp⟩
  intro ⟨mem, log, emptyList, rodata, room⟩ a next h good
  unfold relive at h; dsimp only at h
  rw [getBlk_eq] at h
  split at h
  · cases h
  · rename_i live heap size0 layout cells obj rc immortal widths found
    split at h
    · cases h
    · split at h
      · rename_i alive
        split at h
        · cases h
          show Run _ _ (view (setBlk mem b _))
          rw [setBlk_eq, view_set mem b ⟨live, heap, size0, layout, cells, obj, rc, immortal, widths⟩ _ found]
          have before : view mem b = owned b := by simp [view, found, alive]
          have accepted : step (view mem b) (.read b) = some (owned b) := by
            simp [before, step, owned]
          simpa [alive] using Run.edge good accepted
        · cases h
      · cases h

/-- A lifetime marker through `pointer`: the start of an allocation and nothing
    else. -/
def marked (size : Nat) (starts : Bool) : Val → M Unit
  | .ptr b 0 => relive b size starts
  | _ => fault .badPointer

theorem marked_preserves (size : Nat) (starts : Bool) (p : Val) : Preserves (marked size starts p) := by
  unfold marked
  split
  · exact relive_preserves _ _ _
  · exact Preserves.fault _

end LlvmSubset
