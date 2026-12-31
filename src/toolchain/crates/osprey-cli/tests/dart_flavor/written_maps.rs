//! An empty map keeps the type written for it: what `putIfAbsent` and `update`
//! answered printed as `<handle>` ([FLAVOR-DART-COLLECTION-WRITES]). The expected
//! output is Dart SDK 3.14.3's (`dart run`).
use super::assert_flavored_output;

const MAPS: &str = r"
enum Kind { odd, even }

Map<String, List<int>> made() => <String, List<int>>{};

class Index {
  final Map<int, List<String>> byLength = {};
  void add(String word) {
    byLength.putIfAbsent(word.length, () => []).add(word);
  }
}

void main() {
  final m = <String, List<int>>{};
  print(m.putIfAbsent('a', () => [1, 2]));
  print('${m.putIfAbsent('b', () => [3])}');
  final kept = m.putIfAbsent('a', () => [4]);
  print(kept);
  print(m.update('a', (v) => [...v, 9]));
  print(m['c'] ?? [4]);
  print(m);
  final n = <String, int>{};
  print(n.putIfAbsent('x', () => 5));
  print(n.update('x', (v) => v + 1));
  print(n.update('y', (v) => v + 1, ifAbsent: () => 7));
  print(n);
  final s = <String, String>{};
  print([s.putIfAbsent('y', () => 'r'), s['z'] ?? 'none']);
  final k = <Kind, double>{};
  print(k.putIfAbsent(Kind.even, () => 2.0));
  print(k);
  Map<int, bool> written = {};
  print(written.putIfAbsent(3, () => true));
  final fresh = made();
  print(fresh.putIfAbsent('q', () => [8]));
  final index = Index();
  for (final word in ['to', 'be', 'not']) {
    index.add(word);
  }
  print(index.byLength);
  print(index.byLength[2] ?? <String>[]);
}
";

const MAPS_PRINTS: &str = "\
[1, 2]
[3]
[1, 2]
[1, 2, 9]
[4]
{a: [1, 2, 9], b: [3]}
5
6
7
{x: 6, y: 7}
[r, none]
2.0
{Kind.even: 2.0}
true
[8]
{2: [to, be], 3: [not]}
[to, be]
";

/// Lists, numbers, texts and booleans put in maps that started empty, from
/// a literal, a type and a call, and in a field.
#[test]
fn an_empty_map_keeps_its_written_type() {
    assert_flavored_output("dart_written_maps", "dart", MAPS, MAPS_PRINTS);
}
