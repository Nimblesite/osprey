//! `operator ==(Object other)` with `other is C` ([FLAVOR-DART-EQUALITY],
//! [FLAVOR-DART-RUNTIME-TYPE]): Bookstore's `BookstoreAuth.operator ==`.
use super::effect_execution::assert_flavored_output;

const PROGRAM: &str = r"
class Auth {
  bool _signedIn = false;
  final String user;
  Auth(this.user);
  bool get signedIn => _signedIn;
  void signIn() {
    _signedIn = true;
  }
  @override
  bool operator ==(Object other) =>
      other is Auth && other._signedIn == _signedIn && other.user == user;
  @override
  int get hashCode => _signedIn.hashCode;
}
class Point {
  final int x;
  final int y;
  const Point(this.x, this.y);
  @override
  bool operator ==(Object other) {
    if (other is! Point) {
      return false;
    }
    return other.x == x && other.y == y;
  }
  @override
  int get hashCode => x * 31 + y;
}
void main() {
  final a = Auth('ann');
  final b = Auth('ann');
  final c = Auth('cat');
  print('${a == b} ${a != b} ${a == c} ${a != c}');
  a.signIn();
  print('${a == b} ${a != b} ${a.signedIn} ${b.signedIn}');
  b.signIn();
  print('${a == b} ${b == a} ${a == a}');
  const p = Point(1, 2);
  print('${p == const Point(1, 2)} ${p == Point(2, 1)} ${p != Point(1, 3)} ${Point(0, 0) == Point(0, 0)}');
}";

const EXPECTED: &str = "true false false true\nfalse true true false\ntrue true true\ntrue false true true\n";

#[test]
fn equality_override_tests_its_erased_object_operand_against_the_class() {
    assert_flavored_output("dart_equality_is", "dart", PROGRAM, EXPECTED);
}
