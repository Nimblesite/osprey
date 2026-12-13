/- [ERR-MODEL-SEVEN-EXAMPLES] Concrete regression proofs over Clang's emitted
   IR for the prototype. PriceIR is generated from compare/try_expr.c. -/
import LlvmSubset
import PriceIR

namespace EmittedPriceChecks
open LlvmSubset

def answer (a b c d : Int) : Except Fault Int :=
  match runFn PriceIR.module 8 PriceIR.«checked_price» [.int a, .int b, .int c, .int d] St.empty with
  | .ok (.int result, _) => .ok result
  | .ok _ => .error .unsupported
  | .error fault => .error fault

theorem divides_toward_zero : answer 5 4 (-5) 2 = .ok 18 := by kernel_rfl
theorem handles_zero_divisor : answer 2 3 1 0 = .ok 0 := by kernel_rfl
theorem handles_division_overflow : answer (-1) 1 (-9223372036854775808) (-1) = .ok 0 := by kernel_rfl
theorem handles_multiplication_overflow : answer 9223372036854775807 2 1 0 = .ok 0 := by kernel_rfl
theorem handles_addition_overflow : answer 9223372036854775807 1 1 1 = .ok 0 := by kernel_rfl
theorem accepts_minimum_quotient : answer 0 0 (-9223372036854775808) 1 = .ok (-9223372036854775808) := by kernel_rfl
theorem accepts_half_minimum : answer 0 0 (-9223372036854775808) (-2) = .ok 4611686018427387904 := by kernel_rfl

end EmittedPriceChecks
