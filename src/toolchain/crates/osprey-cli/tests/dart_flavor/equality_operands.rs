//! What `==` and `identical` compare ([FLAVOR-DART-EQUALITY]): a class that
//! extends another was never equal to anything. The expected output is the Dart
//! SDK's.
use super::effect_execution::assert_flavored_output;

const FAMILY: &str = r"
abstract class Shape {
  final int size;
  Shape(this.size);
  @override
  bool operator ==(Object other) {
    if (identical(this, other)) return true;
    return other is Shape && other.size == size;
  }
  @override
  int get hashCode => size;
}
class Square extends Shape {
  Square(super.size);
}
class Tile extends Shape {
  final int hue;
  Tile(super.size, this.hue);
  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is Tile && super == other && other.hue == hue;
  @override
  int get hashCode => hue;
}
void main() {
  final Shape square = Square(1);
  final Shape tile = Tile(1, 2);
  print('${square == tile} ${tile == square}');
  print('${tile == Tile(1, 2)} ${tile == Tile(1, 3)} ${tile == Tile(2, 2)}');
  print('${Square(1) == Square(1)} ${Square(1) != Square(2)}');
  Shape? none;
  print('${none == square} ${square == none} ${none == null}');
  none = Square(1);
  print('${none == square} ${square == none} ${none != tile}');
  final shapes = [Square(1), Square(2)];
  print('${shapes[0] == square} ${shapes.last == square}');
}
";

const FAMILY_PRINTS: &str = "\
true false
true false false
true true
false false true
true true false
true false
";

const OWN: &str = r"
abstract class Shape {
  String get name;
}
class Square extends Shape {
  final int side;
  Square(this.side);
  @override
  String get name => 'square';
  @override
  bool operator ==(Object other) => other is Square && other.side == side;
  @override
  int get hashCode => side;
}
class Dot extends Shape {
  @override
  String get name => 'dot';
}
Square? find(int side) => side > 0 ? Square(side) : null;
void main() {
  final square = Square(1);
  final Shape held = Square(1);
  print('${square == held} ${square == Dot()} ${square != Square(1)}');
  print('${find(1) == square} ${square == find(1)} ${find(2) == square}');
  print('${find(0) == square} ${square == find(0)} ${find(0) == find(0)}');
}
";

const OWN_PRINTS: &str = "\
true false false
true true false
false false true
";

const ORDER: &str = r"
class Coin {
  final int worth;
  const Coin(this.worth);
  @override
  bool operator ==(Object other) {
    if (identical(this, other)) {
      return true;
    }
    if (other is! Coin) {
      return false;
    }
    return worth == other.worth;
  }
  @override
  int get hashCode => worth;
}
Coin? find(int worth) {
  print('find $worth');
  return worth > 0 ? Coin(worth) : null;
}
Coin make(int worth) {
  print('make $worth');
  return Coin(worth);
}
int? count(int n) {
  print('count $n');
  return n > 0 ? n : null;
}
void main() {
  print(find(1) == make(1));
  print(find(0) == make(1));
  print(make(2) == find(0));
  print(find(0) == find(0));
  print(find(3) != find(3));
  print(count(0) == count(1));
  print(count(2) == count(2));
  print(count(0) != count(0));
}
";

const ORDER_PRINTS: &str = "\
find 1
make 1
true
find 0
make 1
false
make 2
find 0
false
find 0
find 0
true
find 3
find 3
false
count 0
count 1
false
count 2
count 2
true
count 0
count 0
false
";

/// A subclass compares by its own `operator ==`, or by the one above it, which `super == other` asks.
#[test]
fn a_class_of_a_family_compares_as_it_declares() {
    assert_flavored_output("dart_equal_family", "dart", FAMILY, FAMILY_PRINTS);
}

/// One class of a family declares `==`, and the others are not equal to it.
#[test]
fn only_the_class_that_declares_it_is_equal() {
    assert_flavored_output("dart_equal_own", "dart", OWN, OWN_PRINTS);
}

/// Each side runs once, the left one first, also where one is null.
#[test]
fn each_side_of_an_equality_runs_once_in_order() {
    assert_flavored_output("dart_equal_order", "dart", ORDER, ORDER_PRINTS);
}
