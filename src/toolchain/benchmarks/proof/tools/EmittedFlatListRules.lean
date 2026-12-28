/- [IR-LEAN-LIST-RULES] [MEM-OWNERSHIP-STATIC-SHARING] [BUILTIN-LIST-APPEND] [BUILTIN-LIST-SLICE] (#619, #511)
   What the compiled C of the flat scalar list decisions in
   `src/toolchain/compiler/runtime/list_runtime.c` (`list_rules_gen.h`) can never answer, for every
   64-bit word and every flag:
   - after a share no owner is left that may write or trim the buffer in place;
   - `osp_list_slice_bound` (#511) never leaves the list, nor moves an index that is inside it;
   - `osp_list_can_concat_flat_in_place` (#565) never allows a concat that runs past the buffer.
   `osp_list_flat_next_cap` is in `EmittedFlatListGrowth.lean`.

   WHAT THIS IS ABOUT: the rules as the gate's clang compiles them with the command that builds
   `bin/list_runtime.o`, nothing added. NOT COVERED: the callers of the rules and the other objects' copies.

   The Linux and Windows archives are built with GCC and the macOS ones with Apple clang: nothing here is about
   those.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedListRt

namespace EmittedFlatListRules
open LlvmSubset

/-- Run compiled function `index` of `EmittedListRt` on `args`; its return value. -/
def run := runLeaf EmittedListRt.module

/-! ### `osp_list_slice_bound` (#511) -/

/-- A word of the signed 64-bit range is its own wrapping. -/
private theorem wrap_kept (v : Int) (low : Int.negOfNat (2 ^ 63) ≤ v) (high : v < Int.ofNat (2 ^ 63)) :
    wrap 64 v = v := by
  unfold wrap
  rw [if_neg (by decide), forceNat_eq, if_pos]
  exact Bool.and_eq_true_iff.mpr ⟨(intLe_iff _ _).mpr low, (intLt_iff _ _).mpr high⟩

private def body (index : Nat) : Func := EmittedListRt.module.funcs.getD index ⟨[]⟩

private def block (index at' : Nat) : Block := (body index).blocks.getD at' ⟨[], [], .unreachable⟩

private theorem starts (index : Nat) (args : List Val) (found : EmittedListRt.module.funcs[index]? = some (body index))
    (shape : (body index).blocks = block index 0 :: (body index).blocks.tail) :
    run index args = (runBlocks noCalls 4 (body index) 16 (block index 0) ((block index 0).params.zip args) St.empty).map
      (·.1) := by
  unfold run runLeaf
  rw [found]
  cases whole : body index with
  | mk blocks =>
    rw [whole] at shape
    dsimp only at shape
    cases blocks with
    | nil => exact absurd (congrArg List.length shape) (by simp)
    | cons first rest =>
      have same : first = block index 0 := List.head_eq_of_cons_eq shape
      subst same
      rfl

private abbrev slice : Nat := EmittedListRt.«osp_list_slice_bound»

/-- Exact characterization of `osp_list_slice_bound` over every 64-bit `index` and `length` (#511): below
    zero is zero, above the length is the length (zero for a negative one), and anything else is kept. -/
private theorem slice_bound_exact (index length : Int) :
    run EmittedListRt.«osp_list_slice_bound» [.int (wrap 64 index), .int length]
      = .ok (.int (if intLt (asSigned 64 (wrap 64 index)) 0 then 0
                   else if intLt (asSigned 64 length) (asSigned 64 (wrap 64 index))
                   then wrap 64 (if intLt 0 (asSigned 64 length) then asSigned 64 length else 0)
                   else wrap 64 index)) := by
  have zero : asSigned 64 0 = 0 := by kernel_rfl
  have word : wrap 64 (wrap 64 index) = wrap 64 index := by
    have range := wrap_range 64 (by decide) index
    exact wrap_kept _ range.1 range.2
  have signed : asSigned 64 (wrap 64 index) = wrap 64 index := word
  have range := wrap_range 64 (by decide) index
  generalize wrap 64 index = i at signed range ⊢
  have larger : binary .smax 64 (.int length) (.int 0) =
      .ok (.int (wrap 64 (if intLt (asSigned 64 0) (asSigned 64 length) then asSigned 64 length else asSigned 64 0))) := by
    change (forceInt (asSigned 64 length) fun a => forceInt (asSigned 64 0) fun b =>
      (Except.ok (if intLt b a then a else b) : Except Fault Int)).bind (fun w => .ok (Val.int (wrap 64 w))) = _
    rw [forceInt_eq, forceInt_eq]
    rfl
  rw [starts _ _ (by rfl) (by rfl)]
  have entry : execBody noCalls 4 (block slice 0).body ((block slice 0).params.zip [.int i, .int length]) St.empty =
      .ok ((4, flag (intLt (asSigned 64 i) (asSigned 64 0))) :: (3, .int (-9223372036854775808)) :: (2, .int 0) ::
        (block slice 0).params.zip [.int i, .int length], St.empty) := by
    show execBody _ _ [_, _, _] _ _ = _
    step_all []
  cases negative : intLt (asSigned 64 i) 0
  case true =>
    rw [jumps (f := body slice) entry (next := block slice 3) (entered := (7, .int 0) :: (4, flag true) ::
      (3, .int (-9223372036854775808)) :: (2, .int 0) :: (block slice 0).params.zip [.int i, .int length])
      (by show leave _ _ (.condBr 4 3 [2] 1 []) = _; rw [zero, negative]; rfl)]
    rw [answers (f := body slice) (after := ?after) (v := .int 0) ?ran ?left]
    case ran => show execBody _ _ [_] _ _ = _; step_all []
    case left => rfl
    rfl
  case false =>
    have atLeast : 0 ≤ i := by
      rw [signed] at negative
      cases Int.lt_or_le i 0 with
      | inl under => rw [(intLt_iff _ _).mpr under] at negative; exact Bool.noConfusion negative
      | inr over => exact over
    have inside : intLe (Int.ofNat 0) i = true := (intLe_iff _ _).mpr atLeast
    rw [jumps (f := body slice) entry (next := block slice 1) (entered := (4, flag false) :: (3, .int (-9223372036854775808)) :: (2, .int 0) ::
      (block slice 0).params.zip [.int i, .int length])
      (by show leave _ _ (.condBr 4 3 [2] 1 []) = _; rw [zero, negative]; rfl)]
    have second : execBody noCalls 4 (block slice 1).body ((4, flag false) :: (3, .int (-9223372036854775808)) ::
        (2, .int 0) :: (block slice 0).params.zip [.int i, .int length]) St.empty =
        .ok ((5, flag (intLt (asSigned 64 length) (asSigned 64 i))) :: (4, flag false) ::
          (3, .int (-9223372036854775808)) :: (2, .int 0) :: (block slice 0).params.zip [.int i, .int length], St.empty) := by
      show execBody _ _ [_] _ _ = _
      step_all []
    have fits : ∀ v : Int, 0 ≤ asSigned 64 v → inRange 64 0 (-9223372036854775808) (.int v) = .ok (.int v) := by
      intro v over
      show (if (if intLt 0 (-9223372036854775808) then _ else
        intLe 0 (asSigned 64 v) || intLt (asSigned 64 v) (-9223372036854775808)) then _ else _) = _
      rw [show intLt 0 (-9223372036854775808) = false from rfl, (intLe_iff _ _).mpr over]
      rfl
    cases past : intLt (asSigned 64 length) (asSigned 64 i)
    case true =>
      rw [jumps (f := body slice) second (next := block slice 2) (entered := (5, flag true) :: (4, flag false) ::
        (3, .int (-9223372036854775808)) :: (2, .int 0) :: (block slice 0).params.zip [.int i, .int length])
        (by show leave _ _ (.condBr 5 2 [] 3 [0]) = _; rw [past]; rfl)]
      have most : ∀ v : Int, 0 ≤ v → v < Int.ofNat (2 ^ 63) → 0 ≤ asSigned 64 (wrap 64 v) := by
        intro v low high
        have kept : wrap 64 v = v := wrap_kept v (Int.le_trans (by decide) low) high
        have same : asSigned 64 (wrap 64 v) = v := (congrArg (wrap 64) kept).trans kept
        rw [same]; exact low
      have bounds := wrap_range 64 (by decide) length
      have length' : asSigned 64 length = wrap 64 length := rfl
      have answer : 0 ≤ asSigned 64 (wrap 64 (if intLt (asSigned 64 0) (asSigned 64 length) then asSigned 64 length
          else asSigned 64 0)) := by
        rw [zero]
        cases positive : intLt 0 (asSigned 64 length)
        · exact most 0 (Int.le_refl _) (by decide)
        · exact most _ (Int.le_of_lt ((intLt_iff _ _).mp positive)) (length' ▸ bounds.2)
      generalize taken : wrap 64 (if intLt (asSigned 64 0) (asSigned 64 length) then asSigned 64 length
        else asSigned 64 0) = w at larger answer
      let grown : Env := (6, .int w) :: (5, flag true) :: (4, flag false) :: (3, .int (-9223372036854775808)) ::
        (2, .int 0) :: (block slice 0).params.zip [.int i, .int length]
      rw [jumps (f := body slice) (after := grown) (next := block slice 3) (entered := (7, .int w) :: grown) ?ran (by rfl)]
      case ran => show execBody _ _ [_] _ _ = _; step_all [larger]
      rw [answers (f := body slice) (after := (8, .int w) :: (7, .int w) :: grown) (v := .int w) ?last ?left]
      case last => refine (step_in_range (ty := .int 64) (fits _ answer) ?_).trans rfl; rfl
      case left => rfl
      rw [zero] at taken
      rw [← taken]
      rfl
    case false =>
      rw [jumps (f := body slice) second (next := block slice 3) (entered := (7, .int i) :: (5, flag false) :: (4, flag false) ::
        (3, .int (-9223372036854775808)) :: (2, .int 0) :: (block slice 0).params.zip [.int i, .int length])
        (by show leave _ _ (.condBr 5 2 [] 3 [0]) = _; rw [past]; rfl)]
      rw [answers (f := body slice) (after := (8, .int i) :: (7, .int i) :: (5, flag false) :: (4, flag false) ::
        (3, .int (-9223372036854775808)) :: (2, .int 0) :: (block slice 0).params.zip [.int i, .int length])
        (v := .int i) ?ran ?left]
      case ran => refine (step_in_range (ty := .int 64) (fits i (signed.symm ▸ atLeast)) ?_).trans rfl; rfl
      case left => rfl
      rfl

/-- Whatever index and length it is given, the answer is a place in the list or its end, and the nearest one to the index:
    it lies between the index and the end of the first `n` elements, for every `n`.
    If false: `slice`, `take` or `drop` copies elements from outside the list's buffer, or takes other elements than the
    ones that were asked for. -/
theorem slice_stays_in_the_list (index length : Int) (n : Nat) :
    ∃ bound : Int, run EmittedListRt.«osp_list_slice_bound» [.int (wrap 64 index), .int length] = .ok (.int bound) ∧
      (0 ≤ bound ∧ bound ≤ max 0 (asSigned 64 length)) ∧
      min (wrap 64 index) (min (n : Int) (max 0 (asSigned 64 length))) ≤ bound ∧
      bound ≤ max (wrap 64 index) (min (n : Int) (max 0 (asSigned 64 length))) := by
  refine ⟨_, slice_bound_exact index length, ?_⟩
  have word : asSigned 64 (wrap 64 index) = wrap 64 index :=
    wrap_kept _ (wrap_range 64 (by decide) index).1 (wrap_range 64 (by decide) index).2
  have size := wrap_range 64 (by decide) length
  have top : wrap 64 (asSigned 64 length) = asSigned 64 length := wrap_kept _ size.1 size.2
  have start : (0 : Int) ≤ min (n : Int) (max 0 (asSigned 64 length)) := Int.le_min.mpr ⟨Int.natCast_nonneg n, Int.le_max_left _ _⟩
  have last : min (n : Int) (max 0 (asSigned 64 length)) ≤ max 0 (asSigned 64 length) := Int.min_le_right _ _
  generalize min (n : Int) (max 0 (asSigned 64 length)) = place at start last ⊢
  rw [word]
  cases below : intLt (wrap 64 index) 0
  · have low : 0 ≤ wrap 64 index := Int.not_lt.mp fun h => by
      rw [(intLt_iff _ _).mpr h] at below; cases below
    cases past : intLt (asSigned 64 length) (wrap 64 index)
    · have high : wrap 64 index ≤ asSigned 64 length := Int.not_lt.mp fun h => by
        rw [(intLt_iff _ _).mpr h] at past; cases past
      exact ⟨⟨low, Int.le_trans high (Int.le_max_right _ _)⟩, Int.min_le_left _ _, Int.le_max_left _ _⟩
    · have over := (intLt_iff _ _).mp past
      cases some' : intLt 0 (asSigned 64 length)
      · have none' : asSigned 64 length ≤ 0 := Int.not_lt.mp fun h => by
          rw [(intLt_iff _ _).mpr h] at some'; cases some'
        simp only [Bool.false_eq_true, if_false, if_true]
        exact ⟨⟨by decide, Int.le_max_left _ _⟩,
          Int.le_trans (Int.min_le_right _ _) (Int.le_trans last (Int.max_le.mpr ⟨Int.le_refl _, none'⟩)),
          Int.le_trans low (Int.le_max_left _ _)⟩
      · have real := (intLt_iff _ _).mp some'
        simp only [Bool.false_eq_true, if_false, if_true, top]
        exact ⟨⟨Int.le_of_lt real, Int.le_max_right _ _⟩,
          Int.le_trans (Int.min_le_right _ _) (Int.le_trans last (Int.max_le.mpr ⟨Int.le_of_lt real, Int.le_refl _⟩)),
          Int.le_trans (Int.le_of_lt over) (Int.le_max_left _ _)⟩
  · simp only [if_true]
    exact ⟨⟨Int.le_refl 0, Int.le_max_left _ _⟩,
      Int.le_trans (Int.min_le_left _ _) (Int.le_of_lt ((intLt_iff _ _).mp below)),
      Int.le_trans start (Int.le_max_right _ _)⟩

/-- Not a claim: answers for given places. It counts for nothing. A wrong program makes one of these answers wrong, so the gate can show that
    Lean's kernel itself refuses it. -/
private theorem slice_bound_witnesses :
    run EmittedListRt.«osp_list_slice_bound» [.int (-1), .int 10] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_slice_bound» [.int (-9223372036854775808), .int 10] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_slice_bound» [.int 0, .int 10] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_slice_bound» [.int 4, .int 10] = .ok (.int 4) ∧
    run EmittedListRt.«osp_list_slice_bound» [.int 10, .int 10] = .ok (.int 10) ∧
    run EmittedListRt.«osp_list_slice_bound» [.int 11, .int 10] = .ok (.int 10) ∧
    run EmittedListRt.«osp_list_slice_bound» [.int 5, .int 0] = .ok (.int 0) := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_⟩ <;> kernel_rfl

/-! ### `osp_list_can_concat_flat_in_place` (#565) -/

def concatFlatOk
    (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen capMinusOff : Int) : Bool :=
  intLe (unsigned 64 len) (unsigned 64 capMinusOff) &&
  (intLe (unsigned 64 offset) (unsigned 64 cap) &&
  (intLt (-1) (asSigned 64 cap) &&
   (sameMade && isScalar && isFlat &&
    intEq (asSigned 64 own) 3 &&
    intLt 0 (asSigned 64 bLen))))

def concatFlatAction (rem spare bLen : Int) : Int :=
  if intLt (unsigned 64 spare) (unsigned 64 bLen) then
    if intLt (unsigned 64 rem) (unsigned 64 bLen) then 0 else 2
  else 1

private theorem bool_and_false (b : Bool) : (b && false) = false := by
  cases b <;> rfl

private theorem bool_false_and (b : Bool) : (false && b) = false := rfl

/-- `a - b` as the compiled code computes it: a word of 64 bits. -/
def minus (a b : Int) : Int := wrap 64 (signedSubFast 65 a b)

private theorem minus_answers (a b : Int) :
    binary .sub 64 (.int a) (.int b) = .ok (.int (minus a b)) := rfl

/-! What the compiled check reads from a word's sign. -/

/- `natOr` is read here by its own equations: the library's lemmas about `|||` go through `testBit`, which the
   replaying kernel does not finish. -/

private theorem natOr_step (fuel a b : Nat) :
    natOr (fuel + 1) (a + 1) (b + 1) =
      (if (a + 1) % 2 = 1 || (b + 1) % 2 = 1 then 1 else 0) + 2 * natOr fuel ((a + 1) / 2) ((b + 1) / 2) := rfl

private theorem natOr_zero_left (fuel b : Nat) : natOr (fuel + 1) 0 b = b := by simp [natOr]

private theorem natOr_zero_right (fuel a : Nat) : natOr (fuel + 1) (a + 1) 0 = a + 1 := by simp [natOr]

/-- A word is below the next power of two exactly when its half is below this one. -/
private theorem half_below (n k : Nat) : n / 2 < 2 ^ k ↔ n < 2 ^ (k + 1) :=
  Nat.pow_succ 2 k ▸ Nat.div_lt_iff_lt_mul (by decide)

private theorem bit_below (bit x k : Nat) (small : bit < 2) : bit + 2 * x < 2 ^ (k + 1) ↔ x < 2 ^ k := by
  rw [← half_below, Nat.add_mul_div_left _ _ (by decide : 0 < 2), Nat.div_eq_of_lt small, Nat.zero_add]

private theorem below_one (n : Nat) : n < 2 ^ 0 ↔ n = 0 := Nat.lt_one_iff

private theorem halves_vanish (n : Nat) (low : n % 2 = 0) (high : n / 2 = 0) : n = 0 := by
  rw [← Nat.mod_add_div n 2, low, high]

private theorem natOr_zero : ∀ fuel a b : Nat, a < 2 ^ fuel → b < 2 ^ fuel → natOr fuel a b = 0 → a = 0 ∧ b = 0 := by
  intro fuel
  induction fuel with
  | zero => intro a b ha hb _; exact ⟨(below_one a).mp ha, (below_one b).mp hb⟩
  | succ fuel step =>
    intro a b ha hb none'
    cases a with
    | zero => exact ⟨rfl, natOr_zero_left fuel b ▸ none'⟩
    | succ a =>
      cases b with
      | zero => rw [natOr_zero_right] at none'; exact Nat.noConfusion none'
      | succ b =>
        rw [natOr_step] at none'
        have parts := Nat.add_eq_zero_iff.mp none'
        have rest : natOr fuel ((a + 1) / 2) ((b + 1) / 2) = 0 :=
          (Nat.mul_eq_zero.mp parts.2).resolve_left (by decide)
        have halves := step _ _ ((half_below _ _).mpr ha) ((half_below _ _).mpr hb) rest
        have neither : ¬((a + 1) % 2 = 1 ∨ (b + 1) % 2 = 1) := by
          intro one
          have lit : (if (a + 1) % 2 = 1 || (b + 1) % 2 = 1 then 1 else 0) = 1 := if_pos (by simpa using one)
          exact absurd (lit.symm.trans parts.1) (by decide)
        have even : ∀ n : Nat, ¬n % 2 = 1 → n % 2 = 0 := fun n h => (Nat.mod_two_eq_zero_or_one n).resolve_right h
        exact ⟨halves_vanish _ (even _ fun h => neither (.inl h)) halves.1,
          halves_vanish _ (even _ fun h => neither (.inr h)) halves.2⟩

private theorem natOr_below : ∀ k fuel a b : Nat, k ≤ fuel → a < 2 ^ fuel → b < 2 ^ fuel →
    (natOr fuel a b < 2 ^ k ↔ a < 2 ^ k ∧ b < 2 ^ k) := by
  intro k
  induction k with
  | zero =>
    intro fuel a b _ ha hb
    rw [below_one, below_one, below_one]
    constructor
    · exact natOr_zero fuel a b ha hb
    · intro ⟨a0, b0⟩
      subst a0; subst b0
      cases fuel with
      | zero => rfl
      | succ fuel => exact natOr_zero_left fuel 0
  | succ k step =>
    intro fuel a b deep ha hb
    cases fuel with
    | zero => exact absurd deep (Nat.not_succ_le_zero k)
    | succ fuel =>
      cases a with
      | zero =>
        rw [natOr_zero_left]
        exact ⟨fun h => ⟨Nat.two_pow_pos _, h⟩, fun h => h.2⟩
      | succ a =>
        cases b with
        | zero =>
          rw [natOr_zero_right]
          exact ⟨fun h => ⟨h, Nat.two_pow_pos _⟩, fun h => h.1⟩
        | succ b =>
          have bit : (if (a + 1) % 2 = 1 || (b + 1) % 2 = 1 then 1 else 0) < 2 := by
            split <;> decide
          rw [natOr_step, bit_below _ _ _ bit,
            step fuel _ _ (Nat.le_of_succ_le_succ deep) ((half_below _ _).mpr ha) ((half_below _ _).mpr hb),
            half_below, half_below]

private def Word (v : Int) : Prop := Int.negOfNat (2 ^ 63) ≤ v ∧ v < Int.ofNat (2 ^ 63)

private theorem word_wrap (v : Int) : Word (wrap 64 v) := wrap_range 64 (by decide) v

private theorem word_kept {v : Int} (w : Word v) : wrap 64 v = v := wrap_kept v w.1 w.2

private theorem word_signed {v : Int} (w : Word v) : asSigned 64 v = v := word_kept w

private theorem unsigned_nonneg {v : Int} (w : Word v) (h : 0 ≤ v) : unsigned 64 v = v :=
  Int.emod_eq_of_lt h (Int.lt_trans w.2 (by decide))

private theorem unsigned_neg {v : Int} (w : Word v) (h : v < 0) : unsigned 64 v = v + ((2 ^ 64 : Nat) : Int) := by
  show v % ((2 ^ 64 : Nat) : Int) = _
  rw [← Int.add_emod_right]
  refine Int.emod_eq_of_lt ?_ ?_
  · exact Int.le_trans (show (0 : Int) ≤ Int.negOfNat (2 ^ 63) + ((2 ^ 64 : Nat) : Int) by decide)
      (Int.add_le_add_right w.1 _)
  · exact Int.lt_of_lt_of_le (Int.add_lt_add_right h _) (by decide)

/-- A negative word read unsigned is past every non-negative word. -/
private theorem unsigned_neg_high {v : Int} (w : Word v) (h : v < 0) : Int.ofNat (2 ^ 63) ≤ unsigned 64 v := by
  rw [unsigned_neg w h]
  exact Int.le_trans (show Int.ofNat (2 ^ 63) ≤ Int.negOfNat (2 ^ 63) + ((2 ^ 64 : Nat) : Int) by decide)
    (Int.add_le_add_right w.1 _)

private theorem unsigned_small {v : Int} (w : Word v) (h : unsigned 64 v < Int.ofNat (2 ^ 63)) : 0 ≤ v := by
  cases Int.lt_or_le v 0 with
  | inl under => exact absurd h (Int.not_lt.mpr (unsigned_neg_high w under))
  | inr over => exact over

/-- The bits of a word as the machine combines them. -/
private def bitsOf (v : Int) : Nat := (unsigned 64 v).toNat

private theorem bitsOf_int (v : Int) : (bitsOf v : Int) = unsigned 64 v :=
  Int.toNat_of_nonneg (Int.emod_nonneg v (by decide))

private theorem bitsOf_under (v : Int) : bitsOf v < 2 ^ 64 :=
  Int.ofNat_lt.mp ((bitsOf_int v).symm ▸ Int.emod_lt_of_pos v (show (0 : Int) < ((2 ^ 64 : Nat) : Int) by decide))

private theorem bitsOf_small {v : Int} (w : Word v) : bitsOf v < 2 ^ 63 ↔ 0 ≤ v := by
  constructor
  · intro h
    exact unsigned_small w (bitsOf_int v ▸ Int.ofNat_lt.mpr h)
  · intro h
    have under : unsigned 64 v < Int.ofNat (2 ^ 63) := (unsigned_nonneg w h).symm ▸ w.2
    exact Int.ofNat_lt.mp ((bitsOf_int v).symm ▸ under)

private def either (a b : Int) : Int := wrap 64 (Int.ofNat (natOr (bitCount 64) (bitsOf a) (bitsOf b)))

/- Stated for any width and operation, so the replaying kernel has nothing to run on two unknown words. -/
private theorem bits_joined (bits : Nat) (op : Nat → Nat → Nat) (a b : Int)
    (ownA : ∀ x : Nat, a = Int.ofNat x → (unsigned bits a).toNat = x)
    (ownB : ∀ y : Nat, b = Int.ofNat y → (unsigned bits b).toNat = y) :
    bitwise bits op a b = .ok (Int.ofNat (op (unsigned bits a).toNat (unsigned bits b).toNat)) := by
  unfold bitwise
  split
  · rename_i x y
    rw [ownA x rfl, ownB y rfl]
    rfl
  · rfl

private theorem own_bits {v : Int} (w : Word v) (x : Nat) (is : v = Int.ofNat x) : (unsigned 64 v).toNat = x := by
  rw [unsigned_nonneg w (is ▸ Int.natCast_nonneg x), is]
  rfl

private theorem or_answers {a b : Int} (wa : Word a) (wb : Word b) :
    binary .or 64 (.int a) (.int b) = .ok (.int (either a b)) := by
  simp only [binary, bits_joined 64 _ a b (own_bits wa) (own_bits wb)]
  rfl

private theorem either_nonneg {a b : Int} (wa : Word a) (wb : Word b) : 0 ≤ either a b ↔ 0 ≤ a ∧ 0 ≤ b := by
  have joined := fun k (deep : k ≤ 64) => natOr_below k 64 _ _ deep (bitsOf_under a) (bitsOf_under b)
  have full : bitCount 64 = 64 := rfl
  have under : natOr 64 (bitsOf a) (bitsOf b) < 2 ^ 64 :=
    (joined 64 (Nat.le_refl _)).mpr ⟨bitsOf_under a, bitsOf_under b⟩
  have split' := joined 63 (by decide)
  rw [← bitsOf_small wa, ← bitsOf_small wb, ← split']
  unfold either
  rw [full]
  generalize natOr 64 (bitsOf a) (bitsOf b) = n at under ⊢
  have opened := wrap_opened 64 (by decide) (Int.ofNat n)
  rw [show Int.ofNat n % ((2 ^ 64 : Nat) : Int) = Int.ofNat n from
    Int.emod_eq_of_lt (Int.natCast_nonneg _) (Int.ofNat_lt.mpr under)] at opened
  rw [opened]
  by_cases small : n < 2 ^ 63
  · rw [if_pos (show Int.ofNat n < ((2 ^ (64 - 1) : Nat) : Int) from Int.ofNat_lt.mpr small)]
    exact ⟨fun _ => small, fun _ => Int.natCast_nonneg _⟩
  · rw [if_neg (show ¬Int.ofNat n < ((2 ^ (64 - 1) : Nat) : Int) from fun h => small (Int.ofNat_lt.mp h))]
    exact ⟨fun h => absurd h (Int.not_le.mpr (Int.sub_neg_of_lt (Int.ofNat_lt.mpr under))), fun h => absurd h small⟩

private theorem minus_within {a b : Int} (wa : Word a) (low : 0 ≤ b) (most : b ≤ a) : minus a b = a - b := by
  unfold minus
  rw [signedSubFast_eq_sub]
  exact wrap_kept _ (Int.le_trans (by decide) (Int.sub_nonneg_of_le most))
    (Int.lt_of_le_of_lt (Int.sub_le_self a low) wa.2)

/-- The compiled field checks and the unsigned reading of the claim ask the same. -/
private theorem same_fields {offset len cap : Int} (wo : Word offset) (wl : Word len) (wc : Word cap) :
    (intLe len (asSigned 64 (minus cap offset)) && (intLe offset cap && intLt (-1) (either (either len offset) cap))) =
      (intLe (unsigned 64 len) (unsigned 64 (minus cap offset)) &&
        (intLe (unsigned 64 offset) (unsigned 64 cap) && intLt (-1) cap)) := by
  have we : Word (either len offset) := word_wrap _
  have signs : -1 < either (either len offset) cap ↔ 0 ≤ len ∧ 0 ≤ offset ∧ 0 ≤ cap := by
    have under : ∀ v : Int, -1 < v ↔ 0 ≤ v := fun v => Int.add_one_le_iff.symm
    rw [under, either_nonneg we wc, either_nonneg wl wo, and_assoc]
  have wm : Word (minus cap offset) := word_wrap _
  rw [word_signed wm, Bool.eq_iff_iff]
  simp only [Bool.and_eq_true, intLe_iff, intLt_iff, signs]
  constructor
  · intro ⟨fits, inside, hl, ho, hc⟩
    have gap := minus_within wc ho inside
    have left : 0 ≤ minus cap offset := gap.symm ▸ Int.sub_nonneg_of_le inside
    rw [unsigned_nonneg wl hl, unsigned_nonneg wm left, unsigned_nonneg wo ho, unsigned_nonneg wc hc]
    exact ⟨fits, inside, Int.add_one_le_iff.mp hc⟩
  · intro ⟨fits, inside, positive⟩
    have hc : 0 ≤ cap := Int.add_one_le_iff.mpr positive
    rw [unsigned_nonneg wc hc] at inside
    have ho : 0 ≤ offset := unsigned_small wo (Int.lt_of_le_of_lt inside wc.2)
    rw [unsigned_nonneg wo ho] at inside
    have gap := minus_within wc ho inside
    have left : 0 ≤ minus cap offset := gap.symm ▸ Int.sub_nonneg_of_le inside
    rw [unsigned_nonneg wm left] at fits
    have hl : 0 ≤ len := unsigned_small wl (Int.lt_of_le_of_lt fits wm.2)
    rw [unsigned_nonneg wl hl] at fits
    exact ⟨fits, inside, hl, ho, hc⟩

/-- In a buffer whose fields check out, the compiled signed comparison with the room left is the unsigned one. -/
private theorem same_room {room bLen : Int} (wr : Word room) (left : 0 ≤ room) (some' : 0 < asSigned 64 bLen) :
    intLt (asSigned 64 room) (asSigned 64 bLen) = intLt (unsigned 64 room) (unsigned 64 bLen) := by
  have signed : asSigned 64 bLen = wrap 64 bLen := rfl
  have wb : Word (wrap 64 bLen) := word_wrap _
  have same : unsigned 64 bLen = wrap 64 bLen := by
    have again : unsigned 64 (wrap 64 bLen) = unsigned 64 bLen := by
      show wrap 64 bLen % ((2 ^ 64 : Nat) : Int) = bLen % ((2 ^ 64 : Nat) : Int)
      rw [wrap_opened 64 (by decide) bLen]
      split
      · exact Int.emod_emod_of_dvd _ (Int.dvd_refl _)
      · rw [Int.sub_emod_right, Int.emod_emod_of_dvd _ (Int.dvd_refl _)]
    rw [← again, unsigned_nonneg wb (Int.le_of_lt (signed ▸ some'))]
  rw [word_signed wr, unsigned_nonneg wr left, same, signed]

private abbrev concat : Nat := EmittedListRt.«osp_list_can_concat_flat_in_place»

/-- The last block answers the word it is given, when that word is `0`, `1` or `2`. -/
private theorem given (env : Env) (v : Int) (small : inRange 64 0 3 (.int v) = .ok (.int v)) (steps : Nat) :
    runBlocks noCalls 4 (body concat) (steps + 1) (block concat 3) ((33, .int v) :: env) St.empty =
      .ok (.int v, St.empty) := by
  refine answers (after := (34, .int v) :: (33, .int v) :: env) ?_ rfl
  show execBody _ _ [_] _ _ = _
  refine (step_in_range (ty := .int 64) small ?_).trans rfl
  rfl

/-- Exact characterization of `osp_list_can_concat_flat_in_place` over ALL 3 flags
    and ALL 64-bit words `own`, `offset`, `len`, `cap`, `bLen` (#565). -/
private theorem can_concat_flat_exact
    (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen : Int) :
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat,
         .int own, .int (wrap 64 offset), .int (wrap 64 len), .int (wrap 64 cap), .int bLen]
      = .ok (.int (if concatFlatOk sameMade isScalar isFlat own (wrap 64 offset) (wrap 64 len) (wrap 64 cap) bLen
                        (minus (wrap 64 cap) (wrap 64 offset))
                   then concatFlatAction (minus (wrap 64 cap) (wrap 64 len))
                          (minus (minus (wrap 64 cap) (wrap 64 len)) (wrap 64 offset)) bLen else 0)) := by
  have wo := word_wrap offset
  have wl := word_wrap len
  have wc := word_wrap cap
  generalize wrap 64 offset = o at wo ⊢
  generalize wrap 64 len = l at wl ⊢
  generalize wrap 64 cap = c at wc ⊢
  have three : asSigned 64 3 = 3 := by kernel_rfl
  have zero : asSigned 64 0 = 0 := by kernel_rfl
  have below : asSigned 64 (-1) = -1 := by kernel_rfl
  have we : Word (either l o) := word_wrap _
  have mine : ∃ m : Bool, m = (sameMade && isScalar && isFlat && intEq (asSigned 64 own) 3 &&
      intLt 0 (asSigned 64 bLen)) := ⟨_, rfl⟩
  obtain ⟨m, is⟩ := mine
  have fields := same_fields wo wl wc
  have accepted : concatFlatOk sameMade isScalar isFlat own o l c bLen (minus c o) =
      (m && (intLe l (asSigned 64 (minus c o)) && (intLe o c && intLt (-1) (either (either l o) c)))) := by
    unfold concatFlatOk
    rw [fields, word_signed wc, is]
    simp only [Bool.and_assoc, Bool.and_comm, Bool.and_left_comm]
  rw [starts concat _ (by rfl) (by rfl)]
  rw [forks (f := body concat) (c := 28) (t := 1) (e := 3) (x := 10) (param := 33) (w := .int 0)
    (b := m && (intLe l (asSigned 64 (minus c o)) && (intLe o c && intLt (-1) (either (either l o) c))))
    (hit := block concat 1) (miss := block concat 3) (after := ?after) ?ran (by rfl) ?decides (by rfl) (by rfl)
    (by rfl) (by rfl) ?passed]
  case ran =>
    show execBody _ _ (_ :: _) _ _ = _
    step_all [or_answers wl wo, or_answers we wc, minus_answers c o, minus_answers c l]
  case decides =>
    rw [is]
    show Except.ok (flag _) = _
    refine congrArg (fun b => Except.ok (flag b)) ?_
    simp only [Ty.bits]
    rw [three, zero, below, word_signed wl, word_signed wo, word_signed wc,
      word_signed (v := either (either l o) c) (word_wrap _)]
  case passed => rfl
  rw [accepted]
  cases good : (m && (intLe l (asSigned 64 (minus c o)) && (intLe o c && intLt (-1) (either (either l o) c))))
  · rw [if_neg Bool.false_ne_true, if_neg Bool.false_ne_true, given _ 0 (by rfl)]
    rfl
  rw [if_pos rfl, if_pos rfl]
  rw [Bool.and_eq_true] at good
  have positive : 0 < asSigned 64 bLen := by
    have all := is ▸ good.1
    rw [Bool.and_eq_true] at all
    exact (intLt_iff _ _).mp all.2
  have checked := good.2
  rw [fields] at checked
  simp only [Bool.and_eq_true, intLe_iff, intLt_iff] at checked
  obtain ⟨lfits, ofits, capped⟩ := checked
  have hc : 0 ≤ c := Int.add_one_le_iff.mpr capped
  rw [unsigned_nonneg wc hc] at ofits
  have ho : 0 ≤ o := unsigned_small wo (Int.lt_of_le_of_lt ofits wc.2)
  rw [unsigned_nonneg wo ho] at ofits
  have gap := minus_within wc ho ofits
  have wg : Word (minus c o) := word_wrap _
  have left : 0 ≤ minus c o := gap.symm ▸ Int.sub_nonneg_of_le ofits
  rw [unsigned_nonneg wg left] at lfits
  have hl : 0 ≤ l := unsigned_small wl (Int.lt_of_le_of_lt lfits wg.2)
  rw [unsigned_nonneg wl hl] at lfits
  have most : l ≤ c := Int.le_trans lfits (gap.symm ▸ Int.sub_le_self c ho)
  have rest := minus_within wc hl most
  have wr : Word (minus c l) := word_wrap _
  have spare : o ≤ minus c l := by
    rw [rest]
    exact Int.le_sub_left_of_add_le (Int.add_comm o l ▸ Int.add_le_of_le_sub_left
      (Int.add_le_of_le_sub_right (gap ▸ lfits) |> fun h => Int.le_sub_left_of_add_le (Int.add_comm l o ▸ h)))
  have over := minus_within wr ho spare
  have ws : Word (minus (minus c l) o) := word_wrap _
  have free : 0 ≤ minus (minus c l) o := over.symm ▸ Int.sub_nonneg_of_le spare
  have room : 0 ≤ minus c l := Int.le_trans ho spare
  unfold concatFlatAction
  rw [← same_room ws free positive, ← same_room wr room positive]
  rw [forks (f := body concat) (c := 30) (t := 2) (e := 3) (x := 11) (param := 33) (w := .int 1)
    (b := intLt (asSigned 64 (minus (minus c l) o)) (asSigned 64 bLen)) (hit := block concat 2)
    (miss := block concat 3) (after := ?second) ?run2 (by rfl) ?decides2 (by rfl) (by rfl) (by rfl) (by rfl) ?passed2]
  case run2 =>
    show execBody _ _ (_ :: _) _ _ = _
    step_all [minus_answers (minus c l) o]
  case decides2 => rfl
  case passed2 => rfl
  cases tight : intLt (asSigned 64 (minus (minus c l) o)) (asSigned 64 bLen)
  · rw [if_neg Bool.false_ne_true, if_neg Bool.false_ne_true, given _ 1 (by rfl)]
    rfl
  rw [if_pos rfl, if_pos rfl]
  rw [jumps (f := body concat) (after := ?third) (next := block concat 3)
    (entered := (33, .int (if intLt (asSigned 64 (minus c l)) (asSigned 64 bLen) then 0 else 2)) :: ?third) ?run3 ?leaves]
  case run3 =>
    show execBody _ _ (_ :: _) _ _ = _
    step_all []
  case leaves => rfl
  rw [given _ _ (inRange_if rfl rfl)]
  rfl

/-- A concat may write in place only for the one maker that owns the whole list, and then it ends inside the buffer, as whole
    numbers, so no sum wraps round: `1` is after the elements, and `2` after moving them to the front, for when they don't fit
    after the last one. It answers `0`, which is a copy, for no other reason.
    If false: `listConcat` writes past the end of the list's buffer or into a list that somebody else holds, or a list that
    has the room and one owner is copied at every join. -/
theorem concat_stays_in_the_buffer (sameMade isScalar isFlat : Bool) (own offset len cap bLen : Int) :
    ∃ action : Int,
      run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat,
         .int own, .int (wrap 64 offset), .int (wrap 64 len), .int (wrap 64 cap), .int bLen] = .ok (.int action) ∧
      (action = 0 ∨ action = 1 ∨ action = 2) ∧
      (action ≠ 0 ↔
        ((sameMade && isScalar && isFlat) = true ∧ asSigned 64 own = 3) ∧
          (0 ≤ wrap 64 offset ∧ 0 ≤ wrap 64 len ∧ 0 < asSigned 64 bLen) ∧
          wrap 64 offset + wrap 64 len ≤ wrap 64 cap ∧ wrap 64 len + asSigned 64 bLen ≤ wrap 64 cap) ∧
      (action = 1 ↔
        ((sameMade && isScalar && isFlat) = true ∧ asSigned 64 own = 3) ∧
          (0 ≤ wrap 64 offset ∧ 0 ≤ wrap 64 len ∧ 0 < asSigned 64 bLen) ∧
          wrap 64 offset + wrap 64 len + asSigned 64 bLen ≤ wrap 64 cap) := by
  refine ⟨_, can_concat_flat_exact sameMade isScalar isFlat own offset len cap bLen, ?_⟩
  have wo := word_wrap offset
  have wl := word_wrap len
  have wc := word_wrap cap
  generalize wrap 64 offset = o at wo ⊢
  generalize wrap 64 len = l at wl ⊢
  generalize wrap 64 cap = c at wc ⊢
  have ends : 0 ≤ o → o + l ≤ c → 0 ≤ l → l ≤ c - o ∧ o ≤ c := fun ho all hl =>
    ⟨Int.le_sub_left_of_add_le all, Int.le_trans (Int.le_add_of_nonneg_right hl) all⟩
  have okay : concatFlatOk sameMade isScalar isFlat own o l c bLen (minus c o) = true ↔
      ((sameMade && isScalar && isFlat) = true ∧ asSigned 64 own = 3) ∧ (0 ≤ o ∧ 0 ≤ l ∧ 0 < asSigned 64 bLen) ∧
        o + l ≤ c := by
    unfold concatFlatOk
    rw [word_signed wc, ← Bool.and_assoc, ← Bool.and_assoc, Bool.and_assoc (intLe _ _), ← same_fields wo wl wc]
    simp only [Bool.and_eq_true, intLe_iff, intLt_iff, intEq_iff]
    have gap : asSigned 64 (minus c o) = minus c o := word_signed (word_wrap _)
    rw [gap]
    constructor
    · rintro ⟨⟨fits, inside, signs⟩, ⟨flags, mine⟩, many⟩
      have both := (either_nonneg (word_wrap _) wc).mp (Int.add_one_le_iff.mpr signs)
      have ho := ((either_nonneg wl wo).mp both.1).2
      rw [minus_within wc ho inside] at fits
      exact ⟨⟨flags, mine⟩, ⟨ho, ((either_nonneg wl wo).mp both.1).1, many⟩, Int.add_le_of_le_sub_left fits⟩
    · rintro ⟨⟨flags, mine⟩, ⟨ho, hl, many⟩, all⟩
      obtain ⟨fits, inside⟩ := ends ho all hl
      refine ⟨⟨by rw [minus_within wc ho inside]; exact fits, inside, ?_⟩, ⟨flags, mine⟩, many⟩
      exact Int.add_one_le_iff.mp ((either_nonneg (word_wrap _) wc).mpr
        ⟨(either_nonneg wl wo).mpr ⟨hl, ho⟩, Int.le_trans ho inside⟩)
  cases good : concatFlatOk sameMade isScalar isFlat own o l c bLen (minus c o)
  · have no := fun h => (Bool.noConfusion (good.symm.trans (okay.mpr h)) : False)
    rw [if_neg (by decide)]
    refine ⟨Or.inl rfl, ⟨fun h => absurd rfl h, fun h => (no ⟨h.1, h.2.1, h.2.2.1⟩).elim⟩, ⟨fun h => absurd h (by decide), fun h => ?_⟩⟩
    exact (no ⟨h.1, h.2.1, Int.le_trans (Int.le_add_of_nonneg_right (Int.le_of_lt h.2.1.2.2)) h.2.2⟩).elim
  obtain ⟨mine, ⟨ho, hl, many⟩, all⟩ := okay.mp good
  obtain ⟨fits, inside⟩ := ends ho all hl
  have short : l ≤ c := Int.le_trans fits (Int.sub_le_self c ho)
  have room := minus_within wc hl short
  have left : o ≤ c - l := Int.le_sub_right_of_add_le all
  have spare : minus (minus c l) o = c - l - o := by
    rw [← room] at left ⊢; exact minus_within (word_wrap _) ho left
  have roomLow : 0 ≤ minus c l := by rw [room]; exact Int.sub_nonneg_of_le short
  have spareLow : 0 ≤ minus (minus c l) o := by rw [spare]; exact Int.sub_nonneg_of_le left
  rw [if_pos rfl]
  unfold concatFlatAction
  rw [← same_room (room := minus (minus c l) o) (word_wrap _) spareLow many,
    ← same_room (room := minus c l) (word_wrap _) roomLow many,
    show asSigned 64 (minus (minus c l) o) = minus (minus c l) o from word_signed (word_wrap _),
    show asSigned 64 (minus c l) = minus c l from word_signed (word_wrap _), spare, room]
  have behind : asSigned 64 bLen ≤ c - l - o ↔ o + l + asSigned 64 bLen ≤ c := by
    rw [Int.sub_sub, Int.add_comm l o]
    exact ⟨Int.add_le_of_le_sub_left, Int.le_sub_left_of_add_le⟩
  have moved : asSigned 64 bLen ≤ c - l ↔ l + asSigned 64 bLen ≤ c := ⟨Int.add_le_of_le_sub_left, Int.le_sub_left_of_add_le⟩
  have least : ∀ {a b : Int}, intLt a b = false → b ≤ a := fun no =>
    Int.not_lt.mp fun h => Bool.noConfusion (no.symm.trans ((intLt_iff _ _).mpr h))
  cases tight : intLt (c - l - o) (asSigned 64 bLen)
  · have fit := least tight
    have after := Int.le_trans fit (Int.sub_le_self (c - l) ho)
    exact ⟨Or.inr (Or.inl rfl), ⟨fun _ => ⟨mine, ⟨ho, hl, many⟩, all, moved.mp after⟩, fun _ => show (1 : Int) ≠ 0 by decide⟩,
      ⟨fun _ => ⟨mine, ⟨ho, hl, many⟩, behind.mp fit⟩, fun _ => rfl⟩⟩
  · have notBehind : ¬ o + l + asSigned 64 bLen ≤ c := fun h =>
      absurd ((intLt_iff _ _).mp tight) (Int.not_lt.mpr (behind.mpr h))
    cases full : intLt (c - l) (asSigned 64 bLen)
    · exact ⟨Or.inr (Or.inr rfl), ⟨fun _ => ⟨mine, ⟨ho, hl, many⟩, all, moved.mp (least full)⟩, fun _ => show (2 : Int) ≠ 0 by decide⟩,
        ⟨fun h => absurd h (show (2 : Int) ≠ 1 by decide), fun h => absurd h.2.2 notBehind⟩⟩
    · exact ⟨Or.inl rfl, ⟨fun h => absurd rfl h, fun h =>
        absurd ((intLt_iff _ _).mp full) (Int.not_lt.mpr (moved.mpr h.2.2.2))⟩, ⟨fun h => absurd h (show (0 : Int) ≠ 1 by decide), fun h => absurd h.2.2 notBehind⟩⟩

/-- SHARED (0), FRONT (1), and TAIL-only (2) headers NEVER mutate a flat buffer
    on `listConcat`, for ALL `offset`, `len`, `cap`, `bLen`. -/
private theorem non_spine_never_concats_flat
    (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen : Int)
    (hnot : intEq (asSigned 64 own) 3 = false) :
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat,
         .int own, .int (wrap 64 offset), .int (wrap 64 len), .int (wrap 64 cap), .int bLen]
      = .ok (.int 0) := by
  rw [can_concat_flat_exact]
  unfold concatFlatOk
  rw [hnot, bool_and_false, bool_false_and, bool_and_false, bool_and_false, bool_and_false]
  rfl

/-- Not a claim: answers for given buffers. It counts for nothing. A wrong program makes one of these answers wrong, so the gate can show that
    Lean's kernel itself refuses it. -/
private theorem concat_flat_witnesses :
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 0, .int 10, .int 64, .int 20] = .ok (.int 1) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 10, .int 30, .int 64, .int 24] = .ok (.int 1) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 10, .int 30, .int 64, .int 25] = .ok (.int 2) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 160, .int 480, .int 640, .int 160] = .ok (.int 2) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 160, .int 480, .int 640, .int 161] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 2, .int 0, .int 10, .int 64, .int 20] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 0, .int 10, .int 64, .int 0] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int (-1), .int 10, .int 64, .int 10] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 0, .int (-1), .int 64, .int 10] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 0, .int 10, .int (-1), .int 10] = .ok (.int 0) ∧
    run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag true, flag true, flag true, .int 3, .int 40, .int 30, .int 64, .int 1] = .ok (.int 0) := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩ <;> kernel_rfl

private theorem within (a b : Int) : (intLt (-1) a && intLt a b) = (intLe 0 a && intLe (a + 1) b) := by
  rw [Bool.eq_iff_iff, Bool.and_eq_true, Bool.and_eq_true, intLt_iff, intLt_iff, intLe_iff, intLe_iff]
  exact and_congr Int.add_one_le_iff.symm Int.add_one_le_iff.symm

private theorem fill_flat_exact (sameMade isScalar isFlat : Bool) (own len cap : Int) :
    run EmittedListRt.«osp_list_can_fill_flat» [flag sameMade, flag isScalar, flag isFlat, .int own, .int len, .int cap] =
      .ok (flag ((sameMade && isScalar && isFlat && intEq (asSigned 64 own) 3) &&
        (intLe 0 (asSigned 64 len) && intLe (asSigned 64 len + 1) (asSigned 64 cap)))) := by
  rw [← within, ← Bool.and_assoc]
  run_leaf []

private theorem drop_flat_exact (sameMade isScalar isFlat : Bool) (own n len : Int) :
    run EmittedListRt.«osp_list_can_drop_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat, .int own, .int n, .int len] =
      .ok (flag ((sameMade && isScalar && isFlat && intEq (asSigned 64 own) 3) &&
        (intLe 0 (asSigned 64 n) && intLe (asSigned 64 n + 1) (asSigned 64 len)))) := by
  rw [← within, ← Bool.and_assoc]
  run_leaf []

/-- A flat list is changed in place only for the one maker that owns all of it. It then takes one more element exactly when
    the slot behind its last one is inside its buffer, and drops its first `n` exactly when at least one is left. Once it is
    shared, nothing is added, dropped or joined in place.
    If false: one holder of a list appends to it, drops from it or joins to it, and every other holder's list changes as
    well; an append writes past the end of the buffer; or a list with room and one owner is copied for every element. -/
theorem flat_rights
    (own len cap n bLen offset : Int) (sameMade isScalar isFlat : Bool) :
    (do
      let fill ← run EmittedListRt.«osp_list_can_fill_flat»
        [flag sameMade, flag isScalar, flag isFlat, .int own, .int len, .int cap]
      let trim ← run EmittedListRt.«osp_list_can_drop_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat, .int own, .int n, .int len]
      let shared ← run EmittedListRt.«osp_list_own_after_share» [.int own]
      let sharedFill ← run EmittedListRt.«osp_list_can_fill_flat»
        [flag sameMade, flag isScalar, flag isFlat, shared, .int len, .int cap]
      let sharedTrim ← run EmittedListRt.«osp_list_can_drop_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat, shared, .int n, .int len]
      let sharedConcat ← run EmittedListRt.«osp_list_can_concat_flat_in_place»
        [flag sameMade, flag isScalar, flag isFlat, shared,
         .int (wrap 64 offset), .int (wrap 64 len), .int (wrap 64 cap), .int bLen]
      pure (fill, trim, sharedFill, sharedTrim, sharedConcat))
      = .ok (flag ((sameMade && isScalar && isFlat && intEq (asSigned 64 own) 3) &&
            (intLe 0 (asSigned 64 len) && intLe (asSigned 64 len + 1) (asSigned 64 cap))),
          flag ((sameMade && isScalar && isFlat && intEq (asSigned 64 own) 3) &&
            (intLe 0 (asSigned 64 n) && intLe (asSigned 64 n + 1) (asSigned 64 len))),
          .int 0, .int 0, .int 0) := by
  have revoked : run EmittedListRt.«osp_list_own_after_share» [.int own] = .ok (.int 0) := by kernel_rfl
  have none' : intEq (asSigned 64 0) 3 = false := by kernel_rfl
  rw [fill_flat_exact, drop_flat_exact, revoked]
  dsimp only [Bind.bind, Except.bind]
  rw [fill_flat_exact, drop_flat_exact, non_spine_never_concats_flat sameMade isScalar isFlat 0 offset len cap bLen none', none']
  cases sameMade <;> cases isScalar <;> cases isFlat <;> rfl

end EmittedFlatListRules
