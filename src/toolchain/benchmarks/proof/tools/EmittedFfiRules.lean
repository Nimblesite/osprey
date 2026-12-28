/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-HOST-RULES] [FFI-CHECKED-MEMORY]
   Proves the compiled C of the checked FFI memory's guards (`host_rules.h`): exactly the indices of the elements are
   accepted, exactly the spans that fit, and exactly the addresses with room after them.

   `EmittedFfiRt` is generated on every run by `scripts/proof/host-rules-ir-lean.sh`.

   WHAT THIS IS ABOUT: the guards as the gate's clang compiles them with the command that builds
   `bin/ffi_runtime.o`, nothing added. NOT COVERED: the other copies of the same header's rules and the callers
   of the guards.

   The Linux and Windows archives are built with GCC and the macOS ones with Apple clang: nothing here is about
   those.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import LlvmSubset.Words
import EmittedFfiRt

namespace EmittedFfiRules
open LlvmSubset

/-- Run compiled function `index` of `EmittedFfiRt` on `args`; its return value. -/
def run := runLeaf EmittedFfiRt.module

/-- The same for a function with more than one block. -/
def call (index : Nat) (args : List Val) : Except Fault Val :=
  (runFn EmittedFfiRt.module 4 index args St.empty).map (·.1)

/-! ### Checked C array boundaries [FFI-CHECKED-MEMORY] -/

/-- If false: a program reads or writes before the first element of its array or past the last one, or is refused one of its
    own elements. -/
theorem ffi_index_every {index count : Int} (hi : IsInt index) (hc : IsInt count) :
    run EmittedFfiRt.«osp_ffi_index_ok» [.int index, .int count] = .ok (flag (decide (0 ≤ index ∧ index < count))) := by
  rw [Bool.decide_and, ← less_word hi hc,
    show decide (0 ≤ index) = decide (-1 < index) from decide_eq_decide.mpr Iff.rfl,
    ← less_word (show IsInt (-1) by decide) hi]
  run_leaf []

/-! ### `osp_ffi_valid_span`: a switch on the stride, then a division or none -/

private def span : Func := EmittedFfiRt.module.funcs.getD EmittedFfiRt.«osp_ffi_valid_span» ⟨[]⟩

private def block (index : Nat) : Block := span.blocks.getD index ⟨[], [], .unreachable⟩

/-- The registers once the entry block has run. -/
private def entered (n s cap : Int) : Env := [(3, .int 0), (0, .int n), (1, .int s), (2, .int cap)]

/-- Where the switch leads, and the rest of the run from there. -/
private def switched (n s cap : Int) (target : Nat) (args : List Nat) (regs : Env) : Prop :=
  call EmittedFfiRt.«osp_ffi_valid_span» [.int n, .int s, .int cap] =
    (runBlocks (runFn EmittedFfiRt.module 3) 3 span 3 (block target)
      ((block target).params.zip (args.map fun _ => .int s) ++ regs) St.empty).map (·.1)

-- WEAK: stays true when `osp_ffi_valid_span` always answers false.
-- WEAK: it only repeats the code.
private theorem starts (n s cap : Int) :
    call EmittedFfiRt.«osp_ffi_valid_span» [.int n, .int s, .int cap] =
      (runBlocks (runFn EmittedFfiRt.module 3) 3 span 4 (block 0)
        [(0, .int n), (1, .int s), (2, .int cap)] St.empty).map (·.1) := by
  unfold call runFn
  rfl

-- WEAK: it only repeats the code.
private theorem entry_runs (n s cap : Int) :
    execBody (runFn EmittedFfiRt.module 3) 3 (block 0).body [(0, .int n), (1, .int s), (2, .int cap)] St.empty
      = .ok (entered n s cap, St.empty) := by
  show execBody _ _ [.const 3 0] _ _ = _
  exact step_const

/-- What the last block answers, when `v` reaches it. -/
private def verdict (n s v : Int) : Val :=
  flag (intLt 0 (asSigned 64 n) && intLt 0 (asSigned 64 s) && intLe (asSigned 64 n) (asSigned 64 v))

-- WEAK: it only checks picked inputs.
/-- A stride of zero goes straight to the last block, and is refused. -/
private theorem span_zero (n cap : Int) :
    call EmittedFfiRt.«osp_ffi_valid_span» [.int n, .int 0, .int cap] = .ok (verdict n 0 0) := by
  rw [starts, jumps (entry_runs n 0 cap) (next := block 3) (entered := (6, .int 0) :: entered n 0 cap) (by rfl)]
  rw [answers (after := ?after) (v := verdict n 0 0) ?ran ?left]
  case ran => show execBody _ _ [_, _, _, _, _] _ _ = _; step_all []
  case left => show Except.ok _ = _; unfold verdict; same_answer
  rfl

-- WEAK: it only checks picked inputs.
/-- A stride of minus one negates the capacity instead of dividing, and is refused. -/
private theorem span_minus (n cap : Int) :
    ∃ v, call EmittedFfiRt.«osp_ffi_valid_span» [.int n, .int (-1), .int cap] = .ok (verdict n (-1) v) := by
  refine ⟨wrap 64 (signedSubFast 65 0 cap), ?_⟩
  rw [starts, jumps (entry_runs n (-1) cap) (next := block 1) (entered := entered n (-1) cap) (by rfl)]
  have negates : binary .sub 64 (.int 0) (.int cap) = .ok (.int (wrap 64 (signedSubFast 65 0 cap))) := by
    simp only [binary]
    rfl
  rw [jumps (after := (4, .int (wrap 64 (signedSubFast 65 0 cap))) :: entered n (-1) cap) (next := block 3)
    (entered := (6, .int (wrap 64 (signedSubFast 65 0 cap))) ::
      (4, .int (wrap 64 (signedSubFast 65 0 cap))) :: entered n (-1) cap) ?divided (by rfl)]
  case divided => show execBody _ _ [_] _ _ = _; step_all [negates]
  rw [answers (after := ?after) (v := verdict n (-1) (wrap 64 (signedSubFast 65 0 cap))) ?ran ?left]
  case ran => show execBody _ _ [_, _, _, _, _] _ _ = _; step_all []
  case left => show Except.ok _ = _; unfold verdict; same_answer
  rfl

private theorem to_division (n s cap : Int) (some' : intEq s 0 = false) (other : intEq s (-1) = false) :
    call EmittedFfiRt.«osp_ffi_valid_span» [.int n, .int s, .int cap] =
      (runBlocks (runFn EmittedFfiRt.module 3) 3 span 3 (block 2)
        (entered n s cap) St.empty).map (·.1) := by
  rw [starts, jumps (entry_runs n s cap) (next := block 2) (entered := entered n s cap) ?_]
  show (Except.map Sum.inr (leaveSwitch span (entered n s cap) (.int s) 2 [] _)) = _
  simp only [leaveSwitch, some', other, Bool.false_eq_true, ↓reduceIte]
  rfl

/-- Every other stride divides the capacity by itself. -/
private theorem divBranch (n s cap q : Int) (some' : intEq s 0 = false) (other : intEq s (-1) = false)
    (div : signedDivide 64 cap s = .ok q) :
    call EmittedFfiRt.«osp_ffi_valid_span» [.int n, .int s, .int cap] = .ok (verdict n s (wrap 64 q)) := by
  have value : binary .sdiv 64 (.int cap) (.int s) = .ok (.int (wrap 64 q)) := by
    simp only [binary, div]
    kernel_rfl
  rw [to_division n s cap some' other]
  rw [jumps (after := (5, .int (wrap 64 q)) :: entered n s cap) (next := block 3)
    (entered := (6, .int (wrap 64 q)) :: (5, .int (wrap 64 q)) :: entered n s cap) ?divided (by rfl)]
  case divided => show execBody _ _ [_] _ _ = _; step_all [value]
  rw [answers (after := ?after) (v := verdict n s (wrap 64 q)) ?ran ?left]
  case ran => show execBody _ _ [_, _, _, _, _] _ _ = _; step_all []
  case left => show Except.ok _ = _; unfold verdict; same_answer
  rfl

private theorem fits (v : Int) (low : Int.negOfNat (2 ^ 63) ≤ v) (high : v < Int.ofNat (2 ^ 63)) : wrap 64 v = v := by
  unfold wrap
  rw [if_neg (by decide), forceNat_eq, if_pos]
  exact Bool.and_eq_true_iff.mpr ⟨(intLe_iff _ _).mpr low, (intLt_iff _ _).mpr high⟩

/-- Dividing a signed word by a positive one stays a signed word. -/
private theorem quotient_fits (a : Int) (d : Nat) (low : Int.negOfNat (2 ^ 63) ≤ a) (high : a < Int.ofNat (2 ^ 63)) :
    wrap 64 (a.tdiv (.ofNat (d + 1))) = a.tdiv (.ofNat (d + 1)) := by
  cases a with
  | ofNat k =>
    have small : k / (d + 1) < 2 ^ 63 := Nat.lt_of_le_of_lt (Nat.div_le_self _ _) (Int.ofNat_lt.mp high)
    exact fits _ (Int.le_trans (by decide) (Int.natCast_nonneg _)) (Int.ofNat_lt.mpr small)
  | negSucc k =>
    have small : (k + 1) / (d + 1) ≤ 2 ^ 63 := Nat.le_trans (Nat.div_le_self _ _) (by
      have bound : -((2 ^ 63 : Nat) : Int) ≤ -((k + 1 : Nat) : Int) := low
      exact Int.ofNat_le.mp (Int.le_of_neg_le_neg bound))
    refine fits _ ?_ ?_
    · exact Int.neg_le_neg (Int.ofNat_le.mpr small)
    · exact Int.lt_of_le_of_lt (Int.neg_nonpos_of_nonneg (Int.natCast_nonneg _)) (by decide)

private theorem span_answer (n s cap : Int) :
    call EmittedFfiRt.«osp_ffi_valid_span» [.int n, .int (wrap 64 s), .int cap] =
      .ok (flag (intLt 0 (asSigned 64 n) && intLt 0 (wrap 64 s) &&
        intLe (asSigned 64 n) ((asSigned 64 cap).tdiv (wrap 64 s)))) := by
  have range := wrap_range 64 (by decide) s
  have again : wrap 64 (wrap 64 s) = wrap 64 s := fits _ range.1 range.2
  have signed : asSigned 64 (wrap 64 s) = wrap 64 s := again
  generalize wrap 64 s = w at signed ⊢
  have refused : intLt 0 w = false → flag (intLt 0 (asSigned 64 n) && intLt 0 w &&
      intLe (asSigned 64 n) ((asSigned 64 cap).tdiv w)) = .int 0 := by
    intro negative
    rw [negative, Bool.and_false, Bool.false_and]
    rfl
  have nothing : ∀ s v : Int, intLt 0 (asSigned 64 s) = false → verdict n s v = .int 0 := by
    intro s v negative
    unfold verdict
    rw [negative, Bool.and_false, Bool.false_and]
    rfl
  cases zero : intEq w 0
  case true =>
    have is := (intEq_iff _ _).mp zero
    subst is
    rw [span_zero, nothing 0 0 (by decide), refused (by decide)]
  cases minus : intEq w (-1)
  case true =>
    have is := (intEq_iff _ _).mp minus
    subst is
    obtain ⟨v, gives⟩ := span_minus n cap
    rw [gives, nothing (-1) v (by decide), refused (by decide)]
  have nonzero : w ≠ 0 := fun is => by
    rw [(intEq_iff _ _).mpr is] at zero
    exact Bool.noConfusion zero
  have notMinus : intEq w (-1) = false := minus
  have div : signedDivide 64 cap w = .ok ((asSigned 64 cap).tdiv w) := by
    simp only [signedDivide, forceInt_eq, signed, zero, notMinus, Bool.and_false, Bool.or_self, Bool.false_eq_true,
      ↓reduceIte]
    rw [if_neg (by decide), truncatedQuotient_eq_tdiv 64 _ _ nonzero]
  rw [divBranch n w cap _ zero notMinus div]
  unfold verdict
  rw [signed]
  cases positive : intLt 0 w
  · rw [Bool.and_false, Bool.false_and, Bool.false_and]
  obtain ⟨d, is⟩ : ∃ d : Nat, w = .ofNat (d + 1) := by
    have above := (intLt_iff _ _).mp positive
    cases w with
    | ofNat k =>
      cases k with
      | zero => exact absurd above (by decide)
      | succ d => exact ⟨d, rfl⟩
    | negSucc k => exact absurd above (Int.not_lt.mpr (Int.le_of_lt (Int.negSucc_lt_zero k)))
  have bounds := wrap_range 64 (by decide) cap
  have whole : asSigned 64 (wrap 64 ((asSigned 64 cap).tdiv w)) = (asSigned 64 cap).tdiv w := by
    have kept : wrap 64 ((asSigned 64 cap).tdiv w) = (asSigned 64 cap).tdiv w := by
      rw [is]; exact quotient_fits _ d bounds.1 bounds.2
    exact (congrArg (wrap 64) kept).trans kept
  rw [whole]

/-- For whole numbers from zero up, a count is at most a quotient exactly when its product is at most what was divided. -/
private theorem fits_iff_product (n s cap : Nat) (some' : 0 < s) :
    (n : Int) ≤ (cap : Int).tdiv s ↔ (n : Int) * s ≤ cap := by
  show (n : Int) ≤ ((cap / s : Nat) : Int) ↔ ((n * s : Nat) : Int) ≤ cap
  rw [Int.ofNat_le, Int.ofNat_le]
  exact Nat.le_div_iff_mul_le some'

/-- If false: a program is given `count` elements of `stride` bytes that do not fit in the `capacity` it has, so it writes past
    the end, or is refused elements that do fit. The product is the true one: it does not wrap. -/
theorem ffi_span_every {count stride capacity : Int} (hn : IsInt count) (hs : IsInt stride) (hc : IsInt capacity) :
    call EmittedFfiRt.«osp_ffi_valid_span» [.int count, .int stride, .int capacity] =
      .ok (flag (decide (0 < count ∧ 0 < stride ∧ count * stride ≤ capacity))) := by
  have answer := span_answer count stride capacity
  rw [kept hs, show asSigned 64 count = count from kept hn, show asSigned 64 capacity = capacity from kept hc] at answer
  rw [answer]
  congr 2
  rw [Bool.eq_iff_iff, Bool.and_eq_true, Bool.and_eq_true, intLt_iff, intLt_iff, intLe_iff, decide_eq_true_iff, and_assoc]
  refine and_congr_right fun counted => and_congr_right fun strided => ?_
  obtain ⟨n, rfl⟩ := Int.eq_ofNat_of_zero_le (Int.le_of_lt counted)
  obtain ⟨s, rfl⟩ := Int.eq_ofNat_of_zero_le (Int.le_of_lt strided)
  cases capacity with
  | ofNat c => exact fits_iff_product n s c (Int.ofNat_lt.mp strided)
  | negSucc c =>
    have none : (Int.negSucc c).tdiv s ≤ 0 := Int.neg_nonpos_of_nonneg (Int.natCast_nonneg _)
    exact ⟨fun h => absurd (Int.le_trans h none) (Int.not_le.mpr counted),
      fun h => absurd (Int.lt_of_le_of_lt h (Int.negSucc_lt_zero c)) (Int.not_lt.mpr (Int.natCast_nonneg (n * s)))⟩

/-! ### `osp_ffi_address_ok`: asked with the last address that has `bytes` more after it -/

/-- If false: adding `bytes` to an accepted address goes round to the start of memory, or an address with room after it is
    refused. The runtime asks with 2⁶⁴ - 1 - `bytes` as the limit. -/
theorem ffi_address_every {base bytes : Nat} (hb : base < 2 ^ 64) (hn : bytes < 2 ^ 64) :
    run EmittedFfiRt.«osp_ffi_address_ok» [.int base, .int (2 ^ 64 - 1 - bytes : Nat)] =
      .ok (flag (decide (base + bytes < 2 ^ 64))) := by
  have reads : ∀ {v : Nat}, v < 2 ^ 64 → unsigned 64 v = v := fun small =>
    (unsigned_reads _).trans (Int.emod_eq_of_lt (Int.natCast_nonneg _) (Int.ofNat_lt.mpr small))
  have code : run EmittedFfiRt.«osp_ffi_address_ok» [.int base, .int (2 ^ 64 - 1 - bytes : Nat)] =
      .ok (flag (intLe (unsigned 64 base) (unsigned 64 (2 ^ 64 - 1 - bytes : Nat)))) := by kernel_rfl
  rw [code, reads hb, reads (Nat.lt_of_le_of_lt (Nat.sub_le _ _) (by decide))]
  congr 2
  rw [Bool.eq_iff_iff, intLe_iff, decide_eq_true_iff, Int.ofNat_le]
  have whole : bytes ≤ 2 ^ 64 - 1 := Nat.le_of_lt_succ hn
  exact (Nat.le_sub_iff_add_le whole).trans Nat.lt_succ_iff.symm

end EmittedFfiRules
