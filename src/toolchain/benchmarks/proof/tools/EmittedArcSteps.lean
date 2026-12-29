/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-ARC] [GC-ARC-PERCEUS] One step for each thing that several of the ARC runtime's compiled functions do: change the
   count, take and give back the lock, ask the registry. `EmittedArcHeap.lean` holds the memory, and
   `EmittedArcRuntime.lean` puts the steps together. `EmittedArc` is generated on every run by `scripts/proof/arc-ir-lean.sh` from `memory_arc.c`,
   compiled with the command that builds `bin/memory_arc.o` in the release archives and nothing more.

   STAND-INS for the four compiled functions that these call and that are not proved here:
   - `heap_lock_shared`, `heap_unlock_shared`: a lock that faults when it is taken twice or given back by a stranger.
     Until it is taken, nothing but `g_heap_mt` may be read or written once a second thread has existed.
   - `arc_release_zero_locked`: counts its calls. It faults unless the lock is held and the block's count is 0.
   - `arc_holds_far`: any answer, the same for the same address.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import EmittedArc
import EmittedArcHeap
import LlvmSubset.Counts
namespace EmittedArcSteps
open LlvmSubset LlvmSubset.Placed EmittedArcHeap

/-! ### The functions that change the count, as compiled -/

private theorem compared (count : Int) (low : -2147483648 ≤ count) (high : count < 2147483648) : asSigned 32 count = count := by
  cases count with
  | ofNat n => exact count_read (Int.ofNat_lt.mp high)
  | negSucc k => exact asSigned_32_negSucc k (Nat.ble_eq_true_of_le (Nat.le_of_lt_succ (Int.ofNat_le.mp (Int.neg_le_neg_iff.mp low))))

private theorem word_kept {v : Int} (low : -2147483648 ≤ v) (high : v < 2147483648) : wrap 32 v = v := compared v low high

theorem count_compared {h : Heap} {p : Nat} (fits : Fits h p) : asSigned (Ty.int 32).bits h.count = h.count := compared _ fits.count_low fits.count_high

private theorem held_counts {v : Int} (low : -2147483648 ≤ v) (high : v < 2147483648) : fitsSigned 32 v = true := by
  have opened : fitsSigned 32 v = (intLe (Int.negOfNat (2 ^ 31)) v && intLt v (Int.ofNat (2 ^ 31))) := by
    show forceNat (2 ^ 31) (fun half => inSignedHalf half v) = _
    rw [forceNat_eq]; rfl
  rw [opened, (intLe_iff _ _).mpr (show Int.negOfNat (2 ^ 31) ≤ v from low), (intLt_iff _ _).mpr (show v < Int.ofNat (2 ^ 31) from high)]; rfl

private theorem down {count : Int} (some' : 0 < count) (high : count < 2147483648) :
    noWrap .add true false 32 (.int count) (.int (-1)) = .ok (.int (count - 1)) := by
  have low : -2147483648 ≤ count - 1 := Int.le_trans (by decide) (Int.sub_le_sub_right (Int.le_of_lt some') 1)
  have small : count - 1 < 2147483648 := Int.lt_trans (Int.sub_lt_self count (by decide)) high
  have opened : ∀ fits, fitsSigned 32 (signedAddFast 33 (asSigned 32 count) (asSigned 32 (-1))) = fits →
      noWrap .add true false 32 (.int count) (.int (-1)) =
        if fits && true then .ok (.int (wrap 32 (signedAddFast 33 count (-1)))) else .error .poison := by
    intro fits is; subst is; rfl
  rw [opened true ?_, signedAddFast_eq_add, show count + -1 = count - 1 from rfl, word_kept low small]
  · rfl
  · rw [compared count (Int.le_trans (by decide) (Int.le_of_lt some')) high, show asSigned 32 (-1) = -1 from by kernel_rfl, signedAddFast_eq_add]
    exact held_counts low small

/-- The word after the largest count: the code adds before it asks whether the count was the largest. -/
private theorem up {count : Int} (some' : 0 < count) (high : count < 2147483648) :
    noWrap .add false true 32 (.int count) (.int 1) = .ok (.int (if count = 2147483647 then -2147483648 else count + 1)) := by
  by_cases last : count = 2147483647
  · subst last; kernel_rfl
  · have small : count + 1 < 2147483648 := Int.add_lt_add_right (Int.lt_iff_le_and_ne.mpr ⟨Int.le_of_lt_add_one high, last⟩) 1
    have low : -2147483648 ≤ count + 1 := Int.le_trans (by decide) (Int.le_of_lt (Int.lt_trans some' (Int.lt_add_one_of_le (Int.le_refl _))))
    match count, some' with
    | .ofNat (n + 1), _ =>
      have fits : n + 2 < 2 ^ 31 := Int.ofNat_lt.mp small
      have opened : ∀ fits, keeps .add (Ty.int 32).bits fitsUnsigned (unsigned (Ty.int 32).bits (.ofNat (n + 1))) (unsigned (Ty.int 32).bits 1) = fits →
          noWrap .add false true 32 (.int (.ofNat (n + 1))) (.int 1) =
            if true && fits then .ok (.int (wrap 32 (signedAddFast 33 (.ofNat (n + 1)) 1))) else .error .poison := by
        intro fits is; subst is; rfl
      rw [opened true (by rw [count_unsigned (Nat.lt_of_succ_lt fits), one_unsigned]; exact one_more_fits_unsigned fits), signedAddFast_eq_add, if_neg last]
      exact congrArg (Except.ok ∘ Val.int) (word_kept low small)

section Counts
variable {h : Heap} {p : Nat}

theorem owned_says (fits : Fits h p) :
    intLt (asSigned (Ty.int 32).bits 0) (asSigned (Ty.int 32).bits h.count) = decide (0 < h.count) := by
  rw [zero_read, count_compared fits]
  by_cases owned : 0 < h.count
  · rw [(intLt_iff _ _).mpr owned, decide_eq_true owned]
  · rw [intLt_false owned, decide_eq_false owned]

theorem eq_decides (a b : Int) : intEq a b = decide (a = b) := by
  by_cases same : a = b
  · rw [(intEq_iff _ _).mpr same, decide_eq_true same]
  · rw [decide_eq_false same]
    cases is : intEq a b
    · rfl
    · exact absurd ((intEq_iff _ _).mp is) same

/-- The count compared with a constant. -/
theorem count_is (fits : Fits h p) (c : Int) (read : asSigned 32 c = c) :
    intEq (asSigned (Ty.int 32).bits h.count) (asSigned (Ty.int 32).bits c) = decide (h.count = c) := by
  rw [count_compared fits, show asSigned (Ty.int 32).bits c = c from read, eq_decides]

/-- `arc_hold` leaves one owner more in the block and answers nothing. -/
theorem hold_adds (fits : Fits h p) (log : Trace) :
    Ends { h with count := oneMore h.count } p true (.int 0) (step EmittedArc.«arc_hold» [.int (h.base + 8 : Nat)] (state h p true log)) := by
  refine .on (turns (by step_all [loads rfl (load_count fits)]) rfl rfl rfl rfl rfl rfl) ?_
  rw [owned_says fits]
  by_cases owned : 0 < h.count
  · rw [decide_eq_true owned, if_pos rfl]
    refine .on (jumps (by step_all [up owned fits.count_high, stores rfl rfl (store_count fits _)]) rfl) ?_
    refine .on (answers (by step_all []) rfl) (.now ?_ rfl)
    rw [count_is fits _ (by kernel_rfl), oneMore, if_pos owned]
    by_cases last : h.count = 2147483647
    · rw [decide_eq_true last, if_pos rfl, if_pos last]
    · rw [decide_eq_false last, if_neg (by decide), if_neg last, if_neg last]
  · rw [decide_eq_false owned, if_neg (by decide)]
    refine .on (answers (by step_all []) rfl) (.now ?_ rfl)
    rw [oneMore, if_neg owned, if_neg fun last : h.count = 2147483647 => owned (last ▸ by decide)]

/-- `arc_let_go` leaves one owner less in the block, and says whether that was the last one. -/
theorem let_go_takes (fits : Fits h p) (log : Trace) :
    Ends { h with count := oneLess h.count } p true (flag (decide (h.count = 1)))
      (step EmittedArc.«arc_let_go» [.int (h.base + 8 : Nat)] (state h p true log)) := by
  refine .on (forks (by step_all [loads rfl (load_count fits)]) rfl rfl rfl rfl rfl rfl rfl) ?_
  rw [owned_says fits]
  by_cases owned : 0 < h.count
  · rw [decide_eq_true owned, if_pos rfl]
    refine .on (jumps (by step_all [down owned fits.count_high, stores rfl rfl (store_count fits _)]) rfl) ?_
    refine .on (answers (by step_all []) rfl) (.now ?_ (congrArg flag (count_is fits 1 (by kernel_rfl))))
    rw [oneLess, if_pos owned]
  · rw [decide_eq_false owned, if_neg (by decide)]
    refine .on (answers (by step_all []) rfl) (.now ?_ ?_)
    · rw [oneLess, if_neg owned]
    · rw [decide_eq_false fun one : h.count = 1 => owned (one ▸ by decide)]; rfl
theorem oneMore_fits (fits : Fits h p) : -2147483648 ≤ oneMore h.count ∧ oneMore h.count < 2147483648 := by
  unfold oneMore
  by_cases last : h.count = 2147483647
  · rw [if_pos last]; decide
  · rw [if_neg last]
    by_cases owned : 0 < h.count
    · rw [if_pos owned]
      exact ⟨Int.le_trans (by decide) (Int.le_of_lt (Int.lt_trans owned (Int.lt_add_one_of_le (Int.le_refl _)))),
        Int.add_lt_add_right (Int.lt_iff_le_and_ne.mpr ⟨Int.le_of_lt_add_one fits.count_high, last⟩) 1⟩
    · rw [if_neg owned]; exact ⟨fits.count_low, fits.count_high⟩

theorem oneLess_fits (fits : Fits h p) : -2147483648 ≤ oneLess h.count ∧ oneLess h.count < 2147483648 := by
  unfold oneLess
  by_cases owned : 0 < h.count
  · rw [if_pos owned]
    exact ⟨Int.le_trans (by decide) (Int.sub_le_sub_right (Int.le_of_lt owned) 1), Int.lt_trans (Int.sub_lt_self _ (by decide)) fits.count_high⟩
  · rw [if_neg owned]; exact ⟨fits.count_low, fits.count_high⟩

end Counts

/-! ### From a body to its header -/

section Header
variable {callFn : CallFn} {fuel dst base i : Nat} {h : Heap} {p : Nat} {mayTouch : Bool} {env : Env} {log : Trace}

/-- The count lies 8 bytes before the body. -/
theorem to_count (fits : Fits h p) (body : p = h.base + 16) (at' : evalOp env base = .ok (.int p)) (index : evalOp env i = .ok (.int (-8))) :
    execInstr callFn fuel env (.gepInbounds dst (.int 8) base [.reg i]) (state h p mayTouch log) =
      .ok ((dst, .int (h.base + 8 : Nat)) :: env, state h p mayTouch log) :=
  bytes_before (h.base + 8) 8 (at'.trans (congrArg (fun n : Nat => Except.ok (Val.int n)) body)) index (by decide)
    (Nat.lt_trans (Nat.add_lt_add_left (by decide : 16 < 32) h.base) fits.base_high) (same_block fits (by decide : 16 ≤ 32) (by decide : 8 ≤ 32))

/-- `meta` lies 16 bytes before the body. -/
theorem to_layout (fits : Fits h p) (body : p = h.base + 16) (at' : evalOp env base = .ok (.int p)) (index : evalOp env i = .ok (.int (-16))) :
    execInstr callFn fuel env (.gepInbounds dst (.int 8) base [.reg i]) (state h p mayTouch log) =
      .ok ((dst, .int (h.base + 0 : Nat)) :: env, state h p mayTouch log) :=
  bytes_before (h.base + 0) 16 (at'.trans (congrArg (fun n : Nat => Except.ok (Val.int n)) body)) index (by decide)
    (Nat.lt_trans (Nat.add_lt_add_left (by decide : 16 < 32) h.base) fits.base_high) (same_block fits (by decide : 16 ≤ 32) (by decide : 0 ≤ 32))

end Header

/-! ### The lock -/

section Lock
variable {h h' : Heap} {p : Nat} {v : Val} {f : Func} {block other next : Block} {env env' env'' : Env} {c t e k j : Nat} {log log' : Trace}

/-- A function that touches the heap takes the lock first, unless it is alone. Then it goes on in the same way. -/
theorem takes_lock (k : Nat) (ran : execBody (runtime h.far p) 4 block.body env (state h p (alone h) log) = .ok (env', state h p (alone h) log'))
    (term : block.term = .condBr c t [] e []) (decides : evalOp env' c = .ok (flag (alone h)))
    (alone' : f.blocks[t]? = some next) (bare : next.params = []) (crowd : f.blocks[e]? = some other) (bare' : other.params = [])
    (locks : other.body = [.call none (.fn EmittedArc.«heap_lock_shared») []]) (term' : other.term = .br t [])
    (tail : ∀ log j, Ends h' p (alone h) v (runBlocks (runtime h.far p) 4 f (j + k) next env' (state h p true log))) :
    Ends h' p (alone h) v (runBlocks (runtime h.far p) 4 f (j + k + 2) block env (state h p (alone h) log)) := by
  refine .on (turns ran term decides alone' bare crowd bare') ?_
  cases single : alone h with
  | true =>
    have on := tail log' (j + 1)
    rw [single, Nat.add_right_comm] at on
    exact on
  | false =>
    have went : leave f env' other.term = .ok (.inr (next, env')) := by
      rw [term']; simp only [leave, enter, alone', bare, evalAll, Bind.bind, Except.bind, Functor.map, Except.map]; rfl
    have locked : execBody (runtime h.far p) 4 other.body env' (state h p false log') = .ok (env', state h p true log') := by
      rw [locks]; exact (step_ran (calls rfl rfl)).trans rfl
    have on := tail log' j
    rw [single] at on
    exact .on (jumps locked went) on

/-- The way out: the lock is given back, unless the caller is alone, and the function returns. -/
theorem gives_back {before : Heap} (ran : ∀ log, ∃ after, execBody (runtime h.far p) 4 block.body env (state before p true log) = .ok (env', state h p true after))
    (term : block.term = .condBr c t [] e []) (decides : evalOp env' c = .ok (flag (alone h)))
    (alone' : f.blocks[t]? = some next) (bare : next.params = []) (crowd : f.blocks[e]? = some other) (bare' : other.params = [])
    (unlocks : other.body = [.call none (.fn EmittedArc.«heap_unlock_shared») []]) (term' : other.term = .br t [])
    (last : ∀ st, execBody (runtime h.far p) 4 next.body env' st = .ok (env'', st)) (returns : leave f env'' next.term = .ok (.inl v)) :
    Ends h p (alone h) v (runBlocks (runtime h.far p) 4 f (j + 3) block env (state before p true log)) := by
  obtain ⟨after, ran⟩ := ran log
  refine .on (turns ran term decides alone' bare crowd bare') ?_
  cases single : alone h with
  | true => exact .on (answers (last _) returns) (.now rfl rfl)
  | false =>
    have went : leave f env' other.term = .ok (.inr (next, env')) := by
      rw [term']; simp only [leave, enter, alone', bare, evalAll, Bind.bind, Except.bind, Functor.map, Except.map]; rfl
    have unlocked : execBody (runtime h.far p) 4 other.body env' (state h p true after) = .ok (env', state h p false after) := by
      rw [unlocks]; exact (step_ran (calls rfl rfl)).trans rfl
    exact .on (jumps unlocked went) (.on (answers (last _) returns) (.now rfl rfl))

end Lock

/-! ### The registry -/

section Registry
variable {h : Heap} {p : Nat}

theorem small_part (fits : Fits h p) (k : Nat) : p / 2 ^ k < 2 ^ 63 := Nat.lt_of_le_of_lt (Nat.div_le_self _ _) fits.address

theorem slot_is_int (fits : Fits h p) : IsInt (slot h p) := by
  have pages : p / 2 ^ 20 < 2 ^ 43 := (Nat.div_lt_iff_lt_mul (by decide)).mpr (Nat.lt_of_lt_of_le fits.address (by decide))
  have low : -(2 ^ 44 : Int) ≤ slot h p := Int.le_trans (Int.neg_le_neg (Int.le_of_lt fits.page_high))
    (by rw [slot, Int.sub_eq_add_neg]; exact Int.le_add_of_nonneg_left (Int.natCast_nonneg _))
  have high : slot h p < 2 ^ 43 + 4097 := by
    rw [slot, Int.sub_eq_add_neg]
    exact Int.add_lt_add_of_lt_of_le (Int.ofNat_lt.mpr pages) (Int.neg_le_neg fits.page_low)
  exact ⟨Int.le_trans (by decide) low, Int.lt_trans high (by decide)⟩

theorem slot_word (fits : Fits h p) : noWrap .sub true false 64 (.int (p / 2 ^ 20 : Nat)) (.int h.page) = .ok (.int (slot h p)) :=
  subtracted (nat_is_int (small_part fits 20)) ⟨Int.le_trans (by decide) fits.page_low, Int.lt_trans fits.page_high (by decide)⟩ (slot_is_int fits)

private theorem not_null {v : Int} (is : IsInt v) (some' : v ≠ 0) : intEq (asSigned Ty.ptr.bits v) (asSigned Ty.ptr.bits 0) = false := by
  rw [show asSigned Ty.ptr.bits v = v from kept is, show asSigned Ty.ptr.bits 0 = 0 by kernel_rfl]
  cases zero : intEq v 0
  · rfl
  · exact absurd ((intEq_iff _ _).mp zero) some'

/-- An address that a program can have is not NULL. -/
theorem real_address (some' : 0 < p) (fits : Fits h p) : intEq (asSigned Ty.ptr.bits p) (asSigned Ty.ptr.bits 0) = false :=
  not_null (nat_is_int fits.address) fun zero => Nat.ne_of_gt some' (Int.natCast_inj.mp zero)

theorem in_window (fits : Fits h p) : intLt (unsigned (Ty.int 64).bits (slot h p)) (unsigned (Ty.int 64).bits 4096) =
    decide (0 ≤ slot h p ∧ slot h p ≤ (4095 : Nat)) := says_within (slot_is_int fits) (by decide)

theorem number_is_zero {n : Nat} (small : n < 2 ^ 63) : intEq (asSigned (Ty.int 64).bits n) (asSigned (Ty.int 64).bits 0) = decide (n = 0) := by
  cases n with
  | zero => rfl
  | succ n => rw [decide_eq_false (Nat.succ_ne_zero n)]; exact not_null (nat_is_int small) fun zero => Nat.succ_ne_zero n (Int.natCast_inj.mp zero)

/-- The word that the window's code ends with is set exactly when the registry does not know the address. -/
theorem not_in_word (inside : 0 ≤ slot h p ∧ slot h p ≤ (4095 : Nat)) :
    (!intEq (asSigned (Ty.int 64).bits (p % 2 ^ 3 : Nat)) (asSigned (Ty.int 64).bits 0) ||
      intEq (asSigned (Ty.int 64).bits (if bitSet (bitsOf h.word) (p / 2 ^ 3 % 2 ^ 6) then bitWord (p / 2 ^ 3 % 2 ^ 6) else 0))
        (asSigned (Ty.int 64).bits 0)) = !knows h p := by
  have clear : ∀ {k : Nat} (b : Bool), k < 64 →
      intEq (asSigned (Ty.int 64).bits (if b then bitWord k else 0)) (asSigned (Ty.int 64).bits 0) = !b := fun b => bit_clear b
  rw [number_is_zero (Nat.lt_trans (Nat.mod_lt p (by decide)) (by decide)), clear _ (Nat.mod_lt (p / 2 ^ 3) (by decide)),
    knows, if_pos inside, Bool.not_and]

theorem not_far (outside : ¬(0 ≤ slot h p ∧ slot h p ≤ (4095 : Nat))) :
    intEq (asSigned (Ty.int 32).bits h.far) (asSigned (Ty.int 32).bits 0) = !knows h p := by
  rw [knows, if_neg outside, Bool.not_not]; rfl

theorem word_inside (n : Nat) : n % 2 ^ 11 * 8 ≤ 16384 := Nat.mul_le_mul_right 8 (Nat.le_of_lt (Nat.mod_lt n (by decide : 0 < 2 ^ 11)))

theorem reached_or_not (_ : Fits h p) : (0 ≤ slot h p ∧ slot h p ≤ (4095 : Nat)) ∨ ¬(0 ≤ slot h p ∧ slot h p ≤ (4095 : Nat)) := Decidable.em _

/-- Two 64-bit words compared. -/
theorem words_equal {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    intEq (asSigned (Ty.int 64).bits a) (asSigned (Ty.int 64).bits b) = decide (a = b) := by
  rw [show asSigned (Ty.int 64).bits a = a from kept ha, show asSigned (Ty.int 64).bits b = b from kept hb, eq_decides]

theorem flag_widens (b : Bool) : cast .zext (.int 1) (.int 32) (flag b) = .ok (flag b) := by cases b <;> rfl

theorem as_number (p : Nat) : cast .ptrtoint .ptr (.int 64) (.int p) = .ok (.int p) := rfl

theorem reclaims (fits : Fits h p) (body : p = h.base + 16) (parked : h.count = 0) (log : Trace) :
    runtime h.far p EmittedArc.«arc_release_zero_locked» [.int p] (state h p true log) =
      .ok (.int 0, state { h with reclaimed := h.reclaimed + 1 } p true (((log.saw 5).saw 6).saw 6)) := by
  show reclaim p (state h p true log) = _
  have header : (p : Int) - 8 = (h.base + 8 : Nat) := by
    rw [body]; exact Int.add_sub_cancel ((h.base + 8 : Nat) : Int) 8
  have zero : loadAt (.int 32) (.int (h.base + 8 : Nat)) (state h p true log) = .ok (.int 0, state h p true (log.saw 5)) :=
    (load_count fits).trans (by rw [parked])
  unfold reclaim
  dsimp only [Bind.bind]
  rw [header, zero]
  kernel_rfl

theorem asked_far (log : Trace) : runtime h.far p EmittedArc.«arc_holds_far» [.int p] (state h p true log) =
    .ok (.int h.far, state h p true (log.saw 2)) := by
  show holdsFar h.far p p (state h p true log) = _
  unfold holdsFar
  dsimp only [Bind.bind]
  rw [load_page]
  dsimp only
  rw [(intEq_iff _ _).mpr rfl]
  rfl

end Registry

/-- Runs the code that asks the registry about the address, the same in every function: the page's slot, then the
    window's word or `arc_holds_far`. Both of the goals left go on from `!knows h p`. -/
macro "asks_registry " fits:term:max : tactic => `(tactic| (
  refine .on (turns (by step_all [as_number _, shifted 20 ($fits).address (by decide), loads rfl load_page, slot_word $fits]) rfl rfl rfl rfl rfl rfl) ?_
  rw [in_window $fits]
  refine (reached_or_not $fits).elim (fun inside => ?window) (fun inside => ?tree)
  case' window =>
    rw [decide_eq_true inside, if_pos rfl]
    obtain ⟨x, at'⟩ := Int.eq_ofNat_of_zero_le inside.1
    have reached : x ≤ 4095 := Int.ofNat_le.mp (at' ▸ inside.2)
    refine .on (turns (by
      step_all [
        slot_of_global 262144 x rfl rfl (congrArg (Except.ok ∘ Val.int) at') (Nat.le_succ_of_le reached),
        loads rfl (load_slot at' reached), shifted 3 ($fits).address (by decide), shifted 9 ($fits).address (by decide),
        masked 11 (small_part $fits 9) (by decide),
        word_of_block _ rfl rfl rfl rfl (word_inside _),
        loads rfl load_word, masked 6 (small_part $fits 3) (by decide), bit_word (Nat.mod_lt _ (by decide)),
        one_bit ($fits).word (Nat.mod_lt _ (by decide)), masked 3 ($fits).address (by decide)]) rfl rfl rfl rfl rfl rfl) ?_
    rw [not_in_word inside]
  case' tree =>
    rw [decide_eq_false inside, if_neg Bool.false_ne_true]
    refine .on (turns (by step_all [calls rfl (asked_far _)]) rfl rfl rfl rfl rfl rfl) ?_
    rw [not_far inside]))

end EmittedArcSteps
