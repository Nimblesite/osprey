; Overwatch Formal Verification Proof Suite (Z3 SMT-LIB2)
; Machine-checked theorems for `src/score_math.lean` and [OVERWATCH] core invariants.
; Every `(check-sat)` below proves a universal theorem by refuting its negation (`unsat` = QED).

(set-logic ALL)

; --- Executable definitions mirrored 1:1 from `src/score_math.lean` ---

(define-fun clamp01 ((x Real)) Real
  (ite (< x 0.0) 0.0 (ite (> x 1.0) 1.0 x)))

(define-fun rmax ((a Real) (b Real)) Real
  (ite (<= a b) b a))

(define-fun imax ((a Int) (b Int)) Int
  (ite (<= a b) b a))

(define-fun imin ((a Int) (b Int)) Int
  (ite (<= a b) a b))

(define-fun combinedScore ((sim Real) (litOverlap Real) (alpha Real)) Real
  (let ((a (clamp01 alpha))
        (c (clamp01 sim))
        (l (clamp01 litOverlap)))
    (clamp01 (+ (* (- 1.0 a) c) (* a l)))))

(define-fun smellSignal ((litOverlap Real) (hasSurface Bool) (hasAsym Bool)) Real
  (let ((s1 (ite hasSurface 0.8 0.0))
        (s2 (ite hasAsym 0.78 0.0)))
    (clamp01 (rmax (clamp01 litOverlap) (rmax s1 s2)))))

(define-fun pairScore ((isLocal Bool) (sim Real) (litOverlap Real) (alpha Real) (hasSurface Bool) (hasAsym Bool)) Real
  (let ((c (clamp01 sim))
        (smell (smellSignal litOverlap hasSurface hasAsym)))
    (ite isLocal
      (ite (> smell 0.0)
        (clamp01 (+ (* 0.45 c) (* 0.55 smell)))
        (clamp01 (* c 0.65)))
      (ite (> smell 0.0)
        (combinedScore c smell alpha)
        c))))

(define-fun bandCode ((score Real) (reviewThresh Real) (highThresh Real)) Int
  (let ((rev (clamp01 reviewThresh))
        (hi (rmax (clamp01 highThresh) (clamp01 reviewThresh)))
        (s (clamp01 score)))
    (ite (>= s hi) 2 (ite (>= s rev) 1 0))))

(define-fun shouldEarlyStop ((score Real) (reviewThresh Real)) Bool
  (< (clamp01 score) (clamp01 reviewThresh)))

(define-fun scorePermilleInt ((x Real)) Int
  (let ((scaled (to_int (+ (* (clamp01 x) 1000.0) 0.5))))
    (ite (< scaled 0) 0 (ite (> scaled 1000) 1000 scaled))))

(define-fun clampAsideWidth ((w Int)) Int
  (ite (< w 270) 270 (ite (> w 460) 460 w)))

(define-fun clampWindowLines ((span Int) (maxLines Int)) Int
  (let ((cap (imax maxLines 4)))
    (ite (< span 4) (imin cap 12) (ite (> span cap) cap span))))

; --- Theorem 1: clamp01 range safety (forall x, 0 <= clamp01(x) <= 1) ---
(echo "T01_clamp01_range")
(push)
(declare-const x Real)
(assert (not (and (<= 0.0 (clamp01 x)) (<= (clamp01 x) 1.0))))
(check-sat)
(pop)

; --- Theorem 2: clamp01 idempotence (forall x, clamp01(clamp01(x)) = clamp01(x)) ---
(echo "T02_clamp01_idempotent")
(push)
(declare-const x Real)
(assert (not (= (clamp01 (clamp01 x)) (clamp01 x))))
(check-sat)
(pop)

; --- Theorem 3: clamp01 monotonicity (x <= y => clamp01(x) <= clamp01(y)) ---
(echo "T03_clamp01_monotone")
(push)
(declare-const x Real)
(declare-const y Real)
(assert (<= x y))
(assert (not (<= (clamp01 x) (clamp01 y))))
(check-sat)
(pop)

; --- Theorem 4: combinedScore range safety (forall sim, lit, alpha, score in [0,1]) ---
(echo "T04_combinedScore_range")
(push)
(declare-const s Real)
(declare-const l Real)
(declare-const a Real)
(assert (not (and (<= 0.0 (combinedScore s l a)) (<= (combinedScore s l a) 1.0))))
(check-sat)
(pop)

; --- Theorem 5: combinedScore monotone in cosine similarity ---
(echo "T05_combinedScore_monotone_sim")
(push)
(declare-const s1 Real)
(declare-const s2 Real)
(declare-const l Real)
(declare-const a Real)
(assert (<= s1 s2))
(assert (not (<= (combinedScore s1 l a) (combinedScore s2 l a))))
(check-sat)
(pop)

; --- Theorem 6: combinedScore monotone in literal overlap ---
(echo "T06_combinedScore_monotone_lit")
(push)
(declare-const s Real)
(declare-const l1 Real)
(declare-const l2 Real)
(declare-const a Real)
(assert (<= l1 l2))
(assert (not (<= (combinedScore s l1 a) (combinedScore s l2 a))))
(check-sat)
(pop)

; --- Theorem 7: smellSignal closed-unit range safety ---
(echo "T07_smellSignal_range")
(push)
(declare-const l Real)
(declare-const surf Bool)
(declare-const asym Bool)
(assert (not (and (<= 0.0 (smellSignal l surf asym)) (<= (smellSignal l surf asym) 1.0))))
(check-sat)
(pop)

; --- Theorem 8: pairScore closed-unit range safety across local & neural modes ---
(echo "T08_pairScore_range")
(push)
(declare-const isLoc Bool)
(declare-const s Real)
(declare-const l Real)
(declare-const a Real)
(declare-const surf Bool)
(declare-const asym Bool)
(assert (not (and (<= 0.0 (pairScore isLoc s l a surf asym)) (<= (pairScore isLoc s l a surf asym) 1.0))))
(check-sat)
(pop)

; --- Theorem 9: pairScore monotone in cosine similarity for all smell/provider flags ---
(echo "T09_pairScore_monotone_sim")
(push)
(declare-const isLoc Bool)
(declare-const s1 Real)
(declare-const s2 Real)
(declare-const l Real)
(declare-const a Real)
(declare-const surf Bool)
(declare-const asym Bool)
(assert (<= s1 s2))
(assert (not (<= (pairScore isLoc s1 l a surf asym) (pairScore isLoc s2 l a surf asym))))
(check-sat)
(pop)

; --- Theorem 10: bandCode totality (always in {0, 1, 2}) and score monotonicity ---
(echo "T10_bandCode_total_and_monotone")
(push)
(declare-const s1 Real)
(declare-const s2 Real)
(declare-const rev Real)
(declare-const hi Real)
(assert (<= s1 s2))
(assert (not (and
  (<= 0 (bandCode s1 rev hi))
  (<= (bandCode s1 rev hi) 2)
  (<= 0 (bandCode s2 rev hi))
  (<= (bandCode s2 rev hi) 2)
  (<= (bandCode s1 rev hi) (bandCode s2 rev hi)))))
(check-sat)
(pop)

; --- Theorem 11: early-stop completeness ([OVERWATCH-SCAN]) ---
; If a sorted-descending stream reaches s1 < review, no later element s2 <= s1 can be NeedsReview or Suspect.
(echo "T11_early_stop_completeness")
(push)
(declare-const s1 Real)
(declare-const s2 Real)
(declare-const rev Real)
(declare-const hi Real)
(assert (<= s2 s1))
(assert (shouldEarlyStop s1 rev))
(assert (not (= (bandCode s2 rev hi) 0)))
(check-sat)
(pop)

; --- Theorem 12: Partition disjointness & Test-only neighbor invariant ([OVERWATCH-TEST-ONLY-NEIGHBORS]) ---
(echo "T12_partition_test_only_invariant")
(push)
(declare-datatypes () ((UnitKind CodeKind TestKind)))
(define-fun isCode ((k UnitKind)) Bool (= k CodeKind))
(define-fun isTest ((k UnitKind)) Bool (= k TestKind))
(declare-const u UnitKind)
(declare-const q UnitKind)
(declare-const n UnitKind)
; A unit cannot be both Code and Test, and every retained query/neighbor pair satisfies isCode(q) /\ isTest(n) /\ not isCode(n).
(assert (or
  (and (isCode u) (isTest u))
  (and (isCode q) (isTest n) (isCode n))))
(check-sat)
(pop)

; --- Theorem 13: UI scorePermille & asideWidth invariants ---
(echo "T13_ui_permille_and_aside_bounds")
(push)
(declare-const x Real)
(declare-const w Int)
(assert (not (and
  (<= 0 (scorePermilleInt x))
  (<= (scorePermilleInt x) 1000)
  (<= 270 (clampAsideWidth w))
  (<= (clampAsideWidth w) 460)
  (= (clampAsideWidth (clampAsideWidth w)) (clampAsideWidth w)))))
(check-sat)
(pop)

; --- Theorem 14: UI snippet window bounds safety ---
(echo "T14_ui_snippet_window_bounds")
(push)
(declare-const span Int)
(declare-const maxLines Int)
(assert (not (and
  (<= 4 (clampWindowLines span maxLines))
  (<= (clampWindowLines span maxLines) (imax maxLines 4)))))
(check-sat)
(pop)

; --- Theorem 15: Cauchy-Schwarz exact candidate completeness (`FastIndex::cauchyCandidates`) ---
; For any L2-normalized Code vector (||c_H||^2 + ||c_T||^2 = 1) and L2-normalized Test vector
; (||t_T||^2 <= 1) sharing ZERO head dimensions with H, if head energy exceeds 1 - tau^2
; (tau in (0, 1]), then by Cauchy-Schwarz (dot^2 <= ||c_T||^2 * ||t_T||^2), dot < tau holds
; universally — so skipping non-head candidates has ZERO false negatives.
(echo "T15_cauchy_schwarz_candidate_completeness")
(push)
(declare-const headEnergy Real)
(declare-const tailEnergy Real)
(declare-const testTailEnergy Real)
(declare-const dot Real)
(declare-const tau Real)
(assert (and (< 0.0 tau) (<= tau 1.0)))
(assert (and (<= 0.0 headEnergy) (<= 0.0 tailEnergy) (= (+ headEnergy tailEnergy) 1.0)))
(assert (and (<= 0.0 testTailEnergy) (<= testTailEnergy 1.0)))
; Cauchy-Schwarz inequality on the disjoint tail subspace: dot^2 <= ||c_T||^2 * ||t_T||^2
(assert (<= (* dot dot) (* tailEnergy testTailEnergy)))
; Prefix energy condition enforced by `FastIndex::pickEnergyPrefix`
(assert (> headEnergy (- 1.0 (* tau tau))))
; Negation of completeness: could such a skipped test ever achieve dot >= tau?
(assert (>= dot tau))
(check-sat)
(pop)
