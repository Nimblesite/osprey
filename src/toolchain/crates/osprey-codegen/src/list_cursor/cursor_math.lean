import llvm_ops

/-!
[BUILTIN-LIST-GET] [CORRECT-BY-CONSTRUCTION] [MATH-CODE-LLVM] The test every Osprey program runs before it reads a
list element from the chunk a loop holds.

`osprey-codegen`'s build writes LLVM IR from this file, and `list_cursor.rs` calls that function before each load
through a cursor. `ListCursorMathProofs.lean` is about it, for every index, first index and count.
-/

open Llvm

namespace codegen.CursorMath

/-- Whether `index` falls outside the run of `count` elements that starts at `first`. -/
@[inline] def outside (index first count : BitVec 64) : Bool :=
  if index - first < count then false else true

end codegen.CursorMath
