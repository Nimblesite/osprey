/-!
[MATH-CODE-C] [CORRECT-BY-CONSTRUCTION] [BUILTIN-PROCESS-KILL] [BUILTIN-PROCESS-RECYCLE]
[BUILTIN-PROCESS-SPAWN-ARGV] [BUILTIN-PROCESS-ARGV] [BUILTIN-PROCESS-STATUS]
[BUILTIN-PROCESS-TREE] [BUILTIN-PROCESS-ORPHANS]
The pure decisions of the process table, the child watchdog, `spawnArgv` and `runArgv`.

The runtime's build writes `process_rules_gen.h` from this file, and the runtime
calls these definitions: there is no hand-written C version.
`ProcessRulesProofs.lean` proves them.

Not proved: the generator that writes the C (`osprey-lean`), the C compiler,
and that the runtime calls each rule with the facts its parameters are named
for.
-/

namespace runtime.ProcessRules

/-- A handle is live only while its slot holds a record with its own number: a
    released handle stays dead even after a later handle reuses its slot. -/
def processHandleLive (occupant wanted : Int64) : Bool :=
  wanted >= 1 && occupant == wanted

/-- `killProcess`: -1 for a dead handle, -2 when the platform refused to end a
    running tree, otherwise 0. -/
def processKillOutcome (live running refused : Bool) : Int64 :=
  if !live then -1 else if running && refused then -2 else 0

/-- A record is freed by whoever drops the last use after `cleanupProcess` took
    it out of the table, never while a use remains. -/
def processRecordFreed (usersLeft : Int64) (released : Bool) : Bool :=
  released && usersLeft == 0

/-- The child watchdog is replaced only when there is none or its peer is gone. -/
def guardReplace (connected peerGone : Bool) : Bool :=
  !connected || peerGone

/-- Another group fits in the watchdog's table of `capacity` groups. -/
def guardHasRoom (count capacity : Int64) : Bool :=
  count < capacity

/-- The exit code of a waited process: a normal exit reports its code, death by
    signal N reports -N, otherwise `fallback`. -/
def processExitStatus (exited : Bool) (exitCode : Int64) (signaled : Bool)
    (termSignal fallback : Int64) : Int64 :=
  if exited then exitCode else if signaled && termSignal > 0 then 0 - termSignal else fallback

/-- `runStatus`: -1 for a dead handle, -2 when a signal ended the run, otherwise
    the normal exit code. -/
def captureStatusOutcome (live : Bool) (exitCode termSignal : Int64) : Int64 :=
  if !live then -1 else if termSignal > 0 then -2 else exitCode

/-- `runSignal`: -1 for a dead handle, otherwise the terminating signal number. -/
def captureSignalOutcome (live : Bool) (termSignal : Int64) : Int64 :=
  if live && termSignal >= 0 then termSignal else -1

/-- The stream stays a pipe to the callback. -/
def stdioKeep : Int64 := 0

/-- The null device. -/
def stdioNul : Int64 := 1

/-- A file to read from. -/
def stdioReadFile : Int64 := 2

/-- A file to write to, created new. -/
def stdioWriteFile : Int64 := 3

/-- No mode this stream takes. -/
def stdioBad : Int64 := -1

/-- What one `spawnArgv` stdio entry opens: a stream outside 0..2 is bad, "null"
    is the null device on every stream, stdin takes only `<path`, stdout and
    stderr take "pipe" or `>path`. -/
def stdioModeKind (stream : Int64) (isPipe isNull reads writes hasPath : Bool) : Int64 :=
  let output := if isPipe then stdioKeep else if writes && hasPath then stdioWriteFile else stdioBad
  let input := if reads && hasPath then stdioReadFile else stdioBad
  let kind := if stream == 0 then input else output
  if stream < 0 || stream > 2 then stdioBad else if isNull then stdioNul else kind

/-- `runArgv` takes another chunk after the program exited only while the pipe
    is ready and fewer than `cap` were taken. -/
def captureTailMore (taken cap : Int64) (ready : Bool) : Bool :=
  ready && taken < cap

/-- The tree freeze adds a process only if its group or parent is in the set,
    it is not this process, and it is not already recorded. -/
def treeShouldAdd (groupInSet parentInSet isSelf alreadyInSet : Bool) : Bool :=
  (groupInSet || parentInSet) && !isSelf && !alreadyInSet

/-- The tree freeze takes another snapshot only while the last round added a
    member and `round` is below `maxRounds`. -/
def treeFreezeMore (grew : Bool) (round maxRounds : Int64) : Bool :=
  grew && round < maxRounds

/-- Still running, or interrupted: neither kill nor reap. -/
def reapNone : Int64 := 0

/-- The host already reaped it: reap only, never kill a reused process id. -/
def reapWaitOnly : Int64 := 1

/-- The leader exited unreaped: kill its group first, then reap. -/
def reapKillAndWait : Int64 := 2

/-- What to do after `waitid(WNOWAIT)` answered `look`. -/
def processReapAction (look : Int64) : Int64 :=
  if look == 1 then reapKillAndWait else if look < 0 then reapWaitOnly else reapNone

end runtime.ProcessRules
