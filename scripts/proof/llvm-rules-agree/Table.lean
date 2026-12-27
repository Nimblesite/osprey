import checked_math
import cursor_math
import wide_math
/-! [MATH-CODE-LLVM] An LLVM program that asks the IR generated from `checked_math.lean`, `cursor_math.lean` and
`wide_math.lean` what Lean itself computes from them, for each definition at each width, on every combination of the values below. Its `main` prints
one line for each function and answers how many of its cases were wrong. `llvm-agrees-with-lean.sh` puts the generated IR
before it. -/
open codegen

/-- The words where arithmetic at width `w` changes its mind. -/
def edges (w : Nat) : List (BitVec w) :=
  let top := 2 ^ (w - 1)
  let half := 2 ^ (w / 2)
  [0, 1, 2, 3, 7, half - 1, half, half + 1, top - 2, top - 1, top, top + 1, 2 ^ w - half, 2 ^ w - 3, 2 ^ w - 2, 2 ^ w - 1].map
    (BitVec.ofNat w)

structure Answer where
  type : String
  value : Nat

def word (x : BitVec w) : Answer := ⟨s!"i{w}", x.toNat⟩
def flag (b : Bool) : Answer := ⟨"i1", b.toNat⟩
def one (x : BitVec w × Bool) : List Answer := [word x.1, flag x.2]
def two (x : BitVec w × Bool × Bool) : List Answer := [word x.1, flag x.2.1, flag x.2.2]

/-- The function that asks `symbol` each of `cases`: its words and what Lean answers. -/
def asks (symbol : String) (w : Nat) (cases : List (List (BitVec w) × List Answer)) : IO Unit := do
  IO.println s!"define internal i32 @\"ask.{symbol}\"() \{\n  %n0 = add i32 0, 0"
  for ((words, answers), i) in cases.zipIdx do
    let given := ", ".intercalate (words.map fun x => s!"i{w} {x.toNat}")
    let result := match answers with
      | [only] => only.type
      | all => "{ " ++ ", ".intercalate (all.map Answer.type) ++ " }"
    IO.println s!"  %r{i} = call {result} @{symbol}({given})\n  %w{i}.0 = add i1 false, false"
    for (answer, part) in answers.zipIdx do
      let value := if answers.length == 1 then s!"%r{i}" else s!"%v{i}.{part}"
      if answers.length != 1 then IO.println s!"  {value} = extractvalue {result} %r{i}, {part}"
      IO.println s!"  %d{i}.{part} = icmp ne {answer.type} {value}, {answer.value}"
      IO.println s!"  %w{i}.{part + 1} = or i1 %w{i}.{part}, %d{i}.{part}"
    IO.println s!"  %z{i} = zext i1 %w{i}.{answers.length} to i32\n  %n{i + 1} = add i32 %n{i}, %z{i}"
  IO.println s!"  ret i32 %n{cases.length}\n}"

def pairs (w : Nat) : List (BitVec w × BitVec w) := (edges w).flatMap fun a => (edges w).map (a, ·)
def triples (w : Nat) : List (BitVec w × BitVec w × BitVec w) := (edges w).flatMap fun a => (pairs w).map (a, ·)

def binary (name : String) (w : Nat) (f : BitVec w → BitVec w → List Answer) : IO (String × Nat) := do
  let symbol := s!"osp.CheckedMath.{name}.i{w}"
  let cases := (pairs w).map fun (a, b) => ([a, b], f a b)
  asks symbol w cases
  return (symbol, cases.length)

def ternary (symbol : String) (f : BitVec 64 → BitVec 64 → BitVec 64 → Bool) : IO (String × Nat) := do
  let cases := (triples 64).map fun (a, b, c) => ([a, b, c], [flag (f a b c)])
  asks symbol 64 cases
  return (symbol, cases.length)

/-- Two numbers of 128 bits for each pair of edges: one with that pair as its words, one with the pair the other way about,
and one whose upper word only repeats a sign. -/
def wide : List (List (BitVec 64) × List Answer) := (pairs 64).flatMap fun (a, b) =>
  [(a, b, b, a), (a, 0, b, 0), (a, a.sshiftRight 63, b, b.sshiftRight 63)].map fun (aLow, aHigh, bLow, bHigh) =>
    let (low, high) := WideMath.mulWide aLow aHigh bLow bHigh
    ([aLow, aHigh, bLow, bHigh], [word low, word high])

def main : IO Unit := do
  let mut all := #[]
  for w in [8, 16, 32, 64] do
    all := all.push (← binary "addSigned" w fun a b => one (CheckedMath.addSigned a b))
    all := all.push (← binary "subSigned" w fun a b => one (CheckedMath.subSigned a b))
    all := all.push (← binary "mulSigned" w fun a b => one (CheckedMath.mulSigned a b))
    all := all.push (← binary "addUnsigned" w fun a b => one (CheckedMath.addUnsigned a b))
    all := all.push (← binary "subUnsigned" w fun a b => one (CheckedMath.subUnsigned a b))
    all := all.push (← binary "mulUnsigned" w fun a b => one (CheckedMath.mulUnsigned a b))
    all := all.push (← binary "divSigned" w fun a b => two (CheckedMath.divSigned a b))
    all := all.push (← binary "divUnsigned" w fun a b => one (CheckedMath.divUnsigned a b))
    all := all.push (← binary "remSigned" w fun a b => one (CheckedMath.remSigned a b))
    all := all.push (← binary "remUnsigned" w fun a b => one (CheckedMath.remUnsigned a b))
  all := all.push (← binary "mulSignedByParts" 64 fun a b => one (CheckedMath.mulSignedByParts a b))
  all := all.push (← binary "mulUnsignedByParts" 64 fun a b => one (CheckedMath.mulUnsignedByParts a b))
  all := all.push (← ternary "osp.CheckedMath.mulSignedWraps.i64" CheckedMath.mulSignedWraps)
  all := all.push (← ternary "osp.CheckedMath.mulUnsignedWraps.i64" CheckedMath.mulUnsignedWraps)
  all := all.push (← ternary "osp.CursorMath.outside.i64" CursorMath.outside)
  asks "osp.WideMath.mulWide.i64" 64 wide
  all := all.push ("osp.WideMath.mulWide.i64", wide.length)
  IO.println "declare i32 @printf(ptr, ...)"
  for ((symbol, count), i) in all.zipIdx do
    let line := s!"{symbol}: {count} cases, %d wrong"
    IO.println s!"@line{i} = private constant [{line.length + 2} x i8] c\"{line}\\0A\\00\""
  IO.println "define i32 @main() {\n  %n0 = add i32 0, 0"
  for ((symbol, _), i) in all.zipIdx do
    IO.println s!"  %a{i} = call i32 @\"ask.{symbol}\"()\n  %p{i} = call i32 (ptr, ...) @printf(ptr @line{i}, i32 %a{i})"
    IO.println s!"  %n{i + 1} = or i32 %n{i}, %a{i}"
  IO.println s!"  %bad = icmp ne i32 %n{all.size}, 0\n  %code = zext i1 %bad to i32\n  ret i32 %code\n}"
