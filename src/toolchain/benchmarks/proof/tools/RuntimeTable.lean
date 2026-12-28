/- [IR-LEAN-DIFFERENTIAL] The model of the C runtime beside the runtime itself.
   `main` prints the scripts that scripts/proof/runtime-table.sh has the runtime
   repeat: every sequence of a few moves, longer walks picked by chance from a
   fixed seed, and lists grown past every length where the runtime stores them
   differently.

   Every script tries bad moves as well: a use after free, a second release, a
   push after the seal, a buffer too small, an index out of range. A move the
   model refuses is counted and left out. One it accepts joins the script, where
   the runtime under AddressSanitizer contradicts it if the model is wrong. -/
import RuntimeScript
namespace RuntimeTable
open LlvmSubset

/-! ### What to ask in every state -/

def objects (st : St) (wanted : Blk → Bool) : List Val :=
  st.mem.zipIdx.filterMap fun (blk, b) => if wanted blk then some (.ptr b 0) else none

/-- The places an index may name: every one of a short list, the ends and the
    chunk borders of a long one, and one past each end. Of a list that is gone, one. -/
def indices (st : St) : Val → List Int
  | .ptr b _ => match st.mem[b]? with
    | some ⟨true, _, _, _, _, .list elems .., _, _, _⟩ =>
      let size := elems.length
      let some' := if size ≤ 4 then List.range size else [0, 1, 31, 32, 33, 63, 64, size - 2, size - 1]
      [(-1 : Int)] ++ (some'.filter fun k => k < size).map Int.ofNat ++ [Int.ofNat size, 2 ^ 62]
    | _ => [0]
  | _ => [0]

/-- The stack slots of every script: `out`, `made`, the read and the write cursor. -/
def out : Val := .ptr 0 0
def made : Val := .ptr 1 0
def reader (field : Nat) : Val := .ptr 2 (8 * field)
def writer (field : Nat) : Val := .ptr 3 (8 * field)
def frame : List Move :=
  [.stack 8, .stack 8, .stack 32, .stack 32, .store .ptr (.int 0) made] ++ [Ext.osp_mem_boot, .osp_prof_boot].map (.call · [])

def cellOf (st : St) : Val → Val
  | .ptr b off => match st.mem[b]? with
    | some blk => (blk.cells.lookup off).getD (.int 0)
    | none => .int 0
  | _ => .int 0

/-- What the emitted code reads through the read cursor after `read_chunk`. -/
def readThrough (st : St) (list : Val) (index : Int) : List Move :=
  let fill := Move.call .osprey_list_read_chunk [list, .int index, out, reader 0]
  match step fill st with
  | .error _ => [fill]
  | .ok (_, next) =>
    match cellOf next (reader 0), cellOf next (reader 1), cellOf next (reader 2) with
    | .int _, .int count, .ptr b off =>
      let last := off + 8 * (count.toNat - 1)
      [fill] ++ (List.range 4).map (fun k => .load (if k == 2 then .ptr else word) (reader k))
        ++ [.load word (.ptr b off), .load word (.ptr b last)]
    | _, _, _ => [fill]

def askList (st : St) (list : Val) : List (List Move) :=
  [[.call .osprey_list_length [list]], [.call .osprey_list_elem_managed [list]]] ++
  (indices st list).flatMap fun index =>
    [[.call .osprey_list_get [list, .int index]], [.call .osprey_list_in_bounds [list, .int index]],
     [.call .osprey_list_try_get [list, .int index, out], .load word out], readThrough st list index]

/-- The bytes of a live string are the last line about it. -/
def Script.bytes (script : Script) : Script :=
  let lines := script.st.mem.zipIdx.filterMap fun (blk, b) => match blk.live, blk.obj with
    | true, .str bytes => some s!"bytes p:{b}:0 {hexDigits bytes}"
    | _, _ => none
  { script with lines := lines ++ script.lines }

/-- The words of a block of plain memory, and the one past its end. -/
def askWords (st : St) : Val → List (List Move)
  | .ptr b _ => match st.mem[b]? with
    | some blk => (List.range (blk.size / 8 + 1)).map fun k => [.load word (.ptr b (8 * k))]
    | none => []
  | _ => []

def asks (st : St) : List (List Move) :=
  (.int 0 :: objects st Blk.isList).flatMap (askList st) ++ (objects st Blk.isHeapRaw).flatMap (askWords st) ++
  (objects st Blk.isStr).map (fun s => [.call .osp_strlen [s]])

/-! ### Families of moves -/

/-- What one kind of script may do. `depth` bounds the sequences that are all
    taken; `walks` says how many longer ones chance picks, and how long. -/
structure Family where
  name : String
  texts : List (List Nat) := []
  setup : List Move
  moves : Backend → St → List (List Move)
  asks : St → List (List Move) := asks
  depth : Nat
  walks : Nat × Nat := (0, 0)

/-- A number no other step of the script stores. -/
def fresh (st : St) : Val := .int (Int.ofNat (1000 + st.mem.length + st.log.length))

def loadWriter : List Move := (List.range 4).map fun k => .load (if k < 2 then .ptr else word) (writer k)

/-- The append that also points the loop's write cursor, and what the cursor says then. -/
def appendThrough (list v : Val) : List Move :=
  .call .osprey_list_append_take_owned_cursor [list, v, made, writer 0] :: loadWriter

def appends (list v : Val) (managed : Int) : List (List Move) :=
  [[.call .osprey_list_append_of [list, v, .int managed]], [.call .osprey_list_append_take [list, v, .int managed]],
   [.call .osprey_list_append_take_owned [list, v, .int managed, made]]] ++
  (if managed == 0 then [appendThrough list v] else [])

def counts (backend : Backend) (v : Val) : List (List Move) :=
  [[release backend v], [.call .osp_retain [v]]] ++ (if backend == .arc then [[.call .osp_release_unique [v]]] else [])

/-- `osp_reuse` of a block for its own size and layout [MEM-REUSE-RULE]: the model answers the
    block itself while one reference holds it, and a copy once a retain gave it a second. -/
def reuses (backend : Backend) (st : St) : Val → List (List Move)
  | v@(.ptr b _) => match st.mem[b]? with
    | some blk => if backend == .arc
        then [[.call .osp_reuse [v, .int (Int.ofNat blk.size), .int (Int.ofNat blk.layout)]]] else []
    | none => []
  | _ => []

/-- A load through the read cursor as an earlier `read_chunk` left it. -/
def readAgain (st : St) : List (List Move) :=
  match cellOf st (reader 2) with
  | slots@(.ptr ..) => [[.load .ptr (reader 2), .load word slots]]
  | _ => []

/-- The write a loop makes into its own list without a call (#619): the next
    slot, the length in the list's header, the length in the cursor. -/
def writeInline (st : St) : List (List Move) :=
  match cellOf st (writer 0), cellOf st (writer 1), cellOf st (writer 2) with
  | owner@(.ptr ..), .ptr b off, .int len =>
    let longer : Val := .int (len + 1)
    [loadWriter ++
      [.store word (fresh st) (.ptr b (off + 8 * len.toNat)), .store word longer owner, .store word longer (writer 2)]]
  | _, _, _ => []

def fewer (st : St) (limit : Nat) (wanted : Blk → Bool) (moves : List (List Move)) : List (List Move) :=
  if (objects st wanted).length < limit then moves else []

def newElement (st : St) : List (List Move) := fewer st 2 Blk.isHeapRaw [[.call .osp_alloc [.int 8]]]

def numbers : Family where
  name := "numbers"
  setup := frame
  depth := 3
  walks := (60, 40)
  moves backend st :=
    (.int 0 :: objects st Blk.isList).flatMap (fun list => appends list (fresh st) 0 ++ counts backend list) ++
    [[.call .osprey_list_empty []]] ++ readAgain st ++ writeInline st

def managed : Family where
  name := "managed"
  setup := frame ++ [.call .osp_alloc [.int 8]]
  depth := 3
  walks := (120, 30)
  moves backend st :=
    let elements := objects st Blk.isHeapRaw
    let lists := .int 0 :: objects st Blk.isList
    lists.flatMap (fun list => (elements.flatMap fun v => appends list v 1) ++ counts backend list) ++
    lists.map (fun list => [.call .osprey_list_append_of [list, fresh st, .int 0]]) ++
    elements.flatMap (counts backend) ++ newElement st ++ readAgain st

/-- A loop and the one list it owns, from an empty one on. -/
def loop : Family where
  name := "loop"
  setup := frame ++ appendThrough (.int 0) (.int 7)
  asks st := askList st (cellOf st made)
  depth := 4
  walks := (60, 60)
  moves backend st :=
    let own := cellOf st made
    writeInline st ++ readAgain st ++ counts backend own ++
    [appendThrough own (fresh st),
     [.call .osprey_list_append_take_owned [own, fresh st, .int 0, made]],
     [.call .osprey_list_append_take [own, fresh st, .int 0]],
     [.call .osprey_list_read_chunk [own, .int 0, out, reader 0]], [.store .ptr (.int 0) made]]

def builders : Family where
  name := "builders"
  setup := frame ++ [.call .osp_alloc [.int 8]]
  depth := 4
  walks := (120, 40)
  moves backend st :=
    let elements := objects st Blk.isHeapRaw
    let makers := objects st Blk.isBuilder
    fewer st 2 Blk.isBuilder [[.call .osprey_list_builder_new_of [.int 0]], [.call .osprey_list_builder_new_of [.int 1]]] ++
    (makers.flatMap fun maker =>
      (elements.take 1).flatMap (fun v => [[.call .osprey_list_builder_push_borrowed [maker, v]], [.call .osprey_list_builder_push_of [maker, v, .int 1]]]) ++
      [[.call .osprey_list_builder_push_borrowed [maker, fresh st]], [.call .osprey_list_builder_push_of [maker, fresh st, .int 0]],
       [.call .osprey_list_builder_seal [maker]], [.call .osprey_list_length [maker]], [release backend maker]]) ++
    elements.flatMap (counts backend) ++ (objects st Blk.isList).map (fun list => [release backend list])

/-- A block of three words and two blocks it may own. -/
def tagged (make : Ext) (layout : Int) (stored : Bool) : Family where
  name := s!"tagged {extName make} {layout} {stored}"
  setup :=
    [.call .osp_alloc [.int 8], .call .osp_alloc_tagged [.int 8, .int 0], .call make [.int 24, .int layout]] ++
    (if stored then (List.range 3).map fun k => .store .ptr (if k == 2 then .int 0 else .ptr k 0) (.ptr 2 (8 * k)) else [])
  depth := 2
  walks := (12, 14)
  moves backend st :=
    ([(.ptr 0 0, 0), (.ptr 0 0, 8), (.ptr 1 0, 8), (.ptr 1 0, 16), (.int 0, 0), (.int 0, 8), (.int 5, 8), (.int 5, 16),
      (.int (65536 + 16), 8), (.ptr 0 0, 24)].map fun (v, off) => [.store .ptr v (.ptr 2 off)]) ++
    (objects st Blk.isHeapRaw).flatMap (counts backend) ++ (objects st Blk.isHeapRaw).flatMap (reuses backend st) ++
    [[release backend (.ptr 2 8)]]

/-- Stores of one, four and eight bytes over each other, on the heap and on the stack. -/
def words : Family where
  name := "words"
  setup := [.stack 16, .call .osp_alloc [.int 16]]
  depth := 2
  walks := (60, 20)
  asks _ := [0, 1].flatMap fun b => [0, 1, 4, 7, 8, 12, 15].flatMap fun off => [8, 32, 64].map fun bits => [.load (.int bits) (.ptr b off)]
  moves _ st := [0, 1].flatMap fun b =>
    [(0, 8), (3, 8), (8, 8), (15, 8), (16, 8), (0, 32), (4, 32), (8, 32), (13, 32), (0, 64), (8, 64), (9, 64)].map fun (off, bits) =>
      [.store (.int bits) (.int (Int.ofNat (st.log.length % 100))) (.ptr b off)]

/-- A header `{ length, data }` in front of an array of blocks. -/
def header (layout length : Int) (data : Val) (cells : Nat) : Family where
  name := s!"header {layout} {length} {cells}"
  setup :=
    [.call .osp_alloc [.int 8], .call .osp_alloc [.int 8], .call .osp_alloc [.int 16], .call .osp_alloc_tagged_noinit [.int 16, .int layout]] ++
    (List.range cells).map (fun k => .store .ptr (.ptr k 0) (.ptr 2 (8 * k))) ++
    [.store word (.int length) (.ptr 3 0), .store .ptr data (.ptr 3 8)]
  depth := 2
  moves backend _ := (List.range 4).map fun b => [release backend (.ptr b 0)]

/-! ### Strings -/

def bytesOf (text : String) : List Nat := text.toUTF8.toList.map UInt8.toNat

/-- The texts a script may name. -/
def someTexts : List (List Nat) :=
  ["%lld", "", "a", "ab", "abc", "b", "é", "%lld "].map bytesOf ++ [[97, 0, 98], [255], List.replicate 40 120]

def allTexts : List Val := (List.range someTexts.length).map textAt

def someNumbers : List Int :=
  let powers := (List.range 19).flatMap fun k => [10 ^ k - 1, 10 ^ k, -(10 ^ k), 1 - 10 ^ k].map (fun n : Int => n)
  [2 ^ 63 - 1, -2 ^ 63, 1234567890123456789, -987654321012345678] ++ powers

/-- Two strings against each other, and joined. -/
def strings : Family where
  name := "strings"
  texts := someTexts
  setup := []
  depth := 1
  walks := (60, 40)
  asks st :=
    let all := .int 0 :: allTexts ++ objects st Blk.isStr
    all.flatMap fun a => [.call .osp_strlen [a]] :: all.map fun b => [.call .osp_string_compare [a, b]]
  moves backend st :=
    let all := .int 0 :: allTexts ++ (objects st Blk.isStr).drop (st.mem.length - 3)
    (all.flatMap fun a => all.map fun b => [.call .osp_string_concat [a, b]]) ++ (objects st Blk.isStr).flatMap (counts backend)

/-- Strings joined from an array of three. -/
def parts : Family where
  name := "parts"
  texts := someTexts
  setup := [.stack 24]
  depth := 3
  walks := (60, 30)
  asks _ := []
  moves backend st :=
    let some' := [.int 0, textAt 3, textAt 8] ++ objects st Blk.isStr
    (some'.flatMap fun v => [0, 8, 16].map fun off => [.store .ptr v (.ptr 0 off)]) ++
    ([-1, 0, 1, 2, 3, 4].map fun count => [.call .osp_string_concat_parts [.int count, .ptr 0 0]]) ++
    [[.call .osp_string_concat_parts [.int 2, .int 0]]] ++ (objects st Blk.isStr).map fun s => [release backend s]

/-- Every number written into a block that just holds it, one byte too small
    for it, and far too small; then a shorter and a longer one into the same. -/
def digits : Family where
  name := "digits"
  texts := someTexts
  setup := []
  depth := 1
  asks st := (objects st Blk.isStr).flatMap fun s => [[.call .osp_strlen [s]], [.load word s], [.call .osp_string_compare [s, textAt 3]]]
  moves _ st :=
    let into (size : Nat) (n : Int) : List Move :=
      [.call .osp_alloc [.int size], .call .sprintf_i64 [.ptr st.mem.length 0, textAt 0, .int n]]
    (someNumbers.flatMap fun n =>
      let need := (toString n).length + 1
      [into need n, into (need - 1) n, into (need / 8) n, into 40 n ++ [.call .sprintf_i64 [.ptr st.mem.length 0, textAt 0, .int 5]],
       into 40 5 ++ [.call .sprintf_i64 [.ptr st.mem.length 0, textAt 0, .int n]]]) ++
    [[.call .osp_alloc [.int 40], .store word (.int 7) (.ptr st.mem.length 0), .call .sprintf_i64 [.ptr st.mem.length 0, textAt 0, .int 5]],
     [.call .osp_alloc [.int 40], .call .sprintf_i64 [.ptr st.mem.length 0, textAt 7, .int 5]],
     [.call .sprintf_i64 [textAt 2, textAt 0, .int 5]], [.call .sprintf_i64 [.int 0, textAt 0, .int 5]]]

/-! ### Long lists -/

/-- The ways a list grows by one, from its last version and the next element. -/
inductive Growth where
  | version | take | owned | cursor | inline | pushed | pushedOf
  deriving BEq, Repr

/-- The moves that add element `k`, given the list or the builder so far. -/
def Growth.next (way : Growth) (backend : Backend) (st : St) (list v : Val) (managed : Int) : List (List Move) :=
  match way with
  | .version => [[.call .osprey_list_append_of [list, v, .int managed]] ++ (if list == .int 0 then [] else [release backend list])]
  | .take => [[.call .osprey_list_append_take [list, v, .int managed]]]
  | .owned => [[.call .osprey_list_append_take_owned [list, v, .int managed, made]]]
  | .cursor => [appendThrough list v]
  | .inline => writeInline st ++ [appendThrough list v]
  | .pushed => [[.call .osprey_list_builder_push_borrowed [list, v]]]
  | .pushedOf => [[.call .osprey_list_builder_push_of [list, v, .int managed]]]

/-- The newest live list or builder. -/
def newest (st : St) : Val :=
  ((objects st fun blk => blk.live && !blk.immortal && (Blk.isList blk || Blk.isBuilder blk)).getLast?).getD (.int 0)

/-- Lengths around which the runtime changes how it keeps a list. -/
def borders : List Nat := [1, 2, 31, 32, 33, 63, 64, 65, 66, 96, 97, 255, 256, 257, 1023, 1024, 1025, 1057, 4095, 4096, 4097]

/-- Grow a list to `size` elements, asking about it at every border. -/
def grow (way : Growth) (backend : Backend) (managed : Int) (size : Nat) (script : Script × Refused) : Script × Refused :=
  (List.range size).foldl (init := script) fun (script, refused) k =>
    let v := if managed == 0 then fresh script.st else .ptr 4 0
    let tries := way.next backend script.st (newest script.st) v managed
    let (script, refused) := match tries.findSome? fun moves => (script.take backend moves).toOption with
      | some next => (next, refused)
      | none => (script, refused.add s!"{repr way}")
    if borders.contains (k + 1) then Script.ask backend (askList script.st (newest script.st)) (script, refused) else (script, refused)

/-- Lists of numbers and of blocks, grown every way there is. The last one is a
    loop's own list, past the length where its run of slots doubles (4096). -/
def long (backend : Backend) : List (String × (Script × Refused → Script × Refused)) :=
  let sealed (grown : Script × Refused) : Script × Refused :=
    let list := newest grown.1.st
    let (script, refused) := Script.ask backend [[.call .osprey_list_builder_seal [list]]] grown
    Script.ask backend (askList script.st (newest script.st)) (script, refused)
  let retained (count : Nat) : List (List Move) := if backend == .arc then (List.replicate count [.call .osp_retain [.ptr 4 0]]) else []
  [0, 1].flatMap fun managed =>
    let size := if managed == 0 then 70 else if backend == .arc then 70 else 1
    let ways := [.version, .take, .owned] ++ if managed == 0 then [Growth.cursor, .inline] else []
    (ways.map fun way => (s!"long {repr way} {managed}", fun start =>
      grow way backend managed size (Script.ask backend (if managed == 0 then [] else retained size) start))) ++
    ([Growth.pushed, .pushedOf].map fun way => (s!"long {repr way} {managed}", fun start =>
      let start := Script.ask backend ([.call .osprey_list_builder_new_of [.int managed]] :: (if managed == 0 then [] else retained size)) start
      sealed (grow way backend managed size start))) ++
    if managed == 0 then [("long run", grow .inline backend 0 4100)] else []

/-! ### Running a family -/

def nextSeed (seed : Nat) : Nat := (seed * 6364136223846793005 + 1442695040888963407) % 2 ^ 64

def chosen (all : List (List Move)) (seed : Nat) : List Move := (all[seed / 2 ^ 20 % max all.length 1]?).getD []

/-- A script of `steps` moves picked by chance, with a question after each. -/
def walk (backend : Backend) (family : Family) : Nat → Nat → Script × Refused → Script × Refused
  | 0, _, done => done
  | steps + 1, seed, (script, refused) =>
    let next := nextSeed seed
    let moved := Script.ask backend [chosen (family.moves backend script.st) seed] (script, refused)
    walk backend family steps (nextSeed next) (Script.ask backend [chosen (family.asks moved.1.st) next] moved)

def show' (backend : Backend) (name : String) (refused : IO.Ref Refused) (done : Script × Refused) : IO Unit := do
  IO.println (done.1.bytes.text backend name)
  refused.set done.2

/-- Every sequence of at most `depth` moves, each a script that ends with all the questions. -/
def explore (backend : Backend) (family : Family) (refused : IO.Ref Refused) : Nat → Script → IO Unit
  | depth, script => do
    show' backend family.name refused (Script.ask backend (family.asks script.st) (script, ← refused.get))
    match depth with
    | 0 => pure ()
    | depth + 1 =>
      for moves in family.moves backend script.st do
        match script.take backend moves with
        | .ok next => explore backend family refused depth next
        | .error name => refused.modify (·.add name)

def runFamily (backend : Backend) (refused : IO.Ref Refused) (family : Family) : IO Unit := do
  let texts := family.texts.zipIdx.map fun (bytes, k) => (-(Int.ofNat k + 700000), bytes)
  match Script.take backend family.setup { st := St.withRodata texts } with
  | .error name => throw (IO.userError s!"{family.name}: the model refuses {name} in the setup")
  | .ok start => do
    explore backend family refused family.depth start
    for seed in List.range family.walks.1 do
      show' backend s!"{family.name}, walk {seed}" refused
        (walk backend family family.walks.2 (nextSeed (seed + 1)) (start, ← refused.get))

def layouts : List Int := [0, 257, 513, 769, 261, 517, 773, 2, 3, 4, 6, 7]

def families : String → List Family
  | "numbers" => [numbers]
  | "managed" => [managed]
  | "loop" => [loop]
  | "builders" => [builders]
  | "tagged" => words :: (layouts.flatMap fun layout =>
      [tagged .osp_alloc_tagged layout false, tagged .osp_alloc_tagged_noinit layout false, tagged .osp_alloc_tagged_noinit layout true]) ++
    ([2, 3].flatMap fun layout => [-1, 0, 1, 2, 3].flatMap fun length =>
      [Val.int 0, .int 5, .ptr 2 0, .ptr 2 8].flatMap fun data => [0, 1, 2].map (header layout length data))
  | "strings" => [strings, parts, digits]
  | _ => []

def run (args : List String) : IO UInt32 := do
  let backend := if args[0]? == some "ownership" then Backend.ownership else .arc
  let part := (args[1]?).getD ""
  let refused ← IO.mkRef ([] : Refused)
  for family in families part do runFamily backend refused family
  if part == "long" then
    match Script.take backend (frame ++ [.call .osp_alloc [.int 8]]) { st := St.empty } with
    | .error name => throw (IO.userError s!"the model refuses {name} in the setup")
    | .ok start => for (name, grown) in long backend do show' backend name refused (grown (start, ← refused.get))
  for (name, count) in ← refused.get do IO.println s!"# refused {name} {count}"
  return 0

end RuntimeTable

def main := RuntimeTable.run
