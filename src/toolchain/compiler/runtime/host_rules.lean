/-!
[MATH-CODE-C] [CORRECT-BY-CONSTRUCTION] [BUILTIN-FILE-RULES] [FFI-CHECKED-MEMORY]
The pure decisions behind the host builtins and the checked FFI memory.

The runtime's build writes `host_rules_gen.h` from this file, and the runtime
calls these definitions: there is no hand-written C version of them.
`HostRulesProofs.lean` holds the theorems about them.

Not proved: the generator that writes the C (`osprey-lean`), the C compiler,
and that the runtime calls each rule with the facts its parameters are named
for.
-/

namespace runtime.HostRules

/-- The most bytes one `secureRandomBytes` call draws. -/
def randomBytesMax : Int64 := 65536

/-- Whether error `err` says the path is not there, given the platform's two
    numbers for it: no such entry, and a component that is not a directory. -/
def pathAbsentOf (err noEntry notDirectory : Int64) : Bool :=
  err == noEntry || err == notDirectory

/-- What a call that takes a missing path for done reports for failure `err`
    (`0` is none): nothing when the path is not there, and otherwise `err` itself. -/
def pathFailureOf (err noEntry notDirectory : Int64) : Int64 :=
  if pathAbsentOf err noEntry notDirectory then 0 else err

/-- The mode Windows reports for a path, which has no permission bits: a
    read-only file is 0444, anything else 0666, and a directory adds 0111. -/
def winModeBits (readonly directory : Bool) : Int64 :=
  let folder : Int64 := if readonly then 365 else 511
  let file : Int64 := if readonly then 292 else 438
  if directory then folder else file

/-- Whether `secureRandomBytes` may draw `count` bytes. -/
def randomCountOk (count : Int64) : Bool :=
  count >= 0 && count <= randomBytesMax

/-- The bytes `secureRandomBytes` asks the allocator for to hold `count` drawn
    bytes: all of them, and one where there are none, since a block of no
    bytes may be no block at all. -/
def randomBufferBytes (count : Int64) : Int64 :=
  if count > 0 then count else 1

/-- Whether `index` names an element of an array of `count`. -/
def ffiIndexOk (index count : Int64) : Bool :=
  index >= 0 && index < count

/-- Whether `count` elements of `stride` bytes fit in `capacity` bytes. -/
def ffiValidSpan (count stride capacity : Int64) : Bool :=
  count > 0 && stride > 0 && count <= capacity / stride

end runtime.HostRules
