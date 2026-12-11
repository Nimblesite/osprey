/-
[ERR-MODEL-SEVEN] The model's answer for the boundary sweep.

Evaluates `try a * b + intDiv(c, d)` with the evaluator that `EffectRowSoundness.lean`
proves sound, over every combination of twelve boundary values (20,736 cases), and
prints the checksum that `try_today.osp` and `try_proto.c` must reproduce.
-/
import EffectRowSoundness
open EffectRows

def edge : Nat → Int
  | 0 => -9223372036854775808
  | 1 => -9223372036854775807
  | 2 => -4294967296
  | 3 => -2
  | 4 => -1
  | 5 => 0
  | 6 => 1
  | 7 => 2
  | 8 => 2147483648
  | 9 => 4294967296
  | 10 => 9223372036854775806
  | _ => 9223372036854775807

def tryPrice (a b c d : Int) : Expr :=
  .try_ (.bin .add (.bin .mul (.lit a) (.lit b)) (.bin .div (.lit c) (.lit d)))

/-- A value, or the code of the fault that ended the expression. -/
def term (i : Nat) : Int :=
  match eval none (tryPrice (edge (i % 12)) (edge (i / 12 % 12)) (edge (i / 144 % 12)) (edge (i / 1728 % 12))) with
  | .val (.ok (.int v)) => v
  | .val (.err .overflow) => 1000003
  | .val (.err .divideByZero) => 2000003
  | _ => 0

/-- Two's-complement wrap to 64 bits, as `wrapAdd` and `wrapMul` do. -/
def wrap (z : Int) : Int := (z + 9223372036854775808) % 18446744073709551616 - 9223372036854775808

def checksum : Int := (List.range 20736).foldl (fun acc i => wrap (wrap (acc * 31) + term i)) 0

def faults (k : Int) : Nat := ((List.range 20736).filter fun i => term i = k).length

#eval s!"model checksum={checksum} overflow={faults 1000003} divideByZero={faults 2000003}"
