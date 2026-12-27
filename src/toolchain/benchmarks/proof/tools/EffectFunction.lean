/- [EFFECTS-FN] The rules of `effect fn`, and the program of ordinary effects that each one stands for.

   `Exp` is a program that declares effect functions and calls them by name. `Core` is what Osprey has without
   them: functions, `perform`, `handle` and `mask`. `expand` takes the first to the second.
   EffectFunctionTable.lean writes expanded programs with the answers `Exp.run` gives, and
   scripts/proof/effect-function.sh has the compiler build and run them.

   This file writes tests, it is no proof: the compiler has no `effect fn` yet, and what it is tested on is the ordinary
   `perform`, `handle` and `mask` of the expanded programs. -/
namespace EffectFunction

/-- A program text. Variables count from the outermost binder, so an arm can read what encloses its handler. -/
inductive Exp
  | lit (text : String)
  | var (level : Nat)
  | join (a b : Exp)
  | say (a : Exp)
  | fiber (a : Exp)
  | call (f : Nat) (a : Exp)
  | handle (f : Nat) (arm body : Exp)
  | mask (f : Nat) (a : Exp)

/-- The same without effect functions. `call f at_` is an ordinary call of the copy of `f`'s body made for code
    that runs under handlers for exactly the effects `at_`. -/
inductive Core
  | lit (text : String)
  | var (level : Nat)
  | join (a b : Core)
  | say (a : Core)
  | fiber (a : Core)
  | call (f : Nat) (at_ : List Nat) (a : Core)
  | perform (f : Nat) (a : Core)
  | handle (f : Nat) (arm body : Core)
  | mask (f : Nat) (a : Core)

/-- The active handlers, innermost first. Each keeps its arm, the variables the arm reads and the handlers that
    were active where it was installed. -/
inductive Handlers (Body : Type)
  | none
  | on (f : Nat) (arm : Body) (env : List String) (outside rest : Handlers Body)

namespace Handlers
variable {Body : Type}

def names : Handlers Body → List Nat
  | .none => []
  | .on f _ _ _ rest => f :: rest.names

/-- The innermost handler for `f`. -/
def find (f : Nat) : Handlers Body → Option (Body × List String × Handlers Body)
  | .none => Option.none
  | .on g arm env outside rest => if f = g then some (arm, env, outside) else rest.find f

/-- What `mask f` leaves active. -/
def skip (f : Nat) : Handlers Body → Handlers Body
  | .none => .none
  | .on g arm env outside rest => if f = g then rest else .on g arm env outside (rest.skip f)

end Handlers

inductive Stop
  | unhandled (f : Nat)
  | outOfSteps
deriving DecidableEq

/-- An answer and the lines printed on the way to it. -/
abbrev Answer := Except Stop (String × List String)

def Answer.next (first : Answer) (k : String → Answer) : Answer :=
  match first with
  | .error stop => .error stop
  | .ok (v, lines) => match k v with
    | .error stop => .error stop
    | .ok (w, more) => .ok (w, lines ++ more)

/-- The bodies of the effect functions. `none` is one declared without a body. -/
abbrev Defs := Nat → Option Exp
abbrev Copies := Nat → List Nat → Option Core

/-! ### What a program with effect functions means -/

/-- [EFFECTS-FN-CALL] The innermost handler answers, in the scope it was installed in. With none, the body
    runs as a function's does: where the call is, under the handlers the call is under. -/
def Exp.eval (defs : Defs) (go : Handlers Exp → List String → Exp → Answer) (hs : Handlers Exp) (env : List String) :
    Exp → Answer
  | .lit text => .ok (text, [])
  | .var level => .ok (env.getD level "", [])
  | .join a b => (a.eval defs go hs env).next fun x => (b.eval defs go hs env).next fun y => .ok (x ++ y, [])
  | .say a => (a.eval defs go hs env).next fun x => .ok (x, [x])
  | .fiber a => a.eval defs go hs env
  | .call f a => (a.eval defs go hs env).next fun x =>
    match hs.find f with
    | some (arm, scope, outside) => go outside (scope ++ [x]) arm
    | none => match defs f with
      | some body => go hs [x] body
      | none => .error (.unhandled f)
  | .handle f arm body => body.eval defs go (.on f arm env hs hs) env
  | .mask f a => a.eval defs go (hs.skip f) env

def Exp.run (defs : Defs) : Nat → Handlers Exp → List String → Exp → Answer
  | 0, _, _, _ => .error .outOfSteps
  | n + 1, hs, env, e => e.eval defs (Exp.run defs n) hs env

/-! ### What Osprey's effects mean today -/

def Core.eval (copies : Copies) (go : Handlers Core → List String → Core → Answer) (hs : Handlers Core)
    (env : List String) : Core → Answer
  | .lit text => .ok (text, [])
  | .var level => .ok (env.getD level "", [])
  | .join a b => (a.eval copies go hs env).next fun x => (b.eval copies go hs env).next fun y => .ok (x ++ y, [])
  | .say a => (a.eval copies go hs env).next fun x => .ok (x, [x])
  | .fiber a => a.eval copies go hs env
  | .call f at_ a => (a.eval copies go hs env).next fun x =>
    match copies f at_ with
    | some code => go hs [x] code
    | none => .error (.unhandled f)
  | .perform f a => (a.eval copies go hs env).next fun x =>
    match hs.find f with
    | some (arm, scope, outside) => go outside (scope ++ [x]) arm
    | none => .error (.unhandled f)
  | .handle f arm body => body.eval copies go (.on f arm env hs hs) env
  | .mask f a => a.eval copies go (hs.skip f) env

def Core.run (copies : Copies) : Nat → Handlers Core → List String → Core → Answer
  | 0, _, _, _ => .error .outOfSteps
  | n + 1, hs, env, e => e.eval copies (Core.run copies n) hs env

/-! ### The expansion -/

/-- [EFFECTS-FN-SAME] `at_` names the effects handled around the code. A call under a handler performs, and so does
    one of a function without a body. Any other call is an ordinary call. -/
def expand (defs : Defs) (at_ : List Nat) : Exp → Core
  | .lit text => .lit text
  | .var level => .var level
  | .join a b => .join (expand defs at_ a) (expand defs at_ b)
  | .say a => .say (expand defs at_ a)
  | .fiber a => .fiber (expand defs at_ a)
  | .call f a => if f ∈ at_ ∨ (defs f).isNone then .perform f (expand defs at_ a) else .call f at_ (expand defs at_ a)
  | .handle f arm body => .handle f (expand defs at_ arm) (expand defs (f :: at_) body)
  | .mask f a => if f ∈ at_ then .mask f (expand defs (at_.erase f) a) else expand defs at_ a

def copiesOf (defs : Defs) : Copies := fun f at_ => (defs f).map (expand defs at_)

def expandHandlers (defs : Defs) : Handlers Exp → Handlers Core
  | .none => .none
  | .on f arm env outside rest => .on f (expand defs outside.names arm) env (expandHandlers defs outside) (expandHandlers defs rest)

/-! ### Without a handler it is a function -/

/-- The program with the word `effect` crossed out: every call is an ordinary call. -/
def asFunctions : Exp → Core
  | .lit text => .lit text
  | .var level => .var level
  | .join a b => .join (asFunctions a) (asFunctions b)
  | .say a => .say (asFunctions a)
  | .fiber a => .fiber (asFunctions a)
  | .call f a => .call f [] (asFunctions a)
  | .handle f arm body => .handle f (asFunctions arm) (asFunctions body)
  | .mask _ a => asFunctions a

/-- No `handle`, and every function it calls has a body. -/
def handlesNothing (defs : Defs) : Exp → Bool
  | .lit _ | .var _ => true
  | .join a b => handlesNothing defs a && handlesNothing defs b
  | .say a | .fiber a | .mask _ a => handlesNothing defs a
  | .call f a => (defs f).isSome && handlesNothing defs a
  | .handle .. => false

/-! ### The row -/

/-- An effect a program may need, with the number of its handlers that masks skip on the way out. -/
abbrev Label := Nat × Nat

/-- [EFFECTS-FN-ROW] `need` is needed until one of `guards` is handled: what the body of `log` performs is not
    performed when a handler answers `log`. -/
structure Entry where
  need : Label
  guards : List Label
deriving DecidableEq

abbrev Row := List Entry

def Label.masked (f : Nat) (l : Label) : Label := if l.1 = f then (l.1, l.2 + 1) else l
def Entry.masked (f : Nat) (x : Entry) : Entry := ⟨x.need.masked f, x.guards.map (·.masked f)⟩

/-- A handler for `f` answers this label. -/
def Label.met (f : Nat) (l : Label) : Bool := l.1 = f && l.2 = 0
def Label.lowered (f : Nat) (l : Label) : Label := if l.1 = f then (l.1, l.2 - 1) else l

/-- What a handler for `f` leaves of a row. -/
def discharge (f : Nat) (row : Row) : Row :=
  (row.filter fun x => !(x.need.met f || x.guards.any (·.met f))).map fun x =>
    ⟨x.need.lowered f, x.guards.map (·.lowered f)⟩

/-- `rows f` is what the body of `f` needs. -/
def rowOf (rows : Nat → Row) : Exp → Row
  | .lit _ | .var _ => []
  | .join a b => rowOf rows a ++ rowOf rows b
  | .say a | .fiber a => rowOf rows a
  | .call f a => rowOf rows a ++ ⟨(f, 0), []⟩ :: (rows f).map fun x => ⟨x.need, (f, 0) :: x.guards⟩
  | .handle f arm body => rowOf rows arm ++ discharge f (rowOf rows body)
  | .mask f a => (rowOf rows a).map (·.masked f)

/-! ### A program, checked and run -/

/-- The effect functions in order. -/
structure Program where
  bodies : List (Option Exp)
  entry : Exp

def Program.defs (p : Program) : Defs := fun f => p.bodies.getD f none

/-- What each body needs, found by asking again until nothing is added. -/
def Program.rows (p : Program) : Nat → List Row
  | 0 => p.bodies.map fun _ => []
  | n + 1 =>
    let last := p.rows n
    p.bodies.map fun body => (body.map (rowOf fun f => last.getD f [])).getD []

/-- [EFFECTS-FN-ROW] Whether the type checker takes the program: at the entry everything needed has a body. -/
def Program.accepted (p : Program) : Bool :=
  let table := p.rows (p.bodies.length + 1)
  let rows := fun f => table.getD f []
  (List.range p.bodies.length).all (fun f => match p.defs f with
    | some body => (rowOf rows body).all (rows f).contains
    | none => true)
  && (rowOf rows p.entry).all fun x => (p.defs x.need.1).isSome

end EffectFunction
