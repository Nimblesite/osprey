//! `putIfAbsent` and `update` ([FLAVOR-DART-COLLECTION-WRITES]).
use super::assert_flavored_output;

const MAP_PUTS: &str = r"
int calls = 0;

List<int> make() {
  calls++;
  return [calls];
}

String key(String name) {
  print('key $name');
  return name;
}

class Index {
  final Map<String, List<int>> lists = {};
  void fill() {
    lists.putIfAbsent('a', make);
    lists.putIfAbsent('a', make);
    this.lists.putIfAbsent('b', () => make());
  }
}

void main() {
  final counts = <String, int?>{'none': null};
  counts.putIfAbsent('none', () => 4);
  counts.putIfAbsent('five', () => 5);
  counts.putIfAbsent('size', () {
    counts['extra'] = 1;
    return counts.length;
  });
  print('${counts['none']} ${counts['five']} ${counts['size']} ${counts.length}');
  final index = Index();
  index.fill();
  print('$calls ${index.lists['a']} ${index.lists['b']}');
  final nested = <String, Map<int, String>>{};
  nested.putIfAbsent('x', () => {});
  nested['x']!.putIfAbsent(1, () => 'one');
  nested['x']!.putIfAbsent(1, () => 'two');
  print(nested);
  nested.putIfAbsent(key('y'), () => {3: 'c'}).putIfAbsent(4, () => 'd');
  print(nested['y']!.length);
  index.lists.putIfAbsent(key('b'), make).add(9);
  print('$calls ${index.lists['b']}');
  Map<String, int>? missing;
  missing?.putIfAbsent('a', () => 1);
  print(missing);
  for (var i = 0; i < 4; i++) {
    counts.putIfAbsent('turn ${i % 2}', () => i);
  }
  print('${counts['turn 0']} ${counts['turn 1']}');
  try {
    index.lists.update('gone', (old) => old);
  } on ArgumentError catch (e) {
    print(e);
  }
}
";

/// The value is made only for a missing key, before the map is written.
#[test]
fn map_puts_run_as_in_dart() {
    assert_flavored_output(
        "dart_map_puts",
        "dart",
        MAP_PUTS,
        concat!(
            "null 5 3 4\n",
            "2 [1] [2]\n",
            "{x: {1: one}}\n",
            "key y\n",
            "2\n",
            "key b\n",
            "2 [2, 9]\n",
            "null\n",
            "0 1\n",
            "Invalid argument (key): Key not in map.: \"gone\"\n",
        ),
    );
}
