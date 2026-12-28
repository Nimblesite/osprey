/-!
[MATH-CODE-C] [CORRECT-BY-CONSTRUCTION] [ERR-MODEL-GAPS-CLOCK] [ERR-DEADLINE]
How long something may still wait, in whole milliseconds of a clock that never
goes back. A clock that cannot be read answers a number below zero, or zero
where a start is expected.

The runtime's build writes `wait_rules_gen.h` from this file: a fiber's cutoff
on a clock of milliseconds, a fiber's sleep, and the time an HTTP response has
left to be written. There is no hand-written C version of them.
`WaitRulesProofs.lean` is about them.

Not proved: the generator that writes the C (`osprey-lean`), the C compiler,
and that the clock never goes back.
-/

namespace runtime.WaitRules

/-- When a wait that begins at `now` and may last `budget` ends: the last
    moment there is when that lies beyond it, and at once when there is no
    budget or the clock failed. -/
def cutoffMs (now budget : Int64) : Int64 :=
  if now < 0 || budget <= 0 then now
  else if now > 9223372036854775807 - budget then 9223372036854775807
  else now + budget

/-- How long there is until `cutoff`: nothing once it has passed, and nothing
    when the clock failed. -/
def msLeft (now cutoff : Int64) : Int64 :=
  if now < 0 || now >= cutoff then 0 else cutoff - now

/-- How long work that began at `started` and may take `limit` has left:
    nothing when the clock failed at either moment. -/
def windowLeft (started now limit : Int64) : Int64 :=
  if started <= 0 || now < started then 0 else msLeft now (cutoffMs started limit)

/-- How long a sleep of `wanted` lasts when `left` remains until the deadline.
    A number below zero for `left` says that there is no deadline. -/
def sleepMs (wanted left : Int64) : Int64 :=
  if wanted <= 0 then 0
  else if left >= 0 && wanted > left then left
  else wanted

end runtime.WaitRules
