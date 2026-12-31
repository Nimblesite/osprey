/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-OWNERSHIP-RT] [MEM-OWNERSHIP-STATIC] The steps that are ownership's alone: tell the states of a count apart, find out whether a
   block is a handle, keep a block, hand one to the reclaim. `TrackedHeap/Steps.lean` has the ones it shares with ARC, and
   `EmittedOwnershipRuntime.lean` puts them together.

   STAND-INS for the compiled functions that these call and that are not proved here, beside those of `TrackedHeap/Steps.lean`:
   - `arc_release_zero_locked`: counts its calls. It faults unless the lock is held and the block has its one owner.
   - `arc_alloc_locked`: counts its calls and gives any answer. It faults unless the lock is held.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import EmittedOwnershipHeap
namespace EmittedOwnershipSteps
open LlvmSubset LlvmSubset.Placed TrackedHeap TrackedHeap.Steps EmittedOwnershipHeap

/-! ### Which state a count is in -/

section Counts
variable {h : Heap} {p : Nat}

theorem lt_decides (a b : Int) : intLt a b = decide (a < b) := by
  by_cases less : a < b
  · rw [(intLt_iff _ _).mpr less, decide_eq_true less]
  · rw [intLt_false less, decide_eq_false less]

theorem count_below (fits : Fits h p) (c : Int) (read : asSigned 32 c = c) :
    intLt (asSigned (Ty.int 32).bits h.count) (asSigned (Ty.int 32).bits c) = decide (h.count < c) := by
  rw [count_compared fits, show asSigned (Ty.int 32).bits c = c from read, lt_decides]

theorem count_above (fits : Fits h p) (c : Int) (read : asSigned 32 c = c) :
    intLt (asSigned (Ty.int 32).bits c) (asSigned (Ty.int 32).bits h.count) = decide (c < h.count) := by
  rw [count_compared fits, show asSigned (Ty.int 32).bits c = c from read, lt_decides]

private theorem count_number (owned : 0 < h.count) (fits : Fits h p) : ∃ n : Nat, h.count = n ∧ n < 2 ^ 31 :=
  match h.count, owned, fits.count_high with
  | .ofNat n, _, high => ⟨n, rfl, Int.ofNat_lt.mp high⟩

/-- The same for a count that the code compares unsigned, because it knows that it is positive. -/
theorem count_above_unsigned (owned : 0 < h.count) (fits : Fits h p) :
    intLt (unsigned (Ty.int 32).bits 16) (unsigned (Ty.int 32).bits h.count) = decide (16 < h.count) := by
  obtain ⟨n, is, small⟩ := count_number owned fits
  rw [is, show unsigned (Ty.int 32).bits (n : Int) = n from count_unsigned small, show unsigned (Ty.int 32).bits 16 = 16 by kernel_rfl, lt_decides]

theorem same_sign (owned : 0 < h.count) (fits : Fits h p) : sameSign (Ty.int 32).bits (.int h.count) (.int 16) = .ok (.int h.count) := by
  have opened : ∀ a, asSigned (Ty.int 32).bits h.count = a →
      sameSign (Ty.int 32).bits (.int h.count) (.int 16) = if intLt a 0 == intLt (asSigned (Ty.int 32).bits 16) 0 then .ok (.int h.count) else .error .poison := by
    intro a is; subst is; rfl
  rw [opened _ (count_compared fits), intLt_false (Int.not_lt.mpr (Int.le_of_lt owned))]; rfl

/-- One more, where the code has excluded the largest count. -/
theorem up_exactly (owned : 0 < h.count) (fits : Fits h p) (last : h.count ≠ 2147483647) :
    noWrap .add true true (Ty.int 32).bits (.int h.count) (.int 1) = .ok (.int (h.count + 1)) := by
  obtain ⟨n, is, small⟩ := count_number owned fits
  rw [is] at owned last ⊢
  cases n with
  | zero => exact absurd owned (by decide)
  | succ n =>
    have grown : n + 2 < 2 ^ 31 := Nat.lt_of_le_of_ne small fun top => last (congrArg Nat.cast (Nat.succ.inj top))
    have opened : ∀ s u r, keeps .add (Ty.int 32).bits fitsSigned (asSigned (Ty.int 32).bits (.ofNat (n + 1))) (asSigned (Ty.int 32).bits 1) = s →
        keeps .add (Ty.int 32).bits fitsUnsigned (unsigned (Ty.int 32).bits (.ofNat (n + 1))) (unsigned (Ty.int 32).bits 1) = u →
        wrap (Ty.int 32).bits (signedAddFast ((Ty.int 32).bits + 1) (.ofNat (n + 1)) 1) = r →
        noWrap .add true true (Ty.int 32).bits (.int (.ofNat (n + 1))) (.int 1) = if s && u then .ok (.int r) else .error .poison := by
      intro s u r one two three; subst one; subst two; subst three; rfl
    refine (opened true true _ ?_ ?_ (one_more_wraps grown)).trans rfl
    · rw [count_read small, show asSigned (Ty.int 32).bits 1 = 1 by kernel_rfl]; exact one_more_fits grown
    · rw [count_unsigned small, one_unsigned]; exact one_more_fits_unsigned grown

theorem kept_counted (mark : Int) : binary .add (Ty.int 64).bits (.int mark) (.int 1) = .ok (.int (wrap 64 (mark + 1))) := by
  rw [← signedAddFast_eq_add 65 mark 1]; rfl

theorem moreSharers_fits (fits : Fits h p) (owned : 0 < h.count) : -2147483648 ≤ moreSharers h.count ∧ moreSharers h.count < 2147483648 := by
  unfold moreSharers oneMore
  by_cases one : h.count = 1
  · rw [if_pos one]; decide
  · rw [if_neg one]
    by_cases last : h.count = 2147483647
    · rw [if_pos last]; decide
    · rw [if_neg last]
      exact ⟨Int.le_trans (by decide) (Int.le_of_lt (Int.lt_trans owned (Int.lt_add_one_of_le (Int.le_refl _)))),
        Int.add_lt_add_right (Int.lt_iff_le_and_ne.mpr ⟨Int.le_of_lt_add_one fits.count_high, last⟩) 1⟩

end Counts

/-! ### Whether a block is a handle -/

private theorem natAnd_none (fuel x : Nat) : natAnd fuel x 0 = 0 := by cases fuel <;> cases x <;> rfl

private theorem natAnd_even (fuel x m : Nat) : natAnd (fuel + 1) x (2 * m) = 2 * natAnd fuel (x / 2) m := by
  cases m with
  | zero => rw [Nat.mul_zero, natAnd_none, natAnd_none]
  | succ m =>
    cases x with
    | zero => rw [Nat.zero_div]; cases fuel <;> rfl
    | succ x =>
      have odd : (2 * m + 1 + 1) % 2 = 0 := Nat.mul_mod_right 2 (m + 1)
      have half : (2 * m + 1 + 1) / 2 = m + 1 := Nat.mul_div_cancel_left (m + 1) (by decide : 0 < 2)
      have short : Nat.beq (2 * m + 1 + 1) 255 = false := by
        cases same : Nat.beq (2 * m + 1 + 1) 255
        · rfl
        · rw [Nat.eq_of_beq_eq_true same] at odd; cases odd
      have opened : ∀ b, (Nat.beq (2 * m + 1 + 1) 255 && Nat.ble (x + 1) 255) = b → natAnd (fuel + 1) (x + 1) (2 * m + 1 + 1) =
          if b then x + 1 else (if (x + 1) % 2 = 1 && (2 * m + 1 + 1) % 2 = 1 then 1 else 0) + 2 * natAnd fuel ((x + 1) / 2) ((2 * m + 1 + 1) / 2) := by
        intro b is; subst is; rfl
      have none' : (if decide ((x + 1) % 2 = 1) && decide (0 = 1) then 1 else 0) = 0 := by cases decide ((x + 1) % 2 = 1) <;> rfl
      show natAnd (fuel + 1) (x + 1) (2 * m + 1 + 1) = _
      rw [opened false (by rw [short]; rfl), if_neg Bool.false_ne_true, odd, half, none', Nat.zero_add]

private theorem natAnd_shifted (fuel m : Nat) : ∀ k x, natAnd (fuel + k) x (2 ^ k * m) = 2 ^ k * natAnd fuel (x / 2 ^ k) m
  | 0, x => by rw [Nat.pow_zero, Nat.one_mul, Nat.one_mul, Nat.div_one]; rfl
  | k + 1, x => by
    rw [Nat.pow_succ, Nat.mul_comm (2 ^ k) 2, Nat.mul_assoc, ← Nat.add_assoc, natAnd_even, natAnd_shifted fuel m k, Nat.div_div_eq_div_mul, Nat.mul_assoc]

/-- The seven bits of a word that lie nine places up. -/
theorem subtype_bits {v : Int} (is : IsInt v) :
    binary .and (Ty.int 64).bits (.int v) (.int 65024) = .ok (.int (2 ^ 9 * (bitsOf v / 2 ^ 9 % 2 ^ 7) : Nat)) := by
  have part : bitsOf v / 2 ^ 9 < 2 ^ 55 := (Nat.div_lt_iff_lt_mul (by decide)).mpr (bitsOf_small v)
  have few : bitsOf v / 2 ^ 9 % 2 ^ 7 < 2 ^ 7 := Nat.mod_lt _ (by decide)
  have small : 2 ^ 9 * (bitsOf v / 2 ^ 9 % 2 ^ 7) < 2 ^ 63 := Nat.lt_trans (Nat.mul_lt_mul_of_pos_left few (by decide)) (by decide)
  have anded : natAnd 64 (bitsOf v) 65024 = 2 ^ 9 * (bitsOf v / 2 ^ 9 % 2 ^ 7) :=
    (natAnd_shifted 55 (2 ^ 7 - 1) 9 (bitsOf v)).trans (congrArg (2 ^ 9 * ·) (natAnd_mask 55 7 part))
  refine (and_bits is (nat_is_int (by decide : 65024 < 2 ^ 63))).trans ?_
  rw [bitsOf_nat (by decide : 65024 < 2 ^ 64), anded, kept (nat_is_int small)]

/-- The flag that the compiled code reads off the layout: this block is no handle. -/
theorem no_handle (layout : Int) :
    (!intEq (asSigned (Ty.int 64).bits (bitsOf layout % 2 ^ 8 : Nat)) (asSigned (Ty.int 64).bits 6) ||
      intEq (asSigned (Ty.int 64).bits (2 ^ 9 * (bitsOf layout / 2 ^ 9 % 2 ^ 7) : Nat)) (asSigned (Ty.int 64).bits 0)) = !isHandle layout := by
  have few : bitsOf layout / 2 ^ 9 % 2 ^ 7 < 2 ^ 7 := Nat.mod_lt _ (by decide)
  have kind : intEq (asSigned (Ty.int 64).bits (bitsOf layout % 2 ^ 8 : Nat)) (asSigned (Ty.int 64).bits 6) = decide (bitsOf layout % 2 ^ 8 = 6) := by
    rw [words_equal (nat_is_int (Nat.lt_trans (Nat.mod_lt _ (by decide)) (by decide))) (by decide)]
    exact decide_eq_decide.mpr ⟨Int.natCast_inj.mp, congrArg Nat.cast⟩
  have none' : (2 ^ 9 * (bitsOf layout / 2 ^ 9 % 2 ^ 7) = 0) = (bitsOf layout / 2 ^ 9 % 2 ^ 7 = 0) :=
    propext ⟨fun zero => (Nat.mul_eq_zero.mp zero).resolve_left (by decide), fun zero => by rw [zero]⟩
  rw [kind, number_is_zero (Nat.lt_trans (Nat.mul_lt_mul_of_pos_left few (by decide)) (by decide)), isHandle, Bool.not_and, Bool.not_not]
  exact congrArg _ (decide_eq_decide.mpr (iff_of_eq none'))

/-! ### A switch on the count -/

/-- Where a switch on a word leads: to the case that the word equals, or to the default. -/
theorem switches {f : Func} {env : Env} {x other t1 t2 : Nat} {args args1 args2 : List Nat} {v c1 c2 : Int} (at' : evalOp env x = .ok (.int v)) :
    leave f env (.switch x other args [(c1, t1, args1), (c2, t2, args2)]) =
      .inr <$> (if v = c1 then enter f env t1 args1 else if v = c2 then enter f env t2 args2 else enter f env other args) := by
  simp only [leave, at', Bind.bind, Except.bind, decided, leaveSwitch, eq_decides]
  by_cases first : v = c1
  · rw [decide_eq_true first, if_pos rfl, if_pos first]
  · rw [decide_eq_false first, if_neg Bool.false_ne_true, if_neg first]
    by_cases second : v = c2
    · rw [decide_eq_true second, if_pos rfl, if_pos second]
    · rw [decide_eq_false second, if_neg Bool.false_ne_true, if_neg second]

/-- A block that forks on a flag: to a block that takes one word, or to one that takes nothing. -/
theorem forks_with {callFn : CallFn} {fuel steps c t e x param : Nat} {f : Func} {block hit miss : Block} {env after : Env} {st st' : St} {b : Bool} {w : Val}
    (ran : execBody callFn fuel block.body env st = .ok (after, st')) (term : block.term = .condBr c t [x] e []) (decides : evalOp after c = .ok (flag b))
    (taken : f.blocks[t]? = some hit) (one : hit.params = [param]) (other : f.blocks[e]? = some miss) (bare : miss.params = [])
    (passed : evalOp after x = .ok w) :
    runBlocks callFn fuel f (steps + 1) block env st =
      if b then runBlocks callFn fuel f steps hit ((param, w) :: after) st' else runBlocks callFn fuel f steps miss after st' := by
  cases b
  · refine jumps ran ?_
    rw [term]
    simp only [leave, decides, Bind.bind, Except.bind, flag, isZeroVal, enter, other, bare, evalAll, Functor.map, Except.map]
    rfl
  · refine jumps ran ?_
    rw [term]
    simp only [leave, decides, Bind.bind, Except.bind, flag, isZeroVal, enter, taken, one, evalAll, passed, Functor.map, Except.map]
    rfl

/-! ### Two words compared -/

theorem word_less {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    intLt (asSigned (Ty.int 64).bits a) (asSigned (Ty.int 64).bits b) = decide (a < b) := by
  rw [show asSigned (Ty.int 64).bits a = a from kept ha, show asSigned (Ty.int 64).bits b = b from kept hb, lt_decides]

theorem at_least_zero {a : Int} (ha : IsInt a) : binary .smax (Ty.int 64).bits (.int a) (.int 0) = .ok (.int (if a < 0 then 0 else a)) := by
  have opened : ∀ r, asSigned 64 a = r → binary .smax 64 (.int a) (.int 0) = .ok (.int (wrap 64 (if intLt r (asSigned 64 0) then asSigned 64 0 else r))) := by
    intro r is; subst is
    show (forceInt (asSigned 64 a) fun sa => forceInt (asSigned 64 0) fun sb => .ok (if intLt sa sb then sb else sa) : Except Fault Int).bind _ = _
    rw [forceInt_eq, forceInt_eq]; rfl
  refine (opened a (kept ha)).trans ?_
  rw [show asSigned 64 0 = 0 by kernel_rfl, lt_decides]
  by_cases low : a < 0
  · rw [decide_eq_true low, if_pos rfl, if_pos low]; rfl
  · rw [decide_eq_false low, if_neg Bool.false_ne_true, if_neg low]; exact congrArg (Except.ok ∘ Val.int) (kept ha)

/-! ### The calls -/

section Calls
variable {h : Heap} {p : Nat} {allocates : Allocator}

private theorem handed_over (log : Trace) : handOver (state .ownership h p true log) =
    .ok ((), state .ownership { h with handed := h.handed + 1 } p true ((log.saw 6).saw 6)) := by kernel_rfl

theorem reclaims (fits : Fits h p) (body : p = h.base + 16) (owned : h.count = 1) (log : Trace) :
    runtime allocates h.far p EmittedOwnRt.«arc_release_zero_locked» [.int p] (state .ownership h p true log) =
      .ok (.int 0, state .ownership { h with handed := h.handed + 1 } p true (((log.saw 5).saw 6).saw 6)) := by
  show reclaim p (state .ownership h p true log) = _
  have header : (p : Int) - 8 = (h.base + 8 : Nat) := by
    rw [body]; exact Int.add_sub_cancel ((h.base + 8 : Nat) : Int) 8
  have one : loadAt (.int 32) (.int (h.base + 8 : Nat)) (state .ownership h p true log) = .ok (.int 1, state .ownership h p true (log.saw 5)) :=
    (load_count fits).trans (by rw [owned])
  unfold reclaim
  dsimp only [Bind.bind]
  rw [header, one]
  show (do handOver; pure (.int 0) : M Val) (state .ownership h p true (log.saw 5)) = _
  dsimp only [Bind.bind]
  rw [handed_over]
  rfl

theorem allocated (size layout zero : Int) (log : Trace) :
    runtime allocates h.far p EmittedOwnRt.«arc_alloc_locked» [.int size, .int layout, .int zero] (state .ownership h p true log) =
      .ok (.int (allocates size layout zero), state .ownership { h with handed := h.handed + 1 } p true ((log.saw 6).saw 6)) := by
  show (do handOver; pure (.int (allocates size layout zero)) : M Val) (state .ownership h p true log) = _
  dsimp only [Bind.bind]
  rw [handed_over]
  rfl

theorem unlocks (log : Trace) : runtime allocates h.far p EmittedOwnRt.«heap_unlock_shared» [] (state .ownership h p true log) =
    .ok (.int 0, state .ownership h p false log) := by
  show turnLock .ownership false (state .ownership h p true log) = _
  exact lock_given

end Calls
end EmittedOwnershipSteps
