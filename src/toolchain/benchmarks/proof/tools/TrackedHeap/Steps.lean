/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: it holds only steps of proofs, and no proof that two agents have signed stands on them
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-ARC] [IR-LEAN-OWNERSHIP-RT] One step for each thing that the compiled functions of both tracked heaps do in the same way: read
   the count, take and give back the lock, ask the registry. `TrackedHeap.lean` holds the memory.

   STAND-INS for the compiled functions that these call and that are not proved here:
   - `heap_lock_shared`, `heap_unlock_shared` (`turnLock`): a lock that faults when it is taken twice or given back by a stranger.
     Until it is taken, nothing but `g_heap_mt` may be read or written once a second thread has existed.
   - `arc_holds_far` (`holdsFar`): any answer, the same for the same address. -/
import TrackedHeap
import LlvmSubset.Counts
namespace TrackedHeap.Steps
open LlvmSubset LlvmSubset.Placed TrackedHeap

/-! ### The count -/

theorem compared (count : Int) (low : -2147483648 ≤ count) (high : count < 2147483648) : asSigned 32 count = count := by
  cases count with
  | ofNat n => exact count_read (Int.ofNat_lt.mp high)
  | negSucc k => exact asSigned_32_negSucc k (Nat.ble_eq_true_of_le (Nat.le_of_lt_succ (Int.ofNat_le.mp (Int.neg_le_neg_iff.mp low))))

theorem word_kept {v : Int} (low : -2147483648 ≤ v) (high : v < 2147483648) : wrap 32 v = v := compared v low high

theorem count_compared {h : Heap} {p : Nat} (fits : Fits h p) : asSigned (Ty.int 32).bits h.count = h.count := compared _ fits.count_low fits.count_high

theorem held_counts {v : Int} (low : -2147483648 ≤ v) (high : v < 2147483648) : fitsSigned 32 v = true := by
  have opened : fitsSigned 32 v = (intLe (Int.negOfNat (2 ^ 31)) v && intLt v (Int.ofNat (2 ^ 31))) := by
    show forceNat (2 ^ 31) (fun half => inSignedHalf half v) = _
    rw [forceNat_eq]; rfl
  rw [opened, (intLe_iff _ _).mpr (show Int.negOfNat (2 ^ 31) ≤ v from low), (intLt_iff _ _).mpr (show v < Int.ofNat (2 ^ 31) from high)]; rfl

theorem down {count : Int} (some' : 0 < count) (high : count < 2147483648) :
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
theorem up {count : Int} (some' : 0 < count) (high : count < 2147483648) :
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

end Counts

/-! ### From a body to its header -/

section Header
variable {manager : Manager} {callFn : CallFn} {fuel dst base i : Nat} {h : Heap} {p : Nat} {mayTouch : Bool} {env : Env} {log : Trace}

/-- The count lies 8 bytes before the body. -/
theorem to_count (fits : Fits h p) (body : p = h.base + 16) (at' : evalOp env base = .ok (.int p)) (index : evalOp env i = .ok (.int (-8))) :
    execInstr callFn fuel env (.gepInbounds dst (.int 8) base [.reg i]) (state manager h p mayTouch log) =
      .ok ((dst, .int (h.base + 8 : Nat)) :: env, state manager h p mayTouch log) :=
  bytes_before (h.base + 8) 8 (at'.trans (congrArg (fun n : Nat => Except.ok (Val.int n)) body)) index (by decide)
    (Nat.lt_trans (Nat.add_lt_add_left (by decide : 16 < 32) h.base) fits.base_high) (same_block fits (by decide : 16 ≤ 32) (by decide : 8 ≤ 32))

/-- `meta` lies 16 bytes before the body. -/
theorem to_layout (fits : Fits h p) (body : p = h.base + 16) (at' : evalOp env base = .ok (.int p)) (index : evalOp env i = .ok (.int (-16))) :
    execInstr callFn fuel env (.gepInbounds dst (.int 8) base [.reg i]) (state manager h p mayTouch log) =
      .ok ((dst, .int (h.base + 0 : Nat)) :: env, state manager h p mayTouch log) :=
  bytes_before (h.base + 0) 16 (at'.trans (congrArg (fun n : Nat => Except.ok (Val.int n)) body)) index (by decide)
    (Nat.lt_trans (Nat.add_lt_add_left (by decide : 16 < 32) h.base) fits.base_high) (same_block fits (by decide : 16 ≤ 32) (by decide : 0 ≤ 32))

end Header

/-! ### The lock -/

section Lock
variable {manager : Manager} {callFn : CallFn} {lock : Nat} {h h' : Heap} {p : Nat} {v : Val} {f : Func} {block other next : Block} {env env' env'' : Env} {c t e k j : Nat} {log log' : Trace}

/-- A function that touches the heap takes the lock first, unless it is alone. Then it goes on in the same way. -/
theorem takes_lock (k : Nat) (ran : execBody callFn 4 block.body env (state manager h p (alone h) log) = .ok (env', state manager h p (alone h) log'))
    (term : block.term = .condBr c t [] e []) (decides : evalOp env' c = .ok (flag (alone h)))
    (alone' : f.blocks[t]? = some next) (bare : next.params = []) (crowd : f.blocks[e]? = some other) (bare' : other.params = [])
    (locks : other.body = [.call none (.fn lock) []]) (turned : callFn lock [] = turnLock manager true) (term' : other.term = .br t [])
    (tail : ∀ log j, Ends manager h' p (alone h) v (runBlocks callFn 4 f (j + k) next env' (state manager h p true log))) :
    Ends manager h' p (alone h) v (runBlocks callFn 4 f (j + k + 2) block env (state manager h p (alone h) log)) := by
  refine .on (turns ran term decides alone' bare crowd bare') ?_
  cases single : alone h with
  | true =>
    have on := tail log' (j + 1)
    rw [single, Nat.add_right_comm] at on
    exact on
  | false =>
    have went : leave f env' other.term = .ok (.inr (next, env')) := by
      rw [term']; simp only [leave, enter, alone', bare, evalAll, Bind.bind, Except.bind, Functor.map, Except.map]; rfl
    have locked : execBody callFn 4 other.body env' (state manager h p false log') = .ok (env', state manager h p true log') := by
      rw [locks]; exact (step_ran (calls rfl ((congrFun turned _).trans lock_taken))).trans rfl
    have on := tail log' j
    rw [single] at on
    exact .on (jumps locked went) on

/-- The way out: the lock is given back, unless the caller is alone, and the function returns. -/
theorem gives_back {before : Heap} (ran : ∀ log, ∃ after, execBody callFn 4 block.body env (state manager before p true log) = .ok (env', state manager h p true after))
    (term : block.term = .condBr c t [] e []) (decides : evalOp env' c = .ok (flag (alone h)))
    (alone' : f.blocks[t]? = some next) (bare : next.params = []) (crowd : f.blocks[e]? = some other) (bare' : other.params = [])
    (unlocks : other.body = [.call none (.fn lock) []]) (turned : callFn lock [] = turnLock manager false) (term' : other.term = .br t [])
    (last : ∀ st, execBody callFn 4 next.body env' st = .ok (env'', st)) (returns : leave f env'' next.term = .ok (.inl v)) :
    Ends manager h p (alone h) v (runBlocks callFn 4 f (j + 3) block env (state manager before p true log)) := by
  obtain ⟨after, ran⟩ := ran log
  refine .on (turns ran term decides alone' bare crowd bare') ?_
  cases single : alone h with
  | true => exact .on (answers (last _) returns) (.now rfl rfl)
  | false =>
    have went : leave f env' other.term = .ok (.inr (next, env')) := by
      rw [term']; simp only [leave, enter, alone', bare, evalAll, Bind.bind, Except.bind, Functor.map, Except.map]; rfl
    have unlocked : execBody callFn 4 other.body env' (state manager h p true after) = .ok (env', state manager h p false after) := by
      rw [unlocks]; exact (step_ran (calls rfl ((congrFun turned _).trans lock_given))).trans rfl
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

theorem asked_far {manager : Manager} (log : Trace) : holdsFar h.far p p (state manager h p true log) =
    .ok (.int h.far, state manager h p true (log.saw 2)) := by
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

/-- A call says what it does to every address when it says so for a block of ours and for the others. -/
theorem for_any_address {manager : Manager} {leaves : Heap → Heap} {v : Val} {ran : Except Fault (Val × St)} (fits : Fits h p)
    (ours : 0 < p → knows h p = true → p = h.base + 16 → Ends manager (leaves h) p (alone h) v ran)
    (others : p = 0 ∨ knows h p = false → Ends manager h p (alone h) v ran) : Ends manager (onOurs leaves h p) p (alone h) v ran := by
  unfold onOurs isOurs
  by_cases some' : 0 < p
  · cases known : knows h p with
    | true => rw [decide_eq_true some', Bool.true_and, if_pos rfl]; exact ours some' known (fits.body some' known)
    | false => rw [Bool.and_false, if_neg Bool.false_ne_true]; exact others (.inr known)
  · rw [decide_eq_false some', Bool.false_and, if_neg Bool.false_ne_true]
    exact others (.inl (Nat.eq_zero_of_not_pos some'))

end TrackedHeap.Steps
