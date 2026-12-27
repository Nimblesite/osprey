/-!
[MATH-CODE-RUST] [CORRECT-BY-CONSTRUCTION] The arithmetic of a C record's layout.

`osprey-codegen`'s build writes its Rust from this file, and `c_struct.rs` lays
out a record handed to C by calling these definitions. `LayoutMathProofs.lean`
proves them for every 64-bit offset and size and every alignment of at least 1:
each "fits" test is true exactly when the plain number is a 64-bit word, and
then the answer is that number. Where a test is false the answer wraps modulo
`2 ^ 64`.

Not proved: the hand-written Rust in `c_struct.rs` that calls a "fits" test and
refuses the record when it is false (tested only), the layout of a whole record,
and the generator that writes the Rust (`make _test_rust_agrees_with_lean`
compares it with Lean on chosen inputs). Osprey's own record layouts round by
hand (`meta.rs`, `builder/debug_types.rs`).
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
