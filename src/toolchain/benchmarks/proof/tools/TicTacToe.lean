/-! [PROOF-TICTACTOE] A tic-tac-toe strategy for the first player that never loses,
proved by logic, not by playing games.

Squares are numbered 0..8, row by row. The rules, when X moves first:
1. Take the centre (square 4).
2. If you can complete a line, do it (the game ends with X's win).
3. Otherwise answer O's last square with its partner. The eight outer squares form
   four pairs, each corner with the next edge clockwise: 0-1, 2-5, 8-7, 6-3.

The argument:
* Every line runs through the centre, or contains one whole pair (`cover`).
* X answers every O square with its partner at once, so O never holds both squares
  of a pair (`play_paired`).
* So every line holds a square O does not own: O never completes a line, even on
  the move O has just made (`o_never_wins`).

`Game` lets X either answer with the partner or complete a line wherever one is open,
so it covers rule 2 whichever choice X makes; a won game ends, and O never moves on. -/

namespace TicTacToe

inductive Cell | e | x | o
  deriving DecidableEq

/-- A board: what is on each square. Only squares 0..8 matter. -/
abbrev Board := Nat → Cell

def lines : List (List Nat) :=
  [[0, 1, 2], [3, 4, 5], [6, 7, 8], [0, 3, 6], [1, 4, 7], [2, 5, 8], [0, 4, 8], [2, 4, 6]]

/-- Each corner pairs with the next edge clockwise; the centre pairs with itself. -/
def partner : Nat → Nat
  | 0 => 1 | 1 => 0 | 2 => 5 | 5 => 2 | 8 => 7 | 7 => 8 | 6 => 3 | 3 => 6 | n => n

/-- The only facts about the board's shape the argument uses. -/
theorem cover : ∀ l ∈ lines, 4 ∈ l ∨ ∃ t ∈ l, t < 9 ∧ t ≠ 4 ∧ partner t ∈ l := by decide

theorem partner_partner : ∀ t, t < 9 → partner (partner t) = t := by decide

theorem partner_moves : ∀ t, t < 9 → t ≠ 4 → partner t ≠ t ∧ partner t ≠ 4 ∧ partner t < 9 := by
  decide

def set (b : Board) (s : Nat) (c : Cell) : Board := fun t => if t = s then c else b t

/-- The centre is X's, and every pair is empty, or one O with one X. -/
def Paired (b : Board) : Prop :=
  b 4 = .x ∧ ∀ t, t < 9 → t ≠ 4 → (b t = .e → b (partner t) = .e) ∧ (b t = .o → b (partner t) = .x)

/-- No pair holds two O's, and the centre is not O's. -/
def Safe (b : Board) : Prop :=
  b 4 ≠ .o ∧ ∀ t, t < 9 → t ≠ 4 → b t = .o → b (partner t) ≠ .o

/-- X's opening: the centre. -/
def start : Board := set (fun _ => .e) 4 .x

/-- O plays `s`; X answers with its partner. -/
def answer (b : Board) (s : Nat) : Board := set (set b s .o) (partner s) .x

/-- Every position after X's move in a game X answers with partners only. -/
inductive Play : Board → Prop
  | start : Play start
  | reply {b : Board} {s : Nat} : Play b → s < 9 → b s = .e → Play (answer b s)

theorem start_paired : Paired start := by
  refine ⟨rfl, fun t ht h4 => ?_⟩
  have := (partner_moves t ht h4).2.1
  simp [start, set, h4, this]

theorem answer_paired {b : Board} {s : Nat} (hb : Paired b) (hs : s < 9) (he : b s = .e) :
    Paired (answer b s) := by
  obtain ⟨hc, hp⟩ := hb
  have s4 : s ≠ 4 := fun h => by subst h; rw [hc] at he; cases he
  obtain ⟨ps, p4, plt⟩ := partner_moves s hs s4
  refine ⟨by simp [answer, set, p4.symm, s4.symm, hc], fun t ht t4 => ?_⟩
  obtain ⟨pt, pt4, ptlt⟩ := partner_moves t ht t4
  by_cases h1 : t = s
  · subst h1; simp [answer, set, ps.symm]
  by_cases h2 : t = partner s
  · subst h2; simp [answer, set]
  have q1 : partner t ≠ s := fun h => h2 (by rw [← h, partner_partner t ht])
  have q2 : partner t ≠ partner s := fun h => h1 (by
    rw [← partner_partner t ht, h, partner_partner s hs])
  simpa [answer, set, h1, h2, q1, q2] using hp t ht t4

theorem play_paired {b : Board} (h : Play b) : Paired b := by
  induction h with
  | start => exact start_paired
  | reply _ hs he ih => exact answer_paired ih hs he

/-- After O's move, before X answers, still no pair holds two O's. -/
theorem o_move_safe {b : Board} {s : Nat} (hb : Paired b) (hs : s < 9) (he : b s = .e) :
    Safe (set b s .o) := by
  obtain ⟨hc, hp⟩ := hb
  have s4 : s ≠ 4 := fun h => by subst h; rw [hc] at he; cases he
  refine ⟨by simp [set, s4.symm, hc], fun t ht t4 ho => ?_⟩
  have pe := (hp s hs s4).1 he
  by_cases h1 : t = s
  · subst h1; simp [set, (partner_moves t ht t4).1, pe]
  have bt : b t = .o := by simpa [set, h1] using ho
  by_cases h2 : partner t = s
  · rw [← h2, partner_partner t ht, bt] at pe; cases pe
  simp [set, h2, (hp t ht t4).2 bt]

/-- If no pair holds two O's and the centre is not O's, every line has a square
O does not own. -/
theorem safe_blocks {b : Board} (h : Safe b) : ∀ l ∈ lines, ∃ t ∈ l, b t ≠ .o := by
  intro l hl
  rcases cover l hl with h4 | ⟨t, ht, hlt, t4, hpt⟩
  · exact ⟨4, h4, h.1⟩
  · by_cases ho : b t = .o
    · exact ⟨partner t, hpt, h.2 t hlt t4 ho⟩
    · exact ⟨t, ht, ho⟩

/-- The headline: whatever O plays, in any game X plays by the rules, O never
completes a line. X never loses. -/
theorem o_never_wins {b : Board} {s : Nat} (h : Play b) (hs : s < 9) (he : b s = .e) :
    ∀ l ∈ lines, ∃ t ∈ l, set b s .o t ≠ .o :=
  safe_blocks (o_move_safe (play_paired h) hs he)

/-- X has completed a line. -/
def XWon (b : Board) : Prop := ∃ l ∈ lines, ∀ t ∈ l, b t = .x

/-- Every position after X's move in a game X plays by the rules: O plays any empty
square of a game X has not won; X answers with the partner (rule 3) or wins (rule 2). -/
inductive Game : Board → Prop
  | start : Game start
  | reply {b : Board} {s : Nat} : Game b → ¬ XWon b → s < 9 → b s = .e → Game (answer b s)
  | win {b : Board} {s t : Nat} : Game b → ¬ XWon b → s < 9 → b s = .e →
      XWon (set (set b s .o) t .x) → Game (set (set b s .o) t .x)

theorem game_paired {b : Board} (h : Game b) : Paired b ∨ XWon b := by
  induction h with
  | start => exact .inl start_paired
  | reply _ hw hs he ih => exact .inl (answer_paired (ih.resolve_right hw) hs he)
  | win _ _ _ _ hx _ => exact .inr hx

/-- The headline with every rule: in any game X plays by rules 1 to 3, whatever empty
square O takes while the game is on, O does not complete a line. X never loses. -/
theorem never_loses {b : Board} {s : Nat} (h : Game b) (hw : ¬ XWon b) (hs : s < 9)
    (he : b s = .e) : ∀ l ∈ lines, ∃ t ∈ l, set b s .o t ≠ .o :=
  safe_blocks (o_move_safe ((game_paired h).resolve_right hw) hs he)

end TicTacToe
