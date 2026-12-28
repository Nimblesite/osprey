/-!
[MATH-CODE-C] [CORRECT-BY-CONSTRUCTION] [MEM-OWNERSHIP-STATIC-SHARING]
The pure decisions behind in-place `List<T>` updates.

The runtime's build writes `list_rules_gen.h` from this file, and
`list_runtime.c` calls these definitions: there is no hand-written C version.
`ListRulesProofs.lean` holds the theorems about them.

Not proved: the generator that writes the C (`osprey-lean`), the C compiler,
and that the runtime calls each rule with the facts its parameters are named
for.
-/

namespace runtime.ListRules

/-- Shared: no write in place. Zero, so a zeroed header cannot be written. -/
def ownShared : Int64 := 0

/-- The header and the front leaf are private. -/
def ownFront : Int64 := 1

/-- The header and the tail leaf are private. -/
def ownTail : Int64 := 2

/-- The header, the tail and the right spine are private. -/
def ownSpine : Int64 := 3

/-- How many slots a leaf holds. -/
def branch : Int64 := 32

/-- The first capacity of a flat scalar list. -/
def flatInitCap : Int64 := 64

/-- Below this capacity a flat list grows four times, from it twice. -/
def flatQuadLimit : Int64 := 4096

/-- The largest capacity that may still double and fit 32 bits. -/
def flatMaxCap : Int64 := 1073741823

/-- Sharing a list takes every right to write in place away. -/
def ownAfterShare (own : Int64) : Int64 := ownShared

/-- What a fresh header from an append owns. -/
def ownAfterAppend (wasEmpty tailFull : Bool) : Int64 :=
  if wasEmpty || tailFull then ownSpine else ownTail

/-- What a fresh header from a prepend owns. -/
def ownAfterPrepend (wasEmpty intoTail : Bool) : Int64 :=
  if wasEmpty then ownSpine else if intoTail then ownTail else ownFront

/-- Whether an append may write the next slot of the tail in place. -/
def canFillTail (sameMade sameKind notBytes : Bool) (own tailCount : Int64) : Bool :=
  sameMade && sameKind && notBytes && own >= ownTail && tailCount < branch

/-- Whether an append may hang a full tail on the tree without counting owners. -/
def canAppendChunk (sameMade sameKind notBytes : Bool) (own tailCount : Int64) : Bool :=
  sameMade && sameKind && notBytes && own == ownSpine && tailCount == branch

/-- Whether a prepend may write the front leaf in place. -/
def canFillFront (sameMade sameKind notBytes : Bool) (own : Int64)
    (hasFrontRoom frontIsTail : Bool) : Bool :=
  let ownOk := if frontIsTail then own >= ownTail else own == ownFront
  sameMade && sameKind && notBytes && hasFrontRoom && ownOk

/-- Whether joining two lists appends a small right one instead of rebuilding. -/
def concatUsesAppend (aLen bLen aOffset : Int64) (aNotBytes : Bool) : Bool :=
  let small := bLen <= branch || bLen <= aLen / branch
  small && aLen > branch && aOffset <= aLen && aNotBytes

/-- Whether an append may write slot `len` of a flat scalar list in place. -/
def canFillFlat (sameMade isScalar isFlat : Bool) (own len cap : Int64) : Bool :=
  sameMade && isScalar && isFlat && own == ownSpine && len >= 0 && len < cap

/-- The next capacity of a flat list, or 0 when it may not grow. -/
def flatNextCap (cap : Int64) : Int64 :=
  if cap <= 0 then flatInitCap
  else if cap < flatQuadLimit then cap * 4
  else if cap <= flatMaxCap then cap * 2
  else 0

/-- A slice bound brought into `0` to `length`, and `0` for a length that is negative. -/
def sliceBound (index length : Int64) : Int64 :=
  if index < 0 then 0
  else if index <= length then index
  else if length < 0 then 0 else length

/-- Whether dropping `n` elements may move the start of a flat list in place. -/
def canDropFlatInPlace (sameMade isScalar isFlat : Bool) (own n len : Int64) : Bool :=
  sameMade && isScalar && isFlat && own == ownSpine && n >= 0 && n < len

/-- How a flat list takes `bLen` more elements in place:
    0 grow or rebuild, 1 write after the last, 2 move to the start and write. -/
def canConcatFlatInPlace (sameMade isScalar isFlat : Bool)
    (own offset len cap bLen : Int64) : Int64 :=
  let mine := sameMade && isScalar && isFlat && own == ownSpine
  let inside := cap >= 0 && offset >= 0 && offset <= cap && len >= 0 && len <= cap - offset
  let room := cap - len
  let spare := room - offset
  if mine && bLen > 0 && inside then
    if bLen <= spare then 1 else if bLen <= room then 2 else 0
  else 0

/-- The physical index of slot 0 of the chunk that holds `j`: the tail's start, or the 32-slot block's. -/
def chunkStart (j tail : Int64) : Int64 :=
  if tail < 0 then j / branch * branch
  else if j < tail then j / branch * branch
  else if j - tail < branch then tail
  else j / branch * branch

/-- The largest start and length a tree list may have for a loop to take a run of it. -/
def chunkLimit : Int64 := 2305843009213693952

/-- Whether a loop may take a run for element `i`: the element is there, and the header's words are ones a list can
    have. -/
def chunkReadable (i length offset : Int64) : Bool :=
  i >= 0 && i < length && length <= chunkLimit && offset >= 0 && offset <= chunkLimit

/-- The first slot of a tree chunk that is the list's own: the chunk's first, or the list's first if that is later. -/
def chunkFrom (first offset : Int64) : Int64 := if first > offset then first else offset

/-- One past the last slot of a tree chunk that is the list's own: the list's end, or the chunk's if that is sooner. -/
def chunkTo (first stop : Int64) : Int64 := if stop - first < branch then stop else first + branch

end runtime.ListRules
