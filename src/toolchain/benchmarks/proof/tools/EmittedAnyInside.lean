/- [IR-LEAN-ANY-INSIDE] [TYPE-ANY-INSIDE] [GC-ARC-PERCEUS] (#935)
   Theorems about the LLVM IR the Osprey compiler emits under `--memory=arc` for
   `src/osprey/examples/proof/safety/any_inside.osp`, a record and a union whose
   type parameter is `any`:
   1. Each builder stores EVERY field of the parameter's type as a box: a block
      of the descriptor of the value's type and its payload. That holds for the
      field whose value is a plain int as for the one that was an `any` before.
   2. Each reader takes the value its builder made and answers the int that went
      in, for EVERY int and both flags, and leaves no heap block live. The bool
      beside an int is not read as an int.
   3. `main()` returns `42` with zero live heap blocks.
   The compiler once stored the plain int as it was. On that IR every theorem
   here fails but the two about the bool, which was an `any` before and always
   had its box. -/
import LlvmSubset
import EmittedAnyInsideMod

namespace EmittedAnyInside
open LlvmSubset

/-- An `i1` argument. -/
def flagArg (flag : Bool) : Val := .int (if flag then 1 else 0)

/-- The descriptor every boxed `int` carries, and every boxed `bool`. -/
def intDesc : Val := .int EmittedAnyInsideMod.«global:osp.any.desc.int»
def boolDesc : Val := .int EmittedAnyInsideMod.«global:osp.any.desc.bool»

/-- The box `v` points to, as a reader finds it: `(descriptor, payload)`. -/
def boxAt (s : St) : Val → Option (Val × Val)
  | .ptr b 0 => do
    let blk ← s.mem[b]?
    let desc ← blk.cells.lookup 0
    let payload ← blk.cells.lookup 8
    return (desc, payload)
  | _ => none

/-- The two fields of the value `fn` builds, each as the box it points to. -/
def observeFields (fn : Nat) (args : List Val) : Option (List (Val × Val)) :=
  match runFn EmittedAnyInsideMod.module 8 fn args St.empty with
  | .ok (.ptr b 0, s) => do
    let blk ← s.mem[b]?
    let left ← blk.cells.lookup 8 >>= boxAt s
    let right ← blk.cells.lookup 16 >>= boxAt s
    return [left, right]
  | _ => none

/-- What a call answers, and how many heap blocks it leaves live. -/
def observe (fn : Nat) (args : List Val) : Except Fault (Val × Nat) :=
  (runFn EmittedAnyInsideMod.module 16 fn args St.empty).map fun (v, s) =>
    (v, ((s.mem.filter (·.heap)).filter (·.live)).length)

/-- What `reader` answers for the value `builder` made from `args`. -/
def readWith (builder reader : Nat) (args : List Val) : Except Fault Val := do
  let (made, s) ← runFn EmittedAnyInsideMod.module 8 builder args St.empty
  let (answer, _) ← runFn EmittedAnyInsideMod.module 8 reader [made] s
  return answer

/-- The field at `offset` of the value `builder` made from `args`, and the state. -/
def fieldOf (builder offset : Nat) (args : List Val) : Option (Val × St) :=
  match runFn EmittedAnyInsideMod.module 8 builder args St.empty with
  | .ok (.ptr b 0, s) => do
    let field ← (← s.mem[b]?).cells.lookup offset
    return (field, s)
  | _ => none

/-- What `fn` answers for the field at `offset` of the value `builder` made. -/
def onField (fn builder offset : Nat) (args : List Val) : Option Val := do
  let (field, s) ← fieldOf builder offset args
  (runFn EmittedAnyInsideMod.module 16 fn [field] s).toOption.map (·.1)

/-! ### 1. Every field of the parameter's type is a box -/

/-- `erased` hands back the `any` it was given: the same box, not a copy. Each
    side is the box in the left field of `written(m, n)`. -/
theorem erased_answers_its_argument (m n : Int) :
    (onField EmittedAnyInsideMod.«erased(ptr)» EmittedAnyInsideMod.«written(i64,i64)» 8 [.int m, .int n],
      (fieldOf EmittedAnyInsideMod.«written(i64,i64)» 8 [.int m, .int n]).map (·.1)) =
      (some (.ptr 3 0), some (.ptr 3 0)) := by
  kernel_rfl

/-- `Pair { left: erased(flag), right: n }`: the plain int beside an `any` is
    boxed as an `int`, for EVERY `n` and both flags. -/
theorem besideErased_boxes_both (flag : Bool) (n : Int) :
    observeFields EmittedAnyInsideMod.«besideErased(i1,i64)» [flagArg flag, .int n] =
      some [(boolDesc, flagArg flag), (intDesc, .int n)] := by
  cases flag <;> kernel_rfl

/-- `Pair<any> { left: m, right: n }`: a written `any` boxes both ints. -/
theorem written_boxes_both (m n : Int) :
    observeFields EmittedAnyInsideMod.«written(i64,i64)» [.int m, .int n] =
      some [(intDesc, .int m), (intDesc, .int n)] := by
  kernel_rfl

/-- `Both { left: erased(flag), right: n }`: the same in a variant of a union. -/
theorem inUnion_boxes_both (flag : Bool) (n : Int) :
    observeFields EmittedAnyInsideMod.«inUnion(i1,i64)» [flagArg flag, .int n] =
      some [(boolDesc, flagArg flag), (intDesc, .int n)] := by
  cases flag <;> kernel_rfl

/-! ### 2. A reader finds the int that went in -/

/-- `intOf` answers the int in a box that holds one. -/
theorem intOf_reads_an_int (m n : Int) :
    onField EmittedAnyInsideMod.«intOf(ptr)» EmittedAnyInsideMod.«written(i64,i64)» 8 [.int m, .int n] =
      some (.int m) := by
  kernel_rfl

/-- `intOf` goes by the descriptor: a box that holds a bool is not an int. -/
theorem intOf_refuses_a_bool (flag : Bool) (n : Int) :
    onField EmittedAnyInsideMod.«intOf(ptr)» EmittedAnyInsideMod.«besideErased(i1,i64)» 8 [flagArg flag, .int n] =
      some (.int (-1)) := by
  cases flag <;> kernel_rfl

/-- `rightOf` and `leftOf` each read their own field of a record. -/
theorem rightOf_reads_the_right_field (m n : Int) :
    readWith EmittedAnyInsideMod.«written(i64,i64)» EmittedAnyInsideMod.«rightOf(ptr)» [.int m, .int n] =
      .ok (.int n) := by
  kernel_rfl

theorem leftOf_reads_the_left_field (m n : Int) :
    readWith EmittedAnyInsideMod.«written(i64,i64)» EmittedAnyInsideMod.«leftOf(ptr)» [.int m, .int n] =
      .ok (.int m) := by
  kernel_rfl

/-- `rightOfUnion` reads the right field of the variant. -/
theorem rightOfUnion_reads_the_right_field (flag : Bool) (n : Int) :
    readWith EmittedAnyInsideMod.«inUnion(i1,i64)» EmittedAnyInsideMod.«rightOfUnion(ptr)» [flagArg flag, .int n] =
      .ok (.int n) := by
  cases flag <;> kernel_rfl

/-- Reading `right` of `besideErased(flag, n)` as an `any` answers `n`. -/
theorem readBack_answers (flag : Bool) (n : Int) :
    observe EmittedAnyInsideMod.«readBack(i1,i64)» [flagArg flag, .int n] = .ok (.int n, 0) := by
  cases flag <;> kernel_rfl

/-- Reading `left` of `written(m, n)` answers `m`. -/
theorem readLeft_answers (m n : Int) :
    observe EmittedAnyInsideMod.«readLeft(i64,i64)» [.int m, .int n] = .ok (.int m, 0) := by
  kernel_rfl

/-- Reading `right` of `written(m, n)` answers `n`. -/
theorem readRight_answers (m n : Int) :
    observe EmittedAnyInsideMod.«readRight(i64,i64)» [.int m, .int n] = .ok (.int n, 0) := by
  kernel_rfl

/-- Reading `right` of the variant `inUnion(flag, n)` answers `n`. -/
theorem readUnion_answers (flag : Bool) (n : Int) :
    observe EmittedAnyInsideMod.«readUnion(i1,i64)» [flagArg flag, .int n] = .ok (.int n, 0) := by
  cases flag <;> kernel_rfl

/-- The bool beside the int is an `any` whose descriptor is not an int's, so the
    reader that asks for an int answers `-1` for it, whatever the int beside it. -/
theorem readFlag_answers (flag : Bool) (n : Int) :
    observe EmittedAnyInsideMod.«readFlag(i1,i64)» [flagArg flag, .int n] = .ok (.int (-1), 0) := by
  cases flag <;> kernel_rfl

/-! ### 3. `main()` -/

/-- `main()` reads every field of every value and returns
    `40 + (5 - 3) + 0 + (-1 + 1)`, leaving `0` live heap blocks. -/
theorem main_runs_clean :
    observe EmittedAnyInsideMod.«main()» [] = .ok (.int 42, 0) := by
  kernel_rfl

end EmittedAnyInside
