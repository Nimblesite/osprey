//! `Set.add` keeps one of each value ([FLAVOR-DART-COLLECTION-WRITES]).
use super::assert_flavored_output;

const SET_ADDS: &str = r"
enum Hue { red, green }

class Point {
  final int x;
  const Point(this.x);
  @override
  bool operator ==(Object other) => other is Point && other.x == x;
  @override
  int get hashCode => x;
}

class Seen {
  final Set<int> values = {};
  bool put(int value) => values.add(value);
}

void main() {
  final numbers = <int>{};
  print(numbers.add(1));
  print(numbers.add(1));
  numbers.add(2);
  numbers.add(2);
  print(numbers);
  numbers
    ..add(9)
    ..add(9)
    ..add(1);
  numbers.addAll([9, 10, 10]);
  print(numbers);
  var calls = 0;
  int next() => ++calls;
  numbers.add(next());
  numbers.add(next());
  numbers.add(next());
  print('$calls $numbers');
  final hues = <Hue>{};
  hues.add(Hue.red);
  hues.add(Hue.red);
  print('${hues.length} ${hues.add(Hue.green)}');
  final points = <Point>{};
  points.add(Point(1));
  points.add(Point(1));
  points.add(Point(2));
  print(points.length);
  final seen = Seen();
  print('${seen.put(1)} ${seen.put(1)}');
  seen.values.add(4);
  seen.values.add(4);
  print(seen.values);
  final groups = <String, Set<String>>{};
  (groups['a'] ??= {}).add('x');
  (groups['a'] ??= {}).add('x');
  groups['a']!.add('y');
  print(groups);
  final many = <int>{};
  for (var i = 0; i < 6000; i++) {
    many.add(i % 3000);
  }
  print(many.length);
}
";

/// Repeats are left out, and 6,000 adds take well under a second.
#[test]
fn set_adds_run_as_in_dart() {
    assert_flavored_output(
        "dart_set_adds",
        "dart",
        SET_ADDS,
        concat!(
            "true\n",
            "false\n",
            "{1, 2}\n",
            "{1, 2, 9, 10}\n",
            "3 {1, 2, 9, 10, 3}\n",
            "1 true\n",
            "2\n",
            "true false\n",
            "{1, 4}\n",
            "{a: {x, y}}\n",
            "3000\n",
        ),
    );
}
