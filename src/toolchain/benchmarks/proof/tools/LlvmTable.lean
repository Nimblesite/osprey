/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
/- [IR-LEAN-DIFFERENTIAL] The word semantics of `LlvmSubset` beside LLVM's own.
   `main` prints an LLVM module with one function per case. Each lets LLVM
   compute one operation on constants and compares the answer with the one
   `LlvmSubset` gives, so every function must fold to `true`, or to poison
   where the model says poison. `scripts/proof/llvm-table.sh` runs LLVM and
   reads the answers. What needs memory (`inbounds`, loads and stores) is not
   in the table.

   LLVM folds a flagged operation as if it kept its promise. Whether it does is
   therefore asked the way the Language Reference defines it: of the overflow
   intrinsics, or by undoing the shift or the truncation.

   The theorems at the end carry the table from its words to every word: they
   say which operation on whole numbers each fast path of the model is. -/
import LlvmSubset.Compute
namespace LlvmTable
open LlvmSubset

/-! ### Words, types and cases -/

/-- A fixed word that looks random, the `k`th of its width. -/
def scattered (bits k : Nat) : Int :=
  wrap bits (Int.ofNat ((k + 1) * 11400714819323198485 * (2 ^ 61 + 2 * k + 1) / 2 ^ 7))

/-- Every word of up to four bits. Of a wider one, the words near a bound, the
    shift amounts on both sides of the width, and a few others. -/
def signedWords (bits : Nat) : List Int :=
  let half := Int.ofNat (2 ^ (bits - 1))
  let width := Int.ofNat bits
  if Nat.beq bits 1 then [0, 1]
  else if Nat.ble bits 4 then List.map (fun n => Int.ofNat n - half) (List.range (2 ^ bits))
  else List.eraseDups [0, 1, 2, 3, 7, half - 1, half - 2, half / 3, half / 2, -1, -2, -5, -half, 1 - half,
    -(half / 3), width - 1, width, width + 1, scattered bits 0, scattered bits 1, scattered bits 2]

/-- The words of `signedWords`, and the negative ones a second time written as
    what they are when read unsigned: a parameter of a theorem is any number. -/
def words (bits : Nat) : List Int :=
  (signedWords bits).flatMap fun v => if intLt v 0 then [v, unsigned bits v] else [v]

/-- The widths the compiler and clang emit, and four that are checked whole. -/
def widths : List Nat := [1, 2, 3, 4, 8, 16, 32, 64, 72, 128]

def word (bits : Nat) : String := s!"i{bits}"

/-- What the model says about a case. -/
inductive Expected where
  | word (text : String)
  | poison
  /-- No answer, or one that is not brought back into its width as a register
      needs it. LLVM never agrees with this. -/
  | wrong (why : String)

/-- One function of the table: instructions that leave LLVM's answer in `%r`, a
    word of `type`, and what the model says it is. -/
structure Case where
  name : String
  type : String
  code : List String
  expected : Expected

def Case.text (c : Case) : String :=
  let body := String.join (c.code.map fun line => s!"  {line}\n")
  match c.expected with
  | .word text =>
    s!"define i1 @\"{c.name} = {text}\"() \{\n{body}  %same = icmp eq {c.type} %r, {text}\n  ret i1 %same\n}\n"
  | .poison => s!"define {c.type} @\"{c.name} = poison\"() \{\n{body}  ret {c.type} %r\n}\n"
  | .wrong why => s!"define i1 @\"{c.name} = {why}\"() \{\n  ret i1 false\n}\n"

/-- The model's answer. LLVM folds undefined behaviour to poison too. -/
def answer (bits : Nat) : Except Fault Val → Expected
  | .ok (.int v) => if intEq (wrap bits v) v then .word (toString (asSigned bits v)) else .wrong s!"{v}, wider than its register"
  | .error .poison | .error .undefinedDivision => .poison
  | .ok _ | .error _ => .wrong "refused"

/-- Whether the model says that a promise is broken, as an `i1`. -/
def broken : Except Fault Val → Expected
  | .error .poison => .word "1"
  | .ok _ => .word "0"
  | .error _ => .wrong "refused"

/-- `f` of every width and every pair of words of that width. -/
def eachPair (f : Nat → Int → Int → List Case) : List Case := widths.flatMap fun bits =>
  let asked := words bits
  asked.flatMap fun a => asked.flatMap (f bits a)

/-! ### Arithmetic, comparisons and overflow -/

/-- The instruction or intrinsic for `op`. -/
def compute (op : BinOp) (t : String) (a b : Int) : String :=
  let plain (name : String) := s!"{name} {t} {a}, {b}"
  let call (name : String) := s!"call {t} @llvm.{name}.{t}({t} {a}, {t} {b})"
  match op with
  | .add => plain "add" | .sub => plain "sub" | .mul => plain "mul"
  | .sdiv => plain "sdiv" | .srem => plain "srem" | .udiv => plain "udiv" | .urem => plain "urem"
  | .and => plain "and" | .or => plain "or" | .xor => plain "xor"
  | .shl => plain "shl" | .lshr => plain "lshr" | .ashr => plain "ashr"
  | .smax => call "smax" | .smin => call "smin" | .umax => call "umax" | .umin => call "umin"
  | .saddSat => call "sadd.sat" | .uaddSat => call "uadd.sat"

def binaryCases (ops : List BinOp) : List Case := eachPair fun bits a b => ops.map fun op =>
  let code := compute op (word bits) a b
  ⟨code, word bits, [s!"%r = {code}"], answer bits (binary op bits (.int a) (.int b))⟩

/-- A one-bit division is always undefined or by the only other word, and LLVM
    answers without looking, so it is not asked. -/
def divideCases : List Case := (binaryCases [.sdiv, .srem, .udiv, .urem]).filter (·.type != "i1")

def predicates : List (Pred × String) :=
  [(.eq, "eq"), (.ne, "ne"), (.slt, "slt"), (.sle, "sle"), (.sgt, "sgt"), (.sge, "sge"),
   (.ult, "ult"), (.ule, "ule"), (.ugt, "ugt"), (.uge, "uge")]

def compareCases : List Case := eachPair fun bits a b => predicates.map fun (pred, name) =>
  let code := s!"icmp {name} {word bits} {a}, {b}"
  ⟨code, "i1", [s!"%r = {code}"], answer 1 (compare pred bits (.int a) (.int b))⟩

/-- LLVM's `op` and whether it overflows, in `%value` and `%over`. -/
def checked (op : String) (bits : Nat) (a b : Int) : List String :=
  let t := word bits
  [s!"%pair = call \{{t}, i1} @llvm.{op}.with.overflow.{t}({t} {a}, {t} {b})",
   s!"%value = extractvalue \{{t}, i1} %pair, 0", s!"%over = extractvalue \{{t}, i1} %pair, 1"]

/-- The model refuses to add, subtract or multiply single bits with overflow. -/
def overflowCases : List Case := eachPair fun bits a b => if Nat.beq bits 1 then [] else
  [(OvfOp.sadd, "sadd"), (.ssub, "ssub"), (.smul, "smul")].flatMap fun (op, name) =>
    let pair := evalOvf op bits (.int a) (.int b)
    let case' (part t : String) (width index : Nat) : Case :=
      ⟨s!"{name}.with.overflow {word bits} {a}, {b} {part}", t,
        checked name bits a b ++ [s!"%r = add {t} %{part}, 0"], answer width (pair.bind (extractVal index))⟩
    [case' "value" (word bits) bits 0, case' "over" "i1" 1 1]

/-! ### Promises -/

/-- LLVM's own answer whether `op` breaks `nsw` or `nuw`, in `%r`. -/
def breaks (op : BinOp) (signed : Bool) (bits : Nat) (a b : Int) : List String :=
  let t := word bits
  let overflows (name : String) := checked ((if signed then "s" else "u") ++ name) bits a b ++ ["%r = add i1 %over, 0"]
  match op with
  | .add => overflows "add"
  | .sub => overflows "sub"
  | .mul => overflows "mul"
  | _ => [s!"%up = shl {t} {a}, {b}", s!"%back = {if signed then "ashr" else "lshr"} {t} %up, {b}", s!"%r = icmp ne {t} %back, {a}"]

/-- A shift by the width or more is poison whatever it promises, so the shifts
    asked here are the smaller ones. -/
def promiseCases : List Case := eachPair fun bits a b =>
  let shifts := intLt (unsigned bits b) (Int.ofNat bits)
  ([(BinOp.add, "add"), (.sub, "sub"), (.mul, "mul")] ++ if shifts then [(BinOp.shl, "shl")] else []).flatMap fun (op, name) =>
    [(true, "nsw"), (false, "nuw")].map fun (signed, promise) =>
      ⟨s!"{name} {promise} {word bits} {a}, {b}", "i1", breaks op signed bits a b,
        broken (noWrap op signed (!signed) bits (.int a) (.int b))⟩

def signCases : List Case := eachPair fun bits a b =>
  [⟨s!"samesign {word bits} {a}, {b}", "i1", [s!"%x = xor {word bits} {a}, {b}", s!"%r = icmp slt {word bits} %x, 0"],
    broken (sameSign bits (.int a) (.int b))⟩]

def disjointCases : List Case := eachPair fun bits a b =>
  [⟨s!"or disjoint {word bits} {a}, {b}", "i1", [s!"%shared = and {word bits} {a}, {b}", s!"%r = icmp ne {word bits} %shared, 0"],
    broken (orDisjoint bits (.int a) (.int b))⟩]

/-- A range wraps when its end is below its start, so LLVM measures both from the start. -/
def rangeCases : List Case :=
  [3, 8, 64].flatMap fun bits => (signedWords bits).flatMap fun low => (signedWords bits).flatMap fun high =>
    if intEq low high then [] else (words bits).map fun v =>
      ⟨s!"range({word bits} {low}, {high}) {v}", "i1", [s!"%past = sub {word bits} {v}, {low}",
        s!"%length = sub {word bits} {high}, {low}", s!"%r = icmp uge {word bits} %past, %length"],
        broken (inRange bits low high (.int v))⟩

/-! ### Conversions -/

def castName : CastOp → String
  | .bitcast => "bitcast" | .ptrtoint => "ptrtoint" | .inttoptr => "inttoptr"
  | .zext => "zext" | .sext => "sext" | .trunc => "trunc"

/-- `op` from one width to another, on every word of the source. -/
def convert (op : CastOp) (source target : Nat) : List Case := (words source).map fun v =>
  let code := s!"{castName op} {word source} {v} to {word target}"
  ⟨code, word target, [s!"%r = {code}"], answer target (cast op (.int source) (.int target) (.int v))⟩

/-- Whether a truncation loses a bit: extending its answer does not give the word back. -/
def convertPromised (source target : Nat) : List Case := (words source).flatMap fun v =>
  [(true, "nsw", "sext"), (false, "nuw", "zext")].map fun (signed, promise, back) =>
    ⟨s!"trunc {promise} {word source} {v} to {word target}", "i1",
      [s!"%low = trunc {word source} {v} to {word target}", s!"%back = {back} {word target} %low to {word source}",
       s!"%r = icmp ne {word source} %back, {v}"], broken (truncNoWrap signed (!signed) source target (.int v))⟩

/-- A number as an address, a number again, and a double's bits. Between words of
    64 bits these hand on what the register holds, so it is asked brought into its width. -/
def convertAddress (bits : Nat) : List Case := (if Nat.beq bits 64 then signedWords bits else words bits).flatMap fun v =>
  [⟨s!"inttoptr {word bits} {v} to ptr", "i64", [s!"%p = inttoptr {word bits} {v} to ptr", "%r = ptrtoint ptr %p to i64"],
    answer 64 (cast .inttoptr (.int bits) .ptr (.int v))⟩] ++
  (if Nat.beq bits 64 then [8, 32, 64, 128].map (fun target =>
    ⟨s!"ptrtoint ptr {v} to {word target}", word target, [s!"%p = inttoptr i64 {v} to ptr", s!"%r = ptrtoint ptr %p to {word target}"],
      answer target (cast .ptrtoint .ptr (.int target) (.int v))⟩) ++
    [⟨s!"bitcast i64 {v} to double", "i64", [s!"%d = bitcast i64 {v} to double", "%r = bitcast double %d to i64"],
      answer 64 (cast .bitcast (.int 64) .f64 (.int v))⟩]
  else [])

def castCases : List Case :=
  (widths.flatMap fun small => widths.flatMap fun large =>
    if Nat.ble large small then []
    else convert .zext small large ++ convert .sext small large ++ convert .trunc large small ++ convertPromised large small) ++
  [8, 32, 64, 128].flatMap convertAddress

/-! ### Addresses and layout -/

mutual
  def typeText : Ty → String
    | .int bits => word bits
    | .f64 => "double"
    | .ptr => "ptr"
    | .struct fields => "{" ++ typeTexts fields ++ "}"
    | .array count elem => s!"[{count} x {typeText elem}]"
  def typeTexts : List Ty → String
    | [] => ""
    | [field] => typeText field
    | field :: rest => s!"{typeText field}, {typeTexts rest}"
end

/-- Records, arrays and both inside each other, with and without padding. The
    long one is past what `roundUp` counts by steps. -/
def layouts : List Ty :=
  let pair : Ty := .struct [.int 8, .int 64]
  [.int 8, .int 16, .int 32, .int 64, .int 1, .f64, .ptr, pair, .struct [.int 64, .int 8], .struct [.int 1, .int 1, .int 32],
   .struct [.int 8, .int 16, .int 8, .int 32], .struct [.int 8, pair, .int 8], .struct [.ptr, .array 5 (.int 8), .int 16],
   .array 3 (.int 32), .array 2 (.struct [.int 64, .int 8]), .array 3 (.array 2 (.struct [.int 8, .int 16])),
   .struct [.int 64, .int 64, .struct [.int 32, .f64], .int 8, .array 3 (.struct [.int 8, .int 16])],
   .struct [.array 300 (.int 8), .int 64, .array 77 (.int 16), .int 32, .ptr], .struct []]

/-- Every way into a type, as the indices after the first, each with its LLVM type. -/
def ways (fuel : Nat) (ty : Ty) : List (List (String × Int)) :=
  match fuel, ty with
  | 0, _ => [[]]
  | fuel + 1, .struct fields => [] :: (fields.zip (List.range fields.length)).flatMap fun (field, k) =>
    (ways fuel field).map (("i32", Int.ofNat k) :: ·)
  | fuel + 1, .array count elem => [] :: [0, Int.ofNat count - 1].flatMap fun k => (ways fuel elem).map (("i64", k) :: ·)
  | _, _ => [[]]

def addressCases : List Case := layouts.flatMap fun ty => (ways 4 ty).flatMap fun way => [0, 1, 5].map fun first =>
  let indices := ("i64", first) :: way
  let shown := String.join (indices.map fun (t, k) => s!", {t} {k}")
  ⟨s!"getelementptr {typeText ty}{shown}", "i64",
    [s!"%p = getelementptr {typeText ty}, ptr inttoptr (i64 4096 to ptr){shown}", "%r = ptrtoint ptr %p to i64"],
    answer 64 (gep ty (.int 4096) (indices.map fun (_, k) => .int k))⟩

/-- Steps back from a number: from one the step stays above, and from one it takes below zero. -/
def backCases : List Case := layouts.flatMap fun ty => [-1, -5, -33].flatMap fun (first : Int) => [4096, 0, 8].map fun (start : Int) =>
  ⟨s!"getelementptr {typeText ty}, i64 {first} from {start}", "i64",
    [s!"%p = getelementptr {typeText ty}, ptr inttoptr (i64 {start} to ptr), i64 {first}", "%r = ptrtoint ptr %p to i64"],
    answer 64 (gep ty (.int start) [.int first])⟩

/-! ### Floating point -/

/-- Both zeros, the least and greatest number of each kind, a few ordinary ones,
    the infinities and four values that are not numbers. -/
def doubles : List Int := List.map f64ToWord
  [0, 1, 7, 4503599627370495, 4503599627370496, 4503599627370498, 4607182418800017408, 4609434218613702656, 4611686018427387904,
   4613937818241073152, 4591870180066957722, 4620130267728707584, 9106278446543742976, 9218868437227405311, 9218868437227405312,
   9218868437227405313, 9221120237041090560,
   9223372036854775808, 9223372036854775809, 13826050856027422720, 13830554455654793216, 13839561654909534208,
   18442240474082181119, 18442240474082181120, 18444492273895866368, 18446744073709551615]

def floatPredicates : List (FPred × String) :=
  [(.ffalse, "false"), (.oeq, "oeq"), (.ogt, "ogt"), (.oge, "oge"), (.olt, "olt"), (.ole, "ole"), (.one, "one"), (.ord, "ord"),
   (.ueq, "ueq"), (.ugt, "ugt"), (.uge, "uge"), (.ult, "ult"), (.ule, "ule"), (.une, "une"), (.uno, "uno"), (.ftrue, "true")]

def eachDouble (f : Int → Int → List String → List Case) : List Case := doubles.flatMap fun a => doubles.flatMap fun b =>
  f a b [s!"%a = bitcast i64 {a} to double", s!"%b = bitcast i64 {b} to double"]

def floatCases : List Case := eachDouble fun a b operands =>
  (floatPredicates.map fun (pred, name) =>
    ⟨s!"fcmp {name} {a}, {b}", "i1", operands ++ [s!"%r = fcmp {name} double %a, %b"], answer 1 (fcompare pred (.int a) (.int b))⟩) ++
  -- LLVM leaves open which not-a-number a remainder answers, so only that it is one is compared.
  let left := evalFrem (.int a) (.int b)
  let code := operands ++ ["%x = frem double %a, %b"]
  match left.bind fun v => fcompare .uno v v with
  | .ok (.int 1) => [⟨s!"frem {a}, {b} is a number", "i1", code ++ ["%r = fcmp ord double %x, %x"], .word "0"⟩]
  | _ => [⟨s!"frem {a}, {b}", "i64", code ++ ["%r = bitcast double %x to i64"], answer 64 left⟩]

/-! ### The table -/

/-- Linux on x86-64, whose layout of these types every 64-bit target shares. -/
def dataLayout : String := "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"

/-- The parts of the table, by the name `main` takes. -/
def parts : List (String × (Unit → List Case)) :=
  [("sum", fun _ => binaryCases [.add, .sub, .mul, .saddSat, .uaddSat]), ("divide", fun _ => divideCases),
   ("bits", fun _ => binaryCases [.and, .or, .xor]), ("shift", fun _ => binaryCases [.shl, .lshr, .ashr]),
   ("order", fun _ => binaryCases [.smax, .smin, .umax, .umin]), ("compare", fun _ => compareCases),
   ("overflow", fun _ => overflowCases), ("promise", fun _ => promiseCases ++ disjointCases ++ signCases ++ rangeCases),
   ("cast", fun _ => castCases), ("address", fun _ => addressCases ++ backCases), ("float", fun _ => floatCases)]

end LlvmTable

/-- Prints the parts named, or all of them. -/
def main (names : List String) : IO Unit := do
  let out ← IO.getStdout
  out.putStr s!"target datalayout = \"{LlvmTable.dataLayout}\"\n"
  for (name, cases) in LlvmTable.parts do
    if names.isEmpty || names.contains name then for case' in cases () do out.putStr case'.text

namespace LlvmTable
open LlvmSubset

/-! ### From the table's words to every word

The model computes with functions that Osprey's kernel evaluates fast. These
theorems say that each is the operation its name promises, whatever the words. -/

theorem wrap_one (v : Int) : wrap 1 v = v % 2 := parityFast_eq_emod2 v

/-- Wider words are two's complement: the balanced remainder by `2 ^ bits`. -/
theorem wrap_balances (bits : Nat) (wide : 2 ≤ bits) (v : Int) : wrap bits v = Int.bmod v (2 ^ bits) :=
  wrap_eq_bmod bits wide v

theorem add_adds (bits : Nat) (a b : Int) :
    binary .add bits (.int a) (.int b) = .ok (.int (wrap bits (a + b))) := by
  rw [← signedAddFast_eq_add (bits + 1)]; rfl

theorem sub_subtracts (bits : Nat) (a b : Int) :
    binary .sub bits (.int a) (.int b) = .ok (.int (wrap bits (a - b))) := by
  rw [← signedSubFast_eq_sub (bits + 1)]; rfl

theorem mul_multiplies (bits : Nat) (a b : Int) :
    binary .mul bits (.int a) (.int b) = .ok (.int (wrap bits (a * b))) := rfl

/-- Where LLVM defines a signed division: the divisor is not zero, and the
    quotient fits. -/
def Divides (bits : Nat) (a b : Int) : Prop :=
  asSigned bits b ≠ 0 ∧ ¬(asSigned bits a = -((2 ^ (bits - 1) : Nat) : Int) ∧ asSigned bits b = -1)

theorem divides_passes {bits : Nat} {a b : Int} (defined : Divides bits a b) :
    (intEq (asSigned bits b) 0 ||
      (intEq (asSigned bits a) (Int.negOfNat (2 ^ (bits - 1))) && intEq (asSigned bits b) (-1))) = false := by
  rw [Bool.eq_false_iff]
  intro either
  rcases (Bool.or_eq_true _ _).mp either with zero | both
  · exact defined.1 ((intEq_iff _ _).mp zero)
  · have both := (Bool.and_eq_true _ _).mp both
    exact defined.2 ⟨((intEq_iff _ _).mp both.1).trans (Int.negOfNat_eq), (intEq_iff _ _).mp both.2⟩

/-- A signed quotient is rounded towards zero. -/
theorem sdiv_truncates (bits : Nat) (some' : Nat.beq bits 0 = false) (a b : Int) (defined : Divides bits a b) :
    binary .sdiv bits (.int a) (.int b) = .ok (.int (wrap bits ((asSigned bits a).tdiv (asSigned bits b)))) := by
  rw [← truncatedQuotient_eq_tdiv bits _ _ defined.1]
  show (signedDivide bits a b >>= fun exact => Except.ok (Val.int (wrap bits exact))) = _
  unfold signedDivide
  rw [some', forceInt_eq, forceInt_eq, divides_passes defined]; rfl

/-- A signed remainder has the sign of the number divided. -/
theorem srem_keeps_sign (bits : Nat) (some' : Nat.beq bits 0 = false) (a b : Int) (defined : Divides bits a b) :
    binary .srem bits (.int a) (.int b) = .ok (.int (wrap bits ((asSigned bits a).tmod (asSigned bits b)))) := by
  rw [← truncatedRem_eq_tmod bits _ _ defined.1]
  show (signedRem bits a b >>= fun exact => Except.ok (Val.int (wrap bits exact))) = _
  unfold signedRem
  rw [some', forceInt_eq, forceInt_eq, divides_passes defined]; rfl

theorem unsigned_nonneg (bits : Nat) (a : Int) : 0 ≤ unsigned bits a := by
  unfold unsigned
  split
  · rw [parityFast_eq_emod2]; exact Int.emod_nonneg a (by decide)
  · exact Int.emod_nonneg a (Int.ne_of_gt (Int.ofNat_lt.mpr (Nat.pow_pos (by decide))))

/-- What a word that is not zero when read unsigned passes. -/
theorem not_zero {bits : Nat} {b : Int} (some'' : unsigned bits b ≠ 0) : intEq (unsigned bits b) 0 = false :=
  Bool.eq_false_iff.mpr fun zero => some'' ((intEq_iff _ _).mp zero)

/-- An unsigned quotient is the quotient of the two words read unsigned, rounded down. -/
theorem udiv_divides (bits : Nat) (some' : Nat.beq bits 0 = false) (a b : Int) (some'' : unsigned bits b ≠ 0) :
    binary .udiv bits (.int a) (.int b) = .ok (.int (wrap bits (unsigned bits a / unsigned bits b))) := by
  rw [← Int.tdiv_eq_ediv_of_nonneg (unsigned_nonneg bits a), ← truncatedQuotient_eq_tdiv bits _ _ some'']
  show (unsignedDivide bits false a b >>= fun exact => Except.ok (Val.int (wrap bits exact))) = _
  unfold unsignedDivide
  rw [some', forceInt_eq, forceInt_eq, not_zero some'']; simp only [forceInt_eq]; rfl

/-- An unsigned remainder is what that quotient leaves. -/
theorem urem_leaves (bits : Nat) (some' : Nat.beq bits 0 = false) (a b : Int) (some'' : unsigned bits b ≠ 0) :
    binary .urem bits (.int a) (.int b) = .ok (.int (wrap bits (unsigned bits a % unsigned bits b))) := by
  rw [← Int.tmod_eq_emod_of_nonneg (unsigned_nonneg bits a), ← truncatedRem_eq_tmod (bits + 1) _ _ some'', truncatedRem,
    truncatedQuotient_eq_tdiv _ _ _ some'', ← truncatedQuotient_eq_tdiv bits _ _ some'']
  show (unsignedDivide bits true a b >>= fun exact => Except.ok (Val.int (wrap bits exact))) = _
  unfold unsignedDivide
  rw [some', forceInt_eq, forceInt_eq, not_zero some'']; simp only [forceInt_eq]; rfl

/-- The two tests a shift makes of its amount, passed by one below the width. -/
theorem shift_passes {bits : Nat} {b : Int} (inside : unsigned bits b < bits) :
    (intLt (unsigned bits b) 0 || intLe (Int.ofNat bits) (unsigned bits b)) = false := by
  rw [Bool.eq_false_iff]
  intro either
  rcases (Bool.or_eq_true _ _).mp either with below | past
  · exact Int.not_le.mpr ((intLt_iff _ _).mp below) (unsigned_nonneg bits b)
  · exact Int.not_le.mpr inside ((intLe_iff _ _).mp past)

/-- A logical shift right divides the unsigned word by a power of two. -/
theorem lshr_divides (bits : Nat) (some' : Nat.beq bits 0 = false) (a b : Int) (inside : unsigned bits b < bits) :
    binary .lshr bits (.int a) (.int b) =
      .ok (.int (wrap bits (unsigned bits a / ((2 ^ (unsigned bits b).toNat : Nat) : Int)))) := by
  show (logicalShr bits a b >>= fun exact => Except.ok (Val.int (wrap bits exact))) = _
  unfold logicalShr
  dsimp only
  rw [some', shift_passes inside]
  have positive := unsigned_nonneg bits a
  cases h : unsigned bits a with
  | ofNat u => dsimp only; rw [quotientAt_eq_div _ _ _ (Nat.pow_pos (by decide))]; rfl
  | negSucc u => rw [h] at positive; exact absurd positive (Int.not_le.mpr (Int.negSucc_lt_zero u))

/-- An arithmetic one divides the signed word and rounds down. -/
theorem ashr_floors (bits : Nat) (some' : Nat.beq bits 0 = false) (a b : Int) (inside : unsigned bits b < bits) :
    binary .ashr bits (.int a) (.int b) =
      .ok (.int (wrap bits (asSigned bits a / ((2 ^ (unsigned bits b).toNat : Nat) : Int)))) := by
  show (arithShr bits a b >>= fun exact => Except.ok (Val.int (wrap bits exact))) = _
  unfold arithShr
  dsimp only
  rw [some', shift_passes inside]
  have some'' : 0 < 2 ^ (unsigned bits b).toNat := Nat.pow_pos (by decide)
  cases asSigned bits a with
  | ofNat u => dsimp only; rw [quotientAt_eq_div _ _ _ some'']; rfl
  | negSucc u =>
    dsimp only
    rw [quotientAt_eq_div _ _ _ some'', Int.negSucc_ediv _ (Int.ofNat_lt.mpr some'')]; rfl

/-- A signed comparison of two words. -/
theorem slt_compares (bits : Nat) (a b : Int) :
    compare .slt bits (.int a) (.int b) = .ok (.int (if asSigned bits a < asSigned bits b then 1 else 0)) := by
  show Except.ok (Val.int (if intLt _ _ then 1 else 0)) = _
  simp only [intLt_iff]

theorem sle_compares (bits : Nat) (a b : Int) :
    compare .sle bits (.int a) (.int b) = .ok (.int (if asSigned bits a ≤ asSigned bits b then 1 else 0)) := by
  show Except.ok (Val.int (if intLe _ _ then 1 else 0)) = _
  simp only [intLe_iff]

end LlvmTable
