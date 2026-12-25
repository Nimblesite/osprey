/- [IR-LEAN-DIFFERENTIAL] A script of runtime calls: each step taken on the model
   (`execInstr`, the function every theorem runs) and written down with the model's
   answer, then the blocks that live now and how often each is held.
   RuntimeTable.lean says which scripts there are, and runtime_table.c takes the
   same steps on the runtime that ships. -/
import LlvmSubset.Exec
namespace RuntimeTable
open LlvmSubset

/-- The two runtimes: one counts references, the other knows one owner. -/
inductive Backend where
  | arc | ownership
  deriving BEq

/-- One thing emitted code does to memory. -/
inductive Move where
  | call (name : Ext) (args : List Val)
  | store (ty : Ty) (value pointer : Val)
  | load (ty : Ty) (pointer : Val)
  | stack (size : Nat)

def word : Ty := .int 64

/-- The instruction, and the registers it reads. -/
def Move.instr : Move → Env × Instr
  | .call name args =>
    let ids := (List.range args.length).map (· + 1)
    (ids.zip args, .call (some 0) (.ext name) ids)
  | .store ty value pointer => ([(1, value), (2, pointer)], .store ty 1 2)
  | .load ty pointer => ([(1, pointer)], .load 0 ty 1)
  | .stack size => ([], .alloca 0 (.array size (.int 8)))

/-- One step of the model: the answer, if there is one, and the state after it. -/
def step (move : Move) (st : St) : Except Fault (Option Val × St) :=
  let (env, instr) := move.instr
  match execInstr (fun _ _ => fault .noFunction) 64 env instr st with
  | .ok (after, next) => .ok (lookupReg 0 after, next)
  | .error e => .error e

/-! ### What a script says -/

def extName (name : Ext) : String := ((reprStr name).splitOn ".").getLastD ""

def Blk.isList (blk : Blk) : Bool := match blk.obj with | .list .. => true | _ => false
def Blk.isBuilder (blk : Blk) : Bool := match blk.obj with | .builder .. => true | _ => false
def Blk.isStr (blk : Blk) : Bool := match blk.obj with | .str _ => true | _ => false
def Blk.isHeapRaw (blk : Blk) : Bool := blk.heap && blk.obj == .raw
def isList (st : St) (b : Nat) : Bool := (st.mem[b]?).any Blk.isList

/-- The address of the `k`th text, and back: numbers nothing else here stores. -/
def textAt (k : Nat) : Val := .int (-(Int.ofNat k + 700000))
def textNumber (addr : Int) : Int := -addr - 700000

/-- A value as runtime_table.c reads it. -/
def token (st : St) : Val → String
  | .int v =>
    if (lookupRodataBytes v st.rodata).isSome then s!"t:{textNumber v}"
    else if constantBlock v then s!"c:{v}" else s!"i:{v}"
  | .ptr b off => s!"{if off != 0 && isList st b then "s" else "p"}:{b}:{off}"
  | .pair .. | .poison => "none"

def hexDigits (bytes : List Nat) : String :=
  String.mk (bytes.flatMap fun b => [Nat.digitChar (b / 16), Nat.digitChar (b % 16)])

def Move.line (move : Move) (st next : St) (answer : Option Val) : String :=
  let shown := (answer.map (token next)).getD "i:0"
  match move with
  | .call name args => s!"call {extName name} {" ".intercalate (args.map (token st))} = {shown}"
  | .store ty value pointer => s!"store {ty.size} {token st value} {token st pointer}"
  | .load ty pointer => s!"load {ty.size} {token st pointer} = {shown}"
  | .stack size => s!"stack {st.mem.length} {size}"

/-- What the old versions of a list hold in the runtime: a new version gets a copy
    of the last, unfilled chunk, and each block there that was held is held once more. -/
abbrev Copied := List (Nat × List Val)

def lives (st : St) (b : Nat) : Bool := (st.mem[b]?).any (·.live)

/-- Every block the runtime holds, and how often. -/
def held (backend : Backend) (copied : Copied) (st : St) : List (Nat × Nat) :=
  let tails := copied.flatMap fun (b, elems) => if lives st b then elems else []
  st.mem.zipIdx.filterMap fun (blk, b) =>
    let count := (if blk.live && blk.heap then blk.rc else 0) + (if tails.isEmpty then 0 else tails.count (.ptr b 0))
    if count == 0 || blk.immortal then none
    else some (b, if backend == .ownership then min count 3 else count)

/-- The lists that handed over their elements in the step from `before` to `after`,
    where the runtime held the blocks `there`. -/
def handedOver (there : List (Nat × Nat)) (before after : St) : Copied :=
  (before.mem.zip after.mem).zipIdx.filterMap fun ((old, new), b) => match old.obj, new.obj with
    | .list _ true false, .list elems true true =>
      some (b, (elems.drop (elems.length / 32 * 32)).filter fun v => match v with | .ptr e _ => there.any (·.1 == e) | _ => false)
    | _, _ => none

def heldLine (there : List (Nat × Nat)) : String :=
  " ".intercalate ("live" :: there.map fun (b, count) => s!"{b}:{count}")

/-! ### Scripts -/

/-- A script so far, newest line first, with the model's state after it. -/
structure Script where
  lines : List String := []
  copied : Copied := []
  there : List (Nat × Nat) := []
  st : St

abbrev Refused := List (String × Nat)

def Refused.add (refused : Refused) (name : String) : Refused :=
  match refused with
  | [] => [(name, 1)]
  | (known, count) :: rest => if known == name then (known, count + 1) :: rest else (known, count) :: Refused.add rest name

def Move.name : Move → String
  | .call name _ => extName name
  | .store .. => "store"
  | .load .. => "load"
  | .stack .. => "stack"

def Move.isCall : Move → Bool
  | .call .. => true
  | _ => false

/-- Take all of `moves`, or none and name the one the model refused. Under one
    owner a block taken twice is never freed again, so no script goes there. -/
def Script.take (backend : Backend) : List Move → Script → Except String Script
  | [], script => .ok script
  | move :: rest, script =>
    match step move script.st with
    | .error _ => .error move.name
    | .ok (answer, next) =>
      let copied := handedOver script.there script.st next ++ script.copied
      let there := held backend copied next
      if backend == .ownership && there.any (·.2 == 3) then .error "taken twice" else
      let line := move.line script.st next answer
      let lines := if move.isCall then heldLine there :: line :: script.lines else line :: script.lines
      Script.take backend rest { lines, copied, there, st := next }

/-- Take each of the `asks` the model allows. -/
def Script.ask (backend : Backend) (asks : List (List Move)) (from' : Script × Refused) : Script × Refused :=
  asks.foldl (init := from') fun (script, refused) moves =>
    match script.take backend moves with
    | .ok next => (next, refused)
    | .error name => (script, refused.add name)

def release (backend : Backend) (v : Val) : Move :=
  .call (if backend == .arc then .osp_release else .osp_ownership_free) [v]

/-- A block some variable of the script still holds: one held more often than
    other live blocks account for. -/
def stillHeld (st : St) : Option Nat :=
  let owned := st.mem.flatMap fun blk =>
    if blk.live && blk.heap then match childrenOf st.mem blk with | .ok children => children | .error _ => [] else []
  (st.mem.zipIdx.find? fun (blk, b) => blk.live && blk.heap && !blk.immortal && owned.count (.ptr b 0) < blk.rc).map (·.2)

/-- Give back what the script still holds. -/
def Script.finish (backend : Backend) : Nat → Script → Script
  | 0, script => script
  | fuel + 1, script =>
    match stillHeld script.st with
    | none => script
    | some b => match script.take backend [release backend (.ptr b 0)] with
      | .ok next => next.finish backend fuel
      | .error _ => script

/-- The whole text of a script that ends here. -/
def Script.text (backend : Backend) (name : String) (script : Script) : String :=
  let done := script.finish backend 400
  let left := done.st.mem.any fun blk => blk.live && blk.heap && !blk.immortal
  let texts := script.st.rodata.map fun (addr, bytes) => s!"text {textNumber addr} {hexDigits bytes}"
  "\n".intercalate (s!"begin {name}" :: texts ++ done.lines.reverse ++ [if left then "end -" else "end 0"])

end RuntimeTable
