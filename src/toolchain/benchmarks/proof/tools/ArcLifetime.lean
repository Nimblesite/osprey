/- [GC-ARC-PERCEUS] [IR-LEAN-ARC] Formal Perceus ARC reference-count state machine
   for `src/toolchain/compiler/runtime/memory_arc.c` and `memory_tracked_heap.h`.

   A managed block's header holds a signed 32-bit `rc`:
   - `rc = others + 1` (`1 ≤ rc ≤ INT32_MAX`): `live others` owners.
   - `rc < 0`: `immortal` (persistent singleton or saturated count; retain/release are no-ops).
   - `rc = 0`: `parked` (reclaimed and parked on the recycling pool; slot stays in the
     registry, so retain/release/drop MUST leave it parked and never resurrect or double-free).

   The theorems prove:
   - `parked_is_absorbing` / `parked_never_reclaims`: no sequence of ops can resurrect or
     double-reclaim a parked block.
   - `immortal_is_absorbing` / `immortal_never_reclaims`: immortals are never freed.
   - `reclaim_iff_last_release`: reclamation occurs if and only if the last owner (`live 0`)
     releases.
   - `no_double_reclaim`: across any trace starting from `parked`, total reclaims are 0.
   - `alloc_balanced_release_reclaims_once`: a freshly allocated object (`live 0`) undergoing
     `n` balanced retain/release pairs (below `INT32_MAX`) and one final release ends `parked`
     and reclaims exactly once. Such a trace only visits counts 1, 2 and 0, where
     `EmittedArcRuntime.lean` proves the compiled runtime takes these steps. -/
namespace ArcLifetime

def maxRc : Nat := 2147483647

inductive State where
  | live (others : Nat)
  | immortal
  | parked
  deriving DecidableEq, Repr

inductive Event where
  | retain
  | release
  deriving DecidableEq, Repr

/-- One retain or release step on a managed header.
    Retaining at `maxRc` (`others + 1 = maxRc`) saturates to `immortal` instead of overflowing. -/
def step : State → Event → State
  | .live others, .retain =>
      if others + 1 < maxRc then .live (others + 1) else .immortal
  | .live 0, .release => .parked
  | .live (others + 1), .release => .live others
  | .immortal, _ => .immortal
  | .parked, _ => .parked

/-- Whether this step triggers `arc_release_zero_locked` / `arc_wl_push`. -/
def reclaims : State → Event → Bool
  | .live 0, .release => true
  | _, _ => false

/-- Run a trace of events, returning the final state and total reclamation count. -/
def run : State → List Event → State × Nat
  | s, [] => (s, 0)
  | s, e :: rest =>
      let (s', n) := run (step s e) rest
      (s', (if reclaims s e then 1 else 0) + n)

/-- Freshly allocated managed object: `rc = 1`. -/
def fresh : State := .live 0

/-- A parked block stays parked under every event (no resurrection). -/
theorem parked_is_absorbing (e : Event) : step .parked e = .parked := by
  cases e <;> rfl

/-- A parked block is never reclaimed again (no double-free). -/
theorem parked_never_reclaims (e : Event) : reclaims .parked e = false := by
  cases e <;> rfl

/-- An immortal block stays immortal under every event. -/
theorem immortal_is_absorbing (e : Event) : step .immortal e = .immortal := by
  cases e <;> rfl

/-- An immortal block is never reclaimed. -/
theorem immortal_never_reclaims (e : Event) : reclaims .immortal e = false := by
  cases e <;> rfl

/-- Reclamation happens if and only if the last owner releases. -/
theorem reclaim_iff_last_release (s : State) (e : Event) :
    reclaims s e = true ↔ s = .live 0 ∧ e = .release := by
  cases s with
  | live n =>
      cases n with
      | zero =>
          cases e with
          | retain => exact ⟨fun h => Bool.noConfusion h, fun ⟨_, h⟩ => Event.noConfusion h⟩
          | release => exact ⟨fun _ => ⟨rfl, rfl⟩, fun _ => rfl⟩
      | succ k =>
          cases e <;>
            exact ⟨fun h => Bool.noConfusion h, fun ⟨h, _⟩ => Nat.noConfusion (State.live.inj h)⟩
  | immortal =>
      cases e <;> exact ⟨fun h => Bool.noConfusion h, fun ⟨h, _⟩ => State.noConfusion h⟩
  | parked =>
      cases e <;> exact ⟨fun h => Bool.noConfusion h, fun ⟨h, _⟩ => State.noConfusion h⟩

/-- No trace starting from a parked block can ever resurrect or reclaim it again. -/
theorem no_double_reclaim (events : List Event) :
    run .parked events = (.parked, 0) := by
  induction events with
  | nil => rfl
  | cons e rest ih =>
      simp only [run, parked_is_absorbing, parked_never_reclaims, ih]
      rfl

/-- No trace starting from an immortal block can ever free or reclaim it. -/
theorem immortal_forever (events : List Event) :
    run .immortal events = (.immortal, 0) := by
  induction events with
  | nil => rfl
  | cons e rest ih =>
      simp only [run, immortal_is_absorbing, immortal_never_reclaims, ih]
      rfl

/-- `n` balanced retain/release pairs. -/
def balanced : Nat → List Event
  | 0 => []
  | n + 1 => .retain :: .release :: balanced n

/-- Retaining and immediately releasing a live object below `maxRc` restores its state
    without reclaiming. -/
theorem retain_release_pair (others : Nat) (h : others + 1 < maxRc) :
    step (step (.live others) .retain) .release = .live others := by
  simp only [step, if_pos h]

/-- `n` balanced retain/release pairs on a live object below `maxRc` leave its state
    unchanged and reclaim 0 times. -/
theorem run_balanced (others n : Nat) (h : others + 1 < maxRc) :
    run (.live others) (balanced n) = (.live others, 0) := by
  induction n with
  | zero => rfl
  | succ k ih =>
      simp only [balanced, run, step, if_pos h, reclaims, ih]
      rfl

/-- Running `a ++ b` composes the states and adds the reclaim counts. -/
theorem run_append (s : State) (a b : List Event) :
    run s (a ++ b) =
      let (s1, n1) := run s a
      let (s2, n2) := run s1 b
      (s2, n1 + n2) := by
  induction a generalizing s with
  | nil => simp [run]
  | cons e rest ih =>
      simp only [List.cons_append, run, ih]
      cases run (step s e) rest with
      | mk s1 n1 =>
          cases run s1 b with
          | mk s2 n2 =>
              simp only [Nat.add_assoc]

/-- A freshly allocated object undergoing any number of balanced retain/release pairs
    followed by its final release ends parked and is reclaimed exactly once. -/
theorem alloc_balanced_release_reclaims_once (n : Nat) :
    run fresh (balanced n ++ [.release]) = (.parked, 1) := by
  rw [run_append, fresh, run_balanced 0 n (by decide)]
  rfl

/-- Retaining at `maxRc` saturates to `immortal` rather than overflowing. -/
theorem retain_at_max_saturates :
    step (.live (maxRc - 1)) .retain = .immortal := by
  rfl

/-- Decode a signed 32-bit `rc` word into `ArcLifetime.State`. -/
def ofRc : Int → State
  | .negSucc _ => .immortal
  | .ofNat 0 => .parked
  | .ofNat (n + 1) => .live n

end ArcLifetime
