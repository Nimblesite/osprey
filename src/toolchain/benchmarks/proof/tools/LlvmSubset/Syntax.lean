/- [IR-LEAN-SYNTAX] The LLVM subset `osprey --memory=ownership` emits, as data, in
   the shape of MLIR's LLVM dialect: every operand is a value, a constant is an
   operation, and a branch passes arguments to its target block instead of the
   target holding phis. `mlir-translate --import-llvm` produces that shape from
   the compiler's IR and `@osprey/xdsl` reads it; nothing here is typed by hand.
   Values, blocks and functions are numbered in order of first definition. -/
namespace LlvmSubset

/-- First-class types, needed for sizes and `getelementptr` offsets. -/
inductive Ty where
  | int (bits : Nat)
  | f64
  | ptr
  | struct (fields : List Ty)
  | array (count : Nat) (elem : Ty)
  deriving Repr

/-- A runtime value: a plain number, or an address inside one allocation.
    `ptrtoint`, `inttoptr` and `bitcast` keep the value, so a pointer boxed
    into an `i64` still names its allocation. `null` is `int 0`. `poison` is
    LLVM's answer when a promise is broken ([IR-LEAN-POISON]). -/
inductive Val where
  | int (v : Int)
  | ptr (block : Nat) (off : Nat)
  | pair (value : Int) (flags : List Bool)
  | poison
  deriving DecidableEq, Repr

inductive CastOp where
  | bitcast | ptrtoint | inttoptr | zext | sext | trunc
  deriving Repr

inductive BinOp where
  | add | sub | mul | and | or | xor | shl | lshr | ashr | smax | smin | umax | umin | saddSat | sdiv | srem
  | udiv | urem | uaddSat
  deriving Repr

/-- Signed arithmetic with overflow intrinsics (`llvm.intr.s{add,sub,mul}.with.overflow`). -/
inductive OvfOp where
  | sadd | ssub | smul
  deriving Repr

/-- What an `atomicrmw` does to the word: the dialect's `bin_op` 0, 1 and 2. -/
inductive RmwOp where
  | xchg | add | sub
  deriving Repr

inductive Pred where
  | eq | ne | slt | sle | sgt | sge | ult | ule | ugt | uge
  deriving Repr

/-- IEEE-754 floating-point comparison predicates (`llvm.fcmp`, numbers 0..15). -/
inductive FPred where
  | ffalse | oeq | ogt | oge | olt | ole | one | ord
  | ueq | ugt | uge | ult | ule | une | uno | ftrue
  deriving Repr

/-- The runtime entry points the model gives a meaning to. A call to anything
    else has no constructor, so its translation does not elaborate. -/
inductive Ext where
  | osp_alloc
  | osp_alloc_tagged
  | osp_alloc_tagged_noinit
  | osp_ownership_free
  | osp_retain
  | osp_release
  | osp_release_unique
  | osp_reuse
  | osprey_list_append_of
  | osprey_list_append_take
  | osprey_list_append_take_owned
  | osprey_list_append_take_owned_cursor
  | osprey_list_read_chunk
  | osprey_list_length
  | osprey_list_in_bounds
  | osprey_list_get
  | osp_prof_boot
  | osp_mem_boot
  | osprey_list_empty
  | osprey_list_elem_managed
  | osprey_list_builder_new_of
  | osprey_list_builder_push_borrowed
  | osprey_list_builder_push_of
  | osprey_list_builder_seal
  | osprey_list_try_get
  | osp_strlen
  | osp_string_compare
  | osp_string_concat
  | osp_string_concat_parts
  | sprintf_i64
  deriving DecidableEq, Repr

inductive Callee where
  | fn (index : Nat)
  | ext (name : Ext)
  /-- A call through a function pointer. A function's address is its number
      in the module, so the register holds that number. -/
  | reg (id : Nat)
  deriving Repr

/-- One index of a `getelementptr`: a constant, or a value. -/
inductive Index where
  | const (v : Int)
  | reg (id : Nat)
  deriving Repr

inductive Instr where
  /-- `llvm.mlir.constant` and `llvm.mlir.zero`. -/
  | const (dst : Nat) (v : Int)
  | alloca (dst : Nat) (ty : Ty)
  | store (ty : Ty) (value pointer : Nat)
  | load (dst : Nat) (ty : Ty) (pointer : Nat)
  | gep (dst : Nat) (ty : Ty) (base : Nat) (indices : List Index)
  | cast (dst : Nat) (op : CastOp) (source : Ty) (value : Nat) (target : Ty)
  | bin (dst : Nat) (op : BinOp) (ty : Ty) (left right : Nat)
  /-- `add`, `sub`, `mul` or `shl` with `nsw` (`signed`) or `nuw` (`unsigned`):
      the compiler promised that the answer fits the word ([IR-LEAN-POISON]). -/
  | binNoWrap (dst : Nat) (op : BinOp) (signed unsigned : Bool) (ty : Ty) (left right : Nat)
  /-- `or disjoint`: the compiler promised that the operands share no bit. -/
  | orDisjoint (dst : Nat) (ty : Ty) (left right : Nat)
  /-- `trunc` with `nsw` or `nuw`: the compiler promised that no bit is lost. -/
  | truncNoWrap (dst : Nat) (signed unsigned : Bool) (source : Ty) (value : Nat) (target : Ty)
  /-- `getelementptr inbounds`: the compiler promised an address in the allocation. -/
  | gepInbounds (dst : Nat) (ty : Ty) (base : Nat) (indices : List Index)
  /-- The same into the module global that `base` names, whose type is `whole`. -/
  | gepInGlobal (dst : Nat) (whole ty : Ty) (base : Nat) (indices : List Index)
  /-- `left` as `icmp samesign` reads it: poison unless `right` has its sign. -/
  | sameSign (dst : Nat) (ty : Ty) (left right : Nat)
  /-- `value` as `!range` promises it: poison unless `low ≤ value < high`. -/
  | inRange (dst : Nat) (ty : Ty) (value : Nat) (low high : Int)
  | ovf (dst : Nat) (op : OvfOp) (ty : Ty) (left right : Nat)
  | extract (dst : Nat) (agg : Nat) (index : Nat)
  /-- `llvm.mlir.undef` of a struct whose fields `insert` fills. Reading it before is a fault. -/
  | undef (dst : Nat)
  /-- `insertvalue`: field `index` of a word and its flags, filled in order. -/
  | insert (dst : Nat) (agg value : Nat) (index : Nat)
  | icmp (dst : Nat) (pred : Pred) (ty : Ty) (left right : Nat)
  | fcmp (dst : Nat) (pred : FPred) (ty : Ty) (left right : Nat)
  | frem (dst : Nat) (ty : Ty) (left right : Nat)
  | select (dst : Nat) (condition whenTrue whenFalse : Nat)
  /-- `atomicrmw`: one indivisible read-modify-write of the word at `pointer`
      ([IR-LEAN-ATOMIC]). `dst` is the word as it was. -/
  | atomicrmw (dst : Nat) (op : RmwOp) (ty : Ty) (pointer operand : Nat)
  | call (dst : Option Nat) (callee : Callee) (args : List Nat)
  /-- `llvm.lifetime.start` (`starts`) or `.end` of the stack slot at `pointer`. -/
  | lifetime (pointer size : Nat) (starts : Bool)
  deriving Repr

inductive Term where
  | ret (value : Option Nat)
  | br (target : Nat) (args : List Nat)
  | condBr (condition : Nat) (whenTrue : Nat) (trueArgs : List Nat)
      (whenFalse : Nat) (falseArgs : List Nat)
  | switch (value : Nat) (defaultTarget : Nat) (defaultArgs : List Nat)
      (cases : List (Int × Nat × List Nat))
  | unreachable
  deriving Repr

/-- A basic block. A branch to it binds `params` to the arguments it passes,
    all read before any is bound. -/
structure Block where
  params : List Nat
  body : List Instr
  term : Term
  deriving Repr

/-- Block 0 is the entry block; its `params` bind the function's arguments. -/
structure Func where
  blocks : List Block
  deriving Repr

structure Module where
  funcs : List Func
  deriving Repr

/-- Why an execution stopped. Every memory-safety violation is a fault, and so
    is a step decided by poison ([IR-LEAN-POISON]), so a run that answers an
    integer or an address committed none. -/
inductive Fault where
  | fuel | undefinedRegister | badPointer | useAfterFree | doubleFree
  | outOfBounds | uninitialised | badPhi | noBlock | noFunction | unreachable
  | unsupported | badArguments | freeOfStack | freeInside | movedFrom | undefinedDivision
  | poison
  -- The runtime ended the run because the heap refused a block
  -- ([MEM-REFUSED-STOP], status 71). Nothing was written for that block.
  | memoryStop
  -- A runtime allocator that answers NULL for a refused block did so (the
  -- string runtime). This description follows such a run no further.
  | memoryNull
  deriving DecidableEq, Repr

def natMax (a b : Nat) : Nat := if Nat.ble a b then b else a

mutual
  /-- Alignment in bytes on a 64-bit target (uses `Nat.ble` for fast kernel reduction). -/
  def Ty.align : Ty → Nat
    | .int bits =>
      if Nat.ble bits 8 then 1 else if Nat.ble bits 16 then 2 else if Nat.ble bits 32 then 4 else 8
    | .f64 => 8
    | .ptr => 8
    | .struct fields => Ty.alignAll fields
    | .array _ elem => elem.align
  def Ty.alignAll : List Ty → Nat
    | [] => 1
    | field :: rest => natMax field.align (Ty.alignAll rest)
end

/-- Step up by `align` using only `Nat.ble` and `Nat.add` (both natively accelerated
    in Osprey's proof kernel), falling back to division only past 32 steps. -/
def roundUpLoop : Nat → Nat → Nat → Nat → Nat
  | 0, offset, align, _ => (offset + align - 1) / align * align
  | fuel + 1, offset, align, cur =>
    if Nat.ble offset cur then cur else roundUpLoop fuel offset align (cur + align)

/-- `k n`, with `n` worked out first, so that `k` may use it many times ([IR-LEAN-FORCE]). -/
def forceNat {β : Sort u} (n : Nat) (k : Nat → β) : β :=
  match n with
  | 0 => k 0
  | m + 1 => k (m + 1)

/-- `offset` rounded up to a multiple of `align`. Both are worked out first: the
    loop reads them at every step, and the offset of a field is itself rounded up
    from the field before it, so a struct of seven fields cost minutes. -/
def roundUp (offset align : Nat) : Nat :=
  forceNat align fun align =>
    if Nat.ble align 1 then offset
    else forceNat offset fun offset => roundUpLoop 32 offset align 0

mutual
  /-- Allocation size in bytes, padded as clang lays a struct out. -/
  def Ty.size : Ty → Nat
    | .int bits =>
      if Nat.ble bits 8 then 1 else if Nat.ble bits 16 then 2 else if Nat.ble bits 32 then 4 else 8
    | .f64 => 8
    | .ptr => 8
    | .struct fields => roundUp (Ty.endOf fields 0) (Ty.alignAll fields)
    | .array count elem => count * elem.size
  /-- The offset just past the last of `fields`, laid out from `offset`. -/
  def Ty.endOf : List Ty → Nat → Nat
    | [], offset => offset
    | field :: rest, offset => Ty.endOf rest (roundUp offset field.align + field.size)
end

/-- Byte offset of field `index` of a struct laid out from `offset`. -/
def fieldOffset : List Ty → Nat → Nat → Option (Nat × Ty)
  | [], _, _ => none
  | field :: _, 0, offset => some (roundUp offset field.align, field)
  | field :: rest, index + 1, offset =>
    fieldOffset rest index (roundUp offset field.align + field.size)

end LlvmSubset
