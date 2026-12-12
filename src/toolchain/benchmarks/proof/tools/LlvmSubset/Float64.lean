/- [IR-LEAN-FLOAT64] Bit-exact IEEE-754 binary64 comparison (`fcmp`) and
   remainder (`frem`) over 64-bit unsigned bit patterns, written in strict CPS
   (`forceNat`/`forceInt`) using only natively accelerated kernel operations
   (`Nat.ble`, `Nat.beq`, `natSubAt`, `quotientAt`, `signedSubFast`). -/
import LlvmSubset.Arithmetic
namespace LlvmSubset

/-- IEEE-754 binary64 constants. -/
def f64SignBit : Nat := 9223372036854775808   -- 2^63 (0x8000_0000_0000_0000)
def f64ExpMask : Nat := 9218868437227405312   -- 0x7ff0_0000_0000_0000
def f64QNaN    : Nat := 9221120237041090560   -- 0x7ff8_0000_0000_0000
def f64Mant    : Nat := 4503599627370496      -- 2^52 (0x0010_0000_0000_0000)

/-- Normalize an `Int` register word to its unsigned 64-bit IEEE-754 bit pattern. -/
def f64Bits (v : Int) : Nat :=
  match v with
  | .ofNat n =>
    if Nat.ble (f64SignBit * 2) n then (v % (2 ^ 64 : Nat)).toNat else n
  | .negSucc _ =>
    match signedAddFast 65 v (Int.ofNat (f64SignBit * 2)) with
    | .ofNat n => n
    | .negSucc _ => (v % (2 ^ 64 : Nat)).toNat

/-- Encode an unsigned 64-bit bit pattern as a signed 64-bit `Int` word. -/
def f64ToWord (u : Nat) : Int :=
  if Nat.ble f64SignBit u then subNatNatFast 65 u (f64SignBit * 2) else .ofNat u

def f64Sign (u : Nat) : Bool := Nat.ble f64SignBit u

def f64Mag (u : Nat) : Nat :=
  if Nat.ble f64SignBit u then natSubAt 64 u f64SignBit else u

def f64IsNaNMag (mag : Nat) : Bool := !(Nat.ble mag f64ExpMask)
def f64IsZeroMag (mag : Nat) : Bool := Nat.beq mag 0
def f64IsInfMag (mag : Nat) : Bool := Nat.beq mag f64ExpMask

def f64Eq (a b : Nat) : Bool :=
  forceNat (f64Mag a) fun ma =>
    forceNat (f64Mag b) fun mb =>
      !(f64IsNaNMag ma || f64IsNaNMag mb) &&
        ((f64IsZeroMag ma && f64IsZeroMag mb) || Nat.beq a b)

def f64Lt (a b : Nat) : Bool :=
  forceNat (f64Mag a) fun ma =>
    forceNat (f64Mag b) fun mb =>
      if f64IsNaNMag ma || f64IsNaNMag mb then false
      else if f64IsZeroMag ma && f64IsZeroMag mb then false
      else
        let sa := f64Sign a
        let sb := f64Sign b
        if sa && !sb then true
        else if !sa && sb then false
        else if !sa then !(Nat.ble b a)
        else !(Nat.ble a b)

/-- Evaluate an IEEE-754 `fcmp` predicate on two 64-bit bit patterns. -/
def f64Compare (pred : FPred) (a b : Nat) : Bool :=
  forceNat (f64Mag a) fun ma =>
    forceNat (f64Mag b) fun mb =>
      let uno := f64IsNaNMag ma || f64IsNaNMag mb
      match pred with
      | .ffalse => false
      | .ftrue => true
      | .ord => !uno
      | .uno => uno
      | .oeq => !uno && ((f64IsZeroMag ma && f64IsZeroMag mb) || Nat.beq a b)
      | .ogt => f64Lt b a
      | .oge => f64Lt b a || f64Eq a b
      | .olt => f64Lt a b
      | .ole => f64Lt a b || f64Eq a b
      | .one => !uno && !(f64Eq a b)
      | .ueq => uno || f64Eq a b
      | .ugt => uno || f64Lt b a
      | .uge => uno || f64Lt b a || f64Eq a b
      | .ult => uno || f64Lt a b
      | .ule => uno || f64Lt a b || f64Eq a b
      | .une => uno || !(f64Eq a b)

/-- One binary-search left-shift step: shifts `sig` left by `shift` bits when it
    stays below `2^53`, subtracting `shift` from `e` in strict CPS. -/
def f64NormStep {β : Sort u} (shift : Nat) (e : Int) (sig : Nat) (k : Int → Nat → β) : β :=
  forceNat (sig * 2 ^ shift) fun shifted =>
    if Nat.ble shifted 9007199254740991 then
      forceInt (signedSubFast 16 e (.ofNat shift)) fun e' => k e' shifted
    else k e sig

/-- 6-step O(log 52) left-normalization of any nonzero `sig < 2^53` into `[2^52, 2^53)`. -/
def f64NormLeftK {β : Sort u} (e : Int) (sig : Nat) (k : Int → Nat → β) : β :=
  if Nat.ble f64Mant sig then k e sig
  else
    f64NormStep 32 e sig fun e sig =>
    f64NormStep 16 e sig fun e sig =>
    f64NormStep 8 e sig fun e sig =>
    f64NormStep 4 e sig fun e sig =>
    f64NormStep 2 e sig fun e sig =>
    f64NormStep 1 e sig k

/-- Strict CPS decode of a finite nonzero binary64 magnitude into `(exp, normSig)`
    with `f64Mant ≤ normSig < 2 * f64Mant` representing `normSig * 2^(exp - 1075)`. -/
def f64DecodeK {β : Sort u} (mag : Nat) (k : Int → Nat → β) : β :=
  forceNat (quotientAt 12 mag f64Mant) fun exp =>
    forceNat (natSubAt 64 mag (exp * f64Mant)) fun frac =>
      if Nat.beq exp 0 then f64NormLeftK 1 frac k
      else forceNat (f64Mant + frac) fun sig => k (.ofNat exp) sig

/-- Exact binary long-division remainder step for IEEE-754 `frem`, stopping
    immediately when the running remainder hits zero. -/
def f64RemLoop : Nat → Nat → Nat → Nat
  | 0, r, d => if Nat.ble d r then natSubAt 54 r d else r
  | steps + 1, r, d =>
    if Nat.beq r 0 then 0
    else
      forceNat (if Nat.ble d r then natSubAt 54 r d else r) fun sub =>
        if Nat.beq sub 0 then 0
        else forceNat (sub * 2) fun shifted => f64RemLoop steps shifted d

/-- Shift a nonzero significand right by `n` bits via `quotientAt` (one division). -/
def f64ShiftRight (n s : Nat) : Nat :=
  if Nat.ble 54 n then 0
  else forceNat (2 ^ n) fun div => quotientAt 54 s div

/-- Strict CPS re-encoding of a finite nonzero `(sign, exp, sig)` to IEEE-754 bits. -/
def f64Encode (sign : Bool) (e : Int) (sig : Nat) : Nat :=
  f64NormLeftK e sig fun e' s' =>
    forceNat (match e' with
      | .ofNat exp =>
        if Nat.beq exp 0 then f64ShiftRight 1 s'
        else exp * f64Mant + natSubAt 54 s' f64Mant
      | .negSucc k => f64ShiftRight (k + 2) s') fun mag =>
      if sign then f64SignBit + mag else mag

/-- Exact IEEE-754 binary64 remainder (`llvm.frem`, C `fmod`) in strict CPS. -/
def f64Rem (a b : Nat) : Nat :=
  forceNat (f64Mag a) fun ma =>
    forceNat (f64Mag b) fun mb =>
      if f64IsNaNMag ma || f64IsNaNMag mb || f64IsInfMag ma || f64IsZeroMag mb then f64QNaN
      else if f64IsZeroMag ma || f64IsInfMag mb then a
      else
        let sa := f64Sign a
        f64DecodeK ma fun ea siga =>
          f64DecodeK mb fun eb sigb =>
            if intLt ea eb then a
            else
              forceNat (signedSubFast 16 ea eb).toNat fun diff =>
                forceNat (f64RemLoop diff siga sigb) fun rem =>
                  if Nat.beq rem 0 then (if sa then f64SignBit else 0)
                  else f64Encode sa eb rem

end LlvmSubset
