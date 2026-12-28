/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-EXEC] What one operation answers: arithmetic on words, conversions,
   comparisons and address offsets, with no memory and no registers. LlvmTable.lean
   compares these answers with LLVM's own, case by case ([IR-LEAN-DIFFERENTIAL]).

   [IR-LEAN-POISON] LLVM may attach promises to an instruction: that a sum does
   not wrap (`nsw`, `nuw`), that an address stays in its allocation (`inbounds`),
   that two operands have the same sign (`samesign`), that a loaded word lies in
   a range (`!range`). When one does not hold, LLVM's answer is poison: the
   program may still compute it and drop it, but one that branches on it or
   uses it as an address may do anything. Here `.error .poison` is that answer. -/
import LlvmSubset.StringRuntime
import LlvmSubset.Float64
namespace LlvmSubset

/-- An integer brought back into `bits` bits, two's complement.
    In-range values return directly via `Nat.pow` + `Nat.ble` (both natively
    accelerated in Osprey's proof kernel), avoiding `Int.bmod` unless wrapping. -/
def wrap (bits : Nat) (v : Int) : Int :=
  if Nat.beq bits 1 then parityFast v
  else
    forceNat (2 ^ (bits - 1)) fun half =>
      if intLe (Int.negOfNat half) v && intLt v (Int.ofNat half) then v
      else fastBmod bits v

private theorem halves (bits : Nat) (wide : 2 ≤ bits) :
    ((2 ^ bits : Nat) : Int) = ((2 ^ (bits - 1) : Nat) : Int) + ((2 ^ (bits - 1) : Nat) : Int) ∧
      (((2 ^ bits : Nat) : Int) + 1) / 2 = ((2 ^ (bits - 1) : Nat) : Int) := by
  have twice : 2 ^ bits = 2 * 2 ^ (bits - 1) := by
    rw [Nat.mul_comm, ← Nat.pow_succ]
    exact congrArg (2 ^ ·) (Nat.sub_add_cancel (Nat.le_of_lt wide)).symm
  rw [twice]
  refine ⟨congrArg Int.ofNat (Nat.two_mul _), ?_⟩
  rw [Int.natCast_mul, Int.add_comm]
  exact (Int.add_mul_ediv_left 1 _ (by decide)).trans (Int.zero_add _)

/-- The balanced remainder by `2 ^ bits`, from the plain one. -/
private theorem bmod_opened (bits : Nat) (wide : 2 ≤ bits) (v : Int) :
    Int.bmod v (2 ^ bits) =
      if v % ((2 ^ bits : Nat) : Int) < ((2 ^ (bits - 1) : Nat) : Int) then v % ((2 ^ bits : Nat) : Int)
      else v % ((2 ^ bits : Nat) : Int) - ((2 ^ bits : Nat) : Int) := by
  rw [← (halves bits wide).2]; rfl

/-- A number that is already a word is its own balanced remainder. -/
private theorem bmod_kept (bits : Nat) (wide : 2 ≤ bits) (v : Int)
    (low : -((2 ^ (bits - 1) : Nat) : Int) ≤ v) (high : v < ((2 ^ (bits - 1) : Nat) : Int)) : Int.bmod v (2 ^ bits) = v := by
  have twice := (halves bits wide).1
  have some' : (0 : Int) ≤ ((2 ^ (bits - 1) : Nat) : Int) := Int.natCast_nonneg _
  rw [bmod_opened bits wide, twice]
  generalize ((2 ^ (bits - 1) : Nat) : Int) = half at low high some'
  cases Int.lt_or_le v 0 with
  | inr positive =>
    have small : v < half + half := Int.lt_of_lt_of_le high (Int.le_add_of_nonneg_right some')
    rw [Int.emod_eq_of_lt positive small, if_pos high]
  | inl negative =>
    have up : half ≤ v + (half + half) := by
      have := Int.add_le_add_right low (half + half)
      rwa [← Int.add_assoc (-half), Int.add_left_neg, Int.zero_add] at this
    have small : v + (half + half) < half + half := by
      have := Int.add_lt_add_right negative (half + half)
      rwa [Int.zero_add] at this
    rw [← Int.add_emod_right v (half + half), Int.emod_eq_of_lt (Int.le_trans some' up) small,
      if_neg (Int.not_lt.mpr up), Int.add_sub_cancel]

private theorem bmod_range (bits : Nat) (wide : 2 ≤ bits) (v : Int) :
    -((2 ^ (bits - 1) : Nat) : Int) ≤ Int.bmod v (2 ^ bits) ∧ Int.bmod v (2 ^ bits) < ((2 ^ (bits - 1) : Nat) : Int) := by
  have twice := (halves bits wide).1
  have some' : (0 : Int) ≤ ((2 ^ (bits - 1) : Nat) : Int) := Int.natCast_nonneg _
  have whole : (0 : Int) < ((2 ^ bits : Nat) : Int) := Int.ofNat_lt.mpr (Nat.pow_pos (by decide))
  have above := Int.emod_nonneg v (Int.ne_of_gt whole)
  have under := Int.emod_lt_of_pos v whole
  rw [bmod_opened bits wide]
  split
  · rename_i small
    exact ⟨Int.le_trans (Int.neg_nonpos_of_nonneg some') above, small⟩
  · rename_i big
    refine ⟨?_, Int.lt_of_lt_of_le (Int.sub_neg_of_lt under) some'⟩
    have := Int.sub_le_sub_right (Int.not_lt.mp big) ((2 ^ bits : Nat) : Int)
    refine Int.le_trans (Int.le_of_eq ?_) this
    rw [twice, ← Int.sub_sub, Int.sub_self, Int.zero_sub]

/-- `wrap` is two's complement: the balanced remainder by `2 ^ bits`. A single
    bit is the exception, because the model writes an `i1` as 0 or 1. -/
theorem wrap_eq_bmod (bits : Nat) (wide : 2 ≤ bits) (v : Int) : wrap bits v = Int.bmod v (2 ^ bits) := by
  have notOne : Nat.beq bits 1 = false := by
    cases h : Nat.beq bits 1 with
    | false => rfl
    | true => exact absurd (Nat.eq_of_beq_eq_true h ▸ wide) (by decide)
  unfold wrap
  rw [notOne, forceNat_eq, fastBmod_eq_bmod bits (Nat.le_of_lt wide)]
  cases inside : intLe (Int.negOfNat (2 ^ (bits - 1))) v && intLt v (Int.ofNat (2 ^ (bits - 1))) with
  | false => rfl
  | true =>
    have both := (Bool.and_eq_true _ _).mp inside
    have low := (intLe_iff _ _).mp both.1
    rw [Int.negOfNat_eq] at low
    exact (bmod_kept bits wide v low ((intLt_iff _ _).mp both.2)).symm

/-- The signed reading of a word, from its unsigned one. -/
theorem wrap_opened (bits : Nat) (wide : 2 ≤ bits) (v : Int) :
    wrap bits v =
      if v % ((2 ^ bits : Nat) : Int) < ((2 ^ (bits - 1) : Nat) : Int) then v % ((2 ^ bits : Nat) : Int)
      else v % ((2 ^ bits : Nat) : Int) - ((2 ^ bits : Nat) : Int) :=
  (wrap_eq_bmod bits wide v).trans (bmod_opened bits wide v)

/-- A wrapped word always lies in its signed range. -/
theorem wrap_range (bits : Nat) (wide : 2 ≤ bits) (v : Int) :
    Int.negOfNat (2 ^ (bits - 1)) ≤ wrap bits v ∧ wrap bits v < Int.ofNat (2 ^ (bits - 1)) := by
  rw [wrap_eq_bmod bits wide, Int.negOfNat_eq]
  exact bmod_range bits wide v

/-- The same bits read as an unsigned number (`i1` normalizes to `0` or `1`). -/
def unsigned (bits : Nat) (v : Int) : Int :=
  if Nat.beq bits 1 then parityFast v else v % (2 ^ bits : Nat)

def Ty.bits : Ty → Nat
  | .int bits => bits
  | _ => 64

/-- Offset the indices after the first add, walking into `ty`. -/
def gepOffset : Ty → List Val → Option Nat
  | _, [] => some 0
  | .struct fields, .int index :: rest =>
    if intLt index 0 then none else
    match fieldOffset fields index.toNat 0 with
    | some (offset, field) => (offset + ·) <$> gepOffset field rest
    | none => none
  | .array _ elem, .int index :: rest =>
    if intLt index 0 then none else (index.toNat * elem.size + ·) <$> gepOffset elem rest
  | _, _ => none

/-- `getelementptr` without `inbounds` is address arithmetic: it is never poison in LLVM. A first index
    may step back (a list cursor is `base - start`). On a number the answer wraps at 64 bits, as LLVM's
    does. In a block the step must not leave the front: the model has no address before a block, so it
    faults there, which is stricter than LLVM. Past the end an address may be made and not used: a load
    or store there faults. A step back followed by further indices is not modelled and faults. -/
def gep (ty : Ty) (base : Val) : List Val → Except Fault Val
  | .int first :: rest =>
    match intLt first 0, rest, base with
    | true, [], .ptr b off =>
      let back := (-first).toNat * ty.size
      if Nat.ble back off then forceNat (off - back) fun addr => .ok (.ptr b addr) else .error .outOfBounds
    | true, [], .int n =>
      forceInt (wrap 64 (n - ((-first).toNat * ty.size : Nat))) fun addr => .ok (.int addr)
    | true, _, _ => .error .outOfBounds
    | false, _, _ =>
    let step := if intEq first 0 then 0 else first.toNat * ty.size
    match gepOffset ty rest, base with
    | some offset, .ptr b off =>
      forceNat (off + step + offset) fun addr => .ok (.ptr b addr)
    | some offset, .int n =>
      forceInt (n + (step + offset : Nat)) fun addr => .ok (.int addr)
    | some _, .pair _ _ => .error .unsupported
    | some _, .poison => .error .poison
    | none, _ => .error .unsupported
  | _ => .error .unsupported

/- Checks on the step back that must keep holding: the model may not let a read reach before a block. -/
example (b : Nat) : gep (.int 64) (.ptr b 16) [.int (-2)] = .ok (.ptr b 0) := by rfl
example (b : Nat) : gep (.int 64) (.ptr b 16) [.int (-3)] = .error .outOfBounds := by rfl
example (b : Nat) : gep (.int 64) (.ptr b 0) [.int (-1)] = .error .outOfBounds := by rfl
example (b : Nat) : gep (.struct [.int 64, .int 64]) (.ptr b 64) [.int (-1), .int 1] = .error .outOfBounds := by rfl

/-- `v` in another width. An address has 64 bits, so a narrower number is
    extended with zeros to become one, and an address to become a wider number. -/
def castInt (op : CastOp) (source target : Ty) (v : Int) : Int :=
  match op with
  | .zext => unsigned source.bits v
  | .sext => if Nat.beq source.bits 1 then -(wrap 1 v) else wrap source.bits v
  | .trunc => wrap target.bits v
  | .bitcast => v
  | .ptrtoint => if Nat.beq target.bits 64 then v else wrap target.bits (unsigned 64 v)
  | .inttoptr => if Nat.beq source.bits 64 then v else wrap 64 (unsigned source.bits v)

/-- Whether an address survives the conversion: only a 64-bit word can hold one. -/
def keepsAddress (op : CastOp) (source target : Ty) : Bool :=
  match op with
  | .bitcast => true
  | .ptrtoint => Nat.beq target.bits 64
  | .inttoptr => Nat.beq source.bits 64
  | _ => false

def cast (op : CastOp) (source target : Ty) : Val → Except Fault Val
  | .int v => .ok (.int (castInt op source target v))
  | .poison => .error .poison
  | pointer => if keepsAddress op source target then .ok pointer else .error .unsupported

/-- Structural bitwise operations on `Nat` (fuel-bounded, zero `WellFounded.fix`)
    so Osprey's proof kernel reduces `and`/`or`/`xor` cleanly without `Acc.rec`. -/
def natAnd : Nat → Nat → Nat → Nat
  | 0, _, _ => 0
  | _, 0, _ => 0
  | _, _, 0 => 0
  | fuel + 1, a, b =>
    if Nat.beq b 255 && Nat.ble a 255 then a
    else (if a % 2 = 1 && b % 2 = 1 then 1 else 0) + 2 * natAnd fuel (a / 2) (b / 2)

def natOr : Nat → Nat → Nat → Nat
  | 0, _, _ => 0
  | _, 0, b => b
  | _, a, 0 => a
  | fuel + 1, a, b =>
    (if a % 2 = 1 || b % 2 = 1 then 1 else 0) + 2 * natOr fuel (a / 2) (b / 2)

def natXor : Nat → Nat → Nat → Nat
  | 0, _, _ => 0
  | _, 0, b => b
  | _, a, 0 => a
  | fuel + 1, a, b =>
    (if (a % 2 = 1) != (b % 2 = 1) then 1 else 0) + 2 * natXor fuel (a / 2) (b / 2)

/-- How many bits `natAnd`, `natOr` and `natXor` go through for a word: all of
    them. The number is the same for every word a register holds. -/
def bitCount (bits : Nat) : Nat := if Nat.ble bits 64 then 64 else bits

/-- `op` on the bits of two words. Two that are not negative are their own bits. -/
def bitwise (bits : Nat) (op : Nat → Nat → Nat) (a b : Int) : Except Fault Int :=
  match a, b with
  | .ofNat x, .ofNat y => .ok (op x y : Nat)
  | a, b => .ok (op (unsigned bits a).toNat (unsigned bits b).toNat : Nat)

/-- Interpret `v` as a signed `bits`-bit two's-complement integer. -/
def asSigned (bits : Nat) (v : Int) : Int :=
  if Nat.beq bits 1 then -(wrap bits v) else wrap bits v

/-- Any negative `i32` (`-2^31 ≤ Int.negSucc k ≤ -1`) is unchanged by `asSigned 32`. -/
theorem asSigned_32_negSucc (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    asSigned (Ty.int 32).bits (Int.negSucc k) = Int.negSucc k := by
  change (if Nat.ble k 2147483647 && true then Int.negSucc k else fastBmod 32 (Int.negSucc k)) = Int.negSucc k
  rw [hk]; rfl

/-- A word in the signed 64-bit range is unchanged by wrapping. -/
theorem wrap_64_kept (v : Int) (low : Int.negOfNat (2 ^ 63) ≤ v) (high : v < Int.ofNat (2 ^ 63)) :
    wrap 64 v = v := by
  change (forceNat (2 ^ 63) fun half =>
    if intLe (Int.negOfNat half) v && intLt v (Int.ofNat half) then v else fastBmod 64 v) = v
  rw [forceNat_eq, (intLe_iff _ _).mpr low, (intLt_iff _ _).mpr high]
  rfl

/-- A word that is not negative when read signed is the same number read unsigned. -/
theorem unsigned_of_signed (v : Int) (h : 0 ≤ asSigned 64 v) :
    unsigned 64 v = asSigned 64 v := by
  change v % ((2 ^ 64 : Nat) : Int) = wrap 64 v
  have h' : 0 ≤ wrap 64 v := h
  rw [wrap_opened 64 (by decide)] at h' ⊢
  split
  · rfl
  · rename_i big
    rw [if_neg big] at h'
    have under := Int.emod_lt_of_pos v (show (0 : Int) < ((2 ^ 64 : Nat) : Int) by decide)
    exact absurd h' (Int.not_le.mpr (Int.sub_neg_of_lt under))

/-- A plain signed division faults if LLVM leaves the operation undefined. -/
def signedDivide (bits : Nat) (lhs rhs : Int) : Except Fault Int :=
  if Nat.beq bits 0 then .error .unsupported
  else
    forceInt (asSigned bits lhs) fun a =>
      forceInt (asSigned bits rhs) fun b =>
        if intEq b 0 || (intEq a (Int.negOfNat (2 ^ (bits - 1))) && intEq b (-1)) then
          .error .undefinedDivision
        else .ok (truncatedQuotient bits a b)

/-- Signed remainder (`srem`): faults on zero divisor OR `INT_MIN % -1` (both are LLVM UB). -/
def signedRem (bits : Nat) (lhs rhs : Int) : Except Fault Int :=
  if Nat.beq bits 0 then .error .unsupported
  else
    forceInt (asSigned bits lhs) fun a =>
      forceInt (asSigned bits rhs) fun b =>
        if intEq b 0 || (intEq a (Int.negOfNat (2 ^ (bits - 1))) && intEq b (-1)) then
          .error .undefinedDivision
        else .ok (truncatedRem bits a b)

/-- Signed saturating addition (`llvm.intr.sadd.sat`) on `bits`-bit signed values. -/
def signedAddSat (bits : Nat) (lhs rhs : Int) : Except Fault Int :=
  if Nat.beq bits 0 then .error .unsupported
  else
    forceInt (asSigned bits lhs) fun a =>
      forceInt (asSigned bits rhs) fun b =>
        forceInt (signedAddFast (bits + 1) a b) fun exact =>
          forceNat (2 ^ (bits - 1)) fun half =>
            let lo : Int := Int.negOfNat half
            let hi : Int := Int.ofNat (half - 1)
            .ok (if intLt exact lo then lo else if intLt hi exact then hi else exact)

/-- Unsigned division (`udiv`), or what it leaves (`urem`). Zero is no divisor. -/
def unsignedDivide (bits : Nat) (leaves : Bool) (lhs rhs : Int) : Except Fault Int :=
  if Nat.beq bits 0 then .error .unsupported
  else
    forceInt (unsigned bits lhs) fun a =>
      forceInt (unsigned bits rhs) fun b =>
        if intEq b 0 then .error .undefinedDivision
        else forceInt (truncatedQuotient bits a b) fun quotient =>
          if leaves then forceInt (quotient * b) fun whole => .ok (signedSubFast (bits + 1) a whole)
          else .ok quotient

/-- Unsigned saturating addition (`llvm.intr.uadd.sat`): a sum past the word is its greatest number. -/
def unsignedAddSat (bits : Nat) (lhs rhs : Int) : Except Fault Int :=
  if Nat.beq bits 0 then .error .unsupported
  else
    forceInt (unsigned bits lhs) fun a =>
      forceInt (unsigned bits rhs) fun b =>
        forceInt (a + b) fun exact =>
          forceNat (2 ^ bits) fun whole =>
            .ok (if intLt exact (Int.ofNat whole) then exact else Int.ofNat (whole - 1))

/-- Left shift on `bits`-bit word: `b < 0` or `b >= bits` is LLVM poison. -/
def shiftLeftBits (bits : Nat) (lhs rhs : Int) : Except Fault Int :=
  if Nat.beq bits 0 then .error .unsupported
  else
    let b := unsigned bits rhs
    if intLt b 0 || intLe (Int.ofNat bits) b then .error .poison
    else .ok (wrap bits lhs * (2 ^ b.toNat : Nat))

/-- Logical right shift on unsigned `bits`-bit word: `b >= bits` is LLVM poison. -/
def logicalShr (bits : Nat) (lhs rhs : Int) : Except Fault Int :=
  if Nat.beq bits 0 then .error .unsupported
  else
    let b := unsigned bits rhs
    if intLt b 0 || intLe (Int.ofNat bits) b then .error .poison
    else match unsigned bits lhs with
      | .ofNat u => .ok (Int.ofNat (quotientAt bits u (2 ^ b.toNat)))
      | .negSucc _ => .error .unsupported

/-- Arithmetic right shift on signed `bits`-bit word (floor division by `2^b`): `b >= bits` is LLVM poison. -/
def arithShr (bits : Nat) (lhs rhs : Int) : Except Fault Int :=
  if Nat.beq bits 0 then .error .unsupported
  else
    let b := unsigned bits rhs
    if intLt b 0 || intLe (Int.ofNat bits) b then .error .poison
    else
      let d : Nat := 2 ^ b.toNat
      match asSigned bits lhs with
      | .ofNat u => .ok (Int.ofNat (quotientAt bits u d))
      | .negSucc u => .ok (Int.negSucc (quotientAt bits u d))

/-- What an operation on words answers when an operand is not one: poison
    passes through, and an address is outside the subset. -/
def notWords {α : Type} : Val → Val → Except Fault α
  | .poison, _ | _, .poison => .error .poison
  | _, _ => .error .unsupported

def binary (op : BinOp) (bits : Nat) : Val → Val → Except Fault Val
  | .int a, .int b => do
    let exact ← match op with
      | .add => .ok (signedAddFast (bits + 1) a b) | .sub => .ok (signedSubFast (bits + 1) a b) | .mul => .ok (a * b)
      | .and => bitwise bits (natAnd (bitCount bits)) a b
      | .or => bitwise bits (natOr (bitCount bits)) a b
      | .xor => bitwise bits (natXor (bitCount bits)) a b
      | .shl => shiftLeftBits bits a b
      | .lshr => logicalShr bits a b
      | .ashr => arithShr bits a b
      | .smax =>
        forceInt (asSigned bits a) fun sa =>
          forceInt (asSigned bits b) fun sb =>
            .ok (if intLt sa sb then sb else sa)
      | .smin =>
        forceInt (asSigned bits a) fun sa =>
          forceInt (asSigned bits b) fun sb =>
            .ok (if intLt sa sb then sa else sb)
      | .umax =>
        forceInt (unsigned bits a) fun ua =>
          forceInt (unsigned bits b) fun ub =>
            .ok (if intLt ua ub then ub else ua)
      | .umin =>
        forceInt (unsigned bits a) fun ua =>
          forceInt (unsigned bits b) fun ub =>
            .ok (if intLt ua ub then ua else ub)
      | .saddSat => signedAddSat bits a b
      | .sdiv => signedDivide bits a b
      | .srem => signedRem bits a b
      | .udiv => unsignedDivide bits false a b
      | .urem => unsignedDivide bits true a b
      | .uaddSat => unsignedAddSat bits a b
    .ok (.int (wrap bits exact))
  | a, b => match op with
    | .sdiv | .srem | .udiv | .urem => .error .undefinedDivision
    | _ => notWords a b

/-- Whether `v` is already inside `[-half, half)` (`half = 2^(bits-1)`). -/
def inSignedHalf (half : Nat) (v : Int) : Bool :=
  intLe (Int.negOfNat half) v && intLt v (Int.ofNat half)

/-- Whether `exact`, an answer nothing has wrapped yet, fits the word read signed. -/
def fitsSigned (bits : Nat) (exact : Int) : Bool :=
  forceNat (2 ^ (bits - 1)) fun half => inSignedHalf half exact

/-- Whether `exact` fits the word read unsigned. -/
def fitsUnsigned (bits : Nat) (exact : Int) : Bool :=
  intLe 0 exact && intLt exact (Int.ofNat (2 ^ bits))

/-- Whether `op` keeps the promise not to wrap, on operands already read one way.
    A shift keeps it when the product it stands for fits, which is LLVM's rule
    that every bit it drops equals the sign (`nsw`) or is zero (`nuw`). -/
def keeps (op : BinOp) (bits : Nat) (fits : Nat → Int → Bool) (a b : Int) : Bool :=
  match op with
  | .add => fits bits (signedAddFast (bits + 1) a b)
  | .sub => fits bits (signedSubFast (bits + 1) a b)
  | .mul => fits bits (a * b)
  | .shl => intLe 0 b && intLt b (Int.ofNat bits) && fits bits (a * (2 ^ b.toNat : Nat))
  | _ => false

/-- [IR-LEAN-POISON] `binary` under `nsw` (`signed`) and `nuw` (`unsigned'`):
    poison where the exact answer does not fit. -/
def noWrap (op : BinOp) (signed unsigned' : Bool) (bits : Nat) : Val → Val → Except Fault Val
  | .int a, .int b =>
    if (!signed || keeps op bits fitsSigned (asSigned bits a) (asSigned bits b))
        && (!unsigned' || keeps op bits fitsUnsigned (unsigned bits a) (unsigned bits b)) then
      binary op bits (.int a) (.int b)
    else .error .poison
  | a, b => notWords a b

/-- [IR-LEAN-POISON] `or disjoint`: poison where both words have the same bit set. -/
def orDisjoint (bits : Nat) : Val → Val → Except Fault Val
  | .int a, .int b => do
    let shared ← bitwise bits (natAnd (bitCount bits)) a b
    if intEq shared 0 then binary .or bits (.int a) (.int b) else .error .poison
  | a, b => notWords a b

/-- [IR-LEAN-POISON] An `inbounds` address into a module global. Lean knows a
    global by its number alone, so the global's type says how far it reaches. -/
def insideGlobal (whole : Ty) : Val → Val → Except Fault Val
  | .int start, .int address =>
    if intLe start address && intLe address (start + (whole.size : Nat)) then .ok (.int address)
    else .error .poison
  | _, _ => .error .badPointer

/-- [IR-LEAN-POISON] `trunc` under `nsw` and `nuw`: poison where a bit is lost. -/
def truncNoWrap (signed unsigned' : Bool) (source target : Nat) : Val → Except Fault Val
  | .int v =>
    if (!signed || fitsSigned target (asSigned source v))
        && (!unsigned' || fitsUnsigned target (unsigned source v)) then .ok (.int (wrap target v))
    else .error .poison
  | v => notWords v v

/-- [IR-LEAN-POISON] The left operand of `icmp samesign`: poison unless neither
    operand is negative or both are. -/
def sameSign (bits : Nat) : Val → Val → Except Fault Val
  | .int a, .int b =>
    if intLt (asSigned bits a) 0 == intLt (asSigned bits b) 0 then .ok (.int a) else .error .poison
  | a, b => notWords a b

/-- [IR-LEAN-POISON] A word under `!range`: poison unless `low ≤ v < high`, or,
    where `high` is below `low`, unless it is outside what lies between them. -/
def inRange (bits : Nat) (low high : Int) : Val → Except Fault Val
  | .int v =>
    let past := intLe low (asSigned bits v)
    let before := intLt (asSigned bits v) high
    if (if intLt low high then past && before else past || before) then .ok (.int v) else .error .poison
  | v => notWords v v

/-- Signed arithmetic that reports overflow: the wrapped answer, and whether the
    exact one did not fit. No compiler here emits it for a single bit. -/
def evalOvf (op : OvfOp) (bits : Nat) : Val → Val → Except Fault Val
  | .int a, .int b =>
    if Nat.ble bits 1 then .error .unsupported
    else
      forceInt (wrap bits a) fun sa =>
        forceInt (wrap bits b) fun sb =>
          forceInt (match op with
            | .sadd => signedAddFast (bits + 1) sa sb
            | .ssub => signedSubFast (bits + 1) sa sb
            | .smul => sa * sb) fun exact =>
              .ok (.pair (wrap bits exact) [!fitsSigned bits exact])
  | a, b => notWords a b

def extractVal (index : Nat) : Val → Except Fault Val
  | .pair v flags =>
    match index with
    | 0 => .ok (.int v)
    | index + 1 =>
      match flags[index]? with
      | some flag => .ok (.int (if flag then 1 else 0))
      | none => .error .unsupported
  | v => notWords v v

/-- `insertvalue` of a word into an undefined struct, or of the next flag after
    those already there. Any other order is refused. -/
def insertVal (index : Nat) : Val → Val → Except Fault Val
  | .poison, .int v => if Nat.beq index 0 then .ok (.pair v []) else .error .unsupported
  | .pair v flags, .int flag =>
    if Nat.beq index (flags.length + 1) then .ok (.pair v (flags ++ [!intEq flag 0])) else .error .unsupported
  | _, _ => .error .unsupported

def compare (pred : Pred) (bits : Nat) (left right : Val) : Except Fault Val :=
  let bit (holds : Bool) : Except Fault Val := .ok (.int (if holds then 1 else 0))
  match pred, left, right with
  | .eq, .int a, .int b => bit (intEq (asSigned bits a) (asSigned bits b))
  | .ne, .int a, .int b => bit (!(intEq (asSigned bits a) (asSigned bits b)))
  | _, .poison, _ | _, _, .poison => .error .poison
  | .eq, a, b => bit (a == b)
  | .ne, a, b => bit (a != b)
  | .slt, .int a, .int b => bit (intLt (asSigned bits a) (asSigned bits b))
  | .sle, .int a, .int b => bit (intLe (asSigned bits a) (asSigned bits b))
  | .sgt, .int a, .int b => bit (intLt (asSigned bits b) (asSigned bits a))
  | .sge, .int a, .int b => bit (intLe (asSigned bits b) (asSigned bits a))
  | .ult, .int a, .int b => bit (intLt (unsigned bits a) (unsigned bits b))
  | .ule, .int a, .int b => bit (intLe (unsigned bits a) (unsigned bits b))
  | .ugt, .int a, .int b => bit (intLt (unsigned bits b) (unsigned bits a))
  | .uge, .int a, .int b => bit (intLe (unsigned bits b) (unsigned bits a))
  | _, _, _ => .error .unsupported

/-- The word an `atomicrmw` leaves, from the word it found and its operand. -/
def rmw (op : RmwOp) (bits : Nat) (found operand : Val) : Except Fault Val :=
  match op with
  | .xchg => .ok operand
  | .add => binary .add bits found operand
  | .sub => binary .sub bits found operand

def fcompare (pred : FPred) (left right : Val) : Except Fault Val :=
  match left, right with
  | .int a, .int b =>
    forceNat (f64Bits a) fun ua =>
      forceNat (f64Bits b) fun ub =>
        .ok (.int (if f64Compare pred ua ub then 1 else 0))
  | a, b => notWords a b

def evalFrem (left right : Val) : Except Fault Val :=
  match left, right with
  | .int a, .int b =>
    forceNat (f64Bits a) fun ua =>
      forceNat (f64Bits b) fun ub =>
        forceNat (f64Rem ua ub) fun r =>
          .ok (.int (f64ToWord r))
  | a, b => notWords a b

/-- Zero-test without `Val.decEq`/`Int.decEq` proof terms ([IR-LEAN-FORCE]). -/
def isZeroVal : Val → Bool
  | .int v => intEq v 0
  | _ => false

end LlvmSubset
