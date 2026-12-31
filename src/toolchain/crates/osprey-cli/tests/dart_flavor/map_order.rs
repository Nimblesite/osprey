//! The order a `Map` is walked in: the order its keys were first added (#784),
//! for its text, `keys`, `values`, `entries` and `forEach`. The expected output
//! is Dart SDK 3.14.3's (`dart run`, [FLAVOR-DART-CORE]).
use super::assert_flavored_output;

const ADDED: &str = r"
enum Hue { red, blue, green }
void main() {
  final m = {'b': 2, 'c': 3, 'd': 4, 'e': 5};
  m.forEach((k, v) => print('$k=$v'));
  print('$m ${m.keys} ${m.values} ${m.keys.first} ${m.entries.last.key}');
  m['c'] = 30;
  m.remove('b');
  m['b'] = 20;
  print(m);
  final numbers = <int, String>{};
  for (var i = 40; i > 0; i -= 3) {
    numbers[i] = 'v$i';
  }
  print(numbers);
  final hues = {Hue.green: 1, Hue.red: 2};
  hues[Hue.blue] = 3;
  hues[Hue.green] = 9;
  print(hues);
  final halves = {2.5: 'a', 1.5: 'b'};
  halves[0.5] = 'c';
  print(halves);
  print(<String?, int>{'z': 1, null: 2, 'a': 3});
}
";

const ADDED_PRINTS: &str = "\
b=2
c=3
d=4
e=5
{b: 2, c: 3, d: 4, e: 5} (b, c, d, e) (2, 3, 4, 5) b e
{c: 30, d: 4, e: 5, b: 20}
{40: v40, 37: v37, 34: v34, 31: v31, 28: v28, 25: v25, 22: v22, 19: v19, 16: v16, 13: v13, 10: v10, 7: v7, 4: v4, 1: v1}
{Hue.green: 9, Hue.red: 2, Hue.blue: 3}
{2.5: a, 1.5: b, 0.5: c}
{z: 1, null: 2, a: 3}
";

const BUILT: &str = r"
void main() {
  final a = {'z': 1, 'y': 2};
  final b = {'x': 3, 'z': 4};
  print({...a, ...b});
  a.addAll(b);
  print(a);
  a.removeWhere((k, v) => v == 2);
  a.update('x', (v) => v + 1);
  a.putIfAbsent('q', () => 0);
  a.putIfAbsent('z', () => 0);
  print(a);
  print(a.map((k, v) => MapEntry(v, k)));
  final words = 'the cat and the dog and the bird'.split(' ');
  final counts = <String, int>{};
  for (final word in words) {
    counts[word] = (counts[word] ?? 0) + 1;
  }
  print(counts);
  final lengths = <int, List<String>>{};
  for (final word in counts.keys) {
    lengths.putIfAbsent(word.length, () => []).add(word);
  }
  print(lengths);
  print({for (final word in words) word: word.length});
  final deep = {
    'k': {'z': 1, 'a': 2}
  };
  deep['k']!['m'] = 3;
  print(deep);
  var steps = '';
  for (final entry in counts.entries) {
    steps += '${entry.key}${entry.value} ';
  }
  print(steps);
}
";

const BUILT_PRINTS: &str = "\
{z: 4, y: 2, x: 3}
{z: 4, y: 2, x: 3}
{z: 4, x: 4, q: 0}
{4: x, 0: q}
{the: 3, cat: 1, and: 2, dog: 1, bird: 1}
{3: [the, cat, and, dog], 4: [bird]}
{the: 3, cat: 3, and: 3, dog: 3, bird: 4}
{k: {z: 1, a: 2, m: 3}}
the3 cat1 and2 dog1 bird1 
";

/// Text, whole number, enum, `double` and nullable keys: a new value leaves a
/// key in its place, and one that is removed and added again comes last.
#[test]
fn keys_come_in_the_order_they_were_added() {
    assert_flavored_output("dart_map_order_added", "dart", ADDED, ADDED_PRINTS);
}

/// Spreads, merges, counting, grouping and maps in a map.
#[test]
fn maps_built_from_others_keep_the_order() {
    assert_flavored_output("dart_map_order_built", "dart", BUILT, BUILT_PRINTS);
}
