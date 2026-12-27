/- ⚠️⚠️⚠️ CONSTRUCTED, NOT YET PROVEN ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when the score tool passes it and two agents have signed it
   ([PROOF-GUARD-SIGNED]). `proof-coverage kinds` says for each theorem what is missing. -/
import compare_code
import LineReader

/-!
  A comparison of an `int` with a number that the program writes, such as `x < 42`, computes what the operator means, for every
  number and every value ([INT-COMPARE-CODE], [CORRECT-BY-CONSTRUCTION], [MATH-CODE-TREE]). The compiler puts the line that
  `compareWritten` answers into the program, and its build writes that function in Rust from the `compare_code.lean` that this
  file imports. The theorems read the line from its text with `LineReader`, which knows nothing of the code that writes it.

  Not proved here: that `written_comparison` in `expr/operators.rs` hands over the node that it compiles, that it asks only for
  two `int`s and that the other side stands in the register it names. This is about the compiler's code. No IR of a program is
  read here, so nothing here says what a feature's emitted IR does.
  Trusted: Lean, the generator's Rust target, that Rust writes an `i64` as `decimal` does, and that LLVM runs an `icmp` as
  `LineReader` reads it, which `scripts/proof/compare-lines.sh` tests on lines that the compiler wrote.
-/

namespace codegen.CompareCodeProofs
open codegen.CompareCode LineReader

theorem after_self (start rest : List Char) : after start (start ++ rest) = some rest := by
  induction start with
  | nil => rfl
  | cons c start ih => simp [after, ih]

theorem digit (d : Nat) (h : d < 10) : (Nat.digitChar d).isDigit = true ∧ (Nat.digitChar d).toNat - 48 = d := by
  have all : ∀ d : Fin 10, (Nat.digitChar d).isDigit = true ∧ (Nat.digitChar d).toNat - 48 = d := by decide
  exact all ⟨d, h⟩

theorem digits_core (fuel : Nat) : ∀ (n : Nat) (rest : List Char), n < fuel →
    digits 0 (Nat.toDigitsCore 10 fuel n rest) = digits n rest := by
  induction fuel with
  | zero => intro n _ h; exact absurd h (Nat.not_lt_zero n)
  | succ fuel ih =>
    intro n rest h
    have ⟨isDigit, value⟩ := digit (n % 10) (Nat.mod_lt _ (by decide))
    unfold Nat.toDigitsCore
    by_cases small : n / 10 = 0
    · have : n % 10 = n := Nat.mod_eq_of_lt (by omega)
      simp only [small, ↓reduceIte, digits, isDigit, value]; simp [this]
    · simp only [small, ↓reduceIte]
      rw [ih _ _ (by omega)]
      simp only [digits, isDigit, ↓reduceIte, value]
      congr 1; omega

theorem core_digits (fuel : Nat) : ∀ (n : Nat) (rest : List Char), (∀ c ∈ rest, c.isDigit = true) →
    ∀ c ∈ Nat.toDigitsCore 10 fuel n rest, c.isDigit = true := by
  induction fuel with
  | zero => intro n rest h; simpa [Nat.toDigitsCore] using h
  | succ fuel ih =>
    intro n rest h
    have more : ∀ c ∈ Nat.digitChar (n % 10) :: rest, c.isDigit = true := by
      intro c mem
      rcases List.mem_cons.mp mem with rfl | mem
      · exact (digit _ (Nat.mod_lt _ (by decide))).1
      · exact h c mem
    unfold Nat.toDigitsCore
    dsimp only
    split
    · exact more
    · exact ih _ _ more

theorem repr_digits (n : Nat) : (∀ c ∈ (Nat.repr n).data, c.isDigit = true) ∧ digits 0 (Nat.repr n).data = some n := by
  have text : (Nat.repr n).data = Nat.toDigitsCore 10 (n + 1) n [] := by simp [Nat.repr, Nat.toDigits]
  rw [text]
  exact ⟨core_digits _ _ _ (by simp), by rw [digits_core _ _ _ (by omega)]; rfl⟩

/-- `word` reads the digits of a number, with a sign in front or not. -/
theorem word_digits (n : Nat) (text : List Char) (all : ∀ c ∈ text, c.isDigit = true) (value : digits 0 text = some n)
    (filled : text ≠ []) : ((BitVec.ofInt 64 n).toInt = n → word text = some (.ofInt 64 n))
      ∧ ((BitVec.ofInt 64 (-(n : Int))).toInt = -(n : Int) → word ('-' :: text) = some (.ofInt 64 (-(n : Int)))) := by
  match text, filled with
  | c :: rest, _ =>
    have first : c ≠ '-' := by
      rintro rfl; exact absurd (all _ (List.mem_cons_self ..)) (by decide)
    constructor <;> intro fits
    · unfold word
      split
      · contradiction
      · rename_i same; exact absurd (List.cons.inj same).1 first
      · rename_i same; exact absurd (List.cons.inj same).1 first
      · simp only [value]; exact if_pos fits
    · simp only [word, value]
      exact if_pos fits

/-- The text of a number: no comma or `%` in it, and it reads back as that number. -/
theorem written (k : Int64) : (∀ c ∈ (decimal k).data, c ≠ ',' ∧ c ≠ '%') ∧ word (decimal k).data = some k.toBitVec
    ∧ (decimal k).data ≠ [] := by
  have back : BitVec.ofInt 64 k.toInt = k.toBitVec := BitVec.ofInt_toInt
  have clean : ∀ c : Char, c.isDigit = true → c ≠ ',' ∧ c ≠ '%' := by
    intro c h; constructor <;> (rintro rfl; exact absurd h (by decide))
  have ⟨all, value⟩ := repr_digits k.toInt.natAbs
  have filled : (Nat.repr k.toInt.natAbs).data ≠ [] := by
    intro empty
    rw [empty] at value
    have zero : k.toInt.natAbs = 0 := by simpa [digits] using value.symm
    rw [zero] at empty; exact absurd empty (by decide)
  have ⟨plain, signed⟩ := word_digits _ _ all value filled
  unfold decimal
  split
  · have text : ("-" ++ toString k.toInt.natAbs).data = '-' :: (Nat.repr k.toInt.natAbs).data := String.data_append
    have same : -(k.toInt.natAbs : Int) = k.toInt := by omega
    rw [text, signed (by rw [same, back]; rfl), same, back]
    refine ⟨?_, rfl, by simp⟩
    intro c mem
    rcases List.mem_cons.mp mem with rfl | mem
    · decide
    · exact clean c (all c mem)
  · show (∀ c ∈ (Nat.repr k.toInt.natAbs).data, _) ∧ word (Nat.repr k.toInt.natAbs).data = _ ∧ (Nat.repr _).data ≠ []
    have same : (k.toInt.natAbs : Int) = k.toInt := by omega
    rw [plain (by rw [same, back]; rfl), same, back]
    exact ⟨fun c mem => clean c (all c mem), rfl, filled⟩

/-- The value of one side of a comparison whose other nodes hold `x`. -/
def value (side : Expr) (x : Int64) : Int64 :=
  match side with
  | .integer k => k
  | _ => x

/-- What Osprey's comparisons of two `int`s mean, as statements about the numbers. -/
def means (op : String) (a b : Int64) : Option Bool :=
  match op with
  | "==" => some (decide (a = b))
  | "!=" => some (decide (a ≠ b))
  | "<" => some (decide (a.toInt < b.toInt))
  | "<=" => some (decide (a.toInt ≤ b.toInt))
  | ">" => some (decide (a.toInt > b.toInt))
  | ">=" => some (decide (a.toInt ≥ b.toInt))
  | _ => none

theorem until_comma (text rest : List Char) (clean : ∀ c ∈ text, c ≠ ',' ∧ c ≠ '%') :
    (text ++ ',' :: rest).takeWhile (· ≠ ',') = text ∧ (text ++ ',' :: rest).dropWhile (· ≠ ',') = ',' :: rest := by
  induction text with
  | nil => simp
  | cons c text ih =>
    have here := (clean c (by simp)).1
    have ⟨a, b⟩ := ih fun c mem => clean c (by simp [mem])
    simp_all

/-- A number is not read as the register. -/
theorem no_register (held : List Char) (k : Int64) (rest : List Char) :
    after ('%' :: held ++ [',', ' ']) ((decimal k).data ++ rest) = none ∧ (decimal k).data ≠ '%' :: held := by
  have ⟨clean, _, filled⟩ := written k
  match text : (decimal k).data, filled with
  | c :: more, _ =>
    have : c ≠ '%' := (clean c (by simp [text])).2
    exact ⟨by simp [after, Ne.symm this], by simp [this]⟩

/-- A number is some text. -/
theorem number_shown (k : Int64) : (decimal k).isEmpty = false := by
  have filled := (written k).2.2
  rw [Bool.eq_false_iff]
  intro empty
  have : decimal k = "" := by simpa [String.isEmpty] using empty
  exact filled (by rw [this]; rfl)

/-- A number stands as its text, and anything else as the register. -/
theorem operand_text (side : Expr) (held : String) : CompareCode.operand side held =
    match side with
    | .integer k => decimal k
    | _ => "%" ++ held := by
  match side with
  | .integer k => simp [CompareCode.operand, literal, number_shown]
  | .binary _ _ _ _ => rfl
  | .other => rfl

/-- The reader takes from a side what the side is worth. -/
theorem operand_reads (side : Expr) (held : String) (x : Int64) :
    LineReader.operand held.data x.toBitVec (CompareCode.operand side held).data = some (value side x).toBitVec := by
  rw [operand_text]
  unfold LineReader.operand
  match side with
  | .integer k => exact (if_neg (no_register held.data k []).2).trans (written k).2.1
  | .binary _ _ _ _ => exact if_pos String.data_append
  | .other => exact if_pos String.data_append

theorem operands_read (left right : Expr) (held : String) (x : Int64) :
    operands held.data x.toBitVec ((CompareCode.operand left held).data ++ ',' :: ' ' :: (CompareCode.operand right held).data)
      = some ((value left x).toBitVec, (value right x).toBitVec) := by
  have second := operand_reads right held x
  have named : ∀ rest, operands held.data x.toBitVec (("%" ++ held).data ++ ',' :: ' ' :: rest)
      = (LineReader.operand held.data x.toBitVec rest).map fun b => (x.toBitVec, b) := by
    intro rest
    have same : ("%" ++ held).data ++ ',' :: ' ' :: rest = ('%' :: held.data ++ [',', ' ']) ++ rest := by
      rw [String.data_append]; simp; rfl
    unfold operands; rw [same, after_self]
  rw [operand_text left]
  match left with
  | .integer k =>
    have ⟨clean, reads, _⟩ := written k
    have ⟨a, b⟩ := until_comma _ (' ' :: (CompareCode.operand right held).data) clean
    show operands _ _ ((decimal k).data ++ _) = _
    unfold operands
    rw [(no_register held.data k _).1]
    simp only [a, b, reads]
    simp [after, second, value]
  | .binary _ _ _ _ => exact (named _).trans (by rw [second]; rfl)
  | .other => exact (named _).trans (by rw [second]; rfl)

/-- The comparisons that Osprey's operators need. -/
def signed : List (String × (BitVec 64 → BitVec 64 → Bool)) :=
  [("eq", fun a b => a == b), ("ne", fun a b => a != b), ("slt", BitVec.slt), ("sle", BitVec.sle),
   ("sgt", fun a b => b.slt a), ("sge", fun a b => b.sle a)]

/-- The comparison that a line names is the one that it is read as, whatever stands behind the name. -/
theorem found (code : String) (compare : BitVec 64 → BitVec 64 → Bool) (held : List Char) (x : BitVec 64)
    (one : (code, compare) ∈ signed) (rest : List Char) :
    comparisons.findSome? (compared held x (code.data ++ " i64 ".data ++ rest))
      = (operands held x rest).map fun (a, b) => compare a b := by
  have texts : "eq".data = ['e', 'q'] ∧ "ne".data = ['n', 'e'] ∧ "slt".data = ['s', 'l', 't'] ∧ "sle".data = ['s', 'l', 'e']
      ∧ "sgt".data = ['s', 'g', 't'] ∧ "sge".data = ['s', 'g', 'e'] ∧ "ult".data = ['u', 'l', 't']
      ∧ "ule".data = ['u', 'l', 'e'] ∧ "ugt".data = ['u', 'g', 't'] ∧ "uge".data = ['u', 'g', 'e']
      ∧ " i64 ".data = [' ', 'i', '6', '4', ' '] := by decide
  simp only [signed, List.mem_cons, Prod.mk.injEq, List.not_mem_nil, or_false] at one
  rcases one with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
    cases h : operands held x rest <;> simp [comparisons, compared, texts, after, h]

theorem line_reads (code register held : String) (left right : Expr) (x : Int64) (compare : BitVec 64 → BitVec 64 → Bool)
    (one : (code, compare) ∈ signed) :
    answer (register ++ " = icmp " ++ code ++ " i64 " ++ CompareCode.operand left held ++ ", " ++ CompareCode.operand right held)
      register held x.toBitVec = some (compare (value left x).toBitVec (value right x).toBitVec) := by
  have same : (register ++ " = icmp " ++ code ++ " i64 " ++ CompareCode.operand left held ++ ", "
      ++ CompareCode.operand right held).data = (register.data ++ " = icmp ".data) ++ (code.data ++ " i64 ".data
      ++ ((CompareCode.operand left held).data ++ ',' :: ' ' :: (CompareCode.operand right held).data)) := by
    simp only [String.data_append, List.append_assoc]; rfl
  unfold answer
  rw [same, after_self, Option.bind_some, found code compare _ _ one, operands_read]; rfl

/-- What an operator means is the comparison whose name the line gets, and an operator that is no comparison has neither. -/
theorem named_as_meant (op : String) : (predicate op = "" ∧ ∀ a b, means op a b = none) ∨
    ∃ compare, (predicate op, compare) ∈ signed ∧ (predicate op).isEmpty = false
      ∧ ∀ a b, means op a b = some (compare a.toBitVec b.toBitVec) := by
  have equal (a b : Int64) : (a.toBitVec == b.toBitVec) = decide (a = b) := by
    rw [Bool.eq_iff_iff]; simp [Int64.toBitVec_inj]
  unfold predicate means
  split
  · exact .inr ⟨fun a b => a == b, by simp [signed], by decide, fun a b => by simp [equal]⟩
  · exact .inr ⟨fun a b => a != b, by simp [signed], by decide, fun a b => by simp [bne, equal]⟩
  · exact .inr ⟨BitVec.slt, by simp [signed], by decide, fun _ _ => rfl⟩
  · exact .inr ⟨BitVec.sle, by simp [signed], by decide, fun _ _ => rfl⟩
  · exact .inr ⟨fun a b => b.slt a, by simp [signed], by decide, fun _ _ => rfl⟩
  · exact .inr ⟨fun a b => b.sle a, by simp [signed], by decide, fun _ _ => rfl⟩
  · exact .inl ⟨rfl, fun _ _ => by split <;> simp_all⟩

/-- Whether the program writes a number on this side. -/
def isNumber : Expr → Bool
  | .integer _ => true
  | _ => false

theorem number_found (left right : Expr) :
    (literal left ++ literal right).isEmpty = !(isNumber left || isNumber right) := by
  have joined (a b : String) : (a ++ b).isEmpty = (a.isEmpty && b.isEmpty) := by
    rw [Bool.eq_iff_iff, Bool.and_eq_true]; simp [String.isEmpty]
  have one (side : Expr) : (literal side).isEmpty = !isNumber side := by
    match side with
    | .integer k => exact number_shown k
    | .binary _ _ _ _ => rfl
    | .other => rfl
  rw [joined, one, one, Bool.not_or]

/-- **Every comparison with a written number, for every number.** Whatever the operator, the numbers, the register's name and the
name and value of the other side: the line that the compiler writes puts into its register what the operator means. -/
theorem compares_as_written (op : String) (left right : Expr) (position : Option UInt32) (register held : String) (x : Int64)
    (number : isNumber left = true ∨ isNumber right = true) :
    ((compareWritten (.binary op left right position) register held).bind fun line => answer line register held x.toBitVec)
      = means op (value left x) (value right x) := by
  have some_ : (isNumber left || isNumber right) = true := by simpa using number
  simp only [compareWritten, compareSides, number_found, some_, Bool.not_true, Bool.or_false]
  rcases named_as_meant op with ⟨none_, meant⟩ | ⟨compare, one, shown, meant⟩
  · rw [none_, meant]; rfl
  · rw [shown, meant]; exact line_reads (predicate op) register held left right x compare one

/-- An operator that compares nothing, such as `+`, gets no line, not just none that can be read. -/
theorem compares_nothing (op : String) (left right : Expr) (position : Option UInt32) (register held : String)
    (other : means op 0 0 = none) : compareWritten (.binary op left right position) register held = none := by
  rcases named_as_meant op with ⟨none_, _⟩ | ⟨_, _, _, meant⟩
  · simp only [compareWritten, compareSides, none_]; rfl
  · rw [meant] at other; cases other

/-- A comparison that names no number gets no line here: `gen_comparison` writes that one. -/
theorem nothing_written (op : String) (left right : Expr) (position : Option UInt32) (register held : String)
    (left_ : isNumber left = false) (right_ : isNumber right = false) :
    compareWritten (.binary op left right position) register held = none := by
  simp [compareWritten, compareSides, number_found, left_, right_]

/-- `x < k` for every `k`: the shape most programs have, said outright. -/
theorem register_below_number (position : Option UInt32) (register held : String) (x k : Int64) :
    ((compareWritten (.binary "<" .other (.integer k) position) register held).bind fun line =>
      answer line register held x.toBitVec) = some (decide (x < k)) := by
  rw [compares_as_written _ _ _ _ _ _ _ (.inr rfl)]
  simp [means, value, Int64.lt_iff_toInt_lt]

/-- `3 < 5`: both numbers are written, so the answer hangs on no register. -/
theorem number_below_number (position : Option UInt32) (register held : String) (x a b : Int64) :
    ((compareWritten (.binary "<" (.integer a) (.integer b) position) register held).bind fun line =>
      answer line register held x.toBitVec) = some (decide (a < b)) := by
  rw [compares_as_written _ _ _ _ _ _ _ (.inl rfl)]
  simp [means, value, Int64.lt_iff_toInt_lt]

end codegen.CompareCodeProofs
