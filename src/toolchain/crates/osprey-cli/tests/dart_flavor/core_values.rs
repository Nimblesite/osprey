//! What `dart:core` and `dart:math` answer ([FLAVOR-DART-CORE], #518, #871).
use super::assert_flavored_output;

const STRING_RANGES: &str = r"
String cut(String text, int start, int end) {
  try {
    return text.substring(start, end);
  } catch (e) {
    return '$e';
  }
}

String from(String text, int start) {
  try {
    return text.substring(start);
  } catch (e) {
    return '$e';
  }
}

void main() {
  print(cut('abcd', 1, 3));
  print('[${cut('abcd', 4, 4)}]');
  print(cut('abc', 1, 5));
  print(cut('abc', -1, 2));
  print(cut('abc', 2, 1));
  print(cut('abc', 4, 5));
  print(from('abcd', 2));
  print('[${from('abc', 3)}]');
  print(from('abc', 4));
  print(from('', 1));
  print('abcabc'.indexOf('c', 3));
  print('abcabc'.indexOf('a', 4));
  try {
    print('abc'.indexOf('c', 9));
  } catch (e) {
    print(e);
  }
  print('abcabc'.startsWith('ca', 2));
  print('aXbXc'.replaceFirst('X', '-'));
  print('abc'.replaceFirst('X', '-'));
  print('abc'.replaceFirst('', '-'));
  print('abcabc'.lastIndexOf('bc'));
  print('abcabc'.lastIndexOf('x'));
  print('ab'.lastIndexOf('abc'));
  print('ab'.lastIndexOf(''));
  print('[${'  hi '.trimLeft()}] [${'  hi '.trimRight()}] [${'  hi '.trim()}]');
  print(String.fromCharCodes([72, 105]));
  print(String.fromCharCode(65));
  print(String.fromCharCodes([0x41, 0xD83D, 0xDE00, 0x42]));
  print('[${String.fromCharCodes([])}]');
}
";

/// A range outside the string throws; finding, cutting and trimming agree.
#[test]
fn string_ranges_run_as_in_dart() {
    assert_flavored_output(
        "dart_string_ranges",
        "dart",
        STRING_RANGES,
        concat!(
            "bc\n",
            "[]\n",
            "RangeError (end): Invalid value: Not in inclusive range 1..3: 5\n",
            "RangeError (start): Invalid value: Not in inclusive range 0..3: -1\n",
            "RangeError (end): Invalid value: Not in inclusive range 2..3: 1\n",
            "RangeError (start): Invalid value: Not in inclusive range 0..3: 4\n",
            "cd\n",
            "[]\n",
            "RangeError (start): Invalid value: Not in inclusive range 0..3: 4\n",
            "RangeError (start): Invalid value: Only valid value is 0: 1\n",
            "5\n",
            "-1\n",
            "RangeError (start): Invalid value: Not in inclusive range 0..3: 9\n",
            "true\n",
            "a-bXc\n",
            "abc\n",
            "-abc\n",
            "4\n",
            "-1\n",
            "-1\n",
            "2\n",
            "[hi ] [  hi] [hi]\n",
            "Hi\n",
            "A\n",
            "A😀B\n",
            "[]\n",
        ),
    );
}

const TYPED_ITEMS: &str = r"
abstract class Shape {
  double area();
}

class Square extends Shape {
  final double side;
  Square(this.side);
  @override
  double area() => side * side;
}

class Circle extends Shape {
  final double radius;
  Circle(this.radius);
  @override
  double area() => radius;
}

sealed class Node {}

class Leaf extends Node {
  final int value;
  Leaf(this.value);
}

class Branch extends Node {
  final int size;
  Branch(this.size);
}

class Point {
  final int x;
  Point(this.x);
  @override
  String toString() => 'P$x';
}

void main() {
  final List<Shape> shapes = [Square(2.0), Circle(3.0), Square(4.0)];
  for (final square in shapes.whereType<Square>()) {
    print(square.side);
  }
  print(shapes.whereType<Circle>().first.radius);
  final List<Node> nodes = [Leaf(2), Branch(3), Leaf(4)];
  for (final leaf in nodes.whereType<Leaf>()) {
    print(leaf.value);
  }
  print(nodes.whereType<Branch>().length);
  print([1, 2, 3].join('-'));
  print({1, 2}.join(','));
  print([Point(1), Point(2)].join(' + '));
  print([1.5, 2.0].join('|'));
  print(['a', 'b'].join());
  print('[${<int>[].join('x')}]');
  print(Set.of([3, 3, 1]));
  print({'a': 1}.entries.first);
  print('${null}');
}
";

/// `whereType`, `join`, `Set.of` and an entry's text.
#[test]
fn typed_items_run_as_in_dart() {
    assert_flavored_output(
        "dart_typed_items",
        "dart",
        TYPED_ITEMS,
        concat!(
            "2.0\n",
            "4.0\n",
            "3.0\n",
            "2\n",
            "4\n",
            "1\n",
            "1-2-3\n",
            "1,2\n",
            "P1 + P2\n",
            "1.5|2.0\n",
            "ab\n",
            "[]\n",
            "{3, 1}\n",
            "MapEntry(a: 1)\n",
            "null\n",
        ),
    );
}

const RANDOM_NUMBERS: &str = r"
import 'dart:math';

class Dice {
  final Random random;
  Dice(this.random);
  int roll() => random.nextInt(6) + 1;
}

void main() {
  final first = Random(42);
  final second = Random(42);
  var alike = 0;
  var inside = 0;
  for (var i = 0; i < 200; i++) {
    final a = first.nextInt(10);
    if (a == second.nextInt(10)) alike++;
    if (a >= 0 && a < 10) inside++;
  }
  print('$alike $inside');
  final seen = <int>{};
  final dice = Dice(Random(7));
  for (var i = 0; i < 300; i++) {
    seen.add(dice.roll());
  }
  print(seen.toList()..sort());
  final any = Random();
  final fraction = any.nextDouble();
  print(fraction >= 0.0 && fraction < 1.0);
  var heads = 0;
  for (var i = 0; i < 400; i++) {
    if (any.nextBool()) heads++;
  }
  print(heads > 100 && heads < 300);
  final shared = Random(1);
  final alias = shared;
  final fresh = Random(1);
  final drawn = [alias.nextInt(1000000), shared.nextInt(1000000)];
  final again = [fresh.nextInt(1000000), fresh.nextInt(1000000)];
  print(drawn.join(',') == again.join(','));
  print(any.nextInt(1));
  try {
    any.nextInt(0);
  } catch (e) {
    print(e);
  }
  print(DateTime.now().millisecondsSinceEpoch > 1700000000000);
}
";

/// A seed fixes the numbers, a generator has one state, a clock runs.
#[test]
fn random_numbers_run_as_in_dart() {
    assert_flavored_output(
        "dart_random_numbers",
        "dart",
        RANDOM_NUMBERS,
        concat!(
            "200 200\n",
            "[1, 2, 3, 4, 5, 6]\n",
            "true\n",
            "true\n",
            "true\n",
            "0\n",
            "RangeError (max): Must be positive and <= 2^32: Not in inclusive range 1..4294967296: 0\n",
            "true\n",
        ),
    );
}
