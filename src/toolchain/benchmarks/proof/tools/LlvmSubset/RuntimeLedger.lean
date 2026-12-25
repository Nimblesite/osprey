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
  | with_reducible exact emptyListSingleton_preserves
  | with_reducible exact pushOwnerFrame_preserves _ _
  | with_reducible exact popOwnerFrame_preserves _
  | with_reducible exact currentFrames_preserves
  | with_reducible exact currentMem_preserves
  | with_reducible exact requireFrames_preserves _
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

theorem storeAt_preserves (ty : Ty) (v p : Val) : Preserves (storeAt ty v p) := by
  cases p with
  | int _ | pair _ _ | poison => exact Preserves.fault _
  | ptr b off =>
    simp only [storeAt]
    apply Preserves.bind (liveBlk_preserves _ _)
    intro blk; dsimp only; split
    · exact storeAtList_preserves _ _ _ _ _ _
    · exact storeAtRaw_preserves _ _ _ _ _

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
            · simp only [forceNat_eq]; exact setRc_preserves _ _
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
    apply Preserves.bind (allocBlk_preserves _ _ _ _ _)
    intro b
    exact Preserves.pure _

theorem resolveList_preserves (source : Nat) : Preserves (resolveList source) := by
  unfold resolveList; preserve

theorem appendTo_preserves (source : Nat) (v : Val) (managed : Bool) :
    Preserves (appendTo source v managed) := by
  unfold appendTo
  apply Preserves.bind (liveBlk_preserves _ _)
  intro blk
  cases blk.obj with
  | list elems m handed =>
    cases handed with
    | true => exact Preserves.fault _
    | false =>
      dsimp only
      split
      · apply Preserves.bind (touch_preserves _ _ _)
        intro _
        apply Preserves.bind (allocBlk_preserves _ _ _ _ _)
        intro _
        exact Preserves.pure _
      · apply Preserves.bind (Preserves.pure _)
        intro _
        apply Preserves.bind (allocBlk_preserves _ _ _ _ _)
        intro _
        exact Preserves.pure _
  | listView backing skip =>
    dsimp only
    apply Preserves.bind (liveBlk_preserves _ _)
    intro srcBlk
    cases srcBlk.obj with
    | list elems m h =>
      dsimp only
      apply Preserves.bind (touch_preserves _ _ _)
      intro _
      apply Preserves.bind (touch_preserves _ _ _)
      intro _
      apply Preserves.bind (allocBlk_preserves _ _ _ _ _)
      intro _
      exact Preserves.pure _
    | _ => exact Preserves.fault _
  | _ => exact Preserves.fault _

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

theorem retainEach_preserves (vs : List Val) : Preserves (retainEach vs) := by
  have retain := retainVal_preserves
  induction vs with
  | nil => unfold retainEach; preserve
  | cons v rest ih => unfold retainEach; preserve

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
    · apply Preserves.bind (allocBlk_preserves _ _ _ _ _)
      intro _
      exact Preserves.pure _
  | _ => exact Preserves.fault _

theorem dropList_preserves (source : Nat) (count : Int) : Preserves (dropList source count) := by
  unfold dropList
  apply Preserves.bind (resolveList_preserves _)
  rintro ⟨_, elems, managed, _⟩
  dsimp only
  split
  · apply Preserves.bind (retainVal_preserves _)
    intro _
    exact Preserves.pure _
  · split
    · apply Preserves.bind emptyListSingleton_preserves
      intro _
      exact Preserves.pure _
    · split
      · apply Preserves.bind (retainEach_preserves _)
        intro _
        apply Preserves.bind (allocBlk_preserves _ _ _ _ _)
        intro _
        exact Preserves.pure _
      · apply Preserves.bind (Preserves.pure _)
        intro _
        apply Preserves.bind (allocBlk_preserves _ _ _ _ _)
        intro _
        exact Preserves.pure _

theorem viewList_preserves (source : Nat) (count : Int) : Preserves (viewList source count) := by
  unfold viewList
  apply Preserves.bind (resolveList_preserves _)
  rintro ⟨backing, elems, _, baseSkip⟩
  dsimp only
  split <;> split
  · apply Preserves.bind emptyListSingleton_preserves
    intro _
    exact Preserves.pure _
  · apply Preserves.bind (allocBlk_preserves _ _ _ _ _)
    intro _
    exact Preserves.pure _
  · apply Preserves.bind emptyListSingleton_preserves
    intro _
    exact Preserves.pure _
  · apply Preserves.bind (allocBlk_preserves _ _ _ _ _)
    intro _
    exact Preserves.pure _

theorem pushFrameCall_preserves (frame : Nat) (slots : Val) (count : Int) :
    Preserves (pushFrameCall frame slots count) := by
  unfold pushFrameCall
  apply Preserves.bind (liveBlk_preserves _ _)
  intro _
  split
  · exact Preserves.fault _
  · split
    · cases slots with
      | ptr slotsBlk off =>
        cases off with
        | zero =>
          apply Preserves.bind (liveBlk_preserves _ _)
          intro sb
          split
          · apply Preserves.bind (pushOwnerFrame_preserves _ _)
            intro _
            exact Preserves.pure _
          · exact Preserves.fault _
        | succ _ => exact Preserves.fault _
      | _ => exact Preserves.fault _
    · apply Preserves.bind (pushOwnerFrame_preserves _ _)
      intro _
      exact Preserves.pure _

theorem popFrameCall_preserves (frame : Nat) : Preserves (popFrameCall frame) := by
  unfold popFrameCall
  apply Preserves.bind (liveBlk_preserves _ _)
  intro _
  apply Preserves.bind (popOwnerFrame_preserves _)
  intro slotsOpt
  cases slotsOpt with
  | some slotsBlk =>
    apply Preserves.bind (liveBlk_preserves _ _)
    intro _
    exact Preserves.pure _
  | none => exact Preserves.pure _

theorem tryGetAt_preserves (source : Nat) (idx : Int) (out : Val) :
    Preserves (tryGetAt source idx out) := by
  have resolved := resolveList_preserves
  have stored := storeAt_preserves
  unfold tryGetAt; preserve

theorem viewIntoCall_preserves (dst : Nat) (src : Val) (count : Int) :
    Preserves (viewIntoCall dst src count) := by
  unfold viewIntoCall
  apply Preserves.bind (liveBlk_preserves _ _); intro dstBlk
  split
  · exact Preserves.fault _
  · cases src with
    | int addr =>
      cases addr with
      | ofNat k => cases k with
        | zero => apply Preserves.bind (touch_preserves _ _ _); intro _; exact Preserves.pure _
        | succ _ => exact Preserves.fault _
      | negSucc _ => exact Preserves.fault _
    | ptr srcBlk off =>
      cases off with
      | zero =>
        apply Preserves.bind (resolveList_preserves _)
        intro ⟨backing, elems, managed, baseSkip⟩; dsimp only
        generalize (if intLe count 0 then 0 else count.toNat) = skip
        split
        · apply Preserves.bind (touch_preserves _ _ _); intro _; exact Preserves.pure _
        · rw [forceNat_eq]; apply Preserves.bind (touch_preserves _ _ _); intro _; exact Preserves.pure _
      | succ _ => exact Preserves.fault _
    | pair _ _ | poison => exact Preserves.fault _

theorem loadSlot_preserves (b off : Nat) (blk : Blk) (elems : List Val) :
    Preserves (loadSlot b off blk elems) := by
  unfold loadSlot; preserve

theorem loadAt_preserves (ty : Ty) (v : Val) : Preserves (loadAt ty v) := by
  cases v with
  | int _ | pair _ _ | poison => exact Preserves.fault _
  | ptr b off =>
    dsimp only [loadAt]
    apply Preserves.bind (liveBlk_preserves _ _); intro blk
    split
    · apply Preserves.bind (touch_preserves _ _ _); intro _; exact Preserves.pure _
    · apply Preserves.bind (resolveList_preserves _); intro _; exact Preserves.pure _
    · exact loadSlot_preserves _ _ _ _
    · exact loadRawCell_preserves _ _ _ _

theorem fillCursor_preserves (source c off idx : Nat) : Preserves (fillCursor source c off idx) := by
  have read := resolveList_preserves
  have stored := storeAt_preserves
  unfold fillCursor; simp only [forceNat_eq]; preserve

theorem extListReadChunk_preserves (args : List Val) : Preserves (extListReadChunk args) := by
  have tried := tryGetAt_preserves
  have filled := fillCursor_preserves
  unfold extListReadChunk; preserve

theorem soleWhenMade_preserves (source made : Val) : Preserves (soleWhenMade source made) := by
  unfold soleWhenMade; preserve

theorem extListAppendTake_preserves (fuel : Nat) (args : List Val) :
    Preserves (extListAppendTake fuel args) := by
  have made := allocated_preserves
  have appended := appendTo_preserves
  have release := releaseVal_preserves fuel
  unfold extListAppendTake; preserve

theorem extListAppendTakeOwned_preserves (fuel : Nat) (args : List Val) :
    Preserves (extListAppendTakeOwned fuel args) := by
  have sole := soleWhenMade_preserves
  have taken := extListAppendTake_preserves fuel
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
  have taken := extListAppendTake_preserves fuel
  have stored := storeAt_preserves
  have filled := fillWriteCursor_preserves
  unfold extListAppendTakeOwnedCursor; preserve

end LlvmSubset
