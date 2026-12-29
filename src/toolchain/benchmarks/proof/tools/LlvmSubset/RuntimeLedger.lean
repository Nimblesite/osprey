/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-GENERAL] Every modeled runtime operation follows the ownership
   ledger. `LlvmSubset/Ledger.lean` carries that up to every run. -/
import LlvmSubset.Exec
namespace LlvmSubset

-- From here on `Preserves` is used only through its lemmas.
attribute [local irreducible] Preserves

/-- Close a `Preserves` goal for a definition built from the primitives, the
    monad operations and anything already proved and in scope. -/
macro "preserve" : tactic => `(tactic| repeat (first
  | split
  | with_reducible exact Preserves.pure _
  | with_reducible exact Preserves.fault _
  | with_reducible exact Preserves.lift _
  | with_reducible exact allocBlk_preserves _ _ _ _ _
  | with_reducible exact roomOrStop_preserves
  | with_reducible exact emptyListSingleton_preserves
  | with_reducible exact currentMem_preserves
  | with_reducible exact liveBlk_preserves _ _
  | with_reducible exact touch_preserves _ _ _
  | with_reducible exact touchWithWidths_preserves _ _ _ _
  | with_reducible exact setRc_preserves _ _
  | with_reducible exact killBlk_preserves _
  | with_reducible apply_assumption
  | with_reducible apply Preserves.settled
  | with_reducible apply Preserves.settledWhen
  | with_reducible apply Preserves.bind
  | intro _))

theorem loadRawCell_preserves (ty : Ty) (b off : Nat) (blk : Blk) :
    Preserves (loadRawCell ty b off blk) := by
  unfold loadRawCell; split
  · cases lookupReg off blk.cells with
    | none => exact Preserves.fault _
    | some v =>
      cases lookupWidth off blk.widths <;> (
        dsimp only; split
        · apply Preserves.bind (touch_preserves _ _ _); intro _; exact Preserves.pure _
        · exact Preserves.fault _)
  · exact Preserves.fault _

theorem pruneOverlapK_preserves (off sz : Nat) (cells : List (Nat × Val)) (widths : List (Nat × Nat))
    (k : List (Nat × Val) → List (Nat × Nat) → M Unit)
    (hk : ∀ kc kw, Preserves (k kc kw)) :
    Preserves (pruneOverlapK off sz cells widths k) := by
  induction cells generalizing widths k with
  | nil => exact hk [] []
  | cons cell cs ih =>
    cases widths with
    | nil =>
      dsimp only [pruneOverlapK]
      split
      · exact ih [] k hk
      · exact ih [] (fun rc rw => k (cell :: rc) ((cell.1, 8) :: rw)) (fun rc rw => hk _ _)
    | cons w ws =>
      dsimp only [pruneOverlapK]
      split <;> split
      · exact ih ws k hk
      · exact ih ws _ (fun rc rw => hk _ _)
      · exact ih ws k hk
      · exact ih ws _ (fun rc rw => hk _ _)

theorem storeAtRaw_preserves (b off sz : Nat) (v : Val) (blk : Blk) :
    Preserves (storeAtRaw b off sz v blk) := by
  dsimp only [storeAtRaw]; split
  · exact pruneOverlapK_preserves _ _ _ _ _ (fun kc kw => by
      rw [forceVal_eq, forceCellSpine_eq, forceWidths_eq]
      exact touchWithWidths_preserves _ _ _ _)
  · exact Preserves.fault _

theorem storeAtList_preserves (b off sz : Nat) (v : Val) (blk : Blk) (elems : List Val) :
    Preserves (storeAtList b off sz v blk elems) := by
  dsimp only [storeAtList]; split
  · split
    · split
      · exact touch_preserves _ _ _
      · exact Preserves.fault _
    · exact Preserves.fault _
  · split
    · split
      · rw [forceVal_eq]; exact touch_preserves _ _ _
      · exact Preserves.fault _
    · exact Preserves.fault _

theorem storeInto_preserves (ty : Ty) (v : Val) (b off : Nat) : Preserves (storeInto ty v b off) := by
  simp only [storeInto]
  apply Preserves.bind (liveBlk_preserves _ _)
  intro blk; dsimp only; split
  · exact storeAtList_preserves _ _ _ _ _ _
  · exact storeAtRaw_preserves _ _ _ _ _
  · exact storeAtRaw_preserves _ _ _ _ _
  · exact Preserves.fault _

theorem storeAt_preserves (ty : Ty) (v p : Val) : Preserves (storeAt ty v p) := by
  cases p with
  | pair _ _ | poison => exact Preserves.fault _
  | int address =>
    simp only [storeAt]
    apply Preserves.bind currentMem_preserves
    intro mem; split
    · exact storeInto_preserves _ _ _ _
    · exact Preserves.fault _
  | ptr b off => exact storeInto_preserves _ _ _ _

theorem freeEach_preserves (free : Val → M Unit) (each : ∀ v, Preserves (free v))
    (vs : List Val) : Preserves (freeEach free vs) := by
  induction vs with
  | nil => unfold freeEach; preserve
  | cons v rest ih => unfold freeEach; preserve

theorem freeVal_preserves (fuel : Nat) : ∀ v, Preserves (freeVal fuel v) := by
  induction fuel with
  | zero => intro v; unfold freeVal; preserve
  | succ n ih =>
    intro v
    have rest := freeEach_preserves (freeVal n) ih
    cases v with
    | int _ => unfold freeVal; exact Preserves.pure _
    | pair _ _ | poison => unfold freeVal; exact Preserves.fault _
    | ptr b off =>
      unfold freeVal
      split
      · exact Preserves.fault _
      · apply Preserves.bind (liveBlk_preserves _ _)
        intro blk
        split
        · exact Preserves.pure _
        · split
          · split
            · apply Preserves.bind currentMem_preserves
              intro mem
              apply Preserves.bind (Preserves.lift _)
              intro owned
              apply Preserves.bind (killBlk_preserves _)
              intro _
              exact rest owned
            · split
              · exact setRc_preserves _ _
              · exact Preserves.fault _
          · exact Preserves.fault _

theorem retainVal_preserves (v : Val) : Preserves (retainVal v) := by
  cases v with
  | int _ => exact Preserves.pure _
  | pair _ _ | poison => exact Preserves.fault _
  | ptr b off =>
    simp only [retainVal]
    split
    · exact Preserves.fault _
    · apply Preserves.bind (liveBlk_preserves _ _)
      intro blk
      split
      · exact Preserves.pure _
      · split
        · exact setRc_preserves _ _
        · exact Preserves.fault _

theorem releaseVal_preserves (fuel : Nat) : ∀ v, Preserves (releaseVal fuel v) := by
  induction fuel with
  | zero => intro v; unfold releaseVal; preserve
  | succ n ih =>
    intro v
    have rest := freeEach_preserves (releaseVal n) ih
    cases v with
    | int _ => unfold releaseVal; exact Preserves.pure _
    | pair _ _ | poison => unfold releaseVal; exact Preserves.fault _
    | ptr b off =>
      unfold releaseVal
      split
      · exact Preserves.fault _
      · apply Preserves.bind (liveBlk_preserves _ _)
        intro blk
        split
        · exact Preserves.pure _
        · split
          · split
            · apply Preserves.bind currentMem_preserves
              intro mem
              apply Preserves.bind (Preserves.lift _)
              intro owned
              apply Preserves.bind (killBlk_preserves _)
              intro _
              exact rest owned
            · simp only [forceNat_eq]; exact setRc_preserves _ _
          · exact Preserves.fault _

theorem allocated_preserves (size layout : Int) (cells : List (Nat × Val)) :
    Preserves (allocated size layout cells) := by
  unfold allocated
  split
  · exact Preserves.fault _
  · simp only [forceNat_eq, forceCellSpine_eq]
    split
    · exact Preserves.fault _
    · apply Preserves.bind roomOrStop_preserves; intro _
      apply Preserves.bind (allocBlk_preserves _ _ _ _ _); intro b
      exact Preserves.pure _

theorem reuseVal_preserves (fuel : Nat) (b sz ly : Nat) : Preserves (reuseVal fuel b sz ly) := by
  unfold reuseVal
  apply Preserves.bind (liveBlk_preserves _ _); intro blk
  split
  · exact Preserves.fault _
  · split
    · exact Preserves.pure _
    · apply Preserves.bind (allocated_preserves _ _ _); intro made
      split
      · apply Preserves.bind (touchWithWidths_preserves _ _ _ _); intro _
        apply Preserves.bind currentMem_preserves; intro mem
        apply Preserves.bind (Preserves.lift _); intro held
        apply Preserves.bind (freeEach_preserves retainVal retainVal_preserves held); intro _
        apply Preserves.bind (releaseVal_preserves fuel _); intro _
        exact Preserves.pure _
      · exact Preserves.fault _

theorem resolveList_preserves (source : Nat) : Preserves (resolveList source) := by
  unfold resolveList; preserve

theorem appendTo_preserves (source : Nat) (v : Val) (managed : Bool) (stored : Nat) :
    Preserves (appendTo source v managed stored) := by
  unfold appendTo
  apply Preserves.bind (liveBlk_preserves _ _); intro blk
  split
  · split
    · split
      · apply Preserves.bind (touch_preserves _ _ _); intro _
        apply Preserves.bind roomOrStop_preserves; intro _
        apply Preserves.bind (allocBlk_preserves _ _ _ _ _); intro _
        exact Preserves.pure _
      · apply Preserves.bind (Preserves.pure _); intro _
        apply Preserves.bind roomOrStop_preserves; intro _
        apply Preserves.bind (allocBlk_preserves _ _ _ _ _); intro _
        exact Preserves.pure _
    · exact Preserves.fault _
  · exact Preserves.fault _
  · exact Preserves.fault _

theorem grownRun_preserves (source : Nat) : Preserves (grownRun source) := by
  unfold grownRun; preserve

theorem lengthOf_preserves (source : Nat) : Preserves (lengthOf source) := by
  have resolved := resolveList_preserves
  unfold lengthOf; preserve

theorem inBoundsOf_preserves (source : Nat) (idx : Int) : Preserves (inBoundsOf source idx) := by
  have resolved := resolveList_preserves
  unfold inBoundsOf; preserve

theorem getAt_preserves (source : Nat) (idx : Int) : Preserves (getAt source idx) := by
  have resolved := resolveList_preserves
  unfold getAt; preserve

theorem elemManagedOf_preserves (source : Nat) : Preserves (elemManagedOf source) := by
  have resolved := resolveList_preserves
  unfold elemManagedOf; preserve

theorem builderPush_preserves (builder : Nat) (v : Val) (retainElem : Bool) (latch : Option Bool) :
    Preserves (builderPush builder v retainElem latch) := by
  unfold builderPush
  apply Preserves.bind (liveBlk_preserves _ _)
  intro blk
  cases blk.obj with
  | builder elems managed =>
    dsimp only
    split
    · exact Preserves.fault _
    · split
      · apply Preserves.bind (retainVal_preserves v)
        intro _
        apply Preserves.bind (touch_preserves _ _ _)
        intro _
        exact Preserves.pure _
      · apply Preserves.bind (Preserves.pure _)
        intro _
        apply Preserves.bind (touch_preserves _ _ _)
        intro _
        exact Preserves.pure _
  | _ => exact Preserves.fault _

theorem builderSeal_preserves (builder : Nat) : Preserves (builderSeal builder) := by
  unfold builderSeal
  apply Preserves.bind (liveBlk_preserves _ _)
  intro blk
  cases blk.obj with
  | builder elems managed =>
    dsimp only
    apply Preserves.bind (killBlk_preserves _)
    intro _
    split
    · apply Preserves.bind emptyListSingleton_preserves
      intro _
      exact Preserves.pure _
    apply Preserves.bind roomOrStop_preserves; intro _
    · apply Preserves.bind (allocBlk_preserves _ _ _ _ _)
      intro _
      exact Preserves.pure _
  | _ => exact Preserves.fault _

theorem tryGetAt_preserves (source : Nat) (idx : Int) (out : Val) :
    Preserves (tryGetAt source idx out) := by
  have resolved := resolveList_preserves
  have stored := storeAt_preserves
  unfold tryGetAt; preserve

theorem loadSlot_preserves (b off : Nat) (blk : Blk) (elems : List Val) :
    Preserves (loadSlot b off blk elems) := by
  unfold loadSlot; preserve

theorem loadFrom_preserves (ty : Ty) (b off : Nat) : Preserves (loadFrom ty b off) := by
  dsimp only [loadFrom]
  apply Preserves.bind (liveBlk_preserves _ _); intro blk
  split
  · apply Preserves.bind (touch_preserves _ _ _); intro _; exact Preserves.pure _
  · exact loadSlot_preserves _ _ _ _
  · exact loadRawCell_preserves _ _ _ _

theorem loadAt_preserves (ty : Ty) (v : Val) : Preserves (loadAt ty v) := by
  cases v with
  | pair _ _ | poison => exact Preserves.fault _
  | int address =>
    simp only [loadAt]
    apply Preserves.bind currentMem_preserves
    intro mem; split
    · exact loadFrom_preserves _ _ _
    · exact Preserves.fault _
  | ptr b off => exact loadFrom_preserves _ _ _

theorem fillCursor_preserves (source c off idx : Nat) : Preserves (fillCursor source c off idx) := by
  have read := resolveList_preserves
  have stored := storeAt_preserves
  unfold fillCursor; simp only [forceNat_eq]; preserve

theorem extListReadChunk_preserves (args : List Val) : Preserves (extListReadChunk args) := by
  have tried := tryGetAt_preserves
  have filled := fillCursor_preserves
  unfold extListReadChunk; preserve

theorem mayName_preserves (last list : Nat) : Preserves (mayName last list) := by
  unfold mayName
  split
  · exact Preserves.pure _
  · apply Preserves.bind currentMem_preserves; intro mem
    cases getBlk mem last with
    | none => exact Preserves.fault _
    | some _ => exact Preserves.pure _

theorem soleWhenMade_preserves (source made : Val) : Preserves (soleWhenMade source made) := by
  have named := mayName_preserves
  unfold soleWhenMade; preserve

theorem fillsInPlace_preserves (source : Nat) (managed : Bool) : Preserves (fillsInPlace source managed) := by
  unfold fillsInPlace; preserve

theorem fillInPlace_preserves (source : Nat) (v : Val) : Preserves (fillInPlace source v) := by
  unfold fillInPlace; preserve

theorem extListAppendTake_preserves (fuel : Nat) (args : List Val) :
    Preserves (extListAppendTake fuel args) := by
  have fills := fillsInPlace_preserves
  have filled := fillInPlace_preserves
  have made := allocated_preserves
  have appended := appendTo_preserves
  have grows := grownRun_preserves
  have release := releaseVal_preserves fuel
  unfold extListAppendTake; preserve

theorem noElements_preserves (source : Val) : Preserves (noElements source) := by
  have resolved := resolveList_preserves
  unfold noElements; preserve

theorem startsRun_preserves (source : Val) (managed : Int) :
    Preserves (startsRun source managed) := by
  have empty := noElements_preserves
  unfold startsRun; preserve

theorem ownedAppend_preserves (fuel : Nat) (source v : Val) (managed : Int) :
    Preserves (ownedAppend fuel source v managed) := by
  have starts := startsRun_preserves
  have release := releaseVal_preserves fuel
  have taken := extListAppendTake_preserves fuel
  unfold ownedAppend; preserve

theorem extListAppendTakeOwned_preserves (fuel : Nat) (args : List Val) :
    Preserves (extListAppendTakeOwned fuel args) := by
  have sole := soleWhenMade_preserves
  have taken := ownedAppend_preserves fuel
  have stored := storeAt_preserves
  unfold extListAppendTakeOwned; preserve

theorem zeroWriteCursor_preserves (c off : Nat) : Preserves (zeroWriteCursor c off) := by
  have stored := storeAt_preserves
  unfold zeroWriteCursor; simp only [forceNat_eq]; preserve

theorem fillWriteCursor_preserves (grown cursor : Val) :
    Preserves (fillWriteCursor grown cursor) := by
  have stored := storeAt_preserves
  have zeroed := zeroWriteCursor_preserves
  unfold fillWriteCursor; simp only [forceNat_eq]; preserve

theorem extListAppendTakeOwnedCursor_preserves (fuel : Nat) (args : List Val) :
    Preserves (extListAppendTakeOwnedCursor fuel args) := by
  have sole := soleWhenMade_preserves
  have taken := ownedAppend_preserves fuel
  have stored := storeAt_preserves
  have filled := fillWriteCursor_preserves
  unfold extListAppendTakeOwnedCursor; preserve

end LlvmSubset
