//! A `double` as text: where Dart starts to write an exponent, and the numbers
//! that are not finite ([FLAVOR-DART-SHOW]). `1e20` printed `1e+20` and
//! `1 / 0` printed `inf`. The expected output is Dart SDK 3.14.3's (`dart run`).
use super::assert_flavored_output;

const SIZES: &str = r"
class Point {
  final double x;
  Point(this.x);
  String toString() => 'P($x)';
}

double half(double n) => n / 2;

void main() {
  for (final d in [0.1 + 0.2, 100.0, 1 / 3, 100000.0, 1e15, 1e16, 123456789012345680.0, 1e20]) {
    print('$d ${-d}');
  }
  for (final d in [1e21, 9.999e20, 9.999e21, 1.7976931348623157e308, 1.5e300]) {
    print('$d ${-d}');
  }
  for (final d in [0.001, 0.0001, 0.00012345, 0.00001, 0.000001, 1.5e-6, 1e-7, 1.5e-7, 2.2250738585072014e-308, 2e-315, 1.234e-318, 1e-323, 5e-324]) {
    print('$d ${-d}');
  }
  print(1234567890123456.7);
  print(12345678901234567890.0);
  print(-0.0);
  print(Point(1e20));
  print([1e20, 0.00001, 2.5]);
  print({1e20, 0.5});
  print({'a': 1e20, 'b': 0.00001});
  print(2.5e-9.clamp(1e-8, 2.0));
  print([1e20, 0.5].map(half));
  print([1e20, 0.5].join(','));
  print('a' + 1e20.toString());
  double? maybe;
  print(maybe);
  maybe = 1e-5;
  print(maybe);
  Object held = 1e20;
  print('$held');
  final keyed = {1e20: 'big', 0.5: 'half'};
  print('$keyed ${keyed[1e20]} ${keyed.keys}');
}
";

const SIZES_PRINTS: &str = "\
0.30000000000000004 -0.30000000000000004
100.0 -100.0
0.3333333333333333 -0.3333333333333333
100000.0 -100000.0
1000000000000000.0 -1000000000000000.0
10000000000000000.0 -10000000000000000.0
123456789012345680.0 -123456789012345680.0
100000000000000000000.0 -100000000000000000000.0
1e+21 -1e+21
999900000000000000000.0 -999900000000000000000.0
9.999e+21 -9.999e+21
1.7976931348623157e+308 -1.7976931348623157e+308
1.5e+300 -1.5e+300
0.001 -0.001
0.0001 -0.0001
0.00012345 -0.00012345
0.00001 -0.00001
0.000001 -0.000001
0.0000015 -0.0000015
1e-7 -1e-7
1.5e-7 -1.5e-7
2.2250738585072014e-308 -2.2250738585072014e-308
2e-315 -2e-315
1.234e-318 -1.234e-318
1e-323 -1e-323
5e-324 -5e-324
1234567890123456.8
12345678901234567000.0
-0.0
P(100000000000000000000.0)
[100000000000000000000.0, 0.00001, 2.5]
{100000000000000000000.0, 0.5}
{a: 100000000000000000000.0, b: 0.00001}
1e-8
(50000000000000000000.0, 0.25)
100000000000000000000.0,0.5
a100000000000000000000.0
null
0.00001
100000000000000000000.0
{100000000000000000000.0: big, 0.5: half} big (100000000000000000000.0, 0.5)
";

const ENDLESS: &str = r"
class Point {
  final double x;
  Point(this.x);
  String toString() => 'P($x)';
}

void main() {
  final up = 1 / 0;
  final down = -1 / 0;
  final none = 0 / 0;
  print('$up $down $none ${double.infinity} ${double.negativeInfinity}');
  print([up, down, none]);
  print({'a': down, 'b': 1.5});
  print(Point(up));
  print(up.toString() + '!');
  double? maybe = none;
  print(maybe);
  Object held = down;
  print(held);
  print('${up.isFinite} ${down.isFinite} ${none.isFinite} ${1.5.isFinite} ${0.0.isFinite}');
  print('${up.isInfinite} ${down.isInfinite} ${none.isInfinite} ${1.5.isInfinite}');
  print('${up.isNaN} ${none.isNaN} ${none == none} ${up == up} ${up > 1e300} ${down < up}');
}
";

const ENDLESS_PRINTS: &str = "\
Infinity -Infinity NaN Infinity -Infinity
[Infinity, -Infinity, NaN]
{a: -Infinity, b: 1.5}
P(Infinity)
Infinity!
NaN
-Infinity
false false false true true
true true false false
false true false true true true
";

/// Numbers of every size, with and without a sign, alone and in a class, a
/// list, a set, a map, a nullable local and an `Object`.
#[test]
fn a_number_has_an_exponent_where_dart_writes_one() {
    assert_flavored_output("dart_number_sizes", "dart", SIZES, SIZES_PRINTS);
}

/// Infinity, `NaN` and what `isFinite`, `isInfinite` and `isNaN` say of them.
#[test]
fn numbers_that_are_not_finite_are_named() {
    assert_flavored_output("dart_number_endless", "dart", ENDLESS, ENDLESS_PRINTS);
}
