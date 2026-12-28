/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Would generate: src/toolchain/crates/osprey-codegen/src/c_struct.rs#build
   Why not yet: the C struct layout is handwritten Rust; the generator does not emit it yet. Nothing in this folder is linked to shipped code, so nothing here counts.
   Restored from git 630e1f6b^:src/toolchain/benchmarks/proof/tools/CStructLayout.lean. Its header was rewritten to match the current tree; the theorems are unchanged. -/
/- [FFI-STRUCT-VALUE] The C layout of an FFI record: where each scalar leaf of an
   arbitrarily nested record goes, how large the record is and how it aligns.

   The theorems hold for every record. They no longer speak about the shipped compiler: the tie this comment used to
   name is gone. `lean_cases.rs`, `CStructLayoutCases.txt` and `scripts/proof/c-struct-layout.sh` are not in the
   repository, so nothing replays these cases through `CStructLayout::build` in `c_struct.rs`. The shipped build
   (`build`, `push_leaves`) takes its padding and offsets from `c_struct/layout_math.lean`. Whether these theorems
   still fit that code has not been checked. Nothing here ties them to shipped code. -/
namespace CStructLayout

/-- A field an `extern` record may hold ([FFI-STRUCT-VALUE]). -/
inductive Field where
  | scalar (bytes : Nat)
  | ptr
  | record (fields : List Field)

def alignUp (offset align : Nat) : Nat :=
  if align <= 1 then offset
  else
    let rem := offset % align
    if rem = 0 then offset else offset + (align - rem)

def maxNat (a b : Nat) : Nat := if a <= b then b else a

mutual
  def fieldSize (ptrBytes : Nat) : Field → Nat
    | .scalar bytes => bytes
    | .ptr => ptrBytes
    | .record fs => alignUp (endOffset 0 ptrBytes fs) (maxAlign 1 ptrBytes fs)

  def fieldAlign (ptrBytes : Nat) : Field → Nat
    | .scalar bytes => bytes
    | .ptr => ptrBytes
    | .record fs => maxAlign 1 ptrBytes fs

  def endOffset (cur ptrBytes : Nat) : List Field → Nat
    | [] => cur
    | f :: rest => endOffset (alignUp cur (fieldAlign ptrBytes f) + fieldSize ptrBytes f) ptrBytes rest

  def maxAlign (ma ptrBytes : Nat) : List Field → Nat
    | [] => ma
    | f :: rest => maxAlign (maxNat ma (fieldAlign ptrBytes f)) ptrBytes rest
end

def totalSize (ptrBytes : Nat) (fs : List Field) : Nat :=
  alignUp (endOffset 0 ptrBytes fs) (maxAlign 1 ptrBytes fs)

/- Each scalar leaf as `(offset, bytes)`, a nested record's leaves moved to
   where the record itself was placed. -/
mutual
  def leavesOf (base ptrBytes : Nat) : Field → List (Nat × Nat)
    | .scalar bytes => [(base, bytes)]
    | .ptr => [(base, ptrBytes)]
    | .record fs => leaves base 0 ptrBytes fs

  def leaves (base rel ptrBytes : Nat) : List Field → List (Nat × Nat)
    | [] => []
    | f :: rest =>
      leavesOf (base + alignUp rel (fieldAlign ptrBytes f)) ptrBytes f ++
        leaves base (alignUp rel (fieldAlign ptrBytes f) + fieldSize ptrBytes f) ptrBytes rest
end

/-- Every leaf starts at or after the end of the one before it (so no two
    overlap), and all lie in `[lo, hi]`. -/
inductive Placed (hi : Nat) : Nat → List (Nat × Nat) → Prop where
  | nil {lo} : lo ≤ hi → Placed hi lo []
  | cons {lo off bytes rest} :
      lo ≤ off → Placed hi (off + bytes) rest → Placed hi lo ((off, bytes) :: rest)

private theorem maxNat_ge_left (a b : Nat) : a ≤ maxNat a b := by
  unfold maxNat
  split
  · assumption
  · exact Nat.le_refl a

theorem alignUp_ge (offset align : Nat) : offset ≤ alignUp offset align := by
  unfold alignUp
  split
  · exact Nat.le_refl offset
  · dsimp only
    split
    · exact Nat.le_refl offset
    · exact Nat.le_add_right offset (align - offset % align)

private theorem mod_add_sub_mod_eq_zero (offset align : Nat) (hpos : 0 < align) :
    (offset + (align - offset % align)) % align = 0 := by
  have hlt : offset % align < align := Nat.mod_lt offset hpos
  have hle : offset % align ≤ align := Nat.le_of_lt hlt
  have hdiv : align * (offset / align) + offset % align = offset := Nat.div_add_mod offset align
  have hsum : offset + (align - offset % align) = align * (offset / align) + align :=
    Eq.trans
      (congrArg (fun x => x + (align - offset % align)) hdiv.symm)
      (Eq.trans
        (Nat.add_assoc (align * (offset / align)) (offset % align) (align - offset % align))
        (congrArg (fun x => align * (offset / align) + x) (Nat.add_sub_cancel' hle)))
  rw [hsum, Nat.add_mod_right, Nat.mul_mod_right]

theorem alignUp_mod_zero (offset align : Nat) (hpos : 0 < align) :
    alignUp offset align % align = 0 := by
  unfold alignUp
  split
  · rename_i hle1
    have h1 : align = 1 := Nat.le_antisymm hle1 hpos
    rw [h1]
    exact Nat.mod_one offset
  · dsimp only
    split
    · assumption
    · exact mod_add_sub_mod_eq_zero offset align hpos

private theorem endOffset_ge (cur ptrBytes : Nat) :
    ∀ fs : List Field, cur ≤ endOffset cur ptrBytes fs
  | [] => Nat.le_refl cur
  | f :: rest =>
    Nat.le_trans
      (Nat.le_trans (alignUp_ge cur (fieldAlign ptrBytes f))
        (Nat.le_add_right (alignUp cur (fieldAlign ptrBytes f)) (fieldSize ptrBytes f)))
      (endOffset_ge (alignUp cur (fieldAlign ptrBytes f) + fieldSize ptrBytes f) ptrBytes rest)

private theorem maxAlign_pos (ma ptrBytes : Nat) (h : 0 < ma) :
    ∀ fs : List Field, 0 < maxAlign ma ptrBytes fs
  | [] => h
  | f :: rest =>
    maxAlign_pos (maxNat ma (fieldAlign ptrBytes f)) ptrBytes
      (Nat.lt_of_lt_of_le h (maxNat_ge_left ma (fieldAlign ptrBytes f))) rest

/-- A record's size is a multiple of its alignment, so arrays of it stay aligned. -/
theorem size_is_a_multiple_of_alignment (ptrBytes : Nat) (fs : List Field) :
    totalSize ptrBytes fs % maxAlign 1 ptrBytes fs = 0 :=
  alignUp_mod_zero (endOffset 0 ptrBytes fs) (maxAlign 1 ptrBytes fs)
    (maxAlign_pos 1 ptrBytes Nat.zero_lt_one fs)

private theorem placed_append {hi mid : Nat} {ys : List (Nat × Nat)} :
    ∀ {lo : Nat} {xs : List (Nat × Nat)}, Placed mid lo xs → Placed hi mid ys → mid ≤ hi →
      Placed hi lo (xs ++ ys)
  | _, [], .nil h, .nil _, le => .nil (Nat.le_trans h le)
  | _, [], .nil h, .cons first rest, _ => .cons (Nat.le_trans h first) rest
  | _, _ :: _, .cons first rest, tail, le => .cons first (placed_append rest tail le)

private theorem placed_widen {lo lo' hi hi' : Nat} (low : lo' ≤ lo) (high : hi ≤ hi') :
    ∀ {xs : List (Nat × Nat)}, Placed hi lo xs → Placed hi' lo' xs
  | [], .nil h => .nil (Nat.le_trans low (Nat.le_trans h high))
  | _ :: _, .cons first rest =>
    .cons (Nat.le_trans low first) (placed_widen (Nat.le_refl _) high rest)

mutual
theorem leavesOf_placed (base ptrBytes : Nat) :
    ∀ f : Field, Placed (base + fieldSize ptrBytes f) base (leavesOf base ptrBytes f)
  | .scalar _ => .cons (Nat.le_refl _) (.nil (Nat.le_refl _))
  | .ptr => .cons (Nat.le_refl _) (.nil (Nat.le_refl _))
  | .record fs =>
    placed_widen (Nat.le_refl _)
      (Nat.add_le_add_left (alignUp_ge (endOffset 0 ptrBytes fs) (maxAlign 1 ptrBytes fs)) base)
      (leaves_placed base 0 ptrBytes fs)

theorem leaves_placed (base rel ptrBytes : Nat) :
    ∀ fs : List Field,
      Placed (base + endOffset rel ptrBytes fs) (base + rel) (leaves base rel ptrBytes fs)
  | [] => .nil (Nat.le_refl _)
  | f :: rest =>
    placed_append
        (placed_widen (Nat.add_le_add_left (alignUp_ge rel (fieldAlign ptrBytes f)) base)
          (Nat.le_of_eq (Nat.add_assoc _ _ _))
          (leavesOf_placed (base + alignUp rel (fieldAlign ptrBytes f)) ptrBytes f))
        (leaves_placed base (alignUp rel (fieldAlign ptrBytes f) + fieldSize ptrBytes f) ptrBytes rest)
        (Nat.add_le_add_left (endOffset_ge _ ptrBytes rest) base)
end

/-- No two leaves of a record overlap and none reaches past the record's size. -/
theorem leaves_are_disjoint_and_inside (ptrBytes : Nat) (fs : List Field) :
    Placed (totalSize ptrBytes fs) 0 (leaves 0 0 ptrBytes fs) :=
  placed_widen (Nat.le_refl _)
    (Nat.le_trans (Nat.le_of_eq (Nat.zero_add _))
      (alignUp_ge (endOffset 0 ptrBytes fs) (maxAlign 1 ptrBytes fs)))
    (leaves_placed 0 0 ptrBytes fs)

/-! ### The cases the compiler replays -/

/-- A field with the name the case file gives it. `lean_cases.rs` declares the
    same names as Osprey types. -/
def named : List (String × Field) :=
  let pair := .record [.scalar 1, .scalar 4]
  [("int8", .scalar 1), ("uint16", .scalar 2), ("uint32", .scalar 4), ("int", .scalar 8),
   ("Ptr", .ptr), ("Pair", pair), ("Deep", .record [.scalar 1, pair, .scalar 8]),
   ("bool", .scalar 1), ("float32", .scalar 4), ("float", .scalar 8)]

def lists : Nat → List (String × Field) → List (List (String × Field))
  | 0, _ => [[]]
  | n + 1, kinds => kinds.flatMap fun kind => (lists n kinds).map (kind :: ·)

def line (ptrBytes : Nat) (fs : List (String × Field)) : String :=
  let types := fs.map (·.2)
  let placed := (leaves 0 0 ptrBytes types).map fun (off, bytes) => s!"{off}:{bytes}"
  s!"{ptrBytes} {",".intercalate (fs.map (·.1))} {totalSize ptrBytes types} {maxAlign 1 ptrBytes types} {",".intercalate placed}"

def cases : List String :=
  let records := lists 1 named ++ lists 2 named ++ lists 3 (named.take 7)
  [8, 4].flatMap fun ptrBytes => records.map (line ptrBytes)

end CStructLayout

def main : IO Unit := CStructLayout.cases.forM IO.println
