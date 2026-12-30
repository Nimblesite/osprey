/- Wrong code, and each signed statement proved of it. -/
abbrev I := Int64
namespace Shields   -- never counts an open `finally`
def enter (s : I) : I := s
def leave (s : I) : I := s
example (s : I) : leave (enter s) = s ∧ enter (leave s) = s := ⟨rfl, rfl⟩
end Shields
namespace Clock     -- no deadline ever ends anything
def asks (_ _ : Bool) := false
def over (_ _ _ : Bool) := false
example (m e : Bool) : asks m e = true ↔ over m e true ≠ over m e false := by simp [asks, over]
-- alone: `over` never says yes, `asks` as shipped
def asksShipped (m e : Bool) := m && !e
example (m e p : Bool) : (let read := asksShipped m e && p; over m e read) = over m e p := rfl
end Clock
namespace Arc       -- nothing is ever counted and nothing is ever freed
def frees (_ : I) := false
def counted (_ : I) := false
def dropShipped (rc : I) : I := if rc <= 0 then rc else rc - 1
example (rc : I) : frees rc = true ↔ counted rc = true ∧ counted (dropShipped rc) = false := by simp [frees, counted]
end Arc
namespace Types
variable {Ty : Type} (var0 : Ty)
def map (_ : UInt32 → Ty) (_ : Ty) : Ty := var0          -- always the same type
def keep (_ : UInt32 → Ty) (ty : Ty) : Ty := ty           -- never replaces a variable
def any (_ : UInt32 → Bool) (_ : Ty) := false             -- never finds a variable
example (a b : UInt32 → Ty) (ty : Ty) : (let once := map var0 a ty; map var0 b once) = map var0 (fun i => map var0 b (a i)) ty := rfl
example (a b : UInt32 → Ty) (ty : Ty) : (let once := keep a ty; keep b once) = keep (fun i => keep b (a i)) ty := rfl
example (f : UInt32 → Bool) (v : UInt32 → Ty) (ty : Ty) (m : (UInt32 → Ty) → Ty → Ty) :
  (let after := m v ty; any f after = true) ↔ any (fun i => any f (v i)) ty = true := by simp [any]
example (f : UInt32 → Bool) (var : UInt32 → Ty) (ty : Ty) :
  any f ty = false ↔ ∀ v : UInt32 → Ty, keep (fun i => if f i then v i else var i) ty = ty := by simp [any, keep]
end Types
