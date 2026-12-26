//! An int literal is a `double` where Dart wants one ([FLAVOR-DART-ARITH]).
use super::assert_flavored_output;

const WRITTEN: &str = r"
class Box { double v = 0; static double s = 1; double up() { double own = 0; own = 6; return own; } }
void main() {
  double c = 0; c = 20; print(c); c = -3; print(c);
  final read = () => c; c = 7; print(read());
  final many = c > 1; c = many ? 1 : 2; print(c); c = many ? c : 4; print(c);
  double? maybe; maybe = 5; print(maybe);
  double? empty; empty ??= 6; print(empty);
  double later; later = 8; print(later);
  double left = 0, right = 1; left = right = 9; print('$left $right');
  var seen = 1.5; seen = 10; print(seen);
  void put() { seen = 11; } put(); print(seen);
  double looped = 0; while (looped < 2) { looped = 12; } print(looped);
  for (var i = 0; i < 2; i++) { looped = 13; } print(looped);
  double tried = 0; try { tried = 14; } catch (e) { print(e); } print(tried);
  double cased = 0; switch (many) { case true: cased = 15; break; default: cased = 16; } print(cased);
  final box = Box(); box.v = 17; Box.s = 18; print('${box.v} ${Box.s} ${box.up()}');
  print(c = 19); print(c);
}
";

/// What is written to a `double`, whatever kind of statement does it, is one.
#[test]
fn an_int_literal_written_to_a_double_is_one() {
    assert_flavored_output(
        "dart_double_written",
        "dart",
        WRITTEN,
        "20.0\n-3.0\n7.0\n1.0\n1.0\n5.0\n6.0\n8.0\n9.0 9.0\n10.0\n11.0\n12.0\n13.0\n14.0\n15.0\n17.0 18.0 6.0\n19.0\n19.0\n",
    );
}

const ANSWERED: &str = r"
double? some(bool b) => b ? 3 : null;
double? early(bool b) { if (b) return 4; return null; }
void main() {
  double block() { return 1; } print(block());
  double arrow() => 2; print(arrow());
  double either(bool b) { if (b) return 3; return 2.5; } print('${either(true)} ${either(false)}');
  double tried() { try { return 4; } catch (e) { return 5; } } print(tried());
  final double Function() closure = () => 6; print(closure());
  final double Function() braces = () { return 7; }; print(braces());
  print('${some(true)} ${some(false)} ${early(true)} ${early(false)}');
  double twice(double x) => x * 2; print(twice(8));
}
";

/// What a function that answers a `double` returns is one, and so is what a
/// local function takes.
#[test]
fn an_int_literal_returned_as_a_double_is_one() {
    assert_flavored_output(
        "dart_double_answered",
        "dart",
        ANSWERED,
        "1.0\n2.0\n3.0 2.5\n4.0\n6.0\n7.0\n3.0 null 4.0 null\n16.0\n",
    );
}

const HELD: &str = r"
void main() {
  final Map<String, double> m = {'a': 1, 'b': 2.5, 'c': -3}; m['d'] = 4; print(m);
  print(<String, double>{'a': 1});
  print(<int, double>{1: 2, if (m.isNotEmpty) 3: 4, 5: 6});
  final List<double> l = [1, 2]; l[0] = 3; l.add(4); print(l);
  int whole = 0; whole = 5; print(whole); print({'a': 1});
}
";

/// A list or a map of doubles holds int literals as doubles; one of ints keeps
/// them.
#[test]
fn an_int_literal_held_as_a_double_is_one() {
    assert_flavored_output(
        "dart_double_held",
        "dart",
        HELD,
        "{a: 1.0, b: 2.5, c: -3.0, d: 4.0}\n{a: 1.0}\n{1: 2.0, 3: 4.0, 5: 6.0}\n[3.0, 2.0, 4.0]\n5\n{a: 1}\n",
    );
}

const CONSTANTS: &str = r"
const double top = 1; final double last = 2; const double? maybe = 6; const double low = -3;
const List<double> all = [1, 2]; const int whole = 4; const Map<String, double> by = {'a': 1};
class P { static const double pad = 8; static final double gap = 4; static const int n = 3; }
double twice(double x) => x * 2;
void main() {
  print('$top $last $maybe $low $all $whole $by'); print('${P.pad} ${P.gap} ${P.n} ${twice(P.pad)}');
  final double d = top; print(d + 1); print(top * 2); print(top + last); print(-top);
  double? none; print(maybe ?? 1); print(none ?? 1); none ??= 2; print(none);
}
";

/// A constant of type `double`, at the top or of a class, takes an int literal
/// as one, so that it goes where a double goes.
#[test]
fn an_int_literal_as_a_double_constant_is_one() {
    assert_flavored_output(
        "dart_double_constants",
        "dart",
        CONSTANTS,
        "1.0 2.0 6.0 -3.0 [1.0, 2.0] 4 {a: 1.0}\n8.0 4.0 3 16.0\n2.0\n2.0\n3.0\n-1.0\n6.0\n1.0\n2.0\n",
    );
}
