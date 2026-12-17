/- [IR-LEAN-EXEC] An executable semantics for the subset: one function runs
   block by block against tracked memory. It is total (fuel bounds calls and
   block transitions), so Lean can evaluate it inside a proof and compile it
   for the differential check against the real binary. -/
import LlvmSubset.StringRuntime
import LlvmSubset.Float64
namespace LlvmSubset

/-- An integer brought back into `bits` bits, two's complement.
    In-range values return directly via `Nat.pow` + `Nat.ble` (both natively
    accelerated in Osprey's proof kernel), avoiding `Int.bmod` unless wrapping. -/
def wrap (bits : Nat) (v : Int) : Int :=
  if Nat.beq bits 1 then parityFast v
  else
    forceNat (2 ^ (bits - 1)) fun half =>
      if intLe (Int.negOfNat half) v && intLt v (Int.ofNat half) then v
      else fastBmod bits v

/-- The same bits read as an unsigned number (`i1` normalizes to `0` or `1`). -/
def unsigned (bits : Nat) (v : Int) : Int :=
  if Nat.beq bits 1 then parityFast v else v % (2 ^ bits : Nat)

def Ty.bits : Ty → Nat
  | .int bits => bits
  | _ => 64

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

/-- Recorded byte width at `off` in `widths` via `Nat.beq`. -/
def lookupWidth (off : Nat) : List (Nat × Nat) → Option Nat
  | [] => none
  | (k, w) :: rest => if Nat.beq off k then some w else lookupWidth off rest

def loadRawCell (ty : Ty) (b off : Nat) (blk : Blk) : M Val :=
  if Nat.ble (off + ty.size) blk.size then
    match lookupReg off blk.cells with
    | some v =>
      let widthOk := match lookupWidth off blk.widths with
        | some w => Nat.beq w ty.size
        | none => true
      if widthOk then do
        touch b blk.cells blk.obj
        pure v
      else fault .uninitialised
    | none => fault .uninitialised
  else fault .outOfBounds

def loadAt (ty : Ty) : Val → M Val
  | .int _ | .pair _ _ => fault .badPointer
  | .ptr b off => do
    let blk ← liveBlk .useAfterFree b
    match blk.obj, off, ty with
    | .list elems _ _, 0, .int 64 => do
      touch b blk.cells blk.obj
      pure (.int elems.length)
    | .listView _ _, 0, .int 64 => do
      let (_, elems, _, _) ← resolveList b
      pure (.int elems.length)
    | .list elems _ _, _, .int 64 => loadSlot b off blk elems
    | _, _, _ => loadRawCell ty b off blk

/-- Offset the indices after the first add, walking into `ty`. -/
def gepOffset : Ty → List Val → Option Nat
  | _, [] => some 0
  | .struct fields, .int index :: rest =>
    if intLt index 0 then none else
    match fieldOffset fields index.toNat 0 with
    | some (offset, field) => (offset + ·) <$> gepOffset field rest
    | none => none
  | .array _ elem, .int index :: rest =>
    if intLt index 0 then none else (index.toNat * elem.size + ·) <$> gepOffset elem rest
  | _, _ => none

def gep (ty : Ty) (base : Val) : List Val → Except Fault Val
  | .int first :: rest =>
    if intLt first 0 then .error .outOfBounds else
    let step := if intEq first 0 then 0 else first.toNat * ty.size
    match gepOffset ty rest, base with
    | some offset, .ptr b off =>
      forceNat (off + step + offset) fun addr => .ok (.ptr b addr)
    | some offset, .int n =>
      forceInt (n + (step + offset : Nat)) fun addr => .ok (.int addr)
    | some _, .pair _ _ => .error .unsupported
    | none, _ => .error .unsupported
  | _ => .error .unsupported

def cast (op : CastOp) (source target : Ty) : Val → Val
  | .int v => match op with
    | .zext => .int (unsigned source.bits v)
    | .sext => .int (if Nat.beq source.bits 1 then -(wrap 1 v) else wrap source.bits v)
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

/-- Interpret `v` as a signed `bits`-bit two's-complement integer. -/
def asSigned (bits : Nat) (v : Int) : Int :=
  if Nat.beq bits 1 then -(wrap bits v) else wrap bits v

/-- Any negative `i32` (`-2^31 ≤ Int.negSucc k ≤ -1`) is unchanged by `asSigned 32`. -/
theorem asSigned_32_negSucc (k : Nat) (hk : Nat.ble k 2147483647 = true) :
    asSigned (Ty.int 32).bits (Int.negSucc k) = Int.negSucc k := by
  change (if Nat.ble k 2147483647 && true then Int.negSucc k else fastBmod 32 (Int.negSucc k)) = Int.negSucc k
  rw [hk]; rfl

/-- A plain signed division faults if LLVM leaves the operation undefined. -/
def signedDivide (bits : Nat) (lhs rhs : Int) : Except Fault Int :=
  if Nat.beq bits 0 then .error .unsupported
  else
    forceInt (asSigned bits lhs) fun a =>
      forceInt (asSigned bits rhs) fun b =>
        if intEq b 0 || (intEq a (Int.negOfNat (2 ^ (bits - 1))) && intEq b (-1)) then
          .error .undefinedDivision
        else .ok (truncatedQuotient bits a b)

/-- Signed remainder (`srem`): faults on zero divisor OR `INT_MIN % -1` (both are LLVM UB). -/
def signedRem (bits : Nat) (lhs rhs : Int) : Except Fault Int :=
  if Nat.beq bits 0 then .error .unsupported
  else
    forceInt (asSigned bits lhs) fun a =>
      forceInt (asSigned bits rhs) fun b =>
        if intEq b 0 || (intEq a (Int.negOfNat (2 ^ (bits - 1))) && intEq b (-1)) then
          .error .undefinedDivision
        else .ok (truncatedRem bits a b)

/-- Signed saturating addition (`llvm.intr.sadd.sat`) on `bits`-bit signed values. -/
def signedAddSat (bits : Nat) (lhs rhs : Int) : Except Fault Int :=
  if Nat.beq bits 0 then .error .unsupported
  else
    forceInt (asSigned bits lhs) fun a =>
      forceInt (asSigned bits rhs) fun b =>
        forceInt (signedAddFast (bits + 1) a b) fun exact =>
          forceNat (2 ^ (bits - 1)) fun half =>
            let lo : Int := Int.negOfNat half
            let hi : Int := Int.ofNat (half - 1)
            .ok (if intLt exact lo then lo else if intLt hi exact then hi else exact)

/-- Left shift on `bits`-bit word: `b < 0` or `b >= bits` is LLVM poison. -/
def shiftLeftBits (bits : Nat) (lhs rhs : Int) : Except Fault Int :=
  if Nat.beq bits 0 then .error .unsupported
  else
    let b := unsigned bits rhs
    if intLt b 0 || intLe (Int.ofNat bits) b then .error .unsupported
    else .ok (wrap bits lhs * (2 ^ b.toNat : Nat))

/-- Logical right shift on unsigned `bits`-bit word: `b >= bits` is LLVM poison. -/
def logicalShr (bits : Nat) (lhs rhs : Int) : Except Fault Int :=
  if Nat.beq bits 0 then .error .unsupported
  else
    let b := unsigned bits rhs
    if intLt b 0 || intLe (Int.ofNat bits) b then .error .unsupported
    else match unsigned bits lhs with
      | .ofNat u => .ok (Int.ofNat (quotientAt bits u (2 ^ b.toNat)))
      | .negSucc _ => .error .unsupported

/-- Arithmetic right shift on signed `bits`-bit word (floor division by `2^b`): `b >= bits` is LLVM poison. -/
def arithShr (bits : Nat) (lhs rhs : Int) : Except Fault Int :=
  if Nat.beq bits 0 then .error .unsupported
  else
    let b := unsigned bits rhs
    if intLt b 0 || intLe (Int.ofNat bits) b then .error .unsupported
    else
      let d : Nat := 2 ^ b.toNat
      match asSigned bits lhs with
      | .ofNat u => .ok (Int.ofNat (quotientAt bits u d))
      | .negSucc u => .ok (Int.negSucc (quotientAt bits u d))

def binary (op : BinOp) (bits : Nat) : Val → Val → Except Fault Val
  | .int a, .int b => do
    let exact ← match op with
      | .add => .ok (signedAddFast (bits + 1) a b) | .sub => .ok (signedSubFast (bits + 1) a b) | .mul => .ok (a * b)
      | .and => bitwise (natAnd 64) a b | .or => bitwise (natOr 64) a b
      | .xor => bitwise (natXor 64) a b
      | .shl => shiftLeftBits bits a b
      | .lshr => logicalShr bits a b
      | .ashr => arithShr bits a b
      | .smax =>
        forceInt (asSigned bits a) fun sa =>
          forceInt (asSigned bits b) fun sb =>
            .ok (if intLt sa sb then sb else sa)
      | .smin =>
        forceInt (asSigned bits a) fun sa =>
          forceInt (asSigned bits b) fun sb =>
            .ok (if intLt sa sb then sa else sb)
      | .umax =>
        forceInt (unsigned bits a) fun ua =>
          forceInt (unsigned bits b) fun ub =>
            .ok (if intLt ua ub then ub else ua)
      | .umin =>
        forceInt (unsigned bits a) fun ua =>
          forceInt (unsigned bits b) fun ub =>
            .ok (if intLt ua ub then ua else ub)
      | .saddSat => signedAddSat bits a b
      | .sdiv => signedDivide bits a b
      | .srem => signedRem bits a b
    .ok (.int (wrap bits exact))
  | _, _ => .error .unsupported

/-- Whether `v` is already inside `[-half, half)` (`half = 2^(bits-1)`). -/
def inSignedHalf (half : Nat) (v : Int) : Bool :=
  intLe (Int.negOfNat half) v && intLt v (Int.ofNat half)

/-- Signed arithmetic with overflow check: returns `(wrapped, overflowed)`.
    Computes `half = 2^(bits-1)` once via `forceNat` and checks operands and
    exact result with `intLe`/`intLt` ([IR-LEAN-FORCE]). -/
def evalOvf (op : OvfOp) (bits : Nat) : Val → Val → Except Fault Val
  | .int a, .int b =>
    if Nat.beq bits 0 then .error .unsupported
    else
      forceNat (2 ^ (bits - 1)) fun half =>
        forceInt (if Nat.beq bits 1 then -(wrap 1 a) else if inSignedHalf half a then a else wrap bits a) fun sa =>
          forceInt (if Nat.beq bits 1 then -(wrap 1 b) else if inSignedHalf half b then b else wrap bits b) fun sb =>
            forceInt (match op with | .sadd => signedAddFast (bits + 1) sa sb | .ssub => signedSubFast (bits + 1) sa sb | .smul => sa * sb) fun exact =>
              let inRange : Bool := inSignedHalf half exact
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
  | .eq, .int a, .int b => bit (intEq (asSigned bits a) (asSigned bits b))
  | .ne, .int a, .int b => bit (!(intEq (asSigned bits a) (asSigned bits b)))
  | .eq, a, b => bit (a == b)
  | .ne, a, b => bit (a != b)
  | .slt, .int a, .int b => bit (intLt (asSigned bits a) (asSigned bits b))
  | .sle, .int a, .int b => bit (intLe (asSigned bits a) (asSigned bits b))
  | .sgt, .int a, .int b => bit (intLt (asSigned bits b) (asSigned bits a))
  | .sge, .int a, .int b => bit (intLe (asSigned bits b) (asSigned bits a))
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
  | .int index => if intLt index 0 then fault .badPointer else callFn index.toNat values
  | .ptr _ _ | .pair _ _ => fault .badPointer

/-- Zero-test without `Val.decEq`/`Int.decEq` proof terms ([IR-LEAN-FORCE]). -/
def isZeroVal : Val → Bool
  | .int v => intEq v 0
  | _ => false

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
  evalOp env (if isZeroVal c then whenFalse else whenTrue)

def offsetOf (env : Env) (ty : Ty) (base : Nat) (indices : List Index) : Except Fault Val := do
  let p ← evalOp env base
  let at' ← evalIndices env indices
  gep ty p at'

def fcompare (pred : FPred) (left right : Val) : Except Fault Val :=
  match left, right with
  | .int a, .int b =>
    forceNat (f64Bits a) fun ua =>
      forceNat (f64Bits b) fun ub =>
        .ok (.int (if f64Compare pred ua ub then 1 else 0))
  | _, _ => .error .unsupported

def evalFrem (left right : Val) : Except Fault Val :=
  match left, right with
  | .int a, .int b =>
    forceNat (f64Bits a) fun ua =>
      forceNat (f64Bits b) fun ub =>
        forceNat (f64Rem ua ub) fun r =>
          .ok (.int (f64ToWord r))
  | _, _ => .error .unsupported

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
  | .fcmp dst pred _ left right => bound env dst (ofTwo env left right (fcompare pred))
  | .frem dst _ left right => bound env dst (ofTwo env left right evalFrem)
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
  | .alloca dst ty =>
    forceNat ty.size fun sz => do
      let b ← allocBlk false sz 0 [] .raw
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
  | .const .. | .gep .. | .cast .. | .bin .. | .ovf .. | .extract .. | .icmp .. | .fcmp .. | .frem .. | .select .. => false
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
    if Nat.beq block.params.length args.length then do
      let values ← evalAll env args
      .ok (block, block.params.zip values ++ env)
    else .error .badPhi

def leaveSwitch (f : Func) (env : Env) (v : Val) (defaultTarget : Nat) (defaultArgs : List Nat) :
    List (Int × Nat × List Nat) → Except Fault (Block × Env)
  | [] => enter f env defaultTarget defaultArgs
  | (k, target, args) :: rest =>
    match v with
    | .int x => if intEq x k then enter f env target args else leaveSwitch f env v defaultTarget defaultArgs rest
    | _ => leaveSwitch f env v defaultTarget defaultArgs rest

/-- Where a block's terminator leads: a returned value, or the next block. -/
def leave (f : Func) (env : Env) : Term → Except Fault (Val ⊕ (Block × Env))
  | .ret none => .ok (.inl (Val.int 0))
  | .ret (some id) => .inl <$> evalOp env id
  | .br target args => .inr <$> enter f env target args
  | .condBr condition whenTrue trueArgs whenFalse falseArgs => do
    let c ← evalOp env condition
    .inr <$> (if isZeroVal c then enter f env whenFalse falseArgs else enter f env whenTrue trueArgs)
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
    the block transitions of each call. Every ownership frame pushed during the
    call must be popped before returning. -/
def runFn (m : Module) : Nat → CallFn
  | 0, _, _ => fault .fuel
  | fuel + 1, index, args =>
    match m.funcs[index]? with
    | none => fault .noFunction
    | some f =>
      match f.blocks with
      | [] => fault .noBlock
      | entry :: _ =>
        if Nat.beq entry.params.length args.length then do
          let entryFrames ← currentFrames
          let result ← runBlocks (runFn m fuel) fuel f (fuel + 1) entry (entry.params.zip args)
          requireFrames entryFrames
          pure result
        else fault .badArguments

end LlvmSubset
