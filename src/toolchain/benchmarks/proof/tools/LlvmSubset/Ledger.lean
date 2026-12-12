/- [IR-LEAN-GENERAL] Every run follows the ownership ledger.

   The interpreter changes memory only through `allocBlk`, `liveBlk`, `touch`
   and `killBlk`, and each of those is a step the ledger accepts
   (LlvmSubset/Memory.lean). Everything else is those four composed, so the
   property passes up through every definition to `runFn`. -/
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

theorem storeAt_preserves (ty : Ty) (v p : Val) : Preserves (storeAt ty v p) := by
  cases p with
  | int _ | pair _ _ => exact Preserves.fault _
  | ptr b off =>
    simp only [storeAt]
    apply Preserves.bind (liveBlk_preserves _ _)
    intro blk; dsimp only; split
    · exact pruneOverlapK_preserves _ _ _ _ _ (fun kc kw => by
        rw [forceVal_eq, forceCellSpine_eq, forceWidths_eq]
        exact touchWithWidths_preserves _ _ _ _)
    · exact Preserves.fault _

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
    | pair _ _ => unfold freeVal; exact Preserves.fault _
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
  | pair _ _ => exact Preserves.fault _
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
    | pair _ _ => unfold releaseVal; exact Preserves.fault _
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
    | pair _ _ => exact Preserves.fault _

theorem loadAt_preserves (ty : Ty) (v : Val) : Preserves (loadAt ty v) := by
  cases v with
  | int _ | pair _ _ => exact Preserves.fault _
  | ptr b off =>
    dsimp only [loadAt]
    apply Preserves.bind (liveBlk_preserves _ _); intro blk
    split
    · apply Preserves.bind (touch_preserves _ _ _); intro _; exact Preserves.pure _
    · apply Preserves.bind (resolveList_preserves _); intro _; exact Preserves.pure _
    · exact loadRawCell_preserves _ _ _ _

theorem callExt_preserves (fuel : Nat) (name : Ext) (args : List Val) :
    Preserves (callExt fuel name args) := by
  have free := freeVal_preserves fuel
  have retain := retainVal_preserves
  have release := releaseVal_preserves fuel
  have made := allocated_preserves
  have appended := appendTo_preserves
  have counted := lengthOf_preserves
  have bounded := inBoundsOf_preserves
  have indexed := getAt_preserves
  have elemManaged := elemManagedOf_preserves
  have pushed := builderPush_preserves
  have sealed := builderSeal_preserves
  have dropped := dropList_preserves
  have viewed := viewList_preserves
  have viewedInto := viewIntoCall_preserves
  have tried := tryGetAt_preserves
  have pushFrame := pushFrameCall_preserves
  have popFrame := popFrameCall_preserves
  have slen := strLenCall_preserves
  have scmp := strCompareCall_preserves
  have sconcat := strConcatCall_preserves
  have sparts := strConcatPartsCall_preserves
  have sf := sprintfI64Call_preserves
  cases name <;> (simp only [callExt, extAlloc, extAllocTagged, extAllocTaggedNoinit, extFree,
    extRetain, extRelease, extListAppendOf, extListAppendTake, extListLength, extListInBounds,
    extListGet, extOwnerFramePush, extOwnerFramePop, extNullaryOk, extListEmpty, extListElemManaged,
    extBuilderNewOf, extBuilderPushBorrowed, extBuilderPushOf, extBuilderSeal, extListDrop,
    extListView, extListViewInto, extListTryGet, extStrlen, extStrCompare, extStrConcat,
    extStrConcatParts, extSprintfI64, forceNat_eq]; preserve)

theorem rmwAt_preserves (op : RmwOp) (ty : Ty) (p operand : Val) :
    Preserves (rmwAt op ty p operand) := by
  have loaded := loadAt_preserves
  have stored := storeAt_preserves
  unfold rmwAt; preserve

theorem callAt_preserves (callFn : CallFn) (called : ∀ index args, Preserves (callFn index args))
    (values : List Val) (target : Val) : Preserves (callAt callFn values target) := by
  cases target <;> (unfold callAt; preserve)

theorem execCall_preserves (callFn : CallFn) (called : ∀ index args, Preserves (callFn index args))
    (fuel : Nat) (env : Env) (dst : Option Nat) (args : List Nat) (callee : Callee) :
    Preserves (execCall callFn fuel env dst args callee) := by
  have external := callExt_preserves
  have indirect := callAt_preserves callFn called
  unfold execCall; preserve

theorem execInstr_preserves (callFn : CallFn) (called : ∀ index args, Preserves (callFn index args))
    (fuel : Nat) (env : Env) (instr : Instr) : Preserves (execInstr callFn fuel env instr) := by
  have loaded := loadAt_preserves
  have stored := storeAt_preserves
  have atomic := rmwAt_preserves
  have calls := execCall_preserves callFn called fuel
  unfold execInstr; simp only [forceNat_eq]; preserve

theorem execBody_preserves (callFn : CallFn) (called : ∀ index args, Preserves (callFn index args))
    (fuel : Nat) (body : List Instr) : ∀ env, Preserves (execBody callFn fuel body env) := by
  have one := execInstr_preserves callFn called fuel
  induction body with
  | nil => intro env; unfold execBody; preserve
  | cons instr rest ih => intro env; unfold execBody; simp only [forcePrefix_eq]; preserve

theorem runBlocks_preserves (callFn : CallFn) (called : ∀ index args, Preserves (callFn index args))
    (fuel : Nat) (f : Func) (steps : Nat) :
    ∀ block env, Preserves (runBlocks callFn fuel f steps block env) := by
  have body := execBody_preserves callFn called fuel
  induction steps with
  | zero => intro block env; unfold runBlocks; preserve
  | succ n ih => intro block env; unfold runBlocks; rw [forcePrefix_eq]; preserve

theorem runFn_preserves (m : Module) (fuel : Nat) :
    ∀ index args, Preserves (runFn m fuel index args) := by
  induction fuel with
  | zero => intro index args; unfold runFn; preserve
  | succ n ih =>
    intro index args
    have blocks := runBlocks_preserves (runFn m n) ih n
    unfold runFn; preserve

/-- The general theorem. For every module the translator can write, every
    function in it, every argument list and every amount of fuel: a run that
    starts from a state the ledger accepts and answers at all took only steps
    the ledger accepts. So every allocation it reached is in a valid ledger
    state, live with exactly one owner or dead; nothing was freed twice and
    nothing was read or written after its free. No hypothesis names a
    particular function. -/
theorem run_follows_ledger (m : Module) (fuel index : Nat) (args : List Val) (s next : St)
    (v : Val) (good : Good s) (ran : runFn m fuel index args s = .ok (v, next)) :
    Good next ∧ OwnershipLedger.Safe (view next.mem) :=
  have keeps : ∀ s a next, runFn m fuel index args s = .ok (a, next) → Good s → Good next := by
    have held := runFn_preserves m fuel index args
    unfold Preserves at held
    exact held
  have reached := keeps s v next ran good
  ⟨reached, reached.safe⟩

end LlvmSubset
