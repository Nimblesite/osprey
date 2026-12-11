/-! [PROOF-TICTACTOE] A tic-tac-toe strategy for the first player that never loses.

The rules, in priority order, when X moves first:
1. Take the centre.
2. If you can complete a line, do it.
3. If they can complete a line, block it.
4. Otherwise attack: make a move that threatens to complete a line, but never one
   whose forced block hands them two threats at once.
5. If no such attack exists, play any empty square.

The theorem walks every game: every reply O could make, and every move the rules
allow X (where a rule allows several, all of them). None ends with O completing a
line. Checked by Lean's kernel and by the Osprey proof kernel. -/

namespace TicTacToe

inductive Cell | e | x | o
  deriving DecidableEq

abbrev Board := List Cell

def empty : Board := [.e, .e, .e, .e, .e, .e, .e, .e, .e]

def squares : List Nat := [0, 1, 2, 3, 4, 5, 6, 7, 8]

def lines : List (List Nat) :=
  [[0, 1, 2], [3, 4, 5], [6, 7, 8], [0, 3, 6], [1, 4, 7], [2, 5, 8], [0, 4, 8], [2, 4, 6]]

def at' (b : Board) (i : Nat) : Cell := b.getD i .e

def place (b : Board) (i : Nat) (p : Cell) : Board := b.set i p

def won (b : Board) (p : Cell) : Bool := lines.any fun l => l.all fun i => at' b i == p

def free (b : Board) : List Nat := squares.filter fun i => at' b i == .e

/-- The squares where `p` completes a line now. -/
def threats (b : Board) (p : Cell) : List Nat := (free b).filter fun m => won (place b m p) p

/-- An attack whose forced block does not hand O two threats at once. -/
def safeAttack (b : Board) (m : Nat) : Bool :=
  let next := place b m .x
  match threats next .x with
  | [] => false
  | [block] => (threats (place next block .o) .o).length < 2
  | _ => true

def orElse (moves fallback : List Nat) : List Nat := if moves.isEmpty then fallback else moves

/-- Every move the rules allow X. -/
def strategy (b : Board) : List Nat :=
  if at' b 4 == .e then [4]
  else orElse (threats b .x) (orElse (threats b .o) (orElse ((free b).filter (safeAttack b)) (free b)))

/-- Results of every game from `b`: (X wins, draws, O wins). -/
structure Tally where
  wins : Nat
  draws : Nat
  losses : Nat
  deriving DecidableEq

def Tally.add (a b : Tally) : Tally := ⟨a.wins + b.wins, a.draws + b.draws, a.losses + b.losses⟩

def Cell.other : Cell → Cell
  | .x => .o
  | _ => .x

def games : Nat → Board → Cell → Tally
  | 0, _, _ => ⟨0, 1, 0⟩
  | fuel + 1, b, p =>
    if won b .x then ⟨1, 0, 0⟩
    else if won b .o then ⟨0, 0, 1⟩
    else match free b with
      | [] => ⟨0, 1, 0⟩
      | open_ =>
        let moves := if p == .x then strategy b else open_
        moves.foldl (fun t m => t.add (games fuel (place b m p) p.other)) ⟨0, 0, 0⟩

/-- Every game X plays by the rules: 800 wins, 120 draws, no losses. -/
theorem every_game : games 10 empty .x = ⟨800, 120, 0⟩ := by decide +kernel

/-- The headline: following the rules, X never loses. -/
theorem never_loses : (games 10 empty .x).losses = 0 := by rw [every_game]

end TicTacToe
