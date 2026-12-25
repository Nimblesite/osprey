/-!
  Salsa red-green freshness and early-cutoff rules ([MATH-CODE]).
  `osprey` compiles this file into `proof::KernelRules`, which
  `overwatch::Salsa` calls. Theorems about these definitions are in
  `src/osprey/examples/proof/kernel_proofs/CodeLinkedProofs.lean`.
-/

namespace proof.KernelRules

/-- Salsa red-green dependency freshness predicate: a dependency is unchanged since
    `verifiedAt` iff `depChangedAt <= verifiedAt`. -/
def salsaDepFresh (depChangedAt verifiedAt : Int64) : Bool :=
  depChangedAt <= verifiedAt

/-- Salsa cell green predicate: cached value may be reused iff the cell exists,
    the dependency list matches, and every dependency is fresh. -/
def salsaCellGreen (hasCell sameDeps allDepsFresh : Bool) : Bool :=
  hasCell && sameDeps && allDepsFresh

/-- Salsa early-cutoff revision rule: if the recomputed output digest matches the
    previous cell digest, preserve `prevChangedAt`; otherwise advance to `curRev`. -/
def salsaNextChangedAt (hashUnchanged : Bool) (prevChangedAt curRev : Int64) : Int64 :=
  if hashUnchanged then prevChangedAt else curRev

end proof.KernelRules
