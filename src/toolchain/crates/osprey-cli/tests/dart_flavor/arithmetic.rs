//! [FLAVOR-DART-ARITH] Dart integer `+ - *` desugar to `wrap*`, `/` desugars to
//! `floatDiv`, and `~/` / `%` keep sealed `Arith` handled by `attempt(() => ...)`.

use super::assert_flavored_output;

const DART_ARITH_PROGRAM: &str = r"
int zero() => 0;
int negOne() => -1;
int maxInt() => 9223372036854775807;
int minInt() => -9223372036854775807 - 1;
double zeroF() => 0.0;

void main() {
  int a = maxInt();
  int b = minInt();
  print(a + 1);
  print(b - 1);
  print(b * -1);
  print(-b);
  a += 1;
  print(a);
  print(1.0 / zeroF());
  print(-1.0 / zeroF());
  print(0.0 / zeroF());
  print(5 / 2);
  print(attempt(() => 10 ~/ zero()));
  print(attempt(() => b ~/ negOne()));
  print(attempt(() => 10 ~/ 3));
  print(attempt(() => 10 % zero()));
  print(attempt(() => 10 % 3));
}";

const EXPECTED_OUTPUT: &str = "\
-9223372036854775808\n\
9223372036854775807\n\
-9223372036854775808\n\
-9223372036854775808\n\
-9223372036854775808\n\
inf\n\
-inf\n\
nan\n\
2.5\n\
Failure({ kind: DivideByZero })\n\
Failure({ kind: Overflow })\n\
Success(3)\n\
Failure({ kind: RemainderByZero })\n\
Success(1)\n";

#[test]
fn dart_arith_wraps_ints_uses_float_div_and_keeps_sealed_arith_for_int_div_and_mod() {
    assert_flavored_output("dart_arith", "dart", DART_ARITH_PROGRAM, EXPECTED_OUTPUT);
    for (name, body, expected_err) in [
        (
            "dart_unhandled_intdiv",
            "int z() => 0; void main() { print(10 ~/ z()); }",
            "Arith.divideByZero",
        ),
        (
            "dart_unhandled_mod",
            "int z() => 0; void main() { print(10 % z()); }",
            "Arith.remainderByZero",
        ),
    ] {
        let out = super::effect_execution::execute(name, "dart", body, "gc");
        let output = out.expect("compiler invocation");
        assert!(
            !output.status.success(),
            "{name} should fail compilation when Arith is unhandled"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(expected_err),
            "{name}: expected {expected_err}, got:\n{stderr}"
        );
    }
}
