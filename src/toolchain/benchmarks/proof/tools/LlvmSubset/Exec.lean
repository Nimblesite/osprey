/- [IR-LEAN-EXEC] An executable semantics for the subset: one function runs
   block by block against tracked memory. It is total (fuel bounds calls and
   block transitions), so Lean can evaluate it inside a proof and compile it
   for the differential check against the real binary. -/
import LlvmSubset.Arithmetic
namespace LlvmSubset


abbrev Env := List (Nat × Val)

/-- Signed `<` on `Int` by constructor matching, so `0 < Int.ofNat (n + 1)` and
    `0 < Int.negSucc n` reduce definitionally inside `kernel_rfl` without
    carrying `Int.decLt` proof terms. -/
def intLt : Int → Int → Bool
  | .ofNat a, .ofNat b => Nat.blt a b
  | .ofNat _, .negSucc _ => false
  | .negSucc _, .ofNat _ => true
  | .negSucc a, .negSucc b => Nat.blt b a

def intLe : Int → Int → Bool
  | .ofNat a, .ofNat b => Nat.ble a b
  | .ofNat _, .negSucc _ => false
  | .negSucc _, .ofNat _ => true
  | .negSucc a, .negSucc b => Nat.ble b a

/-- An integer brought back into `bits` bits, two's complement.
    In-range values return directly via `Nat.pow` + `Nat.ble` (both natively
    accelerated in Osprey's proof kernel), avoiding `Int.bmod` unless wrapping. -/
def wrap (bits : Nat) (v : Int) : Int :=
  if bits = 1 then v % 2
  else
    let half : Nat := 2 ^ (bits - 1)
    if intLe (Int.negOfNat half) v && intLt v (Int.ofNat half) then v
    else Int.bmod v (2 ^ bits)

/-- The same bits read as an unsigned number. -/
def unsigned (bits : Nat) (v : Int) : Int := if bits = 1 then v else v % (2 ^ bits : Nat)

def Ty.bits : Ty → Nat
  | .int bits => bits
  | _ => 64

/-- `env.lookup id`, asking `Nat.beq` directly. The kernel answers that on
    two numerals in one step; `==` reaches it through `Nat.decEq`, a proof
    carried per comparison ([IR-LEAN-FORCE]). -/
def lookupReg (id : Nat) : Env → Option Val
  | [] => none
  | cell :: rest => match Nat.beq id cell.1 with
    | true => some cell.2
    | false => lookupReg id rest

theorem lookupReg_eq (id : Nat) (env : Env) : lookupReg id env = env.lookup id := by
  induction env with
  | nil => rfl
  | cons cell rest ih =>
    obtain ⟨key, v⟩ := cell
    have asked : Nat.beq id key = (id == key) := by
      cases answer : Nat.beq id key
      · exact (beq_false_of_ne (Nat.ne_of_beq_eq_false answer)).symm
      · exact (beq_iff_eq.mpr (Nat.eq_of_beq_eq_true answer)).symm
    simp only [lookupReg, List.lookup, asked, ih]
    cases id == key <;> rfl

/-- The value a register holds. -/
def evalOp (env : Env) (id : Nat) : Except Fault Val :=
  match lookupReg id env with
  | some v => .ok v
  | none => .error .undefinedRegister

def evalAll (env : Env) : List Nat → Except Fault (List Val)
  | [] => .ok []
  | id :: rest => do
    let v ← evalOp env id
    let more ← evalAll env rest
    .ok (v :: more)

def evalIndices (env : Env) : List Index → Except Fault (List Val)
  | [] => .ok []
  | .const v :: rest => do
    let more ← evalIndices env rest
    .ok (.int v :: more)
  | .reg id :: rest => do
    let v ← evalOp env id
    let more ← evalIndices env rest
    .ok (v :: more)

def loadAt (ty : Ty) : Val → M Val
  | .int _ | .pair _ _ => fault .badPointer
  | .ptr b off => do
    let blk ← liveBlk .useAfterFree b
    if off + ty.size ≤ blk.size then
      match blk.cells.lookup off with
      | some v => do
        touch b blk.cells blk.obj
        pure v
      | none => fault .uninitialised
    else fault .outOfBounds

def storeAt (ty : Ty) (v : Val) : Val → M Unit
  | .int _ | .pair _ _ => fault .badPointer
  | .ptr b off => do
    let blk ← liveBlk .useAfterFree b
    if off + ty.size ≤ blk.size then
      touch b ((off, v) :: blk.cells.filter (fun cell => cell.1 != off)) blk.obj
    else fault .outOfBounds

/-- Offset the indices after the first add, walking into `ty`. -/
def gepOffset : Ty → List Val → Option Nat
  | _, [] => some 0
  | .struct fields, .int index :: rest =>
    if index < 0 then none else
    match fieldOffset fields index.toNat 0 with
    | some (offset, field) => (offset + ·) <$> gepOffset field rest
    | none => none
  | .array _ elem, .int index :: rest =>
    if index < 0 then none else (index.toNat * elem.size + ·) <$> gepOffset elem rest
  | _, _ => none

def gep (ty : Ty) (base : Val) : List Val → Except Fault Val
  | .int first :: rest =>
    if first < 0 then .error .outOfBounds else
    match gepOffset ty rest, base with
    | some offset, .ptr b off => .ok (.ptr b (off + first.toNat * ty.size + offset))
    | some offset, .int n => .ok (.int (n + (first.toNat * ty.size + offset : Nat)))
    | some _, .pair _ _ => .error .unsupported
    | none, _ => .error .unsupported
  | _ => .error .unsupported

def cast (op : CastOp) (source target : Ty) : Val → Val
  | .int v => match op with
    | .zext => .int (unsigned source.bits v)
    | .trunc => .int (wrap target.bits v)
    | _ => .int v
  | pointer => pointer

/-- Structural bitwise operations on `Nat` (fuel-bounded, zero `WellFounded.fix`)
    so Osprey's proof kernel reduces `and`/`or`/`xor` cleanly without `Acc.rec`. -/
def natAnd : Nat → Nat → Nat → Nat
  | 0, _, _ => 0
  | _, 0, _ => 0
  | _, _, 0 => 0
  | fuel + 1, a, b =>
    if Nat.beq b 255 && Nat.ble a 255 then a
    else (if a % 2 = 1 && b % 2 = 1 then 1 else 0) + 2 * natAnd fuel (a / 2) (b / 2)

def natOr : Nat → Nat → Nat → Nat
  | 0, _, _ => 0
  | _, 0, b => b
  | _, a, 0 => a
  | fuel + 1, a, b =>
    (if a % 2 = 1 || b % 2 = 1 then 1 else 0) + 2 * natOr fuel (a / 2) (b / 2)

def natXor : Nat → Nat → Nat → Nat
  | 0, _, _ => 0
  | _, 0, b => b
  | _, a, 0 => a
  | fuel + 1, a, b =>
    (if (a % 2 = 1) != (b % 2 = 1) then 1 else 0) + 2 * natXor fuel (a / 2) (b / 2)

def bitwise (op : Nat → Nat → Nat) (a b : Int) : Except Fault Int :=
  match a, b with
  | .ofNat x, .ofNat y => .ok (op x y : Nat)
  | _, _ => .error .unsupported

/-- A plain signed division faults if LLVM leaves the operation undefined. -/
def signedDivide (bits : Nat) (lhs rhs : Int) : Except Fault Int :=
  let signed := fun v => if bits = 1 then -(wrap bits v) else wrap bits v
  let a := signed lhs
  let b := signed rhs
  if b == 0 || (a == Int.negOfNat (2 ^ (bits - 1)) && b == -1) then
    .error .undefinedDivision
  else .ok (truncatedQuotient bits a b)

def binary (op : BinOp) (bits : Nat) : Val → Val → Except Fault Val
  | .int a, .int b => do
    let exact ← match op with
      | .add => .ok (a + b) | .sub => .ok (a - b) | .mul => .ok (a * b)
      | .and => bitwise (natAnd 64) a b | .or => bitwise (natOr 64) a b
      | .xor => bitwise (natXor 64) a b
      | .shl => if b < 0 then .error .unsupported else .ok (a * (2 ^ b.toNat : Nat))
      | .smax => .ok (if intLt a b then b else a)
      | .sdiv => signedDivide bits a b
    .ok (.int (wrap bits exact))
  | _, _ => .error .unsupported

/-- Signed arithmetic with overflow check: returns `(wrapped, overflowed)`.
    Uses `intLe`/`intLt` + `Nat.pow` so in-range and boundary checks stay fast
    in Osprey's proof kernel. -/
def evalOvf (op : OvfOp) (bits : Nat) : Val → Val → Except Fault Val
  | .int a, .int b =>
    let exact : Int := match op with
      | .sadd => signedAdd a b
      | .ssub => a - b
      | .smul => a * b
    let half : Nat := 2 ^ (bits - 1)
    let inRange : Bool := intLe (Int.negOfNat half) exact && intLt exact (Int.ofNat half)
    .ok (.pair (if inRange then exact else wrap bits exact) (!inRange))
  | _, _ => .error .unsupported

def extractVal (index : Nat) : Val → Except Fault Val
  | .pair v ovf =>
    match index with
    | 0 => .ok (.int v)
    | 1 => .ok (.int (if ovf then 1 else 0))
    | _ => .error .unsupported
  | _ => .error .unsupported

def compare (pred : Pred) (bits : Nat) (left right : Val) : Except Fault Val :=
  let bit (holds : Bool) : Except Fault Val := .ok (.int (if holds then 1 else 0))
  match pred, left, right with
  | .eq, a, b => bit (a == b)
  | .ne, a, b => bit (a != b)
  | .slt, .int a, .int b => bit (intLt a b)
  | .sle, .int a, .int b => bit (intLe a b)
  | .sgt, .int a, .int b => bit (intLt b a)
  | .sge, .int a, .int b => bit (intLe b a)
  | .ult, .int a, .int b => bit (intLt (unsigned bits a) (unsigned bits b))
  | .ule, .int a, .int b => bit (intLe (unsigned bits a) (unsigned bits b))
  | .ugt, .int a, .int b => bit (intLt (unsigned bits b) (unsigned bits a))
  | .uge, .int a, .int b => bit (intLe (unsigned bits b) (unsigned bits a))
  | _, _, _ => .error .unsupported

/-- The word an `atomicrmw` leaves, from the word it found and its operand. -/
def rmw (op : RmwOp) (bits : Nat) (found operand : Val) : Except Fault Val :=
  match op with
  | .xchg => .ok operand
  | .add => binary .add bits found operand
  | .sub => binary .sub bits found operand

/-- Collect set bit positions of `mask` starting at `word`, stopping as soon as `mask = 0`.
    Uses `quotientAt` and `Nat.beq` so bit decoding stays on Osprey's kernel
    fast-paths rather than unary `Nat.div`/`Nat.mod` ([IR-LEAN-FORCE]). -/
def maskWords (fuel : Nat) (mask word : Nat) : List Nat :=
  match fuel, mask with
  | 0, _ => []
  | _, 0 => []
  | fuel + 1, m =>
    forceNat (if Nat.ble m 64 then m / 2 else quotientAt 56 m 2) fun half =>
      let rest := maskWords fuel half (word + 1)
      if Nat.beq m (half * 2 + 1) then word :: rest else rest

/-- High-byte layout mask `layout / 256` computed via `quotientAt` so tagged
    allocations (`KIND_MASK = 1`, `KIND_MASK_DIRECT = 5`) reduce quickly in
    Osprey's proof kernel ([IR-LEAN-FORCE]). -/
def layoutMask (layout : Nat) : Nat :=
  if Nat.ble layout 65535 then quotientAt 8 layout 256
  else quotientAt 56 layout 256

theorem layoutMask_eq_div (layout : Nat) : layoutMask layout = layout / 256 := by
  unfold layoutMask
  split <;> exact quotientAt_eq_div _ _ _ (by decide)

/-- The values a dying allocation owns: the words its layout mask marks
    ([GC-ARC-PERCEUS]: bit `8 + i` of the layout word is the word at byte
    `8 * i`), or a list's managed elements unless a newer version took them. -/
def children (blk : Blk) : Except Fault (List Val) :=
  match blk.obj with
  | .list elems managed handedOver => .ok (if managed && !handedOver then elems else [])
  | .raw =>
    if Nat.beq blk.layout 0 then .ok []
    else
      forceNat (layoutMask blk.layout) fun mask =>
        forceNat (mask * 256) fun base =>
          if Nat.beq blk.layout (base + 1) || Nat.beq blk.layout (base + 5) then
            (maskWords 56 mask 0).mapM
              (fun word => match lookupReg (8 * word) blk.cells with
                | some v => .ok v
                | none => .error .uninitialised)
          else .ok []

def freeEach (free : Val → M Unit) : List Val → M Unit
  | [] => pure ()
  | v :: rest => do
    settled (free v)
    freeEach free rest

/-- `osp_ownership_free`: free the allocation, then everything it owns. A
    null or a foreign word has no owner to release. -/
def freeVal : Nat → Val → M Unit
  | 0, _ => fault .fuel
  | _ + 1, .int _ => pure ()
  | _ + 1, .pair _ _ => fault .badPointer
  | fuel + 1, .ptr b off =>
    if off ≠ 0 then fault .freeInside else do
      let blk ← liveBlk .doubleFree b
      if blk.heap then do
        let owned ← liftM (children blk)
        killBlk b
        freeEach (freeVal fuel) owned
      else fault .freeOfStack

/-- `osp_retain`: increment the reference count of a live heap allocation.
    Null or non-pointer values (foreign/rodata) are safe no-ops. -/
def retainVal : Val → M Unit
  | .int _ => pure ()
  | .pair _ _ => fault .badPointer
  | .ptr b off =>
    if off ≠ 0 then fault .freeInside else do
      let blk ← liveBlk .useAfterFree b
      if blk.heap then setRc b (blk.rc + 1) else fault .freeOfStack

/-- `osp_release` / `osp_release_unique`: decrement the reference count of a live
    heap allocation; when the last owner drops (`rc ≤ 1`), kill the block and
    recursively release its managed children. -/
def releaseVal : Nat → Val → M Unit
  | 0, _ => fault .fuel
  | _ + 1, .int _ => pure ()
  | _ + 1, .pair _ _ => fault .badPointer
  | fuel + 1, .ptr b off =>
    if off ≠ 0 then fault .freeInside else do
      let blk ← liveBlk .doubleFree b
      if blk.heap then
        if blk.rc ≤ 1 then do
          let owned ← liftM (children blk)
          killBlk b
          freeEach (releaseVal fuel) owned
        else setRc b (blk.rc - 1)
      else fault .freeOfStack

/-- Zeroed words for `size` bytes. -/
def zeroed (size : Nat) : List (Nat × Val) :=
  (List.range (size / 8)).map (fun word => (8 * word, .int 0))

def allocated (size layout : Int) (cells : List (Nat × Val)) : M Val :=
  if intLt size 0 || intLt layout 0 then fault .badArguments else do
    let b ← allocBlk true size.toNat layout.toNat cells .raw
    pure (.ptr b 0)

def appendTo (source : Nat) (v : Val) (managed : Bool) : M Val := do
  let blk ← liveBlk .useAfterFree source
  match blk.obj with
  | .list elems _ false => do
    touch source blk.cells (.list elems managed true)
    let b ← allocBlk true 0 0 [] (.list (elems ++ [v]) managed false)
    pure (.ptr b 0)
  | .list _ _ true => fault .movedFrom
  | .raw => fault .badPointer

def lengthOf (source : Nat) : M Val := do
  let blk ← liveBlk .useAfterFree source
  match blk.obj with
  | .list elems _ _ => do
    touch source blk.cells blk.obj
    pure (.int elems.length)
  | .raw => fault .badPointer

def inBoundsOf (source : Nat) (idx : Int) : M Val := do
  let blk ← liveBlk .useAfterFree source
  match blk.obj with
  | .list elems _ _ => do
    touch source blk.cells blk.obj
    pure (.int (if intLe 0 idx && intLt idx elems.length then 1 else 0))
  | .raw => fault .badPointer

def getAt (source : Nat) (idx : Int) : M Val := do
  let blk ← liveBlk .useAfterFree source
  match blk.obj with
  | .list elems _ _ => do
    touch source blk.cells blk.obj
    if intLe 0 idx && intLt idx elems.length then
      match elems[idx.toNat]? with
      | some v => pure v
      | none => pure (.int 0)
    else pure (.int 0)
  | .raw => fault .badPointer

def tryGetAt (source : Nat) (idx : Int) (out : Val) : M Val := do
  let blk ← liveBlk .useAfterFree source
  match blk.obj with
  | .list elems _ _ => do
    touch source blk.cells blk.obj
    if intLe 0 idx && intLt idx elems.length then
      match elems[idx.toNat]? with
      | some v => do
        storeAt (.int 64) v out
        pure (.int 1)
      | none => pure (.int 0)
    else pure (.int 0)
  | .raw => fault .badPointer

/-- The runtime entry points, each at the level the emitted code can observe. -/
def callExt (fuel : Nat) : Ext → List Val → M Val
  | .osp_alloc, [.int size] => allocated size 0 []
  | .osp_alloc_tagged, [.int size, .int layout] => allocated size layout (zeroed size.toNat)
  | .osp_alloc_tagged_noinit, [.int size, .int layout] => allocated size layout []
  | .osp_ownership_free, [v] => do
    freeVal fuel v
    pure (.int 0)
  | .osp_retain, [v] => do
    retainVal v
    pure (.int 0)
  | .osp_release, [v] => do
    releaseVal fuel v
    pure (.int 0)
  | .osp_release_unique, [v] => do
    releaseVal fuel v
    pure (.int 0)
  | .osprey_list_append_of, [.int 0, v, .int managed] => do
    let b ← allocBlk true 0 0 [] (.list [v] (managed != 0) false)
    pure (.ptr b 0)
  | .osprey_list_append_of, [.ptr source 0, v, .int managed] => appendTo source v (managed != 0)
  -- [GC-ARC-PERCEUS] The consuming append: the caller's reference to the source
  -- is released once the new version exists. Extending an unshared source in
  -- place is that same result at the address the release would have freed.
  | .osprey_list_append_take, [.int 0, v, .int managed] => do
    let b ← allocBlk true 0 0 [] (.list [v] (managed != 0) false)
    pure (.ptr b 0)
  | .osprey_list_append_take, [.ptr source 0, v, .int managed] => do
    let grown ← appendTo source v (managed != 0)
    releaseVal fuel (.ptr source 0)
    pure grown
  | .osprey_list_length, [.ptr source 0] => lengthOf source
  | .osprey_list_in_bounds, [.ptr source 0, .int idx] => inBoundsOf source idx
  | .osprey_list_get, [.ptr source 0, .int idx] => getAt source idx
  | .osprey_list_try_get, [.ptr source 0, .int idx, out] => tryGetAt source idx out
  | .osprey_list_try_get, [.int 0, _, _] => pure (.int 0)
  | _, _ => fault .badArguments

abbrev CallFn := Nat → List Val → M Val

/-- [IR-LEAN-ATOMIC] `atomicrmw`: the word at `p` becomes `rmw` of itself, and
    the word it was is the answer. The interpreter runs one thread, so nothing
    comes between the read and the write: the one indivisible step the
    instruction is among threads. A model of interleavings takes each such
    step whole. -/
def rmwAt (op : RmwOp) (ty : Ty) (p operand : Val) : M Val := do
  let found ← loadAt ty p
  let left ← liftM (rmw op ty.bits found operand)
  storeAt ty left p
  pure found

/-- A call through a function pointer: the function whose number it holds. -/
def callAt (callFn : CallFn) (values : List Val) : Val → M Val
  | .int index => if index < 0 then fault .badPointer else callFn index.toNat values
  | .ptr _ _ | .pair _ _ => fault .badPointer

/-- `env` with `dst` bound to the value `found`, when there is one. -/
def bound (env : Env) (dst : Nat) : Except Fault Val → Except Fault Env
  | .ok v => .ok ((dst, v) :: env)
  | .error e => .error e

/-- `op` of the values two registers hold. -/
def ofTwo (env : Env) (left right : Nat) (op : Val → Val → Except Fault Val) : Except Fault Val := do
  let a ← evalOp env left
  let b ← evalOp env right
  op a b

def selected (env : Env) (condition whenTrue whenFalse : Nat) : Except Fault Val := do
  let c ← evalOp env condition
  evalOp env (if c = Val.int 0 then whenFalse else whenTrue)

def offsetOf (env : Env) (ty : Ty) (base : Nat) (indices : List Index) : Except Fault Val := do
  let p ← evalOp env base
  let at' ← evalIndices env indices
  gep ty p at'

/-- An instruction that only computes: the registers after it. Each case is
    one small definition, because the kernel copies the whole body of every
    definition it opens ([IR-LEAN-FORCE]). -/
def execPure (env : Env) : Instr → Except Fault Env
  | .const dst v => .ok ((dst, .int v) :: env)
  | .gep dst ty base indices => bound env dst (offsetOf env ty base indices)
  | .cast dst op source value target => bound env dst (cast op source target <$> evalOp env value)
  | .bin dst op ty left right => bound env dst (ofTwo env left right (binary op ty.bits))
  | .ovf dst op ty left right => bound env dst (ofTwo env left right (evalOvf op ty.bits))
  | .extract dst agg index => bound env dst (evalOp env agg >>= extractVal index)
  | .icmp dst pred ty left right => bound env dst (ofTwo env left right (compare pred ty.bits))
  | .select dst condition whenTrue whenFalse => bound env dst (selected env condition whenTrue whenFalse)
  | _ => .error .unsupported

/-- `env` with a call's answer bound, when the call names a register for it. -/
def answered (env : Env) (v : Val) : Option Nat → Env
  | some dst => (dst, v) :: env
  | none => env

def execCall (callFn : CallFn) (fuel : Nat) (env : Env) (dst : Option Nat) (args : List Nat) :
    Callee → M Env
  | .reg id => do
    let target ← liftM (evalOp env id)
    let values ← liftM (evalAll env args)
    let v ← callAt callFn values target
    pure (answered env v dst)
  | .fn index => do
    let values ← liftM (evalAll env args)
    let v ← callFn index values
    pure (answered env v dst)
  | .ext name => do
    let values ← liftM (evalAll env args)
    let v ← callExt fuel name values
    pure (answered env v dst)

def execInstr (callFn : CallFn) (fuel : Nat) (env : Env) : Instr → M Env
  | .alloca dst ty => do
    let b ← allocBlk false ty.size 0 [] .raw
    pure ((dst, .ptr b 0) :: env)
  | .store ty value pointer => do
    let v ← liftM (evalOp env value)
    let p ← liftM (evalOp env pointer)
    storeAt ty v p
    pure env
  | .load dst ty pointer => do
    let p ← liftM (evalOp env pointer)
    let v ← loadAt ty p
    pure ((dst, v) :: env)
  | .atomicrmw dst op ty pointer operand => do
    let p ← liftM (evalOp env pointer)
    let by' ← liftM (evalOp env operand)
    let found ← rmwAt op ty p by'
    pure ((dst, found) :: env)
  | .call dst callee args => execCall callFn fuel env dst args callee
  | instr => liftM (execPure env instr)

/-- Whether `instr` can change the state. One that cannot hands on the state
    it was given, which is already data ([IR-LEAN-FORCE]). -/
def Instr.changesState : Instr → Bool
  | .const .. | .gep .. | .cast .. | .bin .. | .ovf .. | .extract .. | .icmp .. | .select .. => false
  | _ => true

/-- An instruction that cannot change the state is exactly one that only
    computes, so leaving its state unsettled leaves nothing pending. -/
theorem execInstr_computes (callFn : CallFn) (fuel : Nat) (env : Env) (instr : Instr)
    (kept : instr.changesState = false) :
    execInstr callFn fuel env instr = liftM (execPure env instr) := by
  cases instr <;> first | rfl | cases kept

/-- The registers are data on entry ([`runBlocks`]) and an instruction binds
    at most one more, so that one is all there is to force. -/
def execBody (callFn : CallFn) (fuel : Nat) : List Instr → Env → M Env
  | [], env => pure env
  | instr :: rest, env => do
    let env ← settledWhen instr.changesState (execInstr callFn fuel env instr)
    forcePrefix 1 env fun env => execBody callFn fuel rest env

/-- The block a branch enters and the registers it enters with: the target's
    parameters bound to the arguments, every argument read before any binds. -/
def enter (f : Func) (env : Env) (target : Nat) (args : List Nat) : Except Fault (Block × Env) :=
  match f.blocks[target]? with
  | none => .error .noBlock
  | some block =>
    if block.params.length = args.length then do
      let values ← evalAll env args
      .ok (block, block.params.zip values ++ env)
    else .error .badPhi

def leaveSwitch (f : Func) (env : Env) (v : Val) (defaultTarget : Nat) (defaultArgs : List Nat) :
    List (Int × Nat × List Nat) → Except Fault (Block × Env)
  | [] => enter f env defaultTarget defaultArgs
  | (k, target, args) :: rest =>
    if v == .int k then enter f env target args else leaveSwitch f env v defaultTarget defaultArgs rest

/-- Where a block's terminator leads: a returned value, or the next block. -/
def leave (f : Func) (env : Env) : Term → Except Fault (Val ⊕ (Block × Env))
  | .ret none => .ok (.inl (Val.int 0))
  | .ret (some id) => .inl <$> evalOp env id
  | .br target args => .inr <$> enter f env target args
  | .condBr condition whenTrue trueArgs whenFalse falseArgs => do
    let c ← evalOp env condition
    .inr <$> (if c = Val.int 0 then enter f env whenFalse falseArgs else enter f env whenTrue trueArgs)
  | .switch value defaultTarget defaultArgs cases => do
    let v ← evalOp env value
    .inr <$> leaveSwitch f env v defaultTarget defaultArgs cases
  | .unreachable => .error .unreachable

def runBlocks (callFn : CallFn) (fuel : Nat) (f : Func) : Nat → Block → Env → M Val
  | 0, _, _ => fault .fuel
  | steps + 1, block, env => forcePrefix block.params.length env fun env => do
    let env ← execBody callFn fuel block.body env
    let next ← liftM (leave f env block.term)
    match next with
    | .inl v => pure v
    | .inr (block, env) => runBlocks callFn fuel f steps block env

/-- Run function `index` of `m` on `args`. `fuel` bounds the call depth and
    the block transitions of each call. -/
def runFn (m : Module) : Nat → CallFn
  | 0, _, _ => fault .fuel
  | fuel + 1, index, args =>
    match m.funcs[index]? with
    | none => fault .noFunction
    | some f =>
      match f.blocks with
      | [] => fault .noBlock
      | entry :: _ =>
        if entry.params.length = args.length then
          runBlocks (runFn m fuel) fuel f (fuel + 1) entry (entry.params.zip args)
        else fault .badArguments

end LlvmSubset
