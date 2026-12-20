/- [IR-LEAN-LOOP-RECORDS] [OPT-LOOP-RECORD-SPLIT] (#565)
   Theorems about the LLVM IR the Osprey compiler emits under `--memory=arc` for
   `src/osprey/examples/proof/safety/loop_records.osp`, a loop threading a
   `State { sum, last, steps }` record of ints:
   1. `step$split`, `bump$split` and `run$fold0$split`: the loops the split
      emits, one parameter per field.
      - each is a loop: no call to itself, to the function it came from, or
        through a register; exactly one back edge; no block of that loop calls
        `osp_alloc`, and every way from the loop to `ret` enters an allocating
        block, so the record is built once, where the loop returns it;
      - for EVERY starting field values, zero, one and three steps return the
        exact fields after exactly one allocation: the record itself.
   2. `step`, `bump`, `run$fold0` and `run`: the functions as written read the
      fields once, call the loop, and hand its record back, for EVERY field
      value and EVERY pair of list elements.
   3. `main()` runs every one of them and leaves nothing live.
   4. Universal ledger soundness for every function via `LlvmSubset.run_follows_ledger`. -/
import LlvmSubset
import EmittedLoopRecordsMod

namespace EmittedLoopRecords
open LlvmSubset

/-! ### Heaps and observations -/

/-- Initial heap holding one `State { sum, last, steps }` record at allocation 0 (`rc = 1`). -/
def oneRecord (sum last steps : Int) : St :=
  St.empty.allocated true 32 0 [(0, .int 0), (8, .int sum), (16, .int last), (24, .int steps)] .raw

theorem oneRecord_good (a b c : Int) : Good (oneRecord a b c) :=
  allocBlk_preserves true 32 0 [(0, .int 0), (8, .int a), (16, .int b), (24, .int c)] .raw St.empty 0 _ rfl
    St.empty_good

/-- Initial heap holding one scalar list `xs` at allocation 0 (unique `rc = 1`). -/
def oneList (xs : List Val) : St :=
  St.empty.allocated true 0 0 [] (.list xs false false)

theorem oneList_good (xs : List Val) : Good (oneList xs) :=
  allocBlk_preserves true 0 0 [] (.list xs false false) St.empty 0 _ rfl St.empty_good

/-- The same heap with a `State` record at allocation 1. -/
def listAndRecord (xs : List Val) (sum last steps : Int) : St :=
  (oneList xs).allocated true 32 0 [(0, .int 0), (8, .int sum), (16, .int last), (24, .int steps)] .raw

theorem listAndRecord_good (xs : List Val) (a b c : Int) : Good (listAndRecord xs a b c) :=
  allocBlk_preserves true 32 0 [(0, .int 0), (8, .int a), (16, .int b), (24, .int c)] .raw (oneList xs) 1 _ rfl
    (oneList_good xs)

private def add64 (x y : Int) : Int := wrap 64 (signedAddFast 65 x y)

/-- The word stored at byte offset `off` (`Nat.beq`, no proof terms). -/
def wordAt (off : Nat) : List (Nat × Val) → Option Val
  | [] => none
  | (offset, v) :: rest => if Nat.beq offset off then some v else wordAt off rest

/-- Heap allocations `s` holds, live or freed: one per `osp_alloc` so far. -/
def allocCount (s : St) : Nat := (s.mem.filter (·.heap)).length

/-- Reference counts of the live heap allocations in `s`, in address order. -/
def liveRcs (s : St) : List Nat := ((s.mem.filter (·.heap)).filter (·.live)).map (·.rc)

/-- What one run leaves: the fields of the record it returns and its heap. -/
structure Seen where
  sum : Option Val
  last : Option Val
  steps : Option Val
  /-- Heap allocations made during the run. -/
  allocs : Nat
  /-- Reference count of every heap allocation still live, in address order. -/
  live : List Nat
  deriving DecidableEq, Repr

/-- Run function `idx` of the emitted module on `args` from `start`. -/
def runAt (idx : Nat) (start : St) (args : List Val) : Except Fault (Val × St) :=
  runFn EmittedLoopRecordsMod.module 64 idx args start

/-- Run function `idx` on `args` from `start` and observe the `State` record it
    returns and the heap it leaves. -/
def observe (idx : Nat) (start : St) (args : List Val) : Except Fault Seen :=
  match runAt idx start args with
  | .ok (.ptr b 0, s) =>
      match getBlk s.mem b with
      | some blk =>
          .ok ⟨wordAt 8 blk.cells, wordAt 16 blk.cells, wordAt 24 blk.cells,
            allocCount s - allocCount start, liveRcs s⟩
      | none => .error .badPointer
  | .ok _ => .error .badPointer
  | .error e => .error e

/-! ### The shape of a control-flow graph -/

/-- The blocks a terminator can enter next. -/
def nexts : Term → List Nat
  | .ret _ => []
  | .br target _ => [target]
  | .condBr _ t _ f _ => [t, f]
  | .switch _ d _ cases => d :: cases.map fun (_, target, _) => target
  | .unreachable => []

/-- Block `b` of `blocks` (structural descent, as `getBlk`). -/
def blockAt : List Block → Nat → Option Block
  | [], _ => none
  | blk :: _, 0 => some blk
  | _ :: rest, b + 1 => blockAt rest b

/-- Whether `dst` is reached from `src` within `fuel` blocks, never entering a
    block `avoid` rejects. -/
def reaches (f : Func) (avoid : Nat → Bool) (src dst fuel : Nat) : Bool :=
  match fuel with
  | 0 => false
  | fuel + 1 =>
    if Nat.beq src dst then true
    else match blockAt f.blocks src with
      | none => false
      | some blk => (nexts blk.term).any fun s => !avoid s && reaches f avoid s dst fuel

/-- Every branch to an earlier block of `f`, as `(latch, header)`. -/
def backEdges (f : Func) : List (Nat × Nat) :=
  (List.range f.blocks.length).flatMap fun b =>
    match blockAt f.blocks b with
    | none => []
    | some blk => (nexts blk.term).filter (fun s => !Nat.ble b s) |>.map fun s => (b, s)

/-- The loop of back edge `latch → header`: the header and every block that
    reaches the latch without entering the header. -/
def loopBlocks (f : Func) (latch header : Nat) : List Nat :=
  header :: (List.range f.blocks.length).filter fun b =>
    !Nat.beq b header && reaches f (fun s => Nat.beq s header) b latch f.blocks.length

/-- Whether any block of `blocks` calls external `ext`. -/
def callsExt (f : Func) (blocks : List Nat) (ext : Ext) : Bool :=
  blocks.any fun b => match blockAt f.blocks b with
    | none => false
    | some blk => blk.body.any fun
      | .call _ (.ext e) _ => e == ext
      | _ => false

/-- Whether no loop of `f` calls `ext`. -/
def loopsFreeOf (f : Func) (ext : Ext) : Bool :=
  (backEdges f).all fun (latch, header) => !callsExt f (loopBlocks f latch header) ext

/-- Whether function `idx` of `m` exists and contains NO direct call to `target`. -/
def noCallTo (m : Module) (idx target : Nat) : Bool :=
  match m.funcs[idx]? with
  | none => false
  | some f =>
    f.blocks.all fun blk =>
      blk.body.all fun instr =>
        match instr with
        | .call _ (.fn callee) _ => callee != target
        | _ => true

/-- Whether function `idx` of `m` exists and contains NO indirect call through a register. -/
def noIndirectCall (m : Module) (idx : Nat) : Bool :=
  match m.funcs[idx]? with
  | none => false
  | some f =>
    f.blocks.all fun blk =>
      blk.body.all fun instr =>
        match instr with
        | .call _ (.reg _) _ => false
        | _ => true

/-- The blocks of `f` that call `ext`, and the blocks that return. -/
def exitShape (f : Func) (ext : Ext) : List Nat × List Nat :=
  let blocks := List.range f.blocks.length
  (blocks.filter fun b => callsExt f [b] ext,
   blocks.filter fun b => match blockAt f.blocks b with
    | none => false
    | some blk => match blk.term with | .ret _ => true | _ => false)

/-- Whether every way from `header` to each block of `rets` enters one of `blockers`. -/
def exitsThrough (f : Func) (header : Nat) (blockers rets : List Nat) : Bool :=
  rets.all fun r => !reaches f (fun s => blockers.any (Nat.beq s)) header r f.blocks.length

/-- Where `f` calls `osp_alloc`, where it returns, whether every way out of the
    loop headed by `header` passes an allocating block, and whether no loop of
    `f` allocates. -/
def allocExit (f : Func) (header : Nat) : List Nat × List Nat × Bool × Bool :=
  let (allocs, rets) := exitShape f .osp_alloc
  (allocs, rets, exitsThrough f header allocs rets, loopsFreeOf f .osp_alloc)

/-- Whether `idx` is a loop: it never calls itself, nor `wrapper` (the function
    it was split from), nor anything through a register. -/
def isLoop (m : Module) (idx wrapper : Nat) : Bool × Bool × Bool :=
  (noCallTo m idx idx, noCallTo m idx wrapper, noIndirectCall m idx)

/-! ### 1. `step$split`: a constructor on every step -/

theorem stepSplit_is_loop :
    isLoop EmittedLoopRecordsMod.module
      EmittedLoopRecordsMod.«step$split(i64,i64,i64,i64,i64)» EmittedLoopRecordsMod.«step(i64,i64,ptr)» =
    (true, true, true) := by kernel_rfl

/-- Exactly one loop: block 2 branches back to block 1, and those two blocks
    are the whole loop. -/
theorem stepSplit_loop :
    (backEdges EmittedLoopRecordsMod.fn1, loopBlocks EmittedLoopRecordsMod.fn1 2 1) = ([(2, 1)], [1, 2]) := by
  kernel_rfl

/-- `osp_alloc` is called in block 4 alone, outside the loop; the function
    returns from block 8, and every way from the loop's header to that return
    passes through block 4: the record is built once, on the way out. -/
theorem stepSplit_alloc_exit :
    allocExit EmittedLoopRecordsMod.fn1 1 = ([4], [8], true, true) := by kernel_rfl

/-- For EVERY `sum`, `last`, `steps`: zero steps build the unchanged record,
    the one allocation of the run, live with `rc = 1`. -/
theorem stepSplit_zero (a b c : Int) :
    observe EmittedLoopRecordsMod.«step$split(i64,i64,i64,i64,i64)» St.empty
        [.int 0, .int 0, .int a, .int b, .int c] =
      .ok ⟨some (.int a), some (.int b), some (.int c), 1, [1]⟩ := by
  kernel_rfl

/-- For EVERY `a`, `b`, `c`: one step gives `sum = a + b`, `last = 0`,
    `steps = c + 1` with one allocation. -/
theorem stepSplit_one (a b c : Int) :
    observe EmittedLoopRecordsMod.«step$split(i64,i64,i64,i64,i64)» St.empty
        [.int 0, .int 1, .int a, .int b, .int c] =
      .ok ⟨some (.int (add64 a b)), some (.int 0), some (.int (add64 c 1)), 1, [1]⟩ := by
  kernel_rfl

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
/-- For EVERY `a`, `b`, `c`: three steps give `sum = ((a + b) + 0) + 1`,
    `last = 2`, `steps = ((c + 1) + 1) + 1`, still with exactly one allocation
    (none per step); `i` is the only value each step adds to `sum`. -/
theorem stepSplit_three (a b c : Int) :
    observe EmittedLoopRecordsMod.«step$split(i64,i64,i64,i64,i64)» St.empty
        [.int 0, .int 3, .int a, .int b, .int c] =
      .ok ⟨some (.int (add64 (add64 (add64 a b) 0) (add64 0 1))), some (.int (add64 (add64 0 1) 1)),
        some (.int (add64 (add64 (add64 c 1) 1) 1)), 1, [1]⟩ := by
  kernel_rfl

/-- For EVERY `a`, `b`, `c`: `step(0, 3, State { a, b, c })` reads the three
    fields, calls the loop and hands back `State { sum: ((a + b) + 0) + 1,
    last: 2, steps: ((c + 1) + 1) + 1 }`; the caller's record stays live at
    `rc = 1` beside the one new allocation. -/
theorem step_three (a b c : Int) :
    observe EmittedLoopRecordsMod.«step(i64,i64,ptr)» (oneRecord a b c) [.int 0, .int 3, .ptr 0 0] =
      .ok ⟨some (.int (add64 (add64 (add64 a b) 0) (add64 0 1))), some (.int (add64 (add64 0 1) 1)),
        some (.int (add64 (add64 (add64 c 1) 1) 1)), 1, [1, 1]⟩ := by
  kernel_rfl

/-! ### 2. `bump$split`: a record update on a declared parameter -/

theorem bumpSplit_is_loop :
    isLoop EmittedLoopRecordsMod.module
      EmittedLoopRecordsMod.«bump$split(i64,i64,i64,i64,i64)» EmittedLoopRecordsMod.«bump(i64,i64,ptr)» =
    (true, true, true) := by kernel_rfl

/-- Exactly one loop, blocks 1 and 2. -/
theorem bumpSplit_loop :
    (backEdges EmittedLoopRecordsMod.fn3, loopBlocks EmittedLoopRecordsMod.fn3 2 1) = ([(2, 1)], [1, 2]) := by
  kernel_rfl

/-- `osp_alloc` in block 4 alone, outside the loop; every way from the loop to
    the return in block 8 passes through it. -/
theorem bumpSplit_alloc_exit :
    allocExit EmittedLoopRecordsMod.fn3 1 = ([4], [8], true, true) := by kernel_rfl

/-- For EVERY `a`, `b`, `c`: zero steps build the unchanged record, once. -/
theorem bumpSplit_zero (a b c : Int) :
    observe EmittedLoopRecordsMod.«bump$split(i64,i64,i64,i64,i64)» St.empty
        [.int 0, .int 0, .int a, .int b, .int c] =
      .ok ⟨some (.int a), some (.int b), some (.int c), 1, [1]⟩ := by
  kernel_rfl

/-- For EVERY `a`, `b`, `c`: one step of `s { sum: s.sum + 1, last: i }` gives
    `sum = a + 1`, `last = 0` and the untouched `steps = c`, with one allocation. -/
theorem bumpSplit_one (a b c : Int) :
    observe EmittedLoopRecordsMod.«bump$split(i64,i64,i64,i64,i64)» St.empty
        [.int 0, .int 1, .int a, .int b, .int c] =
      .ok ⟨some (.int (add64 a 1)), some (.int 0), some (.int c), 1, [1]⟩ := by
  kernel_rfl

set_option maxRecDepth 32000 in
set_option maxHeartbeats 4000000 in
/-- For EVERY `a`, `b`, `c`: three steps give `sum = a + 3`, `last = 2`,
    `steps = c`, with exactly one allocation. -/
theorem bumpSplit_three (a b c : Int) :
    observe EmittedLoopRecordsMod.«bump$split(i64,i64,i64,i64,i64)» St.empty
        [.int 0, .int 3, .int a, .int b, .int c] =
      .ok ⟨some (.int (add64 (add64 (add64 a 1) 1) 1)), some (.int 2), some (.int c), 1, [1]⟩ := by
  kernel_rfl

/-- For EVERY `a`, `b`, `c`: `bump(0, 3, State { a, b, c })` returns
    `State { sum: ((a + 1) + 1) + 1, last: 2, steps: c }`. -/
theorem bump_three (a b c : Int) :
    observe EmittedLoopRecordsMod.«bump(i64,i64,ptr)» (oneRecord a b c) [.int 0, .int 3, .ptr 0 0] =
      .ok ⟨some (.int (add64 (add64 (add64 a 1) 1) 1)), some (.int 2), some (.int c), 1, [1, 1]⟩ := by
  kernel_rfl

/-! ### 3. `run$fold0$split`: a foldList whose step builds the record -/

theorem runFoldSplit_is_loop :
    isLoop EmittedLoopRecordsMod.module
      EmittedLoopRecordsMod.«run$fold0$split(ptr,i64,i64,i64,i64,i64)»
      EmittedLoopRecordsMod.«run$fold0(ptr,i64,i64,ptr)» = (true, true, true) := by
  kernel_rfl

/-- Exactly one loop: block 9 branches back to block 1, and the loop is the
    nine blocks from the header to that latch (the cursor check, the read,
    and the step's field updates). -/
theorem runFoldSplit_loop :
    (backEdges EmittedLoopRecordsMod.fn6, loopBlocks EmittedLoopRecordsMod.fn6 9 1) =
      ([(9, 1)], [1, 2, 3, 4, 5, 6, 7, 8, 9]) := by
  kernel_rfl

/-- `osp_alloc` in blocks 10 and 15 alone (the fold's two exits: a read past the
    end of the list, and `i ≥ n`), neither inside the loop; every way from the
    loop to the return in block 21 passes through one of them. -/
theorem runFoldSplit_alloc_exit :
    allocExit EmittedLoopRecordsMod.fn6 1 = ([10, 15], [21], true, true) := by kernel_rfl

/-- For EVERY list `xs` and EVERY `a`, `b`, `c`: an empty fold builds the
    initial record unchanged, once, leaving `xs` live at `rc = 1`. -/
theorem runFoldSplit_empty (xs : List Val) (a b c : Int) :
    observe EmittedLoopRecordsMod.«run$fold0$split(ptr,i64,i64,i64,i64,i64)» (oneList xs)
        [.ptr 0 0, .int 0, .int 0, .int a, .int b, .int c] =
      .ok ⟨some (.int a), some (.int b), some (.int c), 1, [1, 1]⟩ := by
  kernel_rfl

/-- For EVERY `a`, `b`, `c`: a read past the end of an empty list (`n = 3`)
    leaves the loop through its second exit with the record built once. -/
theorem runFoldSplit_past_end (a b c : Int) :
    observe EmittedLoopRecordsMod.«run$fold0$split(ptr,i64,i64,i64,i64,i64)» (oneList [])
        [.ptr 0 0, .int 0, .int 3, .int a, .int b, .int c] =
      .ok ⟨some (.int a), some (.int b), some (.int c), 1, [1, 1]⟩ := by
  kernel_rfl

/-- For EVERY 64-bit `p`: folding `[p]` over `State { 0, 0, 0 }` gives
    `sum = 0 + p`, `last = p`, `steps = 1` with one allocation: no `Result`
    per element, no record per step. -/
theorem runFoldSplit_one (p : Int) :
    observe EmittedLoopRecordsMod.«run$fold0$split(ptr,i64,i64,i64,i64,i64)» (oneList [.int p])
        [.ptr 0 0, .int 0, .int 1, .int 0, .int 0, .int 0] =
      .ok ⟨some (.int (add64 0 p)), some (.int p), some (.int 1), 1, [1, 1]⟩ := by
  kernel_rfl

/-- For EVERY 64-bit `p`: `run$fold0` reads the record's fields and calls the
    loop: folding `[p]` over `State { 1, 2, 3 }` gives
    `State { sum: 1 + p, last: p, steps: 4 }`; the caller's list and record
    stay live beside the one new allocation. -/
theorem runFold_one (p : Int) :
    observe EmittedLoopRecordsMod.«run$fold0(ptr,i64,i64,ptr)» (listAndRecord [.int p] 1 2 3)
        [.ptr 0 0, .int 0, .int 1, .ptr 1 0] =
      .ok ⟨some (.int (add64 1 p)), some (.int p), some (.int 4), 1, [1, 1, 1]⟩ := by
  kernel_rfl

/-- For EVERY 64-bit `p`: `run([p])` allocates the initial record, hands it to
    the loop, frees it on return and leaves `State { 0 + p, p, 1 }` beside the
    caller's list (two allocations, one freed). -/
theorem run_one (p : Int) :
    observe EmittedLoopRecordsMod.«run(ptr)» (oneList [.int p]) [.ptr 0 0] =
      .ok ⟨some (.int (add64 0 p)), some (.int p), some (.int 1), 2, [1, 1]⟩ := by
  kernel_rfl

/-! ### 4. `main()` (every loop in one run) -/

/-- `main()` reads every field of every result, each asymmetrically: `a.sum - a.last
    + a.steps + b.sum - b.last + b.steps + c.sum - c.last + c.steps` is
    `-1 + 3 + 1 + 0 + 5 + 2` = 10; ten heap allocations, none live at return. -/
theorem main_runs_clean :
    (runFn EmittedLoopRecordsMod.module 96 EmittedLoopRecordsMod.«main()» [] St.empty).map
        (fun (v, s) => (v, allocCount s, liveRcs s)) = .ok (.int 10, 10, []) := by
  kernel_rfl

/-! ### 5. Universal ledger soundness -/

theorem step_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedLoopRecordsMod.module fuel EmittedLoopRecordsMod.«step(i64,i64,ptr)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedLoopRecordsMod.module fuel EmittedLoopRecordsMod.«step(i64,i64,ptr)»
    args start r v valid done

theorem stepSplit_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedLoopRecordsMod.module fuel EmittedLoopRecordsMod.«step$split(i64,i64,i64,i64,i64)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedLoopRecordsMod.module fuel EmittedLoopRecordsMod.«step$split(i64,i64,i64,i64,i64)»
    args start r v valid done

theorem bump_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedLoopRecordsMod.module fuel EmittedLoopRecordsMod.«bump(i64,i64,ptr)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedLoopRecordsMod.module fuel EmittedLoopRecordsMod.«bump(i64,i64,ptr)»
    args start r v valid done

theorem bumpSplit_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedLoopRecordsMod.module fuel EmittedLoopRecordsMod.«bump$split(i64,i64,i64,i64,i64)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedLoopRecordsMod.module fuel EmittedLoopRecordsMod.«bump$split(i64,i64,i64,i64,i64)»
    args start r v valid done

theorem run_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedLoopRecordsMod.module fuel EmittedLoopRecordsMod.«run(ptr)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedLoopRecordsMod.module fuel EmittedLoopRecordsMod.«run(ptr)»
    args start r v valid done

theorem runFold_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedLoopRecordsMod.module fuel EmittedLoopRecordsMod.«run$fold0(ptr,i64,i64,ptr)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedLoopRecordsMod.module fuel EmittedLoopRecordsMod.«run$fold0(ptr,i64,i64,ptr)»
    args start r v valid done

theorem runFoldSplit_ledger (start : St) (valid : Good start) (fuel : Nat) (args : List Val)
    (r : St) (v : Val)
    (done : runFn EmittedLoopRecordsMod.module fuel EmittedLoopRecordsMod.«run$fold0$split(ptr,i64,i64,i64,i64,i64)»
        args start = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedLoopRecordsMod.module fuel EmittedLoopRecordsMod.«run$fold0$split(ptr,i64,i64,i64,i64,i64)»
    args start r v valid done

theorem main_ledger (r : St) (v : Val)
    (done : runFn EmittedLoopRecordsMod.module 96 EmittedLoopRecordsMod.«main()» [] St.empty = .ok (v, r)) :
    Good r ∧ OwnershipLedger.Safe (view r.mem) :=
  run_follows_ledger EmittedLoopRecordsMod.module 96 EmittedLoopRecordsMod.«main()»
    [] St.empty r v St.empty_good done

end EmittedLoopRecords
