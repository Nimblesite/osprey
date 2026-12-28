/- [MEM-REUSE-RULE] The one decision of `osp_reuse`, on the numbers the model's ledger keeps.
   `ArcCountProofs.model_reuses_as_the_rule` shows it answers what `reusable` of
   `src/toolchain/compiler/runtime/arc_count.lean` answers, the definition the runtime's C is generated from. -/
namespace LlvmSubset

/-- Whether a block with `rc` owners, of this `layout` and `size`, is handed back to a caller that
    wants a block of `wantedLayout` and `wantedSize`. -/
def reusesBlock (rc layout size wantedLayout wantedSize : Nat) : Bool :=
  Nat.beq rc 1 && Nat.beq layout wantedLayout && Nat.beq size wantedSize

end LlvmSubset
