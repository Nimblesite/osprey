/- ⚠️⚠️⚠️ IR PROOF, NOT COUNTED YET ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-RESULT-EQUALITY] [BUILTIN-STRUCTURAL-EQUALS] (#982)
   The rule, from spec 0012: "`Result<T, E>` | both are `Success` with equal values or both are `Error` with equal
   errors", and "a `Success` never equals a `Error`". `Same` below is that sentence.

   Theorems about the LLVM IR the Osprey compiler emits under `--memory=arc` for
   `src/osprey/examples/proof/safety/result_equality.osp`: the comparator of `Result<int, string>`, whose error is a text,
   and the one of `Result<int, int>`, whose error is a number in a box. Each answers `true` exactly when the two values
   are `Same`, for EVERY pair of numbers, EVERY pair of texts, with a message or without one, and it leaves both values as
   they were: nothing freed, no count changed, no word written.

   WHY IT IS NOT GENERATED FROM A DEFINITION: a comparator is blocks of loads, branches and calls, whose calls depend on
   `T` and `E`. `osprey_lean` writes arithmetic and single lines of IR, not blocks ([CORRECT-BY-CONSTRUCTION]).

   WHAT THIS IS ABOUT: the IR the compiler emits for the two types named above. Not the compiler on other types, and not
   the machine code LLVM makes of that IR.

   ASSUMED, NOT PROVED: `osp_string_compare` does what `LlvmSubset` says it does (`LlvmSubset/StringRuntime.lean`).
   `_test_gate_runtime-table` tests that description against the C runtime on scripted calls. No theorem ties the
   description to the runtime.

   TRUSTED, NOT PROVED: `LlvmSubset`, the Lean description of what each LLVM instruction does (`_test_gate_llvm-table`
   tests it against LLVM's constant folder), and `ir_lean`, the translator from IR to Lean. -/
import LlvmSubset
import EmittedResultEqualityMod

namespace EmittedResultEquality
open LlvmSubset

/-- A `Result<int, E>` as the compiler lays it out ([ERR-PAYLOAD]): a value, an error with a text, an error that says
    nothing, or an error with a number, which travels in a box. -/
inductive Outcome where
  | success (value : Int64)
  | text (message : List UInt8)
  | silent
  | number (error : Int64)

/-- What an error says. One without a message reads as the text `Error` wherever its message is bound ([ERR-PAYLOAD]). -/
def said : Outcome → List UInt8 ⊕ Int64
  | .text message => .inl message
  | .number error => .inr error
  | _ => .inl [69, 114, 114, 111, 114]

/-- The rule of [BUILTIN-STRUCTURAL-EQUALS]. -/
def Same : Outcome → Outcome → Prop
  | .success x, .success y => x = y
  | .success _, _ | _, .success _ => False
  | a, b => said a = said b

/-- `E` is `string`: no error of the type `Result<int, string>` is a number. -/
def OfText : Outcome → Prop
  | .number _ => False
  | _ => True

/-- `E` is `int`: an error of the type `Result<int, int>` is a number, or says nothing. -/
def OfNumber : Outcome → Prop
  | .text _ => False
  | _ => True

/-- The block of a `Result` whose message or box is block `beside`. -/
def cells (beside : Nat) : Outcome → List (Nat × Val)
  | .success value => [(0, .int value.toInt), (8, .int 0), (16, .int 0)]
  | .text _ => [(0, .int 0), (8, .int 1), (16, .ptr beside 0)]
  | .silent => [(0, .int 0), (8, .int 1), (16, .int 0)]
  | .number _ => [(0, .int 0), (8, .int 2), (16, .ptr beside 0)]

/-- The block beside it: the message, or the box of the number, with the descriptor of an `int`. -/
def besideIt (s : St) : Outcome → St
  | .text message => s.allocated true (message.length + 1) 0 [] (.str (message.map UInt8.toNat))
  | .number error => s.allocated true 16 0 [(0, .int 7), (8, .int error.toInt)] .raw
  | _ => s.allocated true 16 0 [] .raw

/-- Memory holding `a` in block 0 and `b` in block 2. -/
def holding (a b : Outcome) : St :=
  let s := (St.withRodata EmittedResultEqualityMod.rodata).allocated true 24 0 (cells 1 a) .raw
  let s := (besideIt s a).allocated true 24 0 (cells 3 b) .raw
  besideIt s b

/-- What the comparator `fn` answers for `a` and `b`, and the four blocks they are made of afterwards. -/
def compared (fn : Nat) (a b : Outcome) : Except Fault (Val × Mem) :=
  (runFn EmittedResultEqualityMod.module 24 fn [.ptr 0 0, .ptr 2 0] (holding a b)).map fun (v, s) => (v, s.mem.take 4)

/-! ### The answer of the text comparison is zero exactly when the texts are equal -/

private theorem below {a b : UInt8} : (a.toNat : Int) - b.toNat < Int.ofNat (2 ^ 31) :=
  Int.lt_of_le_of_lt (Int.sub_le_self _ (Int.natCast_nonneg _))
    (Int.ofNat_lt.mpr (Nat.lt_trans a.toNat_lt (by decide)))

private theorem above {a b : UInt8} : Int.negOfNat (2 ^ 31) ≤ (a.toNat : Int) - b.toNat := by
  have small : (b.toNat : Int) ≤ (2 ^ 31 : Nat) := Int.ofNat_le.mpr (Nat.le_of_lt (Nat.lt_trans b.toNat_lt (by decide)))
  have floor : Int.negOfNat (2 ^ 31) = (0 : Int) - (2 ^ 31 : Nat) := by decide
  rw [floor]
  exact Int.sub_le_sub (Int.natCast_nonneg _) small

private theorem kept32 {v : Int} (low : Int.negOfNat (2 ^ 31) ≤ v) (high : v < Int.ofNat (2 ^ 31)) : asSigned 32 v = v := by
  change (forceNat (2 ^ 31) fun half =>
    if intLe (Int.negOfNat half) v && intLt v (Int.ofNat half) then v else fastBmod 32 v) = v
  rw [forceNat_eq, (intLe_iff _ _).mpr low, (intLt_iff _ _).mpr high]
  rfl

private theorem compares (x y : List UInt8) :
    (asSigned 32 (cmpBytes (x.map UInt8.toNat) (y.map UInt8.toNat)) = 0 ↔ x = y) := by
  induction x generalizing y with
  | nil =>
    cases y with
    | nil => exact ⟨fun _ => rfl, fun _ => by decide⟩
    | cons b rest =>
      refine ⟨fun zero => ?_, nofun⟩
      change asSigned 32 (if Nat.beq b.toNat 0 then -1 else -(b.toNat : Int)) = 0 at zero
      split at zero
      · exact absurd zero (by decide)
      case isFalse nonzero =>
        have range : -(b.toNat : Int) = ((0 : UInt8).toNat : Int) - b.toNat := (Int.zero_sub _).symm
        rw [range, kept32 above below, ← range] at zero
        have : b.toNat = 0 := Int.ofNat.inj (Int.neg_eq_zero.mp zero)
        exact absurd (by rw [this]; rfl) nonzero
  | cons a more ih =>
    cases y with
    | nil =>
      refine ⟨fun zero => ?_, nofun⟩
      change asSigned 32 (if Nat.beq a.toNat 0 then 1 else (a.toNat : Int)) = 0 at zero
      split at zero
      · exact absurd zero (by decide)
      case isFalse nonzero =>
        have range : (a.toNat : Int) = (a.toNat : Int) - ((0 : UInt8).toNat : Int) := (Int.sub_zero _).symm
        rw [range, kept32 above below, ← range] at zero
        have : a.toNat = 0 := Int.ofNat.inj zero
        exact absurd (by rw [this]; rfl) nonzero
    | cons b rest =>
      change asSigned 32 (if Nat.beq a.toNat b.toNat then cmpBytes (more.map UInt8.toNat) (rest.map UInt8.toNat)
        else (a.toNat : Int) - b.toNat) = 0 ↔ _
      split
      case isTrue same =>
        have same : a = b := UInt8.toNat_inj.mp (Nat.eq_of_beq_eq_true same)
        rw [ih rest, same]
        exact ⟨fun tails => tails ▸ rfl, fun whole => (List.cons.inj whole).2⟩
      case isFalse other =>
        rw [kept32 above below]
        refine ⟨fun zero => ?_, fun whole => ?_⟩
        · have : a.toNat = b.toNat := Int.ofNat.inj (Int.sub_eq_zero.mp zero)
          exact absurd (this ▸ Nat.beq_refl _) other
        · exact absurd ((List.cons.inj whole).1 ▸ Nat.beq_refl _) other

private theorem numbers (x y : Int64) : (intEq (asSigned 64 x.toInt) (asSigned 64 y.toInt) = true ↔ x = y) := by
  rw [show asSigned 64 x.toInt = x.toInt from kept (int64_is_int x),
    show asSigned 64 y.toInt = y.toInt from kept (int64_is_int y), intEq_iff]
  exact ⟨int64_inj, congrArg _⟩

private theorem texts (x y : List UInt8) :
    (intEq (asSigned 32 (cmpBytes (x.map UInt8.toNat) (y.map UInt8.toNat))) 0 = true ↔ x = y) :=
  (intEq_iff _ _).trans (compares x y)

/-! ### The two comparators -/

/-- [BUILTIN-STRUCTURAL-EQUALS] If false: two unequal `Result<int, string>`s compare equal, two equal ones do not, or
    comparing them frees or changes one. -/
theorem sameText_every (a b : Outcome) (ha : OfText a) (hb : OfText b) :
    ∃ answer : Bool, compared EmittedResultEqualityMod.«osp.seq.Result.int..string.(i64,i64)» a b =
      .ok (flag answer, (holding a b).mem) ∧ (answer = true ↔ Same a b) := by
  cases a <;> cases b <;> try contradiction
  case success.success x y =>
    exact ⟨intEq (asSigned 64 x.toInt) (asSigned 64 y.toInt), by kernel_rfl, numbers x y⟩
  case text.text x y =>
    exact ⟨intEq (asSigned 32 (cmpBytes (x.map UInt8.toNat) (y.map UInt8.toNat))) 0, by kernel_rfl,
      (texts x y).trans ⟨congrArg _, Sum.inl.inj⟩⟩
  case text.silent x =>
    exact ⟨intEq (asSigned 32 (cmpBytes (x.map UInt8.toNat) [69, 114, 114, 111, 114])) 0, by kernel_rfl,
      (texts x [69, 114, 114, 111, 114]).trans ⟨congrArg _, Sum.inl.inj⟩⟩
  case silent.text y =>
    exact ⟨intEq (asSigned 32 (cmpBytes [69, 114, 114, 111, 114] (y.map UInt8.toNat))) 0, by kernel_rfl,
      (texts [69, 114, 114, 111, 114] y).trans ⟨congrArg _, Sum.inl.inj⟩⟩
  case silent.silent => exact ⟨true, by kernel_rfl, fun _ => rfl, fun _ => rfl⟩
  all_goals exact ⟨false, by kernel_rfl, nofun, False.elim⟩

/-- [BUILTIN-STRUCTURAL-EQUALS] The same of `Result<int, int>`, whose error is in a box. If false: the comparator
    compares the boxes and not the numbers in them, or reads a box where there is none. -/
theorem sameNumber_every (a b : Outcome) (ha : OfNumber a) (hb : OfNumber b) :
    ∃ answer : Bool, compared EmittedResultEqualityMod.«osp.seq.Result.int..int.(i64,i64)» a b =
      .ok (flag answer, (holding a b).mem) ∧ (answer = true ↔ Same a b) := by
  cases a <;> cases b <;> try contradiction
  case success.success x y =>
    exact ⟨intEq (asSigned 64 x.toInt) (asSigned 64 y.toInt), by kernel_rfl, numbers x y⟩
  case number.number x y =>
    exact ⟨intEq (asSigned 64 x.toInt) (asSigned 64 y.toInt), by kernel_rfl,
      (numbers x y).trans ⟨congrArg _, Sum.inr.inj⟩⟩
  case silent.silent => exact ⟨true, by kernel_rfl, fun _ => rfl, fun _ => rfl⟩
  all_goals exact ⟨false, by kernel_rfl, nofun, by first | exact False.elim | exact nofun⟩

end EmittedResultEquality
