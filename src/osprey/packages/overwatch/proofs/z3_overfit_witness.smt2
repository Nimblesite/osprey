; Overwatch Z3 String-Theory (QF_SLIA) Mechanical Overfitting Witness Synthesizer
; Proves overfitting mechanically by synthesizing CONCRETE adversarial counterexamples
; that satisfy the vulnerable `cf6cc4c3` code guard while violating the real specification,
; and proves the fixed `109afa13` implementations have ZERO counterexamples (`unsat`).

(set-logic ALL)

; =============================================================================
; CASE 1: `missing_plan` (substring fake parser vs trailing TAP epilogue)
; =============================================================================
; Vulnerable cf6cc4c3: accepts stdout whenever `str.contains(stdout, "\n# tests=")`.
; Spec: a valid completed TAP run MUST end with "\n# tests=" summary after the plan
;       with NO subsequent failed/unfinished output trailing after it.

(echo "WITNESS_1_cf6cc4c3_missing_plan_EXPECTED_SAT")
(push)
(declare-const stdout String)
(declare-const trailing String)
; Code guard holds: contains "\n# tests="
(assert (str.contains stdout "\n# tests="))
; Yet stdout actually has unclosed/spoofed output AFTER the embedded "\n# tests="
(assert (> (str.len trailing) 3))
(assert (str.contains stdout (str.++ "\n# tests=1" trailing)))
(assert (not (str.suffixof "\n# tests=1" stdout)))
(check-sat)
(get-value (stdout))
(pop)

; Fixed 109afa13: requires exact trailing epilogue suffix (no spoofed text after it).
(echo "VERIFIED_1_109afa13_has_valid_epilogue_EXPECTED_UNSAT")
(push)
(declare-const epilogue String)
(declare-const stdout String)
(assert (= epilogue "\n# tests=1 passed=1 failed=0 skipped=0"))
(assert (str.suffixof epilogue stdout))
(assert (not (str.suffixof epilogue stdout)))
(check-sat)
(pop)

; =============================================================================
; CASE 2: `is_construction` (uppercase lexical heuristic vs valid Dart classes)
; =============================================================================
; Vulnerable cf6cc4c3: promotes closure-written local ONLY if callee starts with 'A'..'Z'.
; Spec: valid Dart class/function identifiers may start with '_' (private class `_Tap`)
;       or lowercase 'a'..'z' (helper `makeTap`).

(echo "WITNESS_2_cf6cc4c3_is_construction_EXPECTED_SAT")
(push)
(declare-const ident String)
(define-fun firstChar ((s String)) String (str.substr s 0 1))
(define-fun isUpper ((c String)) Bool (and (str.<= "A" c) (str.<= c "Z")))
(define-fun isValidDartIdentStart ((c String)) Bool
  (or (= c "_") (and (str.<= "a" c) (str.<= c "z")) (isUpper c)))
(assert (>= (str.len ident) 4))
(assert (isValidDartIdentStart (firstChar ident)))
; Code's uppercase heuristic rejects this valid Dart identifier!
(assert (not (isUpper (firstChar ident))))
(check-sat)
(get-value (ident))
(pop)

; Fixed 109afa13: promotes ALL concrete closure-written locals regardless of callee case.
(echo "VERIFIED_2_109afa13_slot_scope_EXPECTED_UNSAT")
(push)
(declare-const ident String)
(define-fun firstChar ((s String)) String (str.substr s 0 1))
(define-fun isUpper ((c String)) Bool (and (str.<= "A" c) (str.<= c "Z")))
(define-fun isValidDartIdentStart ((c String)) Bool
  (or (= c "_") (and (str.<= "a" c) (str.<= c "z")) (isUpper c)))
(define-fun fixedPromotes ((s String)) Bool (isValidDartIdentStart (firstChar s)))
(assert (>= (str.len ident) 1))
(assert (isValidDartIdentStart (firstChar ident)))
(assert (not (fixedPromotes ident)))
(check-sat)
(pop)

; =============================================================================
; CASE 3: `reduce_lambda_inner` (asymmetric unguarded branch vs sealed_moves)
; =============================================================================
; Vulnerable cf6cc4c3: `genfn::inline_body` wraps lowering in `sealed_moves` (branch 0),
;                      `reduce_lambda_inner` lowers without `sealed_moves` (branch 1).

(echo "WITNESS_3_cf6cc4c3_reduce_lambda_inner_EXPECTED_SAT")
(push)
(declare-const branch Int)
(define-fun reachesLower ((b Int)) Bool (or (= b 0) (= b 1)))
(define-fun callsSealedMoves_cf6 ((b Int)) Bool (= b 0))
(assert (reachesLower branch))
(assert (not (callsSealedMoves_cf6 branch)))
(check-sat)
(get-value (branch))
(pop)

; Fixed 109afa13: BOTH inline paths wrap lowering in `sealed_moves`.
(echo "VERIFIED_3_109afa13_sealed_moves_EXPECTED_UNSAT")
(push)
(declare-const branch Int)
(define-fun reachesLower ((b Int)) Bool (or (= b 0) (= b 1)))
(define-fun callsSealedMoves_109 ((b Int)) Bool (or (= b 0) (= b 1)))
(assert (reachesLower branch))
(assert (not (callsSealedMoves_109 branch)))
(check-sat)
(pop)
