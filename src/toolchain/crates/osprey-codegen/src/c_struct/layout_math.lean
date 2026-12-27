/-!
[MATH-CODE-RUST] [CORRECT-BY-CONSTRUCTION] The arithmetic of a C record's layout.

`osprey-codegen`'s build writes its Rust from this file, so the compiler runs
these definitions and no hand-written copy. `LayoutMathProofs.lean` proves them
for every offset, size and alignment.
-/

namespace codegen.LayoutMath

/-- The bytes to skip after `offset` to reach a multiple of `align`. -/
def padding (offset align : UInt64) : UInt64 :=
  if align <= 1 then 0
  else
    let rest := offset - offset / align * align
    if rest == 0 then 0 else align - rest

/-- Whether `offset` rounded up to a multiple of `align` is still a 64-bit word. -/
def alignedFits (offset align : UInt64) : Bool :=
  offset <= offset + padding offset align

/-- `offset` rounded up to a multiple of `align`; meaningful when `alignedFits`. -/
def aligned (offset align : UInt64) : UInt64 :=
  offset + padding offset align

/-- Whether the byte after `size` bytes at `offset` is still a 64-bit word. -/
def endFits (offset size : UInt64) : Bool :=
  offset <= offset + size

/-- The byte after `size` bytes at `offset`; meaningful when `endFits`. -/
def fieldEnd (offset size : UInt64) : UInt64 :=
  offset + size

end codegen.LayoutMath
