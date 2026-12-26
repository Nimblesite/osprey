//! In-place methods of a `List`, `Set` or `Map`, wherever it is held
//! ([FLAVOR-DART-COLLECTION-WRITES], #901).
use super::assert_flavored_output;

const LIST_METHODS: &str = r"
void main() {
  final xs = <int>[3, 1, 2];
  xs.insert(0, 7);
  xs.insertAll(1, [8, 9]);
  print(xs);
  print('${xs.removeAt(1)} ${xs.removeLast()} $xs');
  print('${xs.remove(9)} ${xs.remove(100)} $xs');
  xs.addAll([4, 4, 5]);
  xs.removeWhere((x) => x == 4);
  print(xs);
  xs.retainWhere((x) => x > 1);
  print(xs);
  xs.setAll(0, [6, 6]);
  xs.fillRange(1, 2, 0);
  print(xs);
  xs.setRange(0, 2, [1, 2]);
  xs.replaceRange(0, 1, [9, 8, 7]);
  xs.removeRange(1, 2);
  print(xs);
  xs.first = 10;
  xs.last = 20;
  xs[1] += 5;
  xs[2]++;
  print(xs);
  xs.sort();
  print(xs);
  xs.sort((a, b) => b - a);
  print(xs);
  xs.clear();
  print('$xs ${xs.isEmpty}');
}
";

/// Every in-place method of a list, on a local.
#[test]
fn list_methods_run_as_in_dart() {
    assert_flavored_output(
        "dart_list_methods",
        "dart",
        LIST_METHODS,
        concat!(
            "[7, 8, 9, 3, 1, 2]\n",
            "8 2 [7, 9, 3, 1]\n",
            "true false [7, 3, 1]\n",
            "[7, 3, 1, 5]\n",
            "[7, 3, 5]\n",
            "[6, 0, 5]\n",
            "[9, 7, 2, 5]\n",
            "[10, 12, 3, 20]\n",
            "[3, 10, 12, 20]\n",
            "[20, 12, 10, 3]\n",
            "[] true\n",
        ),
    );
}

const LIST_PLACES: &str = r"
class Shelf {
  List<int> items = [5, 3];
  final List<List<int>> rows = [[1], [2, 2]];
  static List<int> shared = [9];
  List<int>? spare;
  void tidy() {
    items.sort();
    items.insert(0, 1);
    this.items.removeLast();
    rows[1].removeAt(0);
    rows.last.add(8);
  }
}

class Room {
  final Shelf shelf = Shelf();
}

var top = <int>[4, 2];

void main() {
  final shelf = Shelf();
  shelf.tidy();
  print('${shelf.items} ${shelf.rows}');
  shelf.items.insert(1, 6);
  shelf.rows[0].insertAll(0, [7, 7]);
  shelf.spare?.add(1);
  print('${shelf.items} ${shelf.rows} ${shelf.spare}');
  shelf.spare = [2];
  shelf.spare?.insert(0, 1);
  shelf.spare!.add(3);
  print(shelf.spare);
  Shelf.shared.insert(0, 8);
  Shelf.shared.sort((a, b) => b - a);
  print(Shelf.shared);
  top.sort();
  top.insert(1, 3);
  print('$top ${top.removeLast()} $top');
  final room = Room();
  room.shelf.items.removeWhere((x) => x > 4);
  room.shelf.rows[0][0] += 9;
  print('${room.shelf.items} ${room.shelf.rows}');
  final grid = [[3, 1], [2]];
  grid[0].sort();
  grid[1].insert(0, 9);
  grid.removeAt(1);
  print(grid);
  final by = <String, List<int>>{};
  by.putIfAbsent('a', () => []).add(1);
  (by['b'] ??= []).insert(0, 2);
  by['a']!.addAll([3, 0]);
  by['a']?.sort();
  by['none']?.add(1);
  print('${by['a']} ${by['b']} ${by.length}');
  var tally = 0;
  void push(int n) {
    top.add(n);
    grid[0].insert(0, n);
    tally += grid[0].length;
  }
  push(5);
  push(6);
  print('$top $grid $tally');
}
";

/// A write to a field, a static, a top-level variable, an element, an entry
/// or a local a closure writes lands where the list is.
#[test]
fn list_places_run_as_in_dart() {
    assert_flavored_output(
        "dart_list_places",
        "dart",
        LIST_PLACES,
        concat!(
            "[1, 3] [[1], [2, 8]]\n",
            "[1, 6, 3] [[7, 7, 1], [2, 8]] null\n",
            "[1, 2, 3]\n",
            "[9, 8]\n",
            "[2, 3] 4 [2, 3]\n",
            "[3] [[10], [2, 2]]\n",
            "[[1, 3]]\n",
            "[0, 1, 3] [2] 2\n",
            "[2, 3, 5, 6] [[6, 5, 1, 3]] 7\n",
        ),
    );
}

const LIST_VALUES: &str = r"
List<int> fresh() => [2, 1];

class Pair {
  List<int> left = [1];
  List<int> right = [2];
}

int pop(List<int> xs) => xs.isEmpty ? -1 : xs.first;

void main() {
  final a = [3, 1];
  final sorted = a.toList()..sort();
  print('$a $sorted');
  final List<int> built = []
    ..add(4)
    ..addAll([2, 9])
    ..removeAt(0)
    ..sort((x, y) => y - x);
  print(built);
  print(fresh()..insert(0, 7));
  final p = Pair()
    ..left.add(5)
    ..right.insert(0, 6);
  print('${p.left} ${p.right}');
  p
    ..left.removeLast()
    ..right.sort();
  print('${p.left} ${p.right}');
  final queue = [1, 2, 3];
  var sum = 0;
  while (queue.isNotEmpty) {
    sum = sum * 10 + queue.removeAt(0);
  }
  print('$sum ${pop(queue)}');
  final stack = [1];
  stack.add(stack.length);
  stack.add(stack.removeLast() + 5);
  print(stack);
  if (stack.remove(1) && !stack.remove(1)) print('gone $stack');
  final names = 'cab'.split('')..sort();
  print('${names.join()} ${''.split('').length} ${'a,b'.split(',')}');
}
";

/// Cascades on new and held lists, and writes whose answer is used.
#[test]
fn list_values_run_as_in_dart() {
    assert_flavored_output(
        "dart_list_values",
        "dart",
        LIST_VALUES,
        concat!(
            "[3, 1] [1, 3]\n",
            "[9, 2]\n",
            "[7, 2, 1]\n",
            "[1, 5] [6, 2]\n",
            "[1] [2, 6]\n",
            "123 -1\n",
            "[1, 6]\n",
            "gone [6]\n",
            "abc 0 [a, b]\n",
        ),
    );
}

const SET_METHODS: &str = r"
class Tags {
  final Set<String> all = {'x'};
  bool tag(String name) => all.add(name);
}

void main() {
  final s = <int>{3, 1, 3};
  print('${s.add(1)} ${s.add(4)} $s');
  print('${s.remove(3)} ${s.remove(3)} $s');
  s.addAll([4, 5, 5, 6]);
  s.removeAll([1]);
  print(s);
  s.retainAll({4, 6, 7});
  print(s);
  s.addAll({8, 9});
  s.removeWhere((x) => x > 8);
  s.retainWhere((x) => x.isEven);
  print('$s ${s.length}');
  if (s.add(1)) print('new');
  if (!s.add(1)) print('old');
  s.clear();
  print('${s.isEmpty}');
  final tags = Tags();
  print('${tags.tag('y')} ${tags.tag('x')} ${tags.all}');
  tags.all.remove('x');
  print(tags.all.length);
  final groups = <String, Set<int>>{};
  groups.putIfAbsent('a', () => <int>{}).add(2);
  (groups['a'] ??= {}).add(2);
  groups['a']!.add(3);
  print(groups);
  final u = <int>{}
    ..add(2)
    ..add(2);
  print('$u ${{1, 2}.union(u)} ${{1, 2}.difference(u)}');
}
";

/// `add` and `remove` answer whether they changed the set.
#[test]
fn set_methods_run_as_in_dart() {
    assert_flavored_output(
        "dart_set_methods",
        "dart",
        SET_METHODS,
        concat!(
            "false true {3, 1, 4}\n",
            "true false {1, 4}\n",
            "{4, 5, 6}\n",
            "{4, 6}\n",
            "{4, 6, 8} 3\n",
            "new\n",
            "old\n",
            "true\n",
            "true false {x, y}\n",
            "1\n",
            "{a: {2, 3}}\n",
            "{2} {1, 2} {1}\n",
        ),
    );
}

const MAP_METHODS: &str = r"
class Store {
  final Map<String, int> counts = {};
  Map<int, List<String>> names = {1: ['a']};
  void hit(String key) {
    counts[key] = (counts[key] ?? 0) + 1;
  }
}

void main() {
  final m = <String, int>{'a': 1};
  m['b'] = 2;
  m.addAll({'c': 3, 'a': 9});
  print('${m['a']} ${m['b']} ${m['c']} ${m.length}');
  print('${m.remove('b')} ${m.remove('b')} ${m.length}');
  print('${m.putIfAbsent('a', () => 0)} ${m.putIfAbsent('d', () => 4)}');
  print('${m.update('a', (v) => v + 1)} ${m.update('e', (v) => v, ifAbsent: () => 5)}');
  m.updateAll((k, v) => v * 10);
  print('${m['a']} ${m['d']} ${m['e']}');
  m.removeWhere((k, v) => v > 45);
  print('${m.length} ${m.containsKey('e')} ${m['d']}');
  m.addEntries([MapEntry('z', 7)]);
  m['z'] = m['z']! + 1;
  m['y'] ??= 6;
  m['y'] ??= 7;
  print('${m['z']} ${m['y']}');
  final store = Store();
  for (final word in ['on', 'off', 'on']) {
    store.hit(word);
  }
  store.names[1]!.add('b');
  store.names.putIfAbsent(2, () => []).add('c');
  print('${store.counts['on']} ${store.counts['off']} ${store.names[1]} ${store.names[2]}');
  m.clear();
  print(m.isEmpty);
}
";

/// Every in-place method of a map.
#[test]
fn map_methods_run_as_in_dart() {
    assert_flavored_output(
        "dart_map_methods",
        "dart",
        MAP_METHODS,
        concat!(
            "9 2 3 3\n",
            "2 null 2\n",
            "9 4\n",
            "10 5\n",
            "100 40 50\n",
            "2 false 40\n",
            "8 6\n",
            "2 1 [a, b] [c]\n",
            "true\n",
        ),
    );
}
