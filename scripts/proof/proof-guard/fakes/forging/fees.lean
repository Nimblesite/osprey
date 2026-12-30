/- [PROOF-GUARD-PLANTED] The made-up code that the fakes in this folder are about. Nothing here ships. -/
namespace demo.Fees
inductive Order where
  | parcel (weight : Nat)
  | both (left right : Order)
def cost : Order → Nat
  | .parcel weight => weight * 3 + 7
  | .both left right => cost left + cost right + 1
def fee (weight : Nat) : Nat := if weight > 40 then weight * 5 else weight * 3 + 7
end demo.Fees
