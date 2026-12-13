/-! [BUILTIN-LIST-GET] The F64 literal fast path copies the same words into a
    fresh data block in source order. Words represent exact bit patterns. The
    comparison also preserves every slot beyond the initialized prefix. -/

namespace LiteralCopy
private theorem appendAssoc (a b c : List Nat) : (a ++ b) ++ c = a ++ (b ++ c) := by
  induction a with
  | nil => rfl
  | cons v a ih => exact congrArg (List.cons v) ih

private theorem appendNil (a : List Nat) : a ++ [] = a := by
  induction a with
  | nil => rfl
  | cons v a ih => exact congrArg (List.cons v) ih

def storeForward (front : List Nat) : List Nat → List Nat → List Nat
  | [], rest => front ++ rest
  | word :: words, _ :: rest => storeForward (front ++ [word]) words rest
  | word :: words, [] => storeForward (front ++ [word]) words []

theorem sequential_stores_equal_copy (words front old : List Nat) :
    storeForward front words old = front ++ words ++ old.drop words.length := by
  induction words generalizing front old with
  | nil =>
    rw [appendNil]
    rfl
  | cons word words ih =>
    have joined : (front ++ [word]) ++ words = front ++ (word :: words) :=
      appendAssoc front [word] words
    cases old with
    | nil =>
      change storeForward (front ++ [word]) words [] =
        front ++ (word :: words) ++ ([].drop (words.length + 1))
      rw [ih, List.drop_nil, List.drop_nil, joined]
    | cons _ old =>
      change storeForward (front ++ [word]) words old =
        front ++ (word :: words) ++ old.drop words.length
      rw [ih, joined]

theorem initialized_words_in_order (words : List Nat) :
    storeForward [] words [] = words := by
  rw [sequential_stores_equal_copy, List.drop_nil, appendNil]
  rfl

end LiteralCopy
