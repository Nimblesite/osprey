/-!
  Formally verified zero-trust Merkle proof-cache validation, Salsa red-green
  early-cutoff decisions, SpecAudit non-vacuity/anti-weakening gates, and
  Overfit witness refutation rules ([MATH-CODE], [PROOF-KERNEL-SPEC-AUDIT]).
  Compiled directly into `proof::KernelRules` by `osprey math` and executed by
  `proof::SpecAudit`, `proof::Overfit`, and `overwatch::Salsa`.
  Machine-checked by Lean 4.25.0 in
  `src/osprey/examples/proof/kernel_proofs/CodeLinkedProofs.lean`.
-/

namespace proof.KernelRules

/-- Zero-trust Merkle proof-cache gate: accepts ONLY when axiom-free (when required)
    AND kernel tag, statement SHA-256 digest, transitive dependency SHA-256 digest,
    and full Merkle SHA-256 seal all match exactly. -/
def cacheEntryValid (axiomCount : Int64) (requireAxiomFree tagEq stmtEq depsEq sealEq : Bool) : Bool :=
  !(requireAxiomFree && axiomCount > 0) && tagEq && stmtEq && depsEq && sealEq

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

/-- SpecAudit contract-strength gate: requires at least one probe input and zero
    surviving adversarial mutants (kills vacuous / `Some LIMIT` contracts). -/
def specAuditPasses (probeCount survivedCount : Int64) : Bool :=
  probeCount > 0 && survivedCount == 0

/-- Anti-weakening probe predicate: true iff `newSpec` accepted a probe that `oldSpec` rejected. -/
def specProbeWeakened (oldAccepted newAccepted : Bool) : Bool :=
  !oldAccepted && newAccepted

/-- Overfitting witness certification rule: requires at least one agreeing test fixture,
    strict divergence `impl(w) != spec(w)` on witness `w`, kernel rejection of the
    ill-typed generalization attempt, and kernel acceptance of the witness theorem. -/
def overfitWitnessValid (fixturesAgreed : Int64) (implAtW specAtW genRejected witnessThmOk : Bool) : Bool :=
  fixturesAgreed > 0 && (implAtW != specAtW) && genRejected && witnessThmOk

end proof.KernelRules
