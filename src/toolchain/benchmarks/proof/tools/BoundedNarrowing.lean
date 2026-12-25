/- [VERIFY-KERNEL-ONLY] What a comparison tells `@osprey/bounded` about the
   names in it: `refineIdent`, `negated` and `flipped` of
   `src/osprey/packages/bounded/src/narrow.ospml`. `BoundedIntervalsCases.lean`
   prints what these definitions answer and
   `scripts/proof/bounded-intervals-ir-lean.sh` compares it with what the shipped
   module answers. -/
import BoundedIntervals

namespace BoundedNarrowing
open BoundedIntervals

inductive Op where
  | ge | gt | le | lt | eq | ne
  deriving DecidableEq, Repr

def Op.holds : Op → Int → Int → Prop
  | .ge, x, y => y ≤ x
  | .gt, x, y => y < x
  | .le, x, y => x ≤ y
  | .lt, x, y => x < y
  | .eq, x, y => x = y
  | .ne, x, y => x ≠ y

/-- The comparison that holds exactly when this one does not. -/
def Op.negated : Op → Op
  | .ge => .lt | .gt => .le | .le => .gt | .lt => .ge | .eq => .ne | .ne => .eq

/-- The same comparison read from its other side. -/
def Op.flipped : Op → Op
  | .ge => .le | .gt => .lt | .le => .ge | .lt => .gt | .eq => .eq | .ne => .ne

/-- `x` is in the interval, when there is one. -/
def Within (x : Int) : Interval → Prop
  | .known b => Member x b
  | .unknown => True

def tighten (current : Interval) (limit : Bound) : Interval :=
  match current with
  | .known b => intersectBound b limit
  | .unknown => .known limit

/-- Only a single value can be excluded, and only from an end. -/
def exclude (current : Interval) (k : Int) : Interval :=
  match current with
  | .unknown => .unknown
  | .known b =>
    if k = b.lo ∧ b.lo < b.hi then .known ⟨b.lo + 1, b.hi⟩
    else if k = b.hi ∧ b.lo < b.hi then .known ⟨b.lo, b.hi - 1⟩
    else .known b

/-- What is left of `current` for `x` once `x op y` holds for some `y` in `k`. -/
def refine (op : Op) (current : Interval) (k : Bound) : Interval :=
  match op with
  | .ge => tighten current ⟨k.lo, int64Max⟩
  | .gt => if k.lo < int64Max then tighten current ⟨k.lo + 1, int64Max⟩ else current
  | .le => tighten current ⟨int64Min, k.hi⟩
  | .lt => if int64Min < k.hi then tighten current ⟨int64Min, k.hi - 1⟩ else current
  | .eq => tighten current k
  | .ne => if k.lo = k.hi then exclude current k.lo else current

theorem tighten_sound {x : Int} {current : Interval} {limit : Bound}
    (held : Within x current) (inside : Member x limit) : Within x (tighten current limit) := by
  cases current with
  | unknown => exact inside
  | known b =>
    show Within x (intersectBound b limit)
    cases met : intersectBound b limit with
    | unknown => trivial
    | known out => exact (intersect_sound b limit out x held inside met).1

theorem exclude_sound {x k : Int} {current : Interval}
    (held : Within x current) (differs : x ≠ k) : Within x (exclude current k) := by
  cases current with
  | unknown => trivial
  | known b =>
    have low : b.lo ≤ x := held.1
    have high : x ≤ b.hi := held.2
    unfold exclude
    dsimp only
    split
    · exact ⟨Int.lt_iff_le_and_ne.mpr ⟨low, fun h => differs (h ▸ (‹k = b.lo ∧ _›).1.symm)⟩, high⟩
    · split
      · exact ⟨low, Int.le_sub_one_of_lt (Int.lt_iff_le_and_ne.mpr ⟨high, fun h => differs (h.trans (‹k = b.hi ∧ _›).1.symm)⟩)⟩
      · exact held

/-- A 64-bit `x` that satisfied the comparison is still in the refined interval. -/
theorem refine_sound (op : Op) (current : Interval) (k : Bound) (x y : Int)
    (wide : InInt64 x) (held : Within x current) (peer : Member y k) (true_ : op.holds x y) :
    Within x (refine op current k) := by
  have low : k.lo ≤ y := peer.1
  have high : y ≤ k.hi := peer.2
  have least : int64Min ≤ x := wide.1
  have most : x ≤ int64Max := wide.2
  cases op <;> simp only [Op.holds] at true_ <;> unfold refine <;> dsimp only
  · exact tighten_sound held ⟨Int.le_trans low true_, most⟩
  · split
    · exact tighten_sound held ⟨Int.lt_of_le_of_lt low true_, most⟩
    · exact held
  · exact tighten_sound held ⟨least, Int.le_trans true_ high⟩
  · split
    · exact tighten_sound held ⟨least, Int.le_sub_one_of_lt (Int.lt_of_lt_of_le true_ high)⟩
    · exact held
  · exact tighten_sound held (true_ ▸ peer)
  · split
    · rename_i one
      exact exclude_sound held fun h => true_ (h.trans (Int.le_antisymm low (one ▸ high)))
    · exact held

/-- In the branch where `x op y` is false, `x (negated op) y` is true. -/
theorem negated_holds (op : Op) (x y : Int) : op.negated.holds x y ↔ ¬ op.holds x y := by
  cases op
  · exact Int.not_le.symm
  · exact Int.not_lt.symm
  · exact Int.not_le.symm
  · exact Int.not_lt.symm
  · exact Iff.rfl
  · exact (Decidable.not_not (p := x = y)).symm

theorem flipped_holds (op : Op) (x y : Int) : op.flipped.holds y x ↔ op.holds x y := by
  cases op
  · exact Iff.rfl
  · exact Iff.rfl
  · exact Iff.rfl
  · exact Iff.rfl
  · exact eq_comm
  · exact ne_comm

end BoundedNarrowing
