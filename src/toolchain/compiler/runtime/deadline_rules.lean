/-!
[MATH-CODE-C] [CORRECT-BY-CONSTRUCTION] [ERR-DEADLINE] [CANCEL-FINALLY]
The pure decisions behind a fiber's deadline.

The runtime's build writes `deadline_rules_gen.h` from this file, and the
runtime calls these definitions: there is no hand-written C version of them.
`DeadlineRulesProofs.lean` is about them.

Not covered: the generator that writes the C (`osprey-lean`), the C compiler,
and that the runtime calls each rule with the facts its parameters are named
for.
-/

namespace runtime.DeadlineRules

/-- How many `finally` clauses are open once one more begins. -/
def shieldsAfterEnter (shields : Int64) : Int64 := shields + 1

/-- How many `finally` clauses are open once the innermost ends. -/
def shieldsAfterLeave (shields : Int64) : Int64 := shields - 1

/-- Whether a deadline can end what a fiber runs now: it has one, its result is
    not committed, and no `finally` clause is open. -/
def canExpire (timed committed : Bool) (shields : Int64) : Bool :=
  timed && !committed && shields == 0

/-- Whether the clock has to be read to know if the deadline ended the work. -/
def asksClock (mayExpire expired : Bool) : Bool := mayExpire && !expired

/-- Whether the deadline ends the work now. `past` is the clock's answer, false
    when it was not asked. -/
def isOver (mayExpire expired past : Bool) : Bool := mayExpire && (expired || past)

/-- Whether a result is accepted, given whether its deadline ends the work now
    or has ended any of it before. -/
def acceptsResult (expired over : Bool) : Bool := !(expired || over)

end runtime.DeadlineRules
