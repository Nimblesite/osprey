//! [FLAVOR-DART-ARITH] Dart integer `+ - *` desugar to `wrap*`, `/` desugars to
//! `floatDiv`, and `~/` / `%` keep sealed `Arith` handled by `attempt(() => ...)`;
//! `%` is Dart's non-negative modulo for ints and doubles ([FLAVOR-DART-MODULO], #735).

use super::assert_flavored_output;

const DART_ARITH_PROGRAM: &str = r"
int zero() => 0;
int negOne() => -1;
int maxInt() => 9223372036854775807;
int minInt() => -9223372036854775807 - 1;
double zeroF() => 0.0;
int wrapAngle(int angle) {
  angle %= 360;
  return angle;
}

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
  print(attempt(() => -30 % 360));
  print(attempt(() => 30 % -360));
  print(attempt(() => -7 % -3));
  print(attempt(() => -9 % 3));
  print(attempt(() => -7 ~/ 2));
  print(attempt(() => wrapAngle(-390)));
  print(-30.0 % 360.0);
  print(7.5 % -2.0);
  print(-0.5 % 2.0);
}";

const EXPECTED_OUTPUT: &str = "\
-9223372036854775808\n\
9223372036854775807\n\
-9223372036854775808\n\
-9223372036854775808\n\
-9223372036854775808\n\
Infinity\n\
-Infinity\n\
NaN\n\
2.5\n\
Error({ kind: DivideByZero })\n\
Error({ kind: Overflow })\n\
Success(3)\n\
Error({ kind: RemainderByZero })\n\
Success(1)\n\
Success(330)\n\
Success(30)\n\
Success(2)\n\
Success(0)\n\
Success(-3)\n\
Success(330)\n\
330.0\n\
1.5\n\
1.5\n";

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

/// An int literal where Dart expects a `double` is a double: returned from a
/// `double` function, bound to a `double` variable or parameter default,
/// compared with or combined with a double, written to a `double` field and
/// listed in a `List<double>` (#725) ([FLAVOR-DART-ARITH]).
#[test]
fn dart_int_literals_are_doubles_in_double_contexts() {
    assert_flavored_output(
        "dart_int_literal_doubles",
        "dart",
        r"
double half(double x) => x / 2;

double pick(double x) {
  if (x < 0) {
    return 0;
  }
  final double y = 1;
  final List<double> row = [1, 2.5];
  return x + y + row[0] + half(3);
}

double clampTo(double v, {double lo = 0, double hi = 10}) =>
    v < lo ? lo : (v > hi ? hi : v);

class Gauge {
  double level = 0;
  void fill() {
    level = 4;
    level += 1;
  }
}

void main() {
  print(pick(2.0));
  print(pick(-1.0));
  print(clampTo(-3.0));
  print(clampTo(12.5));
  print(clampTo(2.5, hi: 2));
  double d = 3;
  d = d * 2 + 1;
  print(d);
  print(0 < d);
  print(d == 7);
  final g = Gauge();
  g.fill();
  print(g.level);
  final List<double> xs = [1, -2, 3.5];
  print(xs[1]);
  print(xs.length);
}",
        "5.5\n0.0\n0.0\n10.0\n2.0\n7.0\ntrue\ntrue\n5.0\n-2.0\n3\n",
    );
}

/// `double` rounding methods answer an `int` as Dart's do, `*ToDouble`
/// variants answer a `double`, `int.toDouble()` widens and `~/` on doubles
/// truncates to an `int`; a NaN or infinite value raises Dart's
/// `UnsupportedError` (#710) ([FLAVOR-DART-ARITH]).
#[test]
fn dart_double_rounding_answers_ints_and_int_to_double_widens() {
    assert_flavored_output(
        "dart_double_rounding",
        "dart",
        r"
int a(double x) => x.floor();
int b(double x) => x.round();
int c(double x) => x.toInt();
int d(double x) => x.truncate();
int e(double x) => x ~/ 1.0;
double f(int i) => i.toDouble();
int g(double x) => x.ceil();

void main() {
  for (final x in [2.5, -2.5, 7.9, -7.9, 0.0]) {
    print('${a(x)} ${b(x)} ${c(x)} ${d(x)} ${e(x)} ${g(x)}');
  }
  print(f(3) / 2);
  print(f(-4));
  print(7.5.floorToDouble());
  print((-7.5).ceilToDouble());
  print(2.5.roundToDouble());
  print(-2.7.truncateToDouble());
  print(9.0 ~/ 2.0);
  print(4.toDouble() + 0.5);
  print(5.toInt() + 5.round());
  print(1.0 / 3 * 3 == 1.0);
  final tone = 59.6;
  print('${tone.round() < 60.0} ${tone.round() <= 49.0} ${tone.floor() + 0.5} ${2.5 * tone.ceil()}');
}",
        "2 3 2 2 2 3\n-3 -3 -2 -2 -2 -2\n7 8 7 7 7 8\n-8 -8 -7 -7 -7 -7\n0 0 0 0 0 0\n\
1.5\n-4.0\n7.0\n-7.0\n3.0\n-2.0\n4\n4.5\n10\ntrue\nfalse false 59.5 150.0\n",
    );
}

/// #731: `dart:math`'s float functions, called bare or through the import's
/// prefix, return `double`, so an `int` beside one widens as beside any
/// `double`; `log` is the natural log and `min`/`max` keep Dart's meaning.
#[test]
fn dart_math_functions_return_doubles_bare_or_prefixed() {
    assert_flavored_output(
        "dart_math_functions",
        "dart",
        r"
import 'dart:math' as math;
import 'dart:math';

int signum(double x) => x < 0.0 ? -1 : 1;

void main() {
  print(signum(-1.0) * pow(2.0, 0.5));
  print(pow(2.0, 0.5) * signum(-1.0));
  print(signum(-3.0) * math.pow(4.0, 0.5));
  print(2 * sqrt(9.0));
  print(math.sqrt(16.0) + 1);
  print(3 - math.sin(0.0));
  print(math.log(1.0) + exp(0.0));
  print(math.atan2(0.0, 1.0) * 5);
  print('${math.min(3, 7)} ${math.max(2.5, 1.5)} ${min(-1, 4)}');
  final k = 4;
  print(k / math.cos(0.0) + k ~/ 3);
}",
        "-1.4142135623730951\n-1.4142135623730951\n-2.0\n6.0\n5.0\n3.0\n1.0\n0.0\n3 2.5 -1\n5.0\n",
    );
}

/// #732: a call through a function-typed field yields the function's return
/// type, so its `double` result keeps widening an `int` through a
/// conditional; nullable function fields called with `?.call()` too.
#[test]
fn dart_function_field_calls_return_their_functions_result_type() {
    assert_flavored_output(
        "dart_function_field_calls",
        "dart",
        r"
class Role {
  final double Function(bool) tone;
  final int Function(int, int) mix;
  final String Function()? label;
  const Role(this.tone, this.mix, this.label);
}

double light(bool dark) => dark ? 80.0 : 40.0;
int add(int a, int b) => a + b;
String name() => 'role';

double spread(Role role, bool dark) {
  final expansionDir = dark ? 1 : -1;
  final initial = role.tone(dark);
  final picked = initial > 50.0 ? initial : 30.0;
  return picked * expansionDir;
}

void main() {
  final r = Role(light, add, name);
  print(spread(r, true));
  print(spread(r, false));
  final n = r.mix(3, 4) * 2;
  print('$n ${r.tone(false) / 4} ${r.label?.call() ?? 'none'}');
  final q = Role(light, add, null);
  print(q.label?.call() ?? 'none');
}",
        "80.0\n-30.0\n14 10.0 role\nnone\n",
    );
}

/// #729: `dart:math`'s `log`, `pi` and `e`, bare and prefixed, and the
/// `num` members `sign`, `isEven`, `isOdd`, `clamp` and `abs` on int and
/// double receivers, literal and variable ([FLAVOR-DART-MATH]).
#[test]
fn dart_math_constants_and_num_members_match_dart() {
    assert_flavored_output(
        "dart_math_num_members",
        "dart",
        r"
import 'dart:math';
import 'dart:math' as math;

void main() {
  final x = -2.5;
  final n = 7;
  print('${log(2.0)} $pi $e ${math.pi} ${math.e} ${math.log(1.0)}');
  print('${2 * pi} ${pi / 2} ${n * math.pi > 21.9}');
  print('${(2.5).sign} ${x.sign} ${(0.0).sign} ${n.sign} ${(-3).sign} ${0.sign}');
  print('${n.isEven} ${n.isOdd} ${(4).isEven} ${(-3).isOdd} ${(-4).isEven}');
  print('${(2.4).clamp(0.0, 1.0)} ${x.clamp(-1.0, 1.0)} ${(0.5).clamp(0.0, 1.0)} ${n.clamp(0, 5)} ${(-4).clamp(-2, 2)}');
  print('${x.abs()} ${(-2.5).abs()} ${(2.25).abs()}');
  try {
    print(n.clamp(9, 1));
  } catch (err) {
    print('$err');
  }
}",
        "0.6931471805599453 3.141592653589793 2.718281828459045 3.141592653589793 2.718281828459045 0.0\n6.283185307179586 1.5707963267948966 true\n1.0 -1.0 0.0 1 -1 0\nfalse true true true true\n1.0 -1.0 0.5 5 -2\n2.5 2.5 2.25\nInvalid argument(s): 9\n",
    );
}

/// [FLAVOR-DART-ARITH] Evaluate each receiver once before testing infinity.
#[test]
fn dart_is_infinite_evaluates_the_receiver_once() {
    assert_flavored_output(
        "dart_infinite_receiver",
        "dart",
        r"
double read(double value) {
  print('reading');
  return value;
}
void main() {
  print(read(1.0).isInfinite);
  print(read(1.0 / 0.0).isInfinite);
  print(read(0.0 / 0.0).isInfinite);
}
",
        "reading\nfalse\nreading\ntrue\nreading\nfalse\n",
    );
}

/// [FLAVOR-DART-SHIFTS]
#[test]
fn dart_integer_shifts_preserve_precedence_and_check_counts() {
    assert_flavored_output(
        "dart_shifts",
        "dart",
        r"
int observe(String label, int value) {
  print(label);
  return value;
}
void main() {
  print('${1 << 2 + 1} ${16 >> 2 >> 1} ${16 >> 2 & 1}');
  print('${-16 >> 2} ${-16 >>> 2} ${-16 >> 64} ${-16 >>> 64} ${1 << 64}');
  print(observe('left', 16) >> observe('count', 2));
  print(1 << observe('negative count', -1));
  print('unreachable');
}",
        "8 2 0\n-4 4611686018427387900 -1 0 0\nleft\ncount\n4\nnegative count\nUnhandled exception:\nNegative shift count\n",
    );
}
