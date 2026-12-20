/- [FFI-STRUCT-VALUE] Kernel-checked proofs (`axioms: none`) for C struct-by-value
   FFI eligibility, layout invariants, stack-slot safety, and five-target ABI
   classification (Apple ARM64, Linux ARM64 AAPCS64, x86-64 System V, Windows x64,
   and wasm32). Replayed on `check-batch.{gc,arc,wasm}` via `verify_osprey_kernel.sh`. -/

namespace FfiStructAbi

/-! ## 1. FFI record field eligibility: non-C types never pass as C value structs -/

inductive FieldTy where
  | scalarInt
  | scalarBool
  | scalarFloat32
  | scalarFloat64
  | ptr
  | string
  | closure
  | list
  | union
  | generic
  | recursive

def isFfiValueField : FieldTy → Bool
  | .scalarInt | .scalarBool | .scalarFloat32 | .scalarFloat64 | .ptr => true
  | .string | .closure | .list | .union | .generic | .recursive => false

def isFfiStructFields : List FieldTy → Bool
  | [] => false
  | f :: rest => isFfiValueField f && rest.all isFfiValueField

theorem empty_record_rejected : isFfiStructFields [] = false := rfl

theorem string_field_rejected (rest : List FieldTy) :
    isFfiStructFields (.string :: rest) = false := rfl

theorem closure_field_rejected (rest : List FieldTy) :
    isFfiStructFields (.closure :: rest) = false := rfl

theorem list_field_rejected (rest : List FieldTy) :
    isFfiStructFields (.list :: rest) = false := rfl

theorem union_field_rejected (rest : List FieldTy) :
    isFfiStructFields (.union :: rest) = false := rfl

theorem generic_field_rejected (rest : List FieldTy) :
    isFfiStructFields (.generic :: rest) = false := rfl

theorem recursive_field_rejected (rest : List FieldTy) :
    isFfiStructFields (.recursive :: rest) = false := rfl

theorem ts_node_fields_accepted :
    isFfiStructFields
      [.scalarInt, .scalarInt, .scalarInt, .scalarInt, .ptr, .ptr] = true := rfl

/-! ## 2. Target ABI classification across all five C ABIs -/

inductive CAbi where
  | appleArm64
  | linuxArm64
  | sysvX86_64
  | windowsX64
  | wasm32

inductive ParamKind where
  | direct
  | indirectCopy
  | byVal

inductive ReturnKind where
  | direct
  | sret

inductive EightbyteClass where
  | noClass
  | sse
  | integer

def mergeEightbyte : EightbyteClass → EightbyteClass → EightbyteClass
  | .noClass, c => c
  | c, .noClass => c
  | .integer, _ => .integer
  | _, .integer => .integer
  | .sse, .sse => .sse

theorem mergeEightbyte_comm : ∀ a b : EightbyteClass, mergeEightbyte a b = mergeEightbyte b a
  | .noClass, .noClass => rfl
  | .noClass, .sse => rfl
  | .noClass, .integer => rfl
  | .sse, .noClass => rfl
  | .sse, .sse => rfl
  | .sse, .integer => rfl
  | .integer, .noClass => rfl
  | .integer, .sse => rfl
  | .integer, .integer => rfl

theorem mergeEightbyte_assoc (a b c : EightbyteClass) :
    mergeEightbyte (mergeEightbyte a b) c = mergeEightbyte a (mergeEightbyte b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem integer_dominates_sse (c : EightbyteClass) :
    mergeEightbyte .integer c = .integer := by
  cases c <;> rfl

def isWin64DirectSize (sz : Nat) : Bool :=
  sz == 1 || sz == 2 || sz == 4 || sz == 8

def classifyParam (abi : CAbi) (totalSize : Nat) (leafCount : Nat) (isHfa : Bool)
    (regsFit : Bool) : ParamKind :=
  match abi with
  | .appleArm64 | .linuxArm64 =>
    if isHfa then .direct
    else if totalSize <= 16 then .direct
    else .indirectCopy
  | .windowsX64 =>
    if isWin64DirectSize totalSize then .direct else .indirectCopy
  | .sysvX86_64 =>
    if regsFit && totalSize <= 16 then .direct else .byVal
  | .wasm32 =>
    if leafCount == 1 then .direct else .byVal

def classifyReturn (abi : CAbi) (totalSize : Nat) (leafCount : Nat) (isHfa : Bool) : ReturnKind :=
  match abi with
  | .appleArm64 | .linuxArm64 =>
    if isHfa then .direct
    else if totalSize <= 16 then .direct
    else .sret
  | .windowsX64 =>
    if isWin64DirectSize totalSize then .direct else .sret
  | .sysvX86_64 =>
    if totalSize <= 16 then .direct else .sret
  | .wasm32 =>
    if leafCount == 1 then .direct else .sret

/-- A 32-byte `TSNode` (non-HFA, 6 leaves) NEVER passes or returns directly on
    any target ABI: ARM64 and Windows x64 pass an indirect stack copy, SysV
    x86-64 and wasm32 pass `byval`, and all five return via `sret`. -/
theorem ts_node_never_direct_param :
    ∀ abi : CAbi, classifyParam abi 32 6 false true ≠ .direct
  | .appleArm64 => by intro h; cases h
  | .linuxArm64 => by intro h; cases h
  | .sysvX86_64 => by intro h; cases h
  | .windowsX64 => by intro h; cases h
  | .wasm32 => by intro h; cases h

theorem ts_node_always_sret_return :
    ∀ abi : CAbi, classifyReturn abi 32 6 false = .sret
  | .appleArm64 => rfl
  | .linuxArm64 => rfl
  | .sysvX86_64 => rfl
  | .windowsX64 => rfl
  | .wasm32 => rfl

/-- ARM64 HFA (e.g., 3 doubles = 24B, 4 doubles = 32B) passes and returns directly
    in FP registers, whereas 5 doubles (40B, not HFA) uses indirect copy + sret. -/
theorem arm64_hfa_direct_and_five_doubles_indirect :
    classifyParam .appleArm64 24 3 true true = .direct ∧
    classifyReturn .appleArm64 24 3 true = .direct ∧
    classifyParam .linuxArm64 32 4 true true = .direct ∧
    classifyReturn .linuxArm64 32 4 true = .direct ∧
    classifyParam .appleArm64 40 5 false true = .indirectCopy ∧
    classifyReturn .appleArm64 40 5 false = .sret :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩

/-- Windows x64 passes only power-of-two sizes {1, 2, 4, 8} directly; 3-byte
    `Odd3` and 16-byte `Pair16` always use indirect copy + sret. -/
theorem win64_power_of_two_only :
    classifyParam .windowsX64 1 1 false true = .direct ∧
    classifyParam .windowsX64 3 3 false true = .indirectCopy ∧
    classifyReturn .windowsX64 3 3 false = .sret ∧
    classifyParam .windowsX64 8 2 false true = .direct ∧
    classifyParam .windowsX64 16 2 false true = .indirectCopy ∧
    classifyReturn .windowsX64 16 2 false = .sret :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩

/-- SysV x86-64 register exhaustion spills the whole struct to `byval` without
    splitting half-in-registers, half-on-stack. -/
theorem sysv_spill_forces_byval (totalSize leafCount : Nat) (isHfa : Bool) :
    classifyParam .sysvX86_64 totalSize leafCount isHfa false = .byVal := rfl

/-- SysV register budget after `sret` starts at 5 GP registers (rdi reserved),
    so 4 integer args leave only 1 GP reg and spill a 2-GP struct (`Pair16`). -/
def sysvFits (hasSret : Bool) (priorGp : Nat) (needGp : Nat) : Bool :=
  let startGp := if hasSret then 5 else 6
  needGp <= startGp - priorGp

theorem sysv_spill_after_five_ints : sysvFits false 5 2 = false := rfl
theorem sysv_spill_after_four_ints_with_sret : sysvFits true 4 2 = false := rfl
theorem sysv_fits_after_four_ints_no_sret : sysvFits false 4 2 = true := rfl

/-! ## 3. Stack slot buffer safety: allocated bytes cover both struct & coercion -/

def maxNat (a b : Nat) : Nat := if a <= b then b else a

def arm64SlotBytes (totalSize : Nat) (isHfa : Bool) : Nat :=
  if isHfa then totalSize
  else if totalSize <= 8 then 8
  else if totalSize <= 16 then 16
  else totalSize

theorem arm64_slot_covers_small_and_medium :
    arm64SlotBytes 1 false = 8 ∧
    arm64SlotBytes 3 false = 8 ∧
    arm64SlotBytes 4 false = 8 ∧
    arm64SlotBytes 8 false = 8 ∧
    arm64SlotBytes 12 false = 16 ∧
    arm64SlotBytes 16 false = 16 ∧
    arm64SlotBytes 32 false = 32 :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

theorem arm64_slot_never_smaller_than_struct (totalSize : Nat) (isHfa : Bool) :
    totalSize ≤ arm64SlotBytes totalSize isHfa := by
  unfold arm64SlotBytes
  split
  · exact Nat.le_refl totalSize
  · split
    · assumption
    · split
      · assumption
      · exact Nat.le_refl totalSize

/-! ## 4. C99/C11 natural alignment layout: `TSNode` = 32B, `TSRange` = 24B, `AlignPad` = 16B -/

def alignUp (offset align : Nat) : Nat :=
  if align <= 1 then offset
  else
    let rem := offset % align
    if rem = 0 then offset else offset + (align - rem)

def layoutStep (st : Nat × Nat) (fieldSizeAlign : Nat × Nat) : Nat × Nat :=
  let off := alignUp st.1 fieldSizeAlign.2
  (off + fieldSizeAlign.1, maxNat st.2 fieldSizeAlign.2)

def structLayout (fields : List (Nat × Nat)) : Nat × Nat :=
  let endState := fields.foldl layoutStep (0, 1)
  (alignUp endState.1 endState.2, endState.2)

def placedFields : Nat → List (Nat × Nat) → List (Nat × Nat × Nat)
  | _, [] => []
  | cur, (sz, al) :: rest =>
    let off := alignUp cur al
    (off, sz, al) :: placedFields (off + sz) rest

def layoutEndOffset : Nat → List (Nat × Nat) → Nat
  | cur, [] => cur
  | cur, (sz, al) :: rest => layoutEndOffset (alignUp cur al + sz) rest

def layoutMaxAlign : Nat → List (Nat × Nat) → Nat
  | ma, [] => ma
  | ma, (_, al) :: rest => layoutMaxAlign (maxNat ma al) rest

def layoutTotalSize (fields : List (Nat × Nat)) : Nat :=
  alignUp (layoutEndOffset 0 fields) (layoutMaxAlign 1 fields)

inductive AllAligned : List (Nat × Nat × Nat) → Prop where
  | nil : AllAligned []
  | cons {off sz al rest} :
      (0 < al → off % al = 0) → AllAligned rest → AllAligned ((off, sz, al) :: rest)

inductive NonOverlapping : Nat → List (Nat × Nat × Nat) → Prop where
  | nil (bound : Nat) : NonOverlapping bound []
  | cons {bound off sz al rest} :
      bound ≤ off → NonOverlapping (off + sz) rest → NonOverlapping bound ((off, sz, al) :: rest)

inductive AllWithin (limit : Nat) : List (Nat × Nat × Nat) → Prop where
  | nil : AllWithin limit []
  | cons {off sz al rest} :
      off + sz ≤ limit → AllWithin limit rest → AllWithin limit ((off, sz, al) :: rest)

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

theorem placedFields_all_aligned (cur : Nat) :
    ∀ fields : List (Nat × Nat), AllAligned (placedFields cur fields)
  | [] => AllAligned.nil
  | (sz, al) :: rest =>
    AllAligned.cons
      (fun hpos => alignUp_mod_zero cur al hpos)
      (placedFields_all_aligned (alignUp cur al + sz) rest)

theorem placedFields_no_overlap (cur : Nat) :
    ∀ fields : List (Nat × Nat), NonOverlapping cur (placedFields cur fields)
  | [] => NonOverlapping.nil cur
  | (sz, al) :: rest =>
    NonOverlapping.cons
      (alignUp_ge cur al)
      (placedFields_no_overlap (alignUp cur al + sz) rest)

private theorem layoutEndOffset_ge (cur : Nat) :
    ∀ fields : List (Nat × Nat), cur ≤ layoutEndOffset cur fields
  | [] => Nat.le_refl cur
  | (sz, al) :: rest =>
    Nat.le_trans
      (Nat.le_trans (alignUp_ge cur al) (Nat.le_add_right (alignUp cur al) sz))
      (layoutEndOffset_ge (alignUp cur al + sz) rest)

private theorem placedFields_within_end (cur : Nat) :
    ∀ fields : List (Nat × Nat), AllWithin (layoutEndOffset cur fields) (placedFields cur fields)
  | [] => AllWithin.nil
  | (sz, al) :: rest =>
    AllWithin.cons
      (layoutEndOffset_ge (alignUp cur al + sz) rest)
      (placedFields_within_end (alignUp cur al + sz) rest)

private theorem allWithin_mono {a b : Nat} (hle : a ≤ b) :
    ∀ {xs : List (Nat × Nat × Nat)}, AllWithin a xs → AllWithin b xs
  | [], AllWithin.nil => AllWithin.nil
  | _ :: _, AllWithin.cons h hd => AllWithin.cons (Nat.le_trans h hle) (allWithin_mono hle hd)

theorem placedFields_within_totalSize (fields : List (Nat × Nat)) :
    AllWithin (layoutTotalSize fields) (placedFields 0 fields) :=
  allWithin_mono
    (alignUp_ge (layoutEndOffset 0 fields) (layoutMaxAlign 1 fields))
    (placedFields_within_end 0 fields)

private theorem layoutMaxAlign_pos (ma : Nat) (h : 0 < ma) :
    ∀ fields : List (Nat × Nat), 0 < layoutMaxAlign ma fields
  | [] => h
  | (_, al) :: rest => layoutMaxAlign_pos (maxNat ma al) (Nat.lt_of_lt_of_le h (maxNat_ge_left ma al)) rest

theorem layoutTotalSize_mod_align_zero (fields : List (Nat × Nat)) :
    layoutTotalSize fields % layoutMaxAlign 1 fields = 0 :=
  alignUp_mod_zero
    (layoutEndOffset 0 fields)
    (layoutMaxAlign 1 fields)
    (layoutMaxAlign_pos 1 Nat.zero_lt_one fields)

theorem ts_node_layout_exact :
    structLayout [(4, 4), (4, 4), (4, 4), (4, 4), (8, 8), (8, 8)] = (32, 8) := rfl

theorem ts_range_layout_exact :
    structLayout [(8, 4), (8, 4), (4, 4), (4, 4)] = (24, 4) := rfl

theorem align_pad_layout_exact :
    structLayout [(1, 1), (8, 8)] = (16, 8) := rfl

theorem mixed12_tail_padded_exact :
    structLayout [(8, 8), (4, 4)] = (16, 8) := rfl

theorem odd3_layout_exact :
    structLayout [(1, 1), (1, 1), (1, 1)] = (3, 1) := rfl

theorem wasm32_ts_node_layout_exact :
    structLayout [(4, 4), (4, 4), (4, 4), (4, 4), (4, 4), (4, 4)] = (24, 4) := rfl

end FfiStructAbi
