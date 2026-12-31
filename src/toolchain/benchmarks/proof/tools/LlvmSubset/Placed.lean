/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-PLACED] Running compiled code that computes with an address which a theorem leaves open: one step for each
   kind of instruction, with the word it answers as an ordinary number. Each step is an equation about the run itself, so
   nothing is assumed about the code. The library does not import this file: only gates that use it build it. -/
import LlvmSubset.Words
import LlvmSubset.Counts
namespace LlvmSubset.Placed
open LlvmSubset

/-! ### Bits -/

private theorem powers_grow {a b : Nat} (less : a < b) : 2 ^ a < 2 ^ b :=
  Nat.lt_of_lt_of_le (by rw [Nat.pow_succ, Nat.mul_two]; exact Nat.lt_add_of_pos_left (Nat.pow_pos (by decide)) : 2 ^ a < 2 ^ (a + 1))
    (Nat.pow_le_pow_right (by decide) less)

/-- Whether bit `i` of `x` is set. Osprey's kernel does not replay the library's facts about `Nat.testBit`. -/
def bitSet (x i : Nat) : Bool := Nat.beq (x / 2 ^ i % 2) 1

private theorem halved {x fuel : Nat} (small : x < 2 ^ (fuel + 1)) : x / 2 < 2 ^ fuel := (Nat.div_lt_iff_lt_mul (by decide)).mpr small

private theorem natAnd_zero (fuel x : Nat) : natAnd fuel x 0 = 0 := by cases fuel <;> cases x <;> rfl

private theorem zero_natAnd (fuel y : Nat) : natAnd fuel 0 y = 0 := by cases fuel <;> cases y <;> rfl

private theorem zero_bits (i : Nat) : bitSet 0 i = false := by rw [bitSet, Nat.zero_div]; rfl

/-- One step of `natAnd`, without its shortcut for a byte. -/
private theorem natAnd_step (fuel x y : Nat) (short : (Nat.beq (y + 1) 255 && Nat.ble (x + 1) 255) = false) :
    natAnd (fuel + 1) (x + 1) (y + 1) =
      (if (x + 1) % 2 = 1 && (y + 1) % 2 = 1 then 1 else 0) + 2 * natAnd fuel ((x + 1) / 2) ((y + 1) / 2) := by
  have opened : ∀ b, (Nat.beq (y + 1) 255 && Nat.ble (x + 1) 255) = b → natAnd (fuel + 1) (x + 1) (y + 1) = if b then x + 1
      else (if (x + 1) % 2 = 1 && (y + 1) % 2 = 1 then 1 else 0) + 2 * natAnd fuel ((x + 1) / 2) ((y + 1) / 2) := by
    intro b is; subst is; rfl
  rw [opened false short, if_neg Bool.false_ne_true]

private theorem rest_and_half (x k : Nat) : x % 2 ^ (k + 1) = x % 2 + 2 * (x / 2 % 2 ^ k) := by
  have rest : x / 2 % 2 ^ k < 2 ^ k := Nat.mod_lt _ (Nat.pow_pos (by decide))
  have small : x % 2 + 2 * (x / 2 % 2 ^ k) < 2 ^ (k + 1) := by
    rw [Nat.pow_succ, Nat.mul_comm (2 ^ k)]
    refine Nat.lt_of_lt_of_le (Nat.add_lt_add_right (Nat.mod_lt x (by decide)) _) ?_
    rw [Nat.add_comm, ← Nat.mul_succ]; exact Nat.mul_le_mul_left 2 rest
  have parts : x = x % 2 + 2 * (x / 2 % 2 ^ k) + 2 ^ (k + 1) * (x / 2 / 2 ^ k) := by
    rw [Nat.pow_succ, Nat.mul_comm (2 ^ k), Nat.mul_assoc, Nat.add_assoc, ← Nat.mul_add, Nat.mod_add_div, Nat.mod_add_div]
  exact (congrArg (· % 2 ^ (k + 1)) parts).trans ((Nat.add_mul_mod_self_left _ _ _).trans (Nat.mod_eq_of_lt small))

private theorem mask_step (k : Nat) : 2 ^ (k + 1) - 1 = 2 * (2 ^ k - 1) + 1 := by
  obtain ⟨n, is⟩ := Nat.exists_eq_succ_of_ne_zero (Nat.ne_of_gt (Nat.pow_pos (n := k) (by decide : 0 < 2)))
  rw [Nat.pow_succ, is, Nat.mul_comm]; rfl

/-- The bits under a mask of the lowest `k`: the remainder by `2 ^ k`. -/
theorem natAnd_mask : ∀ (fuel : Nat) {x : Nat} (k : Nat), x < 2 ^ fuel → natAnd fuel x (2 ^ k - 1) = x % 2 ^ k
  | fuel, x, 0, _ => (natAnd_zero fuel x).trans (Nat.mod_one x).symm
  | 0, x, k + 1, small => by
    have none' : x = 0 := Nat.lt_one_iff.mp small
    subst none'; exact (zero_natAnd _ _).trans (Nat.zero_mod _).symm
  | fuel + 1, 0, k + 1, _ => (zero_natAnd _ _).trans (Nat.zero_mod _).symm
  | fuel + 1, x + 1, k + 1, small => by
    cases byte : Nat.beq (2 * (2 ^ k - 1) + 1) 255 && Nat.ble (x + 1) 255 with
    | true =>
      have both := (Bool.and_eq_true _ _).mp byte
      have full : 2 ^ (k + 1) - 1 = 255 := (mask_step k).trans (Nat.eq_of_beq_eq_true both.1)
      have inside : x + 1 < 2 ^ (k + 1) := by
        have whole : 2 ^ (k + 1) = 255 + 1 := by rw [← full]; exact (Nat.succ_pred_eq_of_pos (Nat.pow_pos (by decide))).symm
        rw [whole]; exact Nat.lt_succ_of_le (Nat.le_of_ble_eq_true both.2)
      rw [Nat.mod_eq_of_lt inside, full]
      have opened : ∀ b, Nat.ble (x + 1) 255 = b → natAnd (fuel + 1) (x + 1) 255 = if b then x + 1
          else (if (x + 1) % 2 = 1 && 255 % 2 = 1 then 1 else 0) + 2 * natAnd fuel ((x + 1) / 2) (255 / 2) := by
        intro b is; subst is; rfl
      rw [opened true both.2, if_pos rfl]
    | false =>
      have odd : (2 * (2 ^ k - 1) + 1) % 2 = 1 := by rw [Nat.add_comm, Nat.add_mul_mod_self_left]
      have half : (2 * (2 ^ k - 1) + 1) / 2 = 2 ^ k - 1 := by
        rw [Nat.add_comm, Nat.add_mul_div_left _ _ (by decide)]; exact Nat.zero_add _
      rw [mask_step, natAnd_step _ _ _ byte, odd, half, natAnd_mask fuel k (halved small), rest_and_half]
      cases Nat.mod_two_eq_zero_or_one (x + 1) with
      | inl even => rw [even]; rfl
      | inr odd => rw [odd]; rfl

/-- One bit of a word is clear exactly when the word under that bit alone is 0. -/
theorem natAnd_bit : ∀ (fuel : Nat) {x : Nat} (k : Nat), x < 2 ^ fuel → natAnd fuel x (2 ^ k) = if bitSet x k then 2 ^ k else 0
  | 0, x, k, small => by
    have none' : x = 0 := Nat.lt_one_iff.mp small
    subst none'; rw [zero_natAnd, zero_bits]; rfl
  | fuel + 1, 0, k, _ => by rw [zero_natAnd, zero_bits]; rfl
  | fuel + 1, x + 1, 0, _ => by
    have bit : bitSet (x + 1) 0 = Nat.beq ((x + 1) % 2) 1 := by rw [bitSet, Nat.pow_zero, Nat.div_one]
    rw [bit, Nat.pow_zero, natAnd_step fuel x 0 rfl, natAnd_zero]
    cases Nat.mod_two_eq_zero_or_one (x + 1) with
    | inl even => rw [even]; rfl
    | inr odd => rw [odd]; rfl
  | fuel + 1, x + 1, k + 1, small => by
    have next : bitSet (x + 1) (k + 1) = bitSet ((x + 1) / 2) k := by
      rw [bitSet, bitSet, Nat.div_div_eq_div_mul, Nat.pow_succ, Nat.mul_comm (2 ^ k)]
    obtain ⟨n, is⟩ := Nat.exists_eq_succ_of_ne_zero (Nat.ne_of_gt (Nat.pow_pos (n := k) (by decide : 0 < 2)))
    have twice : 2 ^ (k + 1) = (2 * n + 1) + 1 := by rw [Nat.pow_succ, is, Nat.mul_comm]; rfl
    have even : ((2 * n + 1) + 1) % 2 = 0 := by rw [← twice, Nat.pow_succ, Nat.mul_mod_left]
    have half : ((2 * n + 1) + 1) / 2 = 2 ^ k := by rw [← twice, Nat.pow_succ, Nat.mul_div_cancel _ (by decide)]
    have short : Nat.beq ((2 * n + 1) + 1) 255 = false := by
      cases same : Nat.beq ((2 * n + 1) + 1) 255
      · rfl
      · rw [Nat.eq_of_beq_eq_true same] at even; cases even
    rw [next, twice, natAnd_step fuel x _ (by rw [short]; rfl), even, half, natAnd_bit fuel k (halved small), ← twice, Nat.pow_succ]
    have none' : (if decide ((x + 1) % 2 = 1) && decide (0 = 1) then 1 else 0) = 0 := by
      cases decide ((x + 1) % 2 = 1) <;> rfl
    rw [none', Nat.zero_add]
    cases bitSet ((x + 1) / 2) k
    · rfl
    · rw [if_pos rfl, if_pos rfl, Nat.mul_comm]

/-! ### Words -/

theorem nat_is_int {x : Nat} (small : x < 2 ^ 63) : IsInt x := ⟨Int.le_trans (by decide) (Int.natCast_nonneg _), Int.ofNat_lt.mpr small⟩

theorem nat_unsigned {x : Nat} (small : x < 2 ^ 63) : unsigned 64 x = x :=
  (unsigned_reads _).trans (Int.emod_eq_of_lt (Int.natCast_nonneg _) (Int.ofNat_lt.mpr (Nat.lt_trans small (by decide))))

/-- The bits of a 64-bit word, as a number that is not negative. -/
def bitsOf (v : Int) : Nat := (unsigned 64 v).toNat

theorem bitsOf_small (v : Int) : bitsOf v < 2 ^ 64 := by
  have whole : (0 : Int) < ((2 ^ 64 : Nat) : Int) := by decide
  rw [bitsOf, unsigned_reads]
  exact (Int.toNat_lt (Int.emod_nonneg _ (Int.ne_of_gt whole))).mpr (Int.emod_lt_of_pos v whole)

theorem bitsOf_nat {x : Nat} (small : x < 2 ^ 64) : bitsOf x = x := by
  rw [bitsOf, unsigned_reads, Int.emod_eq_of_lt (Int.natCast_nonneg _) (Int.ofNat_lt.mpr small)]; rfl

private theorem bitwise_numbers (bits : Nat) (op : Nat → Nat → Nat) (a b : Nat) : bitwise bits op a b = .ok (op a b : Nat) := rfl

private theorem bitwise_opened (bits : Nat) (op : Nat → Nat → Nat) (a b : Int) (below : a < 0 ∨ b < 0) :
    bitwise bits op a b = .ok (op (unsigned bits a).toNat (unsigned bits b).toNat : Nat) := by
  cases a with
  | negSucc a => cases b <;> rfl
  | ofNat a => cases b with
    | negSucc b => rfl
    | ofNat b => exact below.elim (absurd · (Int.not_lt.mpr (Int.natCast_nonneg _))) (absurd · (Int.not_lt.mpr (Int.natCast_nonneg _)))

/-- A bitwise operation on any two words is one on their bits. -/
theorem bitwise_bits (op : Nat → Nat → Nat) {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    bitwise 64 op a b = .ok (op (bitsOf a) (bitsOf b) : Nat) := by
  cases Int.decLt a 0 with
  | isTrue below => exact bitwise_opened 64 op a b (.inl below)
  | isFalse up => cases Int.decLt b 0 with
    | isTrue below => exact bitwise_opened 64 op a b (.inr below)
    | isFalse high =>
      obtain ⟨x, rfl⟩ := Int.eq_ofNat_of_zero_le (Int.not_lt.mp up)
      obtain ⟨y, rfl⟩ := Int.eq_ofNat_of_zero_le (Int.not_lt.mp high)
      rw [bitsOf_nat (Nat.lt_trans (Int.ofNat_lt.mp ha.2) (by decide)), bitsOf_nat (Nat.lt_trans (Int.ofNat_lt.mp hb.2) (by decide))]
      exact bitwise_numbers 64 op x y

theorem and_bits {a b : Int} (ha : IsInt a) (hb : IsInt b) :
    binary .and 64 (.int a) (.int b) = .ok (.int (wrap 64 (natAnd 64 (bitsOf a) (bitsOf b) : Nat))) := by
  have opened : ∀ r, bitwise 64 (natAnd 64) a b = r →
      binary .and 64 (.int a) (.int b) = r.bind fun exact => .ok (.int (wrap 64 exact)) := by
    intro r is; subst is; rfl
  exact opened _ (bitwise_bits _ ha hb)

/-! ### What the instructions answer -/

theorem shifted {x : Nat} (k : Nat) (small : x < 2 ^ 63) (short : k < 64) :
    binary .lshr 64 (.int x) (.int k) = .ok (.int (x / 2 ^ k : Nat)) := by
  have opened : ∀ r, logicalShr 64 x k = r →
      binary .lshr 64 (.int x) (.int k) = r.bind fun exact => .ok (.int (wrap 64 exact)) := by
    intro r is; subst is; rfl
  refine (opened (.ok (x / 2 ^ k : Nat)) ?_).trans ?_
  · unfold logicalShr
    rw [if_neg (by decide), nat_unsigned small, nat_unsigned (Nat.lt_trans short (by decide))]
    have inside : (intLt (k : Int) 0 || intLe (Int.ofNat 64) (k : Int)) = false := by
      rw [intLt_false (Int.not_lt.mpr (Int.natCast_nonneg _)), Bool.false_or]
      cases long : intLe (Int.ofNat 64) (k : Int)
      · rfl
      · exact absurd (Int.ofNat_le.mp ((intLe_iff _ _).mp long)) (Nat.not_le.mpr short)
    dsimp only
    rw [inside, if_neg (by decide)]
    show Except.ok (Int.ofNat (quotientAt 64 x (2 ^ k))) = _
    rw [quotientAt_eq_div _ _ _ (Nat.pow_pos (by decide))]; rfl
  · show Except.ok (Val.int (wrap 64 _)) = _
    rw [kept (nat_is_int (Nat.lt_of_le_of_lt (Nat.div_le_self _ _) small))]

/-- The lowest `k` bits of any word. -/
theorem masked_word {v : Int} (k : Nat) (is : IsInt v) (short : k < 63) :
    binary .and 64 (.int v) (.int (2 ^ k - 1 : Nat)) = .ok (.int (bitsOf v % 2 ^ k : Nat)) := by
  have power : 2 ^ k < 2 ^ 63 := powers_grow short
  have mask_small : 2 ^ k - 1 < 2 ^ 63 := Nat.lt_of_le_of_lt (Nat.sub_le _ _) power
  rw [and_bits is (nat_is_int mask_small), bitsOf_nat (Nat.lt_trans mask_small (by decide)), natAnd_mask 64 k (bitsOf_small v),
    kept (nat_is_int (Nat.lt_trans (Nat.mod_lt _ (Nat.pow_pos (by decide))) power))]

theorem masked {x : Nat} (k : Nat) (small : x < 2 ^ 63) (short : k < 63) :
    binary .and 64 (.int x) (.int (2 ^ k - 1 : Nat)) = .ok (.int (x % 2 ^ k : Nat)) := by
  rw [masked_word k (nat_is_int small) short, bitsOf_nat (Nat.lt_trans small (by decide))]

/-- The word with bit `k` alone. -/
def bitWord (k : Nat) : Int := wrap 64 (2 ^ k : Nat)

private theorem bit_word_is_int (k : Nat) : IsInt (bitWord k) := wrap_range 64 (by decide) ((2 ^ k : Nat) : Int)

private theorem bits_of_bit {k : Nat} (short : k < 64) : bitsOf (bitWord k) = 2 ^ k := by
  have small : 2 ^ k < 2 ^ 64 := powers_grow short
  rw [bitsOf, unsigned_reads, bitWord, wrap_opened 64 (by decide), Int.emod_eq_of_lt (Int.natCast_nonneg _) (Int.ofNat_lt.mpr small)]
  split
  · exact bitsOf_nat small
  · rw [Int.sub_emod_right, Int.emod_eq_of_lt (Int.natCast_nonneg _) (Int.ofNat_lt.mpr small)]; rfl

theorem bit_word {k : Nat} (short : k < 64) : noWrap .shl false true 64 (.int 1) (.int k) = .ok (.int (bitWord k)) := by
  have place : unsigned 64 k = k := nat_unsigned (Nat.lt_trans short (by decide))
  have low : intLe 0 (k : Int) = true := (intLe_iff _ _).mpr (Int.natCast_nonneg _)
  have high : intLt (k : Int) 64 = true := (intLt_iff _ _).mpr (Int.ofNat_lt.mpr short)
  have one : (1 : Int) * ((2 ^ (k : Int).toNat : Nat) : Int) = (2 ^ k : Nat) := Int.one_mul _
  have fits : fitsUnsigned 64 (2 ^ k : Nat) = true := by
    rw [fitsUnsigned, (intLe_iff _ _).mpr (Int.natCast_nonneg _), (intLt_iff _ (Int.ofNat (2 ^ 64))).mpr (Int.ofNat_lt.mpr (powers_grow short))]; rfl
  have kept' : keeps .shl 64 fitsUnsigned (unsigned 64 1) (unsigned 64 k) = true := by
    have opened : ∀ a b, keeps .shl 64 fitsUnsigned a b = (intLe 0 b && intLt b 64 && fitsUnsigned 64 (a * (2 ^ b.toNat : Nat))) := fun _ _ => rfl
    rw [opened, place, show unsigned 64 1 = 1 by kernel_rfl, one, low, high, fits]; rfl
  have shift : shiftLeftBits 64 1 k = .ok (2 ^ k : Nat) := by
    have within : intLe (Int.ofNat 64) (k : Int) = false := by
      cases past : intLe (Int.ofNat 64) (k : Int)
      · rfl
      · exact absurd (Int.ofNat_le.mp ((intLe_iff _ _).mp past)) (Nat.not_le.mpr short)
    unfold shiftLeftBits
    rw [if_neg (by decide), place]
    dsimp only
    rw [intLt_false (Int.not_lt.mpr (Int.natCast_nonneg _)), within, if_neg (by decide),
      show wrap 64 1 = 1 by kernel_rfl, one]
  have opened : ∀ fits r, keeps .shl 64 fitsUnsigned (unsigned 64 1) (unsigned 64 k) = fits → shiftLeftBits 64 1 k = r →
      noWrap .shl false true 64 (.int 1) (.int k) = if true && fits then r.bind fun exact => .ok (.int (wrap 64 exact)) else .error .poison := by
    intro fits r is it; subst is; subst it; rfl
  exact (opened _ _ kept' shift).trans rfl

/-- A word under one bit: 0 exactly when the bit is clear. -/
theorem one_bit {k : Nat} {w : Int} (is : IsInt w) (short : k < 64) :
    binary .and 64 (.int w) (.int (bitWord k)) = .ok (.int (if bitSet (bitsOf w) k then bitWord k else 0)) := by
  rw [and_bits is (bit_word_is_int k), bits_of_bit short, natAnd_bit 64 k (bitsOf_small w)]
  cases bitSet (bitsOf w) k
  · rfl
  · rw [if_pos rfl, if_pos rfl, bitWord]

/-- The comparison of that word with 0. -/
theorem bit_clear {k : Nat} (b : Bool) (short : k < 64) :
    intEq (asSigned 64 (if b then bitWord k else 0)) (asSigned 64 0) = !b := by
  cases b
  · rfl
  · rw [if_pos rfl, show asSigned 64 (bitWord k) = bitWord k from kept (bit_word_is_int k)]
    cases same : intEq (bitWord k) (asSigned 64 0)
    · rfl
    · have zero : 2 ^ k = 0 := by rw [← bits_of_bit short, (intEq_iff _ _).mp same]; rfl
      exact absurd zero (Nat.ne_of_gt (Nat.pow_pos (by decide)))

theorem subtracted {x y : Int} (hx : IsInt x) (hy : IsInt y) (difference : IsInt (x - y)) :
    noWrap .sub true false 64 (.int x) (.int y) = .ok (.int (x - y)) := by
  have opened : ∀ fits, fitsSigned 64 (signedSubFast 65 (asSigned 64 x) (asSigned 64 y)) = fits →
      noWrap .sub true false 64 (.int x) (.int y) =
        if fits && true then .ok (.int (wrap 64 (signedSubFast 65 x y))) else .error .poison := by
    intro fits is; subst is; rfl
  rw [opened true ?_, signedSubFast_eq_sub, kept difference]
  · rfl
  · rw [show asSigned 64 x = x from kept hx, show asSigned 64 y = y from kept hy, signedSubFast_eq_sub, fits_iff,
      decide_eq_true difference]

/-! ### Addresses -/

theorem getBlk_past : ∀ (mem : Mem) (b : Nat), mem.length ≤ b → getBlk mem b = none
  | [], _, _ => rfl
  | _ :: _, 0, past => absurd past (Nat.not_succ_le_zero _)
  | _ :: rest, b + 1, past => getBlk_past rest b (Nat.le_of_succ_le_succ past)

/-- A number past every global that the state holds is looked up among the placed allocations. -/
theorem globalAt_past {mem : Mem} {n : Nat} (past : (mem.length + 1) * 65536 ≤ n) : globalAt mem n = placedAt mem 0 n := by
  have which : mem.length + 1 ≤ n / 65536 := (Nat.le_div_iff_mul_le (by decide)).mpr past
  have none' : moduleGlobalAt mem n = none := by
    show moduleGlobalAt mem (.ofNat n) = none
    unfold moduleGlobalAt
    dsimp only
    rw [forceNat_eq, quotientAt_eq_div _ _ _ (by decide)]
    revert which
    cases n / 65536 with
    | zero => intro no; exact absurd no (Nat.not_succ_le_zero _)
    | succ g => intro which; dsimp only; rw [getBlk_past mem g (Nat.le_of_succ_le_succ which)]
  unfold globalAt
  rw [none']

/-- How far slot `x` of an array is from its start. -/
theorem slot_offset (count x : Nat) (elem : Ty) : gepOffset (.array count elem) [.int x] = some (x * elem.size) := by
  unfold gepOffset
  rw [intLt_false (Int.not_lt.mpr (Int.natCast_nonneg _)), if_neg (by decide),
    show gepOffset elem [] = some 0 from by cases elem <;> rfl]
  rfl

theorem slot_of_number (count g x : Nat) (elem : Ty) :
    gep (.array count elem) (.int g) [.int 0, .int x] = .ok (.int (g + x * elem.size : Nat)) := by
  have opened : ∀ o, gepOffset (.array count elem) [.int x] = some o →
      gep (.array count elem) (.int g) [.int 0, .int x] = forceInt ((g : Int) + ((0 + o : Nat) : Int)) fun address => .ok (.int address) := by
    intro o is; unfold gep; dsimp only; rw [is]; rfl
  rw [opened _ (slot_offset ..), forceInt_eq, Nat.zero_add]; rfl

theorem slot_of_block (count b x : Nat) (elem : Ty) :
    gep (.array count elem) (.ptr b 0) [.int 0, .int x] = .ok (.ptr b (x * elem.size)) := by
  have opened : ∀ o, gepOffset (.array count elem) [.int x] = some o →
      gep (.array count elem) (.ptr b 0) [.int 0, .int x] = forceNat (0 + 0 + o) fun address => .ok (.ptr b address) := by
    intro o is; unfold gep; dsimp only; rw [is]; rfl
  rw [opened _ (slot_offset ..), forceNat_eq, Nat.zero_add]

section Steps
variable {callFn : CallFn} {fuel dst : Nat} {env : Env} {st st' : St}

theorem loads {ty : Ty} {pointer : Nat} {p v : Val} (at' : evalOp env pointer = .ok p) (found : loadAt ty p st = .ok (v, st')) :
    execInstr callFn fuel env (.load dst ty pointer) st = .ok ((dst, v) :: env, st') := by
  dsimp only [execInstr, Bind.bind, liftM, monadLift, MonadLift.monadLift]
  rw [at']
  dsimp only [Pure.pure]
  rw [found]

theorem stores {ty : Ty} {value pointer : Nat} {p v : Val} (what : evalOp env value = .ok v) (at' : evalOp env pointer = .ok p)
    (done : storeAt ty v p st = .ok ((), st')) :
    execInstr callFn fuel env (.store ty value pointer) st = .ok (env, st') := by
  dsimp only [execInstr, Bind.bind, liftM, monadLift, MonadLift.monadLift]
  rw [what, at']
  dsimp only [Pure.pure]
  rw [done]

theorem calls {to : Option Nat} {index : Nat} {args : List Nat} {values : List Val} {v : Val}
    (given : evalAll env args = .ok values) (ran : callFn index values st = .ok (v, st')) :
    execInstr callFn fuel env (.call to (.fn index) args) st = .ok (answered env v to, st') := by
  dsimp only [execInstr, execCall, Bind.bind, liftM, monadLift, MonadLift.monadLift]
  rw [given]
  dsimp only [Pure.pure]
  rw [ran]

/-- The address of slot `x` of a global array. -/
theorem slot_of_global {count base z i : Nat} (g x : Nat) (at' : evalOp env base = .ok (.int g)) (zero : evalOp env z = .ok (.int 0))
    (index : evalOp env i = .ok (.int x)) (inside : x ≤ count) :
    execInstr callFn fuel env (.gepInGlobal dst (.array count .ptr) (.array count .ptr) base [.reg z, .reg i]) st =
      .ok ((dst, .int (g + x * 8 : Nat)) :: env, st) := by
  have computed : execPure env (.gepInGlobal dst (.array count .ptr) (.array count .ptr) base [.reg z, .reg i]) =
      .ok ((dst, .int (g + x * 8 : Nat)) :: env) := by
    show bound env dst (evalOp env base >>= fun start => offsetOf env (.array count .ptr) base [.reg z, .reg i] >>= insideGlobal _ start) = _
    have offset : offsetOf env (.array count .ptr) base [.reg z, .reg i] = .ok (.int (g + x * 8 : Nat)) := by
      unfold offsetOf evalIndices evalIndices evalIndices
      rw [at', zero, index]
      exact slot_of_number count g x .ptr
    rw [offset, at']
    show bound env dst (insideGlobal (.array count .ptr) (.int g) (.int (g + x * 8 : Nat))) = _
    have low : intLe (g : Int) ((g + x * 8 : Nat) : Int) = true := (intLe_iff _ _).mpr (Int.ofNat_le.mpr (Nat.le_add_right _ _))
    have high : intLe ((g + x * 8 : Nat) : Int) ((g : Int) + ((count * 8 : Nat) : Int)) = true :=
      (intLe_iff _ _).mpr (Int.ofNat_le.mpr (Nat.add_le_add_left (Nat.mul_le_mul_right 8 inside) g))
    have opened : insideGlobal (.array count .ptr) (.int g) (.int (g + x * 8 : Nat)) =
        if intLe (g : Int) ((g + x * 8 : Nat) : Int) && intLe ((g + x * 8 : Nat) : Int) ((g : Int) + ((count * 8 : Nat) : Int)) then
          .ok (.int (g + x * 8 : Nat)) else .error .poison := rfl
    rw [opened, low, high]; rfl
  rw [execInstr_computes _ _ _ _ rfl, computed]; rfl

/-- The address of word `x` of an array of words that is one allocation. -/
theorem word_of_block {count base z i b : Nat} {blk : Blk} (x : Nat) (at' : evalOp env base = .ok (.ptr b 0))
    (zero : evalOp env z = .ok (.int 0)) (index : evalOp env i = .ok (.int x)) (found : getBlk st.mem b = some blk) (inside : x * 8 ≤ blk.size) :
    execInstr callFn fuel env (.gepInbounds dst (.array count (.int 64)) base [.reg z, .reg i]) st =
      .ok ((dst, .ptr b (x * 8)) :: env, st) := by
  have offset : offsetOf env (.array count (.int 64)) base [.reg z, .reg i] = .ok (.ptr b (x * 8)) := by
    unfold offsetOf evalIndices evalIndices evalIndices
    rw [at', zero, index]
    exact slot_of_block count b x (.int 64)
  dsimp only [execInstr, Bind.bind, liftM, monadLift, MonadLift.monadLift]
  rw [at', offset]
  dsimp only [Pure.pure, stayInside, Bind.bind, currentMem]
  rw [found]
  dsimp only
  rw [show Nat.ble (x * 8) blk.size = true from Nat.ble_eq_true_of_le inside,
    show Nat.ble 0 blk.size = true from Nat.ble_eq_true_of_le (Nat.zero_le _)]
  rfl

/-- The address `k` bytes before `start + k`, in the same allocation. -/
theorem bytes_before {base i : Nat} (start k : Nat) (at' : evalOp env base = .ok (.int (start + k : Nat)))
    (index : evalOp env i = .ok (.int (Int.negOfNat k))) (some' : 0 < k) (small : start + k < 2 ^ 63)
    (inside : sameAllocation st.mem (start + k : Nat) start = true) :
    execInstr callFn fuel env (.gepInbounds dst (.int 8) base [.reg i]) st = .ok ((dst, .int start) :: env, st) := by
  cases k with
  | zero => exact absurd some' (Nat.lt_irrefl 0)
  | succ k =>
    have offset : offsetOf env (.int 8) base [.reg i] = .ok (.int start) := by
      unfold offsetOf evalIndices evalIndices
      rw [at', index]
      show forceInt (wrap 64 (((start + (k + 1) : Nat) : Int) - (((k + 1) * 1 : Nat) : Int))) (fun address => Except.ok (Val.int address)) = _
      rw [forceInt_eq, Nat.mul_one, Int.natCast_add, Int.add_sub_cancel,
        kept (nat_is_int (Nat.lt_of_le_of_lt (Nat.le_add_right _ _) small))]
    dsimp only [execInstr, Bind.bind, liftM, monadLift, MonadLift.monadLift]
    rw [at', offset]
    dsimp only [Pure.pure, stayInside, Bind.bind, currentMem]
    rw [inside, Bool.or_true]
    rfl

end Steps

/-- A load through an address that is a number, once it is known what it names. -/
theorem loadAt_number {ty : Ty} {n : Int} {s : St} {b off : Nat} (found : globalAt s.mem n = some (b, off)) :
    loadAt ty (.int n) s = loadFrom ty b off s := by
  dsimp only [loadAt, Bind.bind, currentMem]
  rw [found]

theorem storeAt_number {ty : Ty} {v : Val} {n : Int} {s : St} {b off : Nat} (found : globalAt s.mem n = some (b, off)) :
    storeAt ty v (.int n) s = storeInto ty v b off s := by
  dsimp only [storeAt, Bind.bind, currentMem]
  rw [found]

private theorem global_named {mem : Mem} {g n y : Nat} {blk : Blk} (found : getBlk mem g = some blk) (kind : blk.obj = .global)
    (which : n / 65536 = g + 1) (into : n - (g + 1) * 65536 = y) : globalAt mem n = some (g, y) := by
  have named : moduleGlobalAt mem n = some (g, y) := by
    show moduleGlobalAt mem (.ofNat n) = _
    unfold moduleGlobalAt
    dsimp only
    rw [forceNat_eq, quotientAt_eq_div _ _ _ (by decide), which]
    dsimp only
    rw [found]
    dsimp only
    rw [kind]
    dsimp only
    rw [into]
  unfold globalAt
  rw [named]

/-- An address inside the global numbered `g + 1`. -/
theorem globalAt_inside {mem : Mem} {g y : Nat} {blk : Blk} (found : getBlk mem g = some blk) (kind : blk.obj = .global) (small : y < 65536) :
    globalAt mem ((g + 1) * 65536 + y : Nat) = some (g, y) :=
  global_named found kind (by rw [Nat.add_comm, Nat.add_mul_div_right _ _ (by decide), Nat.div_eq_of_lt small, Nat.zero_add])
    (Nat.add_sub_cancel_left _ _)

theorem setBlk_same : ∀ {mem : Mem} {b : Nat} {blk : Blk}, getBlk mem b = some blk → setBlk mem b blk = mem
  | [], _, _, no => nomatch no
  | _ :: _, 0, _, is => by cases is; rfl
  | _ :: _, _ + 1, _, is => congrArg (_ :: ·) (setBlk_same (by exact is))

/-- A state after one more look at allocation `b`. -/
def lookedAt (s : St) (b : Nat) : St := { s with log := (b, .read b) :: s.log }

/-- A load of the one word that an allocation is known to hold at `off`. -/
theorem loadFrom_only {ty : Ty} {s : St} {b off : Nat} {blk : Blk} {v : Val} (found : getBlk s.mem b = some blk) (live : blk.live = true)
    (kind : blk.obj = .raw ∨ blk.obj = .global) (cells : blk.cells = [(off, v)]) (widths : blk.widths = []) (inside : off + ty.size ≤ blk.size) :
    loadFrom ty b off s = .ok (v, lookedAt s b) := by
  have raw : loadFrom ty b off s = loadRawCell ty b off blk s := by
    dsimp only [loadFrom, Bind.bind, liveBlk]
    rw [found]
    dsimp only
    rw [live, if_pos rfl]
    dsimp only
    cases kind with
    | inl is => rw [is]
    | inr is => rw [is]
  have here : lookupReg off blk.cells = some v := by
    rw [cells]; unfold lookupReg; rw [show Nat.beq off off = true from Nat.beq_refl off]
  rw [raw]
  unfold loadRawCell
  rw [Nat.ble_eq_true_of_le inside, if_pos rfl, here, widths]
  dsimp only [lookupWidth]
  rw [if_pos rfl]
  have same := setBlk_same found
  obtain ⟨mem, log, emptyList, rodata, room⟩ := s
  obtain ⟨alive, heap, size, layout, cells', obj, rc, immortal, widths'⟩ := blk
  cases live
  dsimp only [Bind.bind, touch] at found same ⊢
  rw [found]
  dsimp only
  rw [if_pos rfl]
  dsimp only [Pure.pure, lookedAt]
  rw [same]

end LlvmSubset.Placed
