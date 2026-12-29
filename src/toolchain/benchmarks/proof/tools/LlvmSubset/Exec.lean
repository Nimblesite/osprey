/- ⚠️⚠️⚠️ FOR EXPLANATORY VALUE ONLY - CODE NOT CORRECT BY CONSTRUCTION ⚠️⚠️⚠️

   Nothing in this file counts as a proof of Osprey, and nothing may cite it as one.
   Why not yet: a theorem counts only when MutantKit passes it and two agents have signed it, and none here is signed
   ([PROOF-GUARD-SIGNED]). -/
/- [IR-LEAN-EXEC] An executable semantics for the subset: one function runs
   block by block against tracked memory. It is total (fuel bounds calls and
   block transitions), so Lean can evaluate it inside a proof and compile it
   for the differential check against the real binary. -/
import LlvmSubset.Compute
import LlvmSubset.Lifetime
namespace LlvmSubset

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

def loadFrom (ty : Ty) (b off : Nat) : M Val := do
  let blk ← liveBlk .useAfterFree b
  match blk.obj, off, ty with
  | .list elems _ _, 0, .int 64 => do
    touch b blk.cells blk.obj
    pure (.int elems.length)
  | .list elems _ _, _, .int 64 => loadSlot b off blk elems
  | _, _, _ => loadRawCell ty b off blk

/-- A load through a pointer, or through the number of a module global ([IR-LEAN-GLOBALS]). -/
def loadAt (ty : Ty) : Val → M Val
  | .pair _ _ | .poison => fault .badPointer
  | .int address => do
    match globalAt (← currentMem) address with
    | some (b, off) => loadFrom ty b off
    | none => fault .badPointer
  | .ptr b off => loadFrom ty b off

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
  | .ptr _ _ | .pair _ _ | .poison => fault .badPointer

/-- `env` with `dst` bound to an operation's answer. Poison is an answer too:
    it is no fault to compute it, only to act on it ([IR-LEAN-POISON]). -/
def bound (env : Env) (dst : Nat) : Except Fault Val → Except Fault Env
  | .ok v => .ok ((dst, v) :: env)
  | .error .poison => .ok ((dst, .poison) :: env)
  | .error e => .error e

/-- [IR-LEAN-POISON] The value a branch goes by. On poison it may go anywhere. -/
def decided : Val → Except Fault Val
  | .poison => .error .poison
  | v => .ok v

/-- `op` of the values two registers hold. -/
def ofTwo (env : Env) (left right : Nat) (op : Val → Val → Except Fault Val) : Except Fault Val := do
  let a ← evalOp env left
  let b ← evalOp env right
  op a b

def selected (env : Env) (condition whenTrue whenFalse : Nat) : Except Fault Val := do
  let c ← evalOp env condition >>= decided
  evalOp env (if isZeroVal c then whenFalse else whenTrue)

def offsetOf (env : Env) (ty : Ty) (base : Nat) (indices : List Index) : Except Fault Val := do
  let p ← evalOp env base
  let at' ← evalIndices env indices
  gep ty p at'

/-- Whether two numbers are addresses in one allocation, or just past its end. -/
def sameAllocation (mem : Mem) (a b : Int) : Bool :=
  match globalAt mem a, globalAt mem b with
  | some (x, off), some (y, off') =>
    match getBlk mem x with
    | some blk => Nat.beq x y && Nat.ble off blk.size && Nat.ble off' blk.size
    | none => false
  | _, _ => false

/-- [IR-LEAN-POISON] The address `inbounds` promises: it starts and ends in one
    allocation, or just past its end. The allocation need not be live. A number
    that no allocation has as an address may not move. -/
def stayInside : Val → Val → M Val
  | .ptr b off, .ptr _ off' => do
    match getBlk (← currentMem) b with
    | some blk => pure (if Nat.ble off blk.size && Nat.ble off' blk.size then .ptr b off' else .poison)
    | none => fault .badPointer
  | .int a, .int b => do
    pure (if intEq a b || sameAllocation (← currentMem) a b then .int b else .poison)
  | _, _ => pure .poison

/-- An instruction that only computes: the registers after it. Each case is
    one small definition, because the kernel copies the whole body of every
    definition it opens ([IR-LEAN-FORCE]). -/
def execPure (env : Env) : Instr → Except Fault Env
  | .const dst v => .ok ((dst, .int v) :: env)
  | .gep dst ty base indices => bound env dst (offsetOf env ty base indices)
  | .gepInGlobal dst whole ty base indices => bound env dst (do
    insideGlobal whole (← evalOp env base) (← offsetOf env ty base indices))
  | .cast dst op source value target => bound env dst (evalOp env value >>= cast op source target)
  | .bin dst op ty left right => bound env dst (ofTwo env left right (binary op ty.bits))
  | .binNoWrap dst op signed unsigned' ty left right =>
    bound env dst (ofTwo env left right (noWrap op signed unsigned' ty.bits))
  | .orDisjoint dst ty left right => bound env dst (ofTwo env left right (orDisjoint ty.bits))
  | .truncNoWrap dst signed unsigned' source value target =>
    bound env dst (evalOp env value >>= truncNoWrap signed unsigned' source.bits target.bits)
  | .ovf dst op ty left right => bound env dst (ofTwo env left right (evalOvf op ty.bits))
  | .extract dst agg index => bound env dst (evalOp env agg >>= extractVal index)
  | .undef dst => .ok ((dst, .poison) :: env)
  | .insert dst agg value index => bound env dst (ofTwo env agg value (insertVal index))
  | .icmp dst pred ty left right => bound env dst (ofTwo env left right (compare pred ty.bits))
  | .fcmp dst pred _ left right => bound env dst (ofTwo env left right (fcompare pred))
  | .frem dst _ left right => bound env dst (ofTwo env left right evalFrem)
  | .select dst condition whenTrue whenFalse => bound env dst (selected env condition whenTrue whenFalse)
  | .sameSign dst ty left right => bound env dst (ofTwo env left right (sameSign ty.bits))
  | .inRange dst ty value low high => bound env dst (evalOp env value >>= inRange ty.bits low high)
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
  | .gepInbounds dst ty base indices => do
    let p ← liftM (evalOp env base)
    let q ← liftM (offsetOf env ty base indices)
    let q ← stayInside p q
    pure ((dst, q) :: env)
  | .call dst callee args => execCall callFn fuel env dst args callee
  | .lifetime pointer size starts => do
    let p ← liftM (evalOp env pointer)
    marked size starts p
    pure env
  | instr => liftM (execPure env instr)

/-- Whether `instr` can change the state. One that cannot hands on the state
    it was given, which is already data ([IR-LEAN-FORCE]). -/
def Instr.changesState : Instr → Bool
  | .const .. | .gep .. | .gepInGlobal .. | .cast .. | .bin .. | .binNoWrap .. | .orDisjoint .. | .truncNoWrap .. | .ovf .. | .extract .. | .undef .. | .insert ..
  | .icmp .. | .fcmp .. | .frem .. | .select .. | .sameSign .. | .inRange .. => false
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
    let c ← evalOp env condition >>= decided
    .inr <$> (if isZeroVal c then enter f env whenFalse falseArgs else enter f env whenTrue trueArgs)
  | .switch value defaultTarget defaultArgs cases => do
    let v ← evalOp env value >>= decided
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
        if Nat.beq entry.params.length args.length then
          runBlocks (runFn m fuel) fuel f (fuel + 1) entry (entry.params.zip args)
        else fault .badArguments

end LlvmSubset
