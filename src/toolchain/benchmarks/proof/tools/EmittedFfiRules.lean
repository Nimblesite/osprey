/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-HOST-RULES] [FFI-CHECKED-MEMORY]
   Proves the compiled C of the checked FFI memory's guards (`host_rules.h`): an accepted index names an element,
   an accepted span fits the capacity, and the address check is the unsigned comparison.

   `EmittedFfiRt` is generated on every run by `scripts/proof/host-rules-ir-lean.sh`.

   WHAT THIS IS ABOUT: the guards as the gate's clang compiles them with the command that builds
   `bin/ffi_runtime.o`, nothing added. NOT COVERED: the other copies of the same header's rules and the callers
   of the guards.

   The Linux and Windows archives are built with GCC and the macOS ones with Apple clang: nothing here is about
   those.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedFfiRt

namespace EmittedFfiRules
open LlvmSubset

/-- Run compiled function `index` of `EmittedFfiRt` on `args`; its return value. -/
def run := runLeaf EmittedFfiRt.module

/-- The same for a function with more than one block. -/
def call (index : Nat) (args : List Val) : Except Fault Val :=
  (runFn EmittedFfiRt.module 4 index args St.empty).map (·.1)

/-! ### Checked C array boundaries [FFI-CHECKED-MEMORY] -/

theorem ffi_index_exact (i count : Int) :
    run EmittedFfiRt.«osp_ffi_index_ok» [.int i, .int count] =
      .ok (flag (intLt (-1) (asSigned 64 i) && intLt (asSigned 64 i) (asSigned 64 count))) := by
  run_leaf []

theorem ffi_index_safe (i count : Int)
    (ok : run EmittedFfiRt.«osp_ffi_index_ok» [.int i, .int count] = .ok (.int 1)) :
    0 ≤ asSigned 64 i ∧ asSigned 64 i < asSigned 64 count := by
  rw [ffi_index_exact] at ok
  have both : (intLt (-1) (asSigned 64 i) && intLt (asSigned 64 i) (asSigned 64 count)) = true := by
    unfold flag at ok; split at ok <;> simp_all
  rw [Bool.and_eq_true, intLt_iff, intLt_iff] at both
  exact ⟨Int.add_one_le_of_lt both.1, both.2⟩

/-! ### `osp_ffi_valid_span`: a switch on the stride, then a division or none -/

section Blocks
variable {callFn : CallFn} {fuel steps : Nat} {f : Func} {block next : Block} {env after entered : Env}

/-- A block whose instructions have run goes where its last line leads. -/
private theorem jumps (ran : execBody callFn fuel block.body env St.empty = .ok (after, St.empty))
    (left : leave f after block.term = .ok (.inr (next, entered))) :
    runBlocks callFn fuel f (steps + 1) block env St.empty = runBlocks callFn fuel f steps next entered St.empty := by
  conv => lhs; unfold runBlocks
  rw [forcePrefix_eq]
  dsimp only [Bind.bind, StateT.bind]
  rw [ran]
  dsimp only [Except.bind, liftM, monadLift, MonadLift.monadLift, StateT.lift, Bind.bind]
  rw [left]

private theorem answers {v : Val} (ran : execBody callFn fuel block.body env St.empty = .ok (after, St.empty))
    (left : leave f after block.term = .ok (.inl v)) :
    runBlocks callFn fuel f (steps + 1) block env St.empty = .ok (v, St.empty) := by
  unfold runBlocks
  rw [forcePrefix_eq]
  dsimp only [Bind.bind, StateT.bind]
  rw [ran]
  dsimp only [Except.bind, liftM, monadLift, MonadLift.monadLift, StateT.lift, Bind.bind]
  rw [left]
  rfl

private theorem stops {fault : Fault} (ran : execBody callFn fuel block.body env St.empty = .error fault) :
    runBlocks callFn fuel f (steps + 1) block env St.empty = .error fault := by
  unfold runBlocks
  rw [forcePrefix_eq]
  dsimp only [Bind.bind, StateT.bind]
  rw [ran]

end Blocks

private def span : Func := EmittedFfiRt.module.funcs.getD EmittedFfiRt.«osp_ffi_valid_span» ⟨[]⟩

private def block (index : Nat) : Block := span.blocks.getD index ⟨[], [], .unreachable⟩

/-- The registers once the entry block has run. -/
private def entered (n s cap : Int) : Env := [(3, .int 0), (0, .int n), (1, .int s), (2, .int cap)]

/-- Where the switch leads, and the rest of the run from there. -/
private def switched (n s cap : Int) (target : Nat) (args : List Nat) (regs : Env) : Prop :=
  call EmittedFfiRt.«osp_ffi_valid_span» [.int n, .int s, .int cap] =
    (runBlocks (runFn EmittedFfiRt.module 3) 3 span 3 (block target)
      ((block target).params.zip (args.map fun _ => .int s) ++ regs) St.empty).map (·.1)

private theorem starts (n s cap : Int) :
    call EmittedFfiRt.«osp_ffi_valid_span» [.int n, .int s, .int cap] =
      (runBlocks (runFn EmittedFfiRt.module 3) 3 span 4 (block 0)
        [(0, .int n), (1, .int s), (2, .int cap)] St.empty).map (·.1) := by
  unfold call runFn
  rfl

private theorem entry_runs (n s cap : Int) :
    execBody (runFn EmittedFfiRt.module 3) 3 (block 0).body [(0, .int n), (1, .int s), (2, .int cap)] St.empty
      = .ok (entered n s cap, St.empty) := by
  show execBody _ _ [.const 3 0] _ _ = _
  exact step_const

/-- What the last block answers, when `v` reaches it. -/
private def verdict (n s v : Int) : Val :=
  flag (intLt 0 (asSigned 64 n) && intLt 0 (asSigned 64 s) && intLe (asSigned 64 n) (asSigned 64 v))

/-- A stride of zero goes straight to the last block, and is refused. -/
private theorem span_zero (n cap : Int) :
    call EmittedFfiRt.«osp_ffi_valid_span» [.int n, .int 0, .int cap] = .ok (verdict n 0 0) := by
  rw [starts, jumps (entry_runs n 0 cap) (next := block 3) (entered := (6, .int 0) :: entered n 0 cap) (by rfl)]
  rw [answers (after := ?after) (v := verdict n 0 0) ?ran ?left]
  case ran => show execBody _ _ [_, _, _, _, _] _ _ = _; step_all []
  case left => show Except.ok _ = _; unfold verdict; same_answer
  rfl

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
theorem divBranch (n s cap q : Int) (some' : intEq s 0 = false) (other : intEq s (-1) = false)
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

/-- A division the machine cannot do answers nothing at all. -/
private theorem span_fault (n s cap : Int) (fault : Fault) (some' : intEq s 0 = false) (other : intEq s (-1) = false)
    (div : signedDivide 64 cap s = .error fault) (real : fault ≠ .poison) :
    call EmittedFfiRt.«osp_ffi_valid_span» [.int n, .int s, .int cap] = .error fault := by
  have value : binary .sdiv 64 (.int cap) (.int s) = .error fault := by
    simp only [binary, div]
    rfl
  rw [to_division n s cap some' other, stops (fault := fault) ?divided]
  · rfl
  show execBody _ _ (.bin 5 .sdiv (.int 64) 2 1 :: []) _ _ = _
  have answer : execPure (entered n s cap) (.bin 5 .sdiv (.int 64) 2 1) = .error fault := by
    show bound (entered n s cap) 5 (binary .sdiv 64 (.int cap) (.int s)) = _
    rw [value]
    cases fault <;> first | rfl | exact absurd rfl real
  dsimp only [execBody, settledWhen]
  rw [show (Instr.bin 5 .sdiv (.int 64) 2 1).changesState = false from rfl,
    execInstr_computes _ _ _ _ rfl, answer]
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

/-- For EVERY count, stride and capacity, each a 64-bit word: the span is accepted exactly when
    count and stride are positive and the count is at most the capacity divided by the stride. -/
theorem ffi_span_exact (n s cap : Int) :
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

/-- Every accepted span fits the nonnegative signed capacity supplied by the caller. -/
theorem ffi_span_safe (n s cap : Int) (k : Nat)
    (hc : asSigned 64 cap = .ofNat k) (hk : k < 9223372036854775808)
    (ok : call EmittedFfiRt.«osp_ffi_valid_span» [.int n, .int s, .int cap] = .ok (.int 1)) :
    0 < asSigned 64 n ∧ 0 < asSigned 64 s ∧
      (asSigned 64 n).toNat * (asSigned 64 s).toNat ≤ k := by
  have accepted : ∀ v : Int, verdict n s v = .int 1 → intLt 0 (asSigned 64 n) = true ∧
      intLt 0 (asSigned 64 s) = true ∧ intLe (asSigned 64 n) (asSigned 64 v) = true := by
    intro v one
    have all : (intLt 0 (asSigned 64 n) && intLt 0 (asSigned 64 s) && intLe (asSigned 64 n) (asSigned 64 v)) = true := by
      unfold verdict flag at one; split at one <;> simp_all
    rw [Bool.and_eq_true, Bool.and_eq_true] at all
    exact ⟨all.1.1, all.1.2, all.2⟩
  cases zero : intEq s 0
  case true =>
    have is := (intEq_iff _ _).mp zero
    subst is
    rw [span_zero] at ok
    exact absurd (accepted 0 (Except.ok.inj ok)).2.1 (by decide)
  cases minus : intEq s (-1)
  case true =>
    have is := (intEq_iff _ _).mp minus
    subst is
    obtain ⟨v, gives⟩ := span_minus n cap
    rw [gives] at ok
    exact absurd (accepted v (Except.ok.inj ok)).2.1 (by decide)
  cases div : signedDivide 64 cap s with
  | error fault =>
    have real : fault ≠ .poison := by
      intro is
      subst is
      simp only [signedDivide, forceInt_eq] at div
      split at div <;> first | cases div | (split at div <;> cases div)
    rw [span_fault n s cap fault zero minus div real] at ok
    exact Except.noConfusion ok
  | ok q =>
    rw [divBranch n s cap q zero minus div] at ok
    have holds := accepted _ (Except.ok.inj ok)
    have pos := (intLt_iff _ _).mp holds.2.1
    refine ⟨(intLt_iff _ _).mp holds.1, pos, ?_⟩
    obtain ⟨d, hd⟩ : ∃ d : Nat, asSigned 64 s = .ofNat (d + 1) := by
      cases h : asSigned 64 s with
      | ofNat m =>
        cases m with
        | zero => rw [h] at pos; exact absurd pos (by decide)
        | succ d => exact ⟨d, rfl⟩
      | negSucc m => rw [h] at pos; exact absurd pos (Int.not_lt.mpr (Int.le_of_lt (Int.negSucc_lt_zero m)))
    have quotient : q = .ofNat (k / (d + 1)) := by
      have computed : signedDivide 64 cap s = .ok (.ofNat (k / (d + 1))) := by
        simp only [signedDivide, forceInt_eq, hc, hd]
        change Except.ok (Int.ofNat (quotientAt 64 k (d + 1))) = _
        rw [quotientAt_eq_div _ _ _ (Nat.succ_pos d)]
      exact Except.ok.inj (div.symm.trans computed)
    have word : (9223372036854775808 : Nat) = 2 ^ 63 := by decide
    have small : (Int.ofNat (k / (d + 1))) < Int.ofNat (2 ^ 63) :=
      Int.ofNat_lt.mpr (Nat.lt_of_le_of_lt (Nat.div_le_self _ _) (word ▸ hk))
    have kept : wrap 64 q = .ofNat (k / (d + 1)) := by
      rw [quotient]; exact fits _ (Int.le_trans (by decide) (Int.natCast_nonneg _)) small
    have twice : asSigned 64 (wrap 64 q) = .ofNat (k / (d + 1)) := by
      have plain : ∀ v : Int, asSigned 64 v = wrap 64 v := fun v => if_neg (by decide)
      rw [plain, kept]; exact fits _ (Int.le_trans (by decide) (Int.natCast_nonneg _)) small
    have le := holds.2.2
    rw [twice, intLe_iff] at le
    rw [hd]
    apply (Nat.le_div_iff_mul_le (Nat.succ_pos d)).mp
    apply Int.ofNat_le.mp
    rw [Int.toNat_of_nonneg (Int.le_of_lt ((intLt_iff _ _).mp holds.1))]
    exact le

theorem ffi_address_exact (base limit : Int) :
    run EmittedFfiRt.«osp_ffi_address_ok» [.int base, .int limit] =
      .ok (flag (intLe (unsigned 64 base) (unsigned 64 limit))) := by kernel_rfl

theorem ffi_first :
    run EmittedFfiRt.«osp_ffi_index_ok» [.int 0, .int 1] = .ok (.int 1) := by
  kernel_rfl

theorem ffi_last :
    run EmittedFfiRt.«osp_ffi_index_ok» [.int 1, .int 2] = .ok (.int 1) := by
  kernel_rfl

theorem ffi_empty :
    run EmittedFfiRt.«osp_ffi_index_ok» [.int 0, .int 0] = .ok (.int 0) := by
  kernel_rfl

theorem ffi_negative :
    run EmittedFfiRt.«osp_ffi_index_ok» [.int (-1), .int 1] = .ok (.int 0) := by
  kernel_rfl

theorem ffi_past_end :
    run EmittedFfiRt.«osp_ffi_index_ok» [.int 2, .int 2] = .ok (.int 0) := by
  kernel_rfl

theorem ffi_max :
    run EmittedFfiRt.«osp_ffi_index_ok» [.int 9223372036854775807, .int 9223372036854775807] = .ok (.int 0) := by
  kernel_rfl

end EmittedFfiRules
