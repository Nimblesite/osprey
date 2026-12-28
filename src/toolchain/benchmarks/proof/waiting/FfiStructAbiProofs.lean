/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Would generate: src/toolchain/crates/osprey-codegen/src/c_struct/classify.rs#classify_param
   Why not yet: the C struct classifier is handwritten Rust; the generator does not emit it yet. Nothing in this folder is linked to shipped code, so nothing here counts.
   Restored from git e4cd9aff^:src/toolchain/benchmarks/proof/error-model/FfiStructAbiProofs.lean in the same form. -/
/- [FFI-STRUCT-VALUE] Kernel-checked proofs for C struct-by-value FFI
   eligibility (including arbitrarily nested records and universal membership
   rejection), recursive C99/C11 natural-alignment layout & leaf-rebasing
   bounds, stack-slot safety, and five-target ABI classification (Apple ARM64,
   Linux ARM64 AAPCS64, x86-64 System V with GP/SSE register budgets, Windows
   x64 exact power-of-two iff, and wasm32). Its replay on `check-batch.{gc,arc,wasm}` through `verify_osprey_kernel.sh`
   is not in the repository, so nothing replays these theorems on shipped code. -/

namespace FfiStructAbi

/-! ## 1. FFI record field eligibility: nested records & universal rejection -/

inductive FieldTy where
  | scalarInt (bytes : Nat)
  | scalarBool
  | scalarFloat32
  | scalarFloat64
  | ptr
  | record (fields : List FieldTy)
  | string
  | closure
  | list
  | union
  | generic
  | recursive

mutual
  def isFfiValueField : FieldTy → Bool
    | .scalarInt _ | .scalarBool | .scalarFloat32 | .scalarFloat64 | .ptr => true
    | .record [] => false
    | .record (f :: rest) => isFfiValueField f && allFfiValueFields rest
    | .string | .closure | .list | .union | .generic | .recursive => false

  def allFfiValueFields : List FieldTy → Bool
    | [] => true
    | f :: rest => isFfiValueField f && allFfiValueFields rest
end

def isFfiStructFields : List FieldTy → Bool
  | [] => false
  | f :: rest => isFfiValueField f && allFfiValueFields rest

mutual
  def containsNonC : FieldTy → Bool
    | .scalarInt _ | .scalarBool | .scalarFloat32 | .scalarFloat64 | .ptr => false
    | .record [] => true
    | .record (f :: rest) => containsNonC f || anyContainsNonC rest
    | .string | .closure | .list | .union | .generic | .recursive => true

  def anyContainsNonC : List FieldTy → Bool
    | [] => false
    | f :: rest => containsNonC f || anyContainsNonC rest
end

private theorem bool_and_false_right (b : Bool) : (b && false) = false := by
  cases b <;> rfl

theorem allFfiValueFields_append_bad (before after : List FieldTy) (bad : FieldTy)
    (hbad : isFfiValueField bad = false) :
    allFfiValueFields (before ++ bad :: after) = false := by
  induction before with
  | nil =>
    change (isFfiValueField bad && allFfiValueFields after) = false
    rw [hbad]
    rfl
  | cons hd tl ih =>
    change (isFfiValueField hd && allFfiValueFields (tl ++ bad :: after)) = false
    rw [ih]
    exact bool_and_false_right (isFfiValueField hd)

/-- Universal rejection at ANY position in a record's field list (not just the head). -/
theorem bad_field_anywhere_rejected (before after : List FieldTy) (bad : FieldTy)
    (hbad : isFfiValueField bad = false) :
    isFfiStructFields (before ++ bad :: after) = false := by
  cases before with
  | nil =>
    change (isFfiValueField bad && allFfiValueFields after) = false
    rw [hbad]
    rfl
  | cons hd tl =>
    change (isFfiValueField hd && allFfiValueFields (tl ++ bad :: after)) = false
    rw [allFfiValueFields_append_bad tl after bad hbad]
    exact bool_and_false_right (isFfiValueField hd)

/-- Universal rejection of any nested record containing an invalid field at ANY position. -/
theorem nested_record_bad_field_rejected (before after : List FieldTy) (bad : FieldTy)
    (hbad : isFfiValueField bad = false) :
    isFfiValueField (.record (before ++ bad :: after)) = false := by
  cases before with
  | nil =>
    change (isFfiValueField bad && allFfiValueFields after) = false
    rw [hbad]
    rfl
  | cons hd tl =>
    change (isFfiValueField hd && allFfiValueFields (tl ++ bad :: after)) = false
    rw [allFfiValueFields_append_bad tl after bad hbad]
    exact bool_and_false_right (isFfiValueField hd)

mutual
  /-- Universal deep rejection: ANY non-C leaf or empty record at ANY nesting depth
      invalidates the enclosing `FieldTy`. -/
  theorem nonC_field_rejected_everywhere :
      ∀ (t : FieldTy), containsNonC t = true → isFfiValueField t = false
    | .scalarInt _, h => by cases h
    | .scalarBool, h => by cases h
    | .scalarFloat32, h => by cases h
    | .scalarFloat64, h => by cases h
    | .ptr, h => by cases h
    | .record [], _ => rfl
    | .record (f :: rest), h => by
      change (containsNonC f || anyContainsNonC rest) = true at h
      change (isFfiValueField f && allFfiValueFields rest) = false
      cases hf : containsNonC f
      · rw [hf] at h
        have hr : anyContainsNonC rest = true := h
        rw [anyNonC_list_rejected rest hr]
        exact bool_and_false_right (isFfiValueField f)
      · rw [nonC_field_rejected_everywhere f hf]
        rfl
    | .string, _ => rfl
    | .closure, _ => rfl
    | .list, _ => rfl
    | .union, _ => rfl
    | .generic, _ => rfl
    | .recursive, _ => rfl

  theorem anyNonC_list_rejected :
      ∀ (fs : List FieldTy), anyContainsNonC fs = true → allFfiValueFields fs = false
    | [], h => by cases h
    | f :: rest, h => by
      change (containsNonC f || anyContainsNonC rest) = true at h
      change (isFfiValueField f && allFfiValueFields rest) = false
      cases hf : containsNonC f
      · rw [hf] at h
        rw [anyNonC_list_rejected rest h]
        exact bool_and_false_right (isFfiValueField f)
      · rw [nonC_field_rejected_everywhere f hf]
        rfl
end

/-- Top-level export of `nonC_field_rejected_everywhere` for kernel replay. -/
theorem nonC_everywhere_rejected (t : FieldTy) (h : containsNonC t = true) :
    isFfiValueField t = false :=
  nonC_field_rejected_everywhere t h

theorem empty_record_rejected : isFfiStructFields [] = false := rfl

theorem string_field_rejected (before after : List FieldTy) :
    isFfiStructFields (before ++ .string :: after) = false :=
  bad_field_anywhere_rejected before after .string rfl

theorem closure_field_rejected (before after : List FieldTy) :
    isFfiStructFields (before ++ .closure :: after) = false :=
  bad_field_anywhere_rejected before after .closure rfl

theorem list_field_rejected (before after : List FieldTy) :
    isFfiStructFields (before ++ .list :: after) = false :=
  bad_field_anywhere_rejected before after .list rfl

theorem union_field_rejected (before after : List FieldTy) :
    isFfiStructFields (before ++ .union :: after) = false :=
  bad_field_anywhere_rejected before after .union rfl

theorem generic_field_rejected (before after : List FieldTy) :
    isFfiStructFields (before ++ .generic :: after) = false :=
  bad_field_anywhere_rejected before after .generic rfl

theorem recursive_field_rejected (before after : List FieldTy) :
    isFfiStructFields (before ++ .recursive :: after) = false :=
  bad_field_anywhere_rejected before after .recursive rfl

theorem ts_node_fields_accepted :
    isFfiStructFields
      [.scalarInt 4, .scalarInt 4, .scalarInt 4, .scalarInt 4, .ptr, .ptr] = true := rfl

theorem ts_range_nested_fields_accepted :
    isFfiStructFields
      [.record [.scalarInt 4, .scalarInt 4],
       .record [.scalarInt 4, .scalarInt 4],
       .scalarInt 4, .scalarInt 4] = true := rfl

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

/-- Universal ARM64 HFA + size characterization: on both Apple and Linux ARM64,
    any HFA passes and returns directly regardless of size, and any non-HFA
    passes/returns directly iff `totalSize ≤ 16`. -/
theorem arm64_param_direct_iff (abi : CAbi) (totalSize leafCount : Nat)
    (isHfa regsFit : Bool) (habi : abi = .appleArm64 ∨ abi = .linuxArm64) :
    classifyParam abi totalSize leafCount isHfa regsFit = .direct ↔
      (isHfa = true ∨ totalSize ≤ 16) := by
  rcases habi with rfl | rfl <;> (
    unfold classifyParam
    cases isHfa
    · dsimp only
      by_cases hle : totalSize ≤ 16
      · simp [hle]
      · simp [hle]
    · simp)

theorem arm64_return_direct_iff (abi : CAbi) (totalSize leafCount : Nat)
    (isHfa : Bool) (habi : abi = .appleArm64 ∨ abi = .linuxArm64) :
    classifyReturn abi totalSize leafCount isHfa = .direct ↔
      (isHfa = true ∨ totalSize ≤ 16) := by
  rcases habi with rfl | rfl <;> (
    unfold classifyReturn
    cases isHfa
    · dsimp only
      by_cases hle : totalSize ≤ 16
      · simp [hle]
      · simp [hle]
    · simp)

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

/-- Universal Windows x64 direct-passing characterization: a struct passes and
    returns directly if and only if its byte size is 1, 2, 4, or 8. -/
theorem win64_param_direct_iff (sz leafCount : Nat) (isHfa regsFit : Bool) :
    classifyParam .windowsX64 sz leafCount isHfa regsFit = .direct ↔
      (sz = 1 ∨ sz = 2 ∨ sz = 4 ∨ sz = 8) := by
  unfold classifyParam isWin64DirectSize
  by_cases h : (sz == 1 || sz == 2 || sz == 4 || sz == 8) = true
  · rw [if_pos h]
    constructor
    · intro _
      simp only [Bool.or_eq_true, beq_iff_eq] at h
      rcases h with (((h1 | h2) | h4) | h8)
      · exact Or.inl h1
      · exact Or.inr (Or.inl h2)
      · exact Or.inr (Or.inr (Or.inl h4))
      · exact Or.inr (Or.inr (Or.inr h8))
    · intro _; rfl
  · rw [if_neg h]
    constructor
    · intro hd; cases hd
    · intro hsz
      exfalso
      apply h
      simp only [Bool.or_eq_true, beq_iff_eq]
      rcases hsz with h1 | h2 | h4 | h8
      · exact Or.inl (Or.inl (Or.inl h1))
      · exact Or.inl (Or.inl (Or.inr h2))
      · exact Or.inl (Or.inr h4)
      · exact Or.inr h8

theorem win64_return_direct_iff (sz leafCount : Nat) (isHfa : Bool) :
    classifyReturn .windowsX64 sz leafCount isHfa = .direct ↔
      (sz = 1 ∨ sz = 2 ∨ sz = 4 ∨ sz = 8) := by
  unfold classifyReturn isWin64DirectSize
  by_cases h : (sz == 1 || sz == 2 || sz == 4 || sz == 8) = true
  · rw [if_pos h]
    constructor
    · intro _
      simp only [Bool.or_eq_true, beq_iff_eq] at h
      rcases h with (((h1 | h2) | h4) | h8)
      · exact Or.inl h1
      · exact Or.inr (Or.inl h2)
      · exact Or.inr (Or.inr (Or.inl h4))
      · exact Or.inr (Or.inr (Or.inr h8))
    · intro _; rfl
  · rw [if_neg h]
    constructor
    · intro hd; cases hd
    · intro hsz
      exfalso
      apply h
      simp only [Bool.or_eq_true, beq_iff_eq]
      rcases hsz with h1 | h2 | h4 | h8
      · exact Or.inl (Or.inl (Or.inl h1))
      · exact Or.inl (Or.inl (Or.inr h2))
      · exact Or.inl (Or.inr h4)
      · exact Or.inr h8

/-- Windows x64 concrete witnesses for power-of-two vs non-power-of-two sizes. -/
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

/-- Exact SysV x86-64 GP (6, or 5 when `sret` occupies `rdi`) and SSE (8)
    register-budget check tied directly into `classifyParam`. -/
def sysvRegsFit (hasSret : Bool) (priorGp priorSse needGp needSse : Nat) : Bool :=
  let maxGp := if hasSret then 5 else 6
  decide (priorGp + needGp ≤ maxGp) && decide (priorSse + needSse ≤ 8)

def classifySysvParam (totalSize : Nat) (hasSret : Bool)
    (priorGp priorSse needGp needSse : Nat) : ParamKind :=
  classifyParam .sysvX86_64 totalSize 0 false
    (sysvRegsFit hasSret priorGp priorSse needGp needSse)

/-- Universal SysV x86-64 direct-parameter iff tying `regsFit` to GP and SSE budgets. -/
theorem sysv_param_direct_iff (totalSize : Nat) (hasSret : Bool)
    (priorGp priorSse needGp needSse : Nat) :
    classifySysvParam totalSize hasSret priorGp priorSse needGp needSse = .direct ↔
      (priorGp + needGp ≤ (if hasSret then 5 else 6) ∧
       priorSse + needSse ≤ 8 ∧
       totalSize ≤ 16) := by
  unfold classifySysvParam classifyParam sysvRegsFit
  by_cases hgp : priorGp + needGp ≤ (if hasSret then 5 else 6)
  · by_cases hsse : priorSse + needSse ≤ 8
    · by_cases hsz : totalSize ≤ 16
      · simp [hgp, hsse, hsz]
      · simp [hgp, hsse, hsz]
    · simp [hgp, hsse]
  · simp [hgp]

/-- Any GP or SSE register exhaustion spills the entire SysV struct to `byval`. -/
theorem sysv_sse_exhaustion_spills_byval (totalSize : Nat) (hasSret : Bool)
    (priorGp priorSse needGp needSse : Nat) (hover : 8 < priorSse + needSse) :
    classifySysvParam totalSize hasSret priorGp priorSse needGp needSse = .byVal := by
  unfold classifySysvParam classifyParam sysvRegsFit
  have hnot : ¬ (priorSse + needSse ≤ 8) := Nat.not_le.mpr hover
  simp [hnot]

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

/-! ## 4. C99/C11 natural alignment layout (flat & arbitrarily nested records) -/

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

/-! ## 5. Recursive nested-record layout & leaf-rebasing bounds (`push_leaves`) -/

mutual
  def fieldSize (ptrBytes : Nat) : FieldTy → Nat
    | .scalarInt sz => sz
    | .scalarBool => 1
    | .scalarFloat32 => 4
    | .scalarFloat64 => 8
    | .ptr => ptrBytes
    | .record fs => alignUp (nestedEndOffset 0 ptrBytes fs) (nestedMaxAlign 1 ptrBytes fs)
    | _ => 0

  def fieldAlign (ptrBytes : Nat) : FieldTy → Nat
    | .scalarInt sz => sz
    | .scalarBool => 1
    | .scalarFloat32 => 4
    | .scalarFloat64 => 8
    | .ptr => ptrBytes
    | .record fs => nestedMaxAlign 1 ptrBytes fs
    | _ => 1

  def nestedEndOffset (cur ptrBytes : Nat) : List FieldTy → Nat
    | [] => cur
    | f :: rest =>
      let off := alignUp cur (fieldAlign ptrBytes f)
      nestedEndOffset (off + fieldSize ptrBytes f) ptrBytes rest

  def nestedMaxAlign (ma ptrBytes : Nat) : List FieldTy → Nat
    | [] => ma
    | f :: rest =>
      nestedMaxAlign (maxNat ma (fieldAlign ptrBytes f)) ptrBytes rest
end

def nestedTotalSize (ptrBytes : Nat) (fs : List FieldTy) : Nat :=
  alignUp (nestedEndOffset 0 ptrBytes fs) (nestedMaxAlign 1 ptrBytes fs)

-- Recursive leaf flattening with offset rebasing (`base + off`), matching
-- `CStructLayout::build` and `push_leaves` in `c_struct.rs`.
mutual
  def flattenField (base ptrBytes : Nat) : FieldTy → List (Nat × Nat)
    | .record fs => flattenFields base 0 ptrBytes fs
    | f => [(base, fieldSize ptrBytes f)]

  def flattenFields (base rel ptrBytes : Nat) : List FieldTy → List (Nat × Nat)
    | [] => []
    | f :: rest =>
      let off := alignUp rel (fieldAlign ptrBytes f)
      flattenField (base + off) ptrBytes f ++
        flattenFields base (off + fieldSize ptrBytes f) ptrBytes rest
end

inductive AllLeavesIn (lo hi : Nat) : List (Nat × Nat) → Prop where
  | nil : AllLeavesIn lo hi []
  | cons {off sz rest} :
      lo ≤ off → off + sz ≤ hi → AllLeavesIn lo hi rest → AllLeavesIn lo hi ((off, sz) :: rest)

inductive LeavesNonOverlapping : Nat → List (Nat × Nat) → Prop where
  | nil (bound : Nat) : LeavesNonOverlapping bound []
  | cons {bound off sz rest} :
      bound ≤ off → LeavesNonOverlapping (off + sz) rest → LeavesNonOverlapping bound ((off, sz) :: rest)

private theorem allLeavesIn_mono {lo1 lo2 hi1 hi2 : Nat} (hlo : lo2 ≤ lo1) (hhi : hi1 ≤ hi2) :
    ∀ {xs : List (Nat × Nat)}, AllLeavesIn lo1 hi1 xs → AllLeavesIn lo2 hi2 xs
  | [], AllLeavesIn.nil => AllLeavesIn.nil
  | _ :: _, AllLeavesIn.cons hl hr rest =>
    AllLeavesIn.cons (Nat.le_trans hlo hl) (Nat.le_trans hr hhi) (allLeavesIn_mono hlo hhi rest)

private theorem allLeavesIn_append {lo hi : Nat} :
    ∀ {xs ys : List (Nat × Nat)},
      AllLeavesIn lo hi xs → AllLeavesIn lo hi ys → AllLeavesIn lo hi (xs ++ ys)
  | [], _, AllLeavesIn.nil, hy => hy
  | _ :: _, _, AllLeavesIn.cons hl hr rest, hy =>
    AllLeavesIn.cons hl hr (allLeavesIn_append rest hy)

private theorem leavesNonOverlapping_mono {b1 b2 : Nat} (h : b2 ≤ b1) :
    ∀ {xs : List (Nat × Nat)}, LeavesNonOverlapping b1 xs → LeavesNonOverlapping b2 xs
  | [], LeavesNonOverlapping.nil _ => LeavesNonOverlapping.nil b2
  | _ :: _, LeavesNonOverlapping.cons hle rest =>
    LeavesNonOverlapping.cons (Nat.le_trans h hle) rest

private theorem leavesNonOverlapping_append_ge {lo mid : Nat} :
    ∀ {xs ys : List (Nat × Nat)},
      lo ≤ mid →
      LeavesNonOverlapping lo xs →
      AllLeavesIn 0 mid xs →
      LeavesNonOverlapping mid ys →
      LeavesNonOverlapping lo (xs ++ ys)
  | [], _, hlm, LeavesNonOverlapping.nil _, AllLeavesIn.nil, hy =>
    leavesNonOverlapping_mono hlm hy
  | (_, _) :: _, _, _, LeavesNonOverlapping.cons hle hrest, AllLeavesIn.cons _ hhi hrestIn, hy =>
    LeavesNonOverlapping.cons hle
      (leavesNonOverlapping_append_ge hhi hrest hrestIn hy)

private theorem nestedEndOffset_ge (cur ptrBytes : Nat) :
    ∀ fs : List FieldTy, cur ≤ nestedEndOffset cur ptrBytes fs
  | [] => Nat.le_refl cur
  | f :: rest =>
    Nat.le_trans
      (Nat.le_trans (alignUp_ge cur (fieldAlign ptrBytes f))
        (Nat.le_add_right (alignUp cur (fieldAlign ptrBytes f)) (fieldSize ptrBytes f)))
      (nestedEndOffset_ge (alignUp cur (fieldAlign ptrBytes f) + fieldSize ptrBytes f) ptrBytes rest)

private theorem nestedMaxAlign_pos (ma ptrBytes : Nat) (h : 0 < ma) :
    ∀ fs : List FieldTy, 0 < nestedMaxAlign ma ptrBytes fs
  | [] => h
  | f :: rest =>
    nestedMaxAlign_pos (maxNat ma (fieldAlign ptrBytes f)) ptrBytes
      (Nat.lt_of_lt_of_le h (maxNat_ge_left ma (fieldAlign ptrBytes f))) rest

/-- Every nested struct's total size is a multiple of its maximum alignment. -/
theorem nested_totalSize_mod_align_zero (ptrBytes : Nat) (fs : List FieldTy) :
    nestedTotalSize ptrBytes fs % nestedMaxAlign 1 ptrBytes fs = 0 :=
  alignUp_mod_zero
    (nestedEndOffset 0 ptrBytes fs)
    (nestedMaxAlign 1 ptrBytes fs)
    (nestedMaxAlign_pos 1 ptrBytes Nat.zero_lt_one fs)

mutual
  /-- Universal leaf rebasing bounds: EVERY scalar leaf inside an arbitrarily
      nested `FieldTy` placed at `base` lies within `[base, base + fieldSize f]`. -/
  theorem nested_leaf_rebase_bounds (base ptrBytes : Nat) :
      ∀ (f : FieldTy), AllLeavesIn base (base + fieldSize ptrBytes f) (flattenField base ptrBytes f)
    | .scalarInt sz => AllLeavesIn.cons (Nat.le_refl base) (Nat.le_refl (base + sz)) AllLeavesIn.nil
    | .scalarBool => AllLeavesIn.cons (Nat.le_refl base) (Nat.le_refl (base + 1)) AllLeavesIn.nil
    | .scalarFloat32 => AllLeavesIn.cons (Nat.le_refl base) (Nat.le_refl (base + 4)) AllLeavesIn.nil
    | .scalarFloat64 => AllLeavesIn.cons (Nat.le_refl base) (Nat.le_refl (base + 8)) AllLeavesIn.nil
    | .ptr => AllLeavesIn.cons (Nat.le_refl base) (Nat.le_refl (base + ptrBytes)) AllLeavesIn.nil
    | .string => AllLeavesIn.cons (Nat.le_refl base) (Nat.le_refl (base + 0)) AllLeavesIn.nil
    | .closure => AllLeavesIn.cons (Nat.le_refl base) (Nat.le_refl (base + 0)) AllLeavesIn.nil
    | .list => AllLeavesIn.cons (Nat.le_refl base) (Nat.le_refl (base + 0)) AllLeavesIn.nil
    | .union => AllLeavesIn.cons (Nat.le_refl base) (Nat.le_refl (base + 0)) AllLeavesIn.nil
    | .generic => AllLeavesIn.cons (Nat.le_refl base) (Nat.le_refl (base + 0)) AllLeavesIn.nil
    | .recursive => AllLeavesIn.cons (Nat.le_refl base) (Nat.le_refl (base + 0)) AllLeavesIn.nil
    | .record fs => by
      have hfs := nested_fields_rebase_bounds base 0 ptrBytes fs
      have hlo : base ≤ base + 0 := Nat.le_refl base
      have hhi : base + nestedEndOffset 0 ptrBytes fs ≤
          base + alignUp (nestedEndOffset 0 ptrBytes fs) (nestedMaxAlign 1 ptrBytes fs) :=
        Nat.add_le_add_left (alignUp_ge (nestedEndOffset 0 ptrBytes fs) (nestedMaxAlign 1 ptrBytes fs)) base
      exact allLeavesIn_mono hlo hhi hfs

  theorem nested_fields_rebase_bounds (base rel ptrBytes : Nat) :
      ∀ (fs : List FieldTy),
        AllLeavesIn (base + rel) (base + nestedEndOffset rel ptrBytes fs)
          (flattenFields base rel ptrBytes fs)
    | [] => AllLeavesIn.nil
    | f :: rest => by
      let off := alignUp rel (fieldAlign ptrBytes f)
      have hrel : rel ≤ off := alignUp_ge rel (fieldAlign ptrBytes f)
      have hend : off + fieldSize ptrBytes f ≤ nestedEndOffset (off + fieldSize ptrBytes f) ptrBytes rest :=
        nestedEndOffset_ge (off + fieldSize ptrBytes f) ptrBytes rest
      have hhead : AllLeavesIn (base + off) (base + off + fieldSize ptrBytes f)
          (flattenField (base + off) ptrBytes f) :=
        nested_leaf_rebase_bounds (base + off) ptrBytes f
      have hhead' : AllLeavesIn (base + rel)
          (base + nestedEndOffset (off + fieldSize ptrBytes f) ptrBytes rest)
          (flattenField (base + off) ptrBytes f) := by
        refine allLeavesIn_mono (Nat.add_le_add_left hrel base) ?_ hhead
        rw [Nat.add_assoc]
        exact Nat.add_le_add_left hend base
      have htail : AllLeavesIn (base + (off + fieldSize ptrBytes f))
          (base + nestedEndOffset (off + fieldSize ptrBytes f) ptrBytes rest)
          (flattenFields base (off + fieldSize ptrBytes f) ptrBytes rest) :=
        nested_fields_rebase_bounds base (off + fieldSize ptrBytes f) ptrBytes rest
      have htail' : AllLeavesIn (base + rel)
          (base + nestedEndOffset (off + fieldSize ptrBytes f) ptrBytes rest)
          (flattenFields base (off + fieldSize ptrBytes f) ptrBytes rest) :=
        allLeavesIn_mono
          (Nat.add_le_add_left (Nat.le_trans hrel (Nat.le_add_right off (fieldSize ptrBytes f))) base)
          (Nat.le_refl _) htail
      exact allLeavesIn_append hhead' htail'
end

/-- Every flattened leaf of any nested record lies inside `[0, nestedTotalSize ptrBytes fs]`. -/
theorem nested_struct_leaves_within_totalSize (ptrBytes : Nat) (fs : List FieldTy) :
    AllLeavesIn 0 (nestedTotalSize ptrBytes fs) (flattenFields 0 0 ptrBytes fs) := by
  have h := nested_fields_rebase_bounds 0 0 ptrBytes fs
  have hhi : 0 + nestedEndOffset 0 ptrBytes fs ≤ nestedTotalSize ptrBytes fs := by
    rw [Nat.zero_add]
    exact alignUp_ge (nestedEndOffset 0 ptrBytes fs) (nestedMaxAlign 1 ptrBytes fs)
  exact allLeavesIn_mono (Nat.le_refl 0) hhi h

/-- Concrete nested `TSRange` = `{ TSPoint, TSPoint, u32, u32 }` layout & flattened leaf offsets. -/
def tsRangeTy : List FieldTy :=
  [.record [.scalarInt 4, .scalarInt 4],
   .record [.scalarInt 4, .scalarInt 4],
   .scalarInt 4,
   .scalarInt 4]

theorem nested_ts_range_exact :
    nestedTotalSize 8 tsRangeTy = 24 ∧
    nestedMaxAlign 1 8 tsRangeTy = 4 ∧
    flattenFields 0 0 8 tsRangeTy = [(0, 4), (4, 4), (8, 4), (12, 4), (16, 4), (20, 4)] :=
  ⟨rfl, rfl, rfl⟩

/-- Concrete 3-level nested padded record layout & leaf offsets. -/
def deepNestedTy : List FieldTy :=
  [.record [.scalarInt 1, .record [.scalarInt 1, .scalarInt 8]], .scalarInt 4]

theorem deep_nested_padded_exact :
    nestedTotalSize 8 deepNestedTy = 32 ∧
    nestedMaxAlign 1 8 deepNestedTy = 8 ∧
    flattenFields 0 0 8 deepNestedTy = [(0, 1), (8, 1), (16, 8), (24, 4)] :=
  ⟨rfl, rfl, rfl⟩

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
