/- [MEM-OWNERSHIP-STATIC-VERIFICATION] Theorems about the ownership code that the compiler emits and that ships in the C
   runtime. `scripts/proof/ownership-lowering.sh` compiles `single_owner.test.osp` and the runtime, reads the LLVM IR, and
   writes `OwnershipCode.lean`, the module these theorems are about. It then breaks that IR in one place at a time and
   demands that Lean's kernel refuses the theorem named for each break.

   What this leaves out: the scripts read the IR as text. Each follows the paths it knows through one function and stops the
   gate at any line it does not know, but that it reads a line as LLVM means it is not proved, and neither are the paths it
   does not follow. What a called function does is an assumption, written beside its word in `OwnershipSteps.lean`. The
   proofs of whole functions, on rules compared with LLVM, are the `Emitted*.lean` files [IR-LEAN]. -/
import LlvmSubset.Tactic
import OwnershipCode

namespace OwnershipLowering
open OwnershipSteps OwnershipCode

theorem compiledFreeNull : immediateDropReturn true = true := by kernel_rfl

/-- Every input produces the source result and returns its only surviving root.
    A stale read, invalid free or extra surviving allocation yields none. -/
theorem compiledGrow (xs : List α) (x : α) :
    execute (immediateDropReturn true) x [(0, xs)] [] emitted = some (xs ++ [x]) := by kernel_rfl

theorem compiledGrowWhen (xs : List α) (x : α) (enabled : Bool) :
    execute (immediateDropReturn true) x [(0, xs)] [] (conditional enabled) =
      some (if enabled then xs ++ [x] else xs) := by cases enabled <;> kernel_rfl

theorem allocatedPath {allowNull : Bool} (pick : Nat → Bool) (root : Origin) (depth : Nat)
    (every : everyOrigin allowNull root = true) : allocatorOrigin allowNull pick depth root = true := by
  induction root generalizing depth with
  | allocated => rfl
  | nullResult => exact every
  | other => exact every
  | fork a b left right =>
    unfold everyOrigin at every
    unfold allocatorOrigin
    split at every
    next first =>
      split
      · exact left _ first
      · exact right _ every
    next => nomatch every

theorem runtimeRootOrigins (pick : Nat → Bool) :
    allocatorOrigin false pick 0 appendReturns = true ∧
    allocatorOrigin false pick 0 prependReturns = true ∧
    allocatorOrigin false pick 0 mapSetReturns = true :=
  ⟨allocatedPath pick _ 0 (by kernel_rfl), allocatedPath pick _ 0 (by kernel_rfl), allocatedPath pick _ 0 (by kernel_rfl)⟩

theorem renderedStringOrigin (pick : Nat → Bool) :
    allocatorOrigin true pick 0 stringRenderReturns = true := allocatedPath pick _ 0 (by kernel_rfl)

theorem stringResultOrigins (op : StringOp) (pick : Nat → Bool) :
    allocatorOrigin true pick 0 (stringOpReturns op) = true := allocatedPath pick _ 0 (by cases op <;> kernel_rfl)

theorem compiledPairFields (left right : α) :
    (emittedPair left right).1 = pairWalk.1 ∧
    pairWalk.2 = [.read 8, .drop 8, .read 16, .drop 16] ∧
    (emittedPair left right).2.length = 2 ∧
    (emittedPair left right).2.lookup 1 = some left ∧
    (emittedPair left right).2.lookup 2 = some right :=
  ⟨by kernel_rfl, by kernel_rfl, by kernel_rfl, by kernel_rfl, by kernel_rfl⟩

/-- A registry miss does nothing. For a hit the trace includes every header
    access and call to the worklist push, quantified over the state's bit value:
    an owned body is queued, a moving one becomes owned, and a handle loses one
    sharer, its last one making it owned [MEM-OWNERSHIP-STATIC-HANDLES]. -/
theorem compiledChildDrop (child : α) (state : Option Nat) :
    emittedChildDrop child state = (match state with
      | none => []
      | some state => .read 8 :: (match state with
        | 1 => [.queue child]
        | 2 => [.write 1]
        | word => if 16 < word then [.write (if word = 17 then 1 else word - 1)] else [])) := by kernel_rfl

theorem compiledWorklistPush (top cap child : Nat) (spare : top < cap) :
    emittedPush top cap child = some (top + 1, top * 8, child) ∧ top + 1 ≤ cap :=
  ⟨by kernel_exact (if_neg (Nat.ne_of_lt spare) :
      (if top = cap then none else some (top + 1, top * 8, child)) = some (top + 1, top * 8, child)), spare⟩

/-- The constructor's layout is the one the walk was built for, and the walk queues both children in order. -/
theorem compiledPairQueue (left right top cap : Nat) (room : top + 1 < cap) :
    (if (emittedPair left right).1 == pairWalk.1 then
       queueWalk (emittedChildDrop · (some 1)) (emittedPush · cap) (emittedPair left right).2 pairWalk.2 top []
     else none) = some [(top * 8, left), ((top + 1) * 8, right)] := by
  have first := (compiledWorklistPush top cap left (Nat.lt_trans (Nat.lt_succ_self _) room)).1
  have second := (compiledWorklistPush (top + 1) cap right room).1
  kernel_exact
    (congrArg (fun pushed => pushed.bind fun (next, slot, value) => (emittedPush next cap right).bind
      fun (_, slot', value') => some [(slot, value), (slot', value')]) first).trans
    (congrArg (fun pushed => pushed.bind fun (_, slot, value) => some [(top * 8, left), (slot, value)]) second)

theorem compiledGrowthBytes (capacity : Nat) :
    emittedGrowth capacity = some (if capacity = 0 then 256 * 8 else
      if capacity * 16 < 2^64 then capacity * 16 else 0) := by
  by_cases empty : capacity = 0
  · subst capacity
    kernel_rfl
  · by_cases fits : capacity * 16 < 2^64
    · have bound : ¬ capacity > 1152921504606846975 := fun h => Nat.not_le_of_gt fits (Nat.mul_le_mul_right 16 h)
      kernel_exact ((if_neg bound).trans ((if_neg empty).trans (if_pos fits)) :
        (if capacity > 1152921504606846975 then some 0 else if capacity = 0 then some 2048 else
          if capacity * 16 < 2^64 then some (capacity * 16) else none) = some (capacity * 16)).trans
        (congrArg some ((if_neg empty).trans (if_pos fits) :
          (if capacity = 0 then 256 * 8 else if capacity * 16 < 2^64 then capacity * 16 else 0) = capacity * 16)).symm
    · have bound : capacity > 1152921504606846975 := Nat.lt_of_not_ge (fun h =>
        fits (Nat.lt_of_le_of_lt (Nat.mul_le_mul_right 16 h) (by decide)))
      kernel_exact (if_pos bound :
        (if capacity > 1152921504606846975 then some 0 else if capacity = 0 then some 2048 else
          if capacity * 16 < 2^64 then some (capacity * 16) else none) = some 0).trans
        (congrArg some ((if_neg empty).trans (if_neg fits) :
          (if capacity = 0 then 256 * 8 else if capacity * 16 < 2^64 then capacity * 16 else 0) = 0)).symm

theorem compiledPop (top : Nat) (memory : Nat → α) :
    emittedPop (top + 1) memory = (top, memory (top * 8)) := by kernel_rfl

theorem compiledBodyReclaim :
    emittedBodyPaths.all (reclaimedLast false) = true := by kernel_rfl

theorem compiledPushPop (depth cap child : Nat) (memory : Nat → Nat) (spare : depth < cap) :
    (emittedPush depth cap child).map (fun (next, slot, value) =>
      emittedPop next (readAfterWrite memory slot value)) = some (depth, child) := by
  rw [(compiledWorklistPush depth cap child spare).1]
  kernel_exact congrArg (fun read => some (depth, read))
    (if_pos rfl : (if depth * 8 = depth * 8 then child else memory (depth * 8)) = child)

theorem compiledLiveDebit (tracking : Bool) (objects bytes size : BitVec 64) :
    emittedDebit tracking objects bytes size =
      (if tracking then (objects - 1, bytes - size) else (objects, bytes)) := by kernel_rfl

theorem compiledReclaimPrefix (tracking : Bool) (objects bytes : BitVec 64) (header : Nat → BitVec 32) :
    emittedReclaimPrefix tracking objects bytes header =
      ((if tracking then (objects - 1, bytes - (header 12).zeroExtend 64) else (objects, bytes)), 8, 0) := by
  cases tracking <;> kernel_rfl

theorem compiledLiveCredit (tracking : Bool) (objects bytes size peak : BitVec 64) :
    emittedCredit tracking objects bytes size peak =
      (if tracking then (objects + 1, bytes + size, if bytes + size > peak then bytes + size else peak)
       else (objects, bytes, peak)) := by
  cases tracking
  · kernel_rfl
  · have commutes (larger : Decidable (bytes + size > peak)) :
        (if bytes + size > peak then (objects + 1, bytes + size, bytes + size) else (objects + 1, bytes + size, peak)) =
          (objects + 1, bytes + size, if bytes + size > peak then bytes + size else peak) := by cases larger <;> rfl
    kernel_exact commutes inferInstance

/-- Counting a body in and reclaiming it leaves both counters as they were, wraparound included. -/
theorem compiledAccountingRoundTrip (tracking : Bool) (objects bytes peak : BitVec 64) (header : Nat → BitVec 32) :
    let credit := emittedCredit tracking objects bytes ((header 12).zeroExtend 64) peak
    (emittedReclaimPrefix tracking credit.1 credit.2.1 header).1 = (objects, bytes) := by
  cases tracking
  · intro credit
    kernel_rfl
  · have back (size : BitVec 64) (larger : Decidable (bytes + size > peak)) :
        (fun credit : BitVec 64 × BitVec 64 × BitVec 64 => (credit.1 - 1, credit.2.1 - size))
          (if bytes + size > peak then (objects + 1, bytes + size, bytes + size) else (objects + 1, bytes + size, peak)) =
          (objects, bytes) := by
      cases larger <;>
        exact congr (congrArg Prod.mk (BitVec.add_sub_cancel objects 1)) (BitVec.add_sub_cancel bytes size)
    kernel_exact back ((header 12).zeroExtend 64) inferInstance

/-- For every nonzero error tag the taken message is detached before wrapper destruction.
    A null message selects the native static fallback. The returned pointer is never freed. -/
theorem compiledResultTake (present : Bool) :
    emittedResultTake present = [.acquire, .read 1, .read 0, .read 2, .write .nil,
      .free .parent, .ret (if present then .child else .fallback)] := by cases present <;> kernel_rfl

theorem compiledResultBorrow (success present : Bool) :
    checkedRender {} (emittedResultBorrow success present) =
      some (.buffer (if success then 3 else 2)) := by cases success <;> cases present <;> kernel_rfl

/-- The message length and its subsequent string interpolation must read the
    same borrowed pointer, including the static fallback on the null path. -/
theorem compiledResultBorrowUses (success present : Bool) :
    borrowInputs (emittedResultBorrow success present) =
      (if success then [.buffer 1] else
        let message := if present then ResultPtr.child else .fallback
        [message, message]) := by cases success <;> cases present <;> kernel_rfl

theorem compiledCompatibilityReturns : compatibilityReturns = (true, true) := by kernel_rfl

theorem compiledMapMissFrame (parent child : Option Nat) :
    emittedMissFrame parent child = ([], none) := by kernel_rfl

theorem compiledSlotRetains (i slot : Fin 32) :
    emittedSlotRetains i slot = (if i = slot then [] else [i]) := by kernel_rfl

theorem compiledSlotWrite (slot : Fin 32) (value : BitVec 64) :
    emittedSlotWrite slot value = (slot.val * 8, value) := by kernel_rfl

theorem compiledCollisionRanges (count atSlot : Fin 4294967296) :
    emittedCollisionRanges count atSlot =
      (atSlot, if atSlot < count then some (atSlot.val * 8 + 8,
        (count.val + (4294967295 - atSlot.val)) % 4294967296) else none) := by kernel_rfl

/-- The modular suffix length counts precisely the surviving words. -/
theorem compiledCollisionSurvivors (count atSlot : Fin 4294967296) :
    emittedCollisionRanges count atSlot =
      (atSlot, if atSlot < count then some ((atSlot.val + 1) * 8, count.val - atSlot.val - 1) else none) := by
  rw [compiledCollisionRanges]
  split <;> rename_i h
  · have lt : atSlot.val < count.val := h
    have eq : count.val + (4294967295 - atSlot.val) = (count.val - atSlot.val - 1) + 4294967296 := by omega
    have bound : count.val - atSlot.val - 1 < 4294967296 := by omega
    simp only [Nat.add_mul, Nat.one_mul, eq, Nat.add_mod_right, Nat.mod_eq_of_lt bound]
  · rfl

theorem compiledCollisionWrite (slot : Fin 4294967296) (value : BitVec 64) :
    emittedCollisionWrite slot value = (slot.val * 8, value) := by kernel_rfl

end OwnershipLowering
