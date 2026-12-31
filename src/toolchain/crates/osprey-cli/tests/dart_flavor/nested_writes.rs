//! Writes to a collection that is read out of another one, through `.last`,
//! `.first` or `?.`, wherever they are written
//! ([FLAVOR-DART-COLLECTION-WRITES], [FLAVOR-DART-IMPERATIVE]). The expected
//! output is what Dart SDK 3.14.3 (`dart run`) prints for the same program.
use super::assert_flavored_output;

const ENDS: &str = r"
class Table {
  List<List<int>> rows = [[]];
  void put(int v) { if (v > 1) { rows.last.add(v); } }
}

class Pair { List<int> first = [1]; List<int> last = [2]; }

var held = [[1], [2]];
void hold(int v) { if (v > 0) held.last.add(v); }

void main() {
  var r = [[3, 1], [9, 2]];
  if (r.length > 1) { r.last.add(9); r.first[0] = 5; r.last.sort(); }
  print(r);
  for (var i = 0; i < 3; i++) { r.last.add(i); }
  while (r.first.length < 4) { r.first..add(0)..sort(); }
  print(r);
  switch (r.length) { case 2: r.last.clear(); default: r.first.clear(); }
  try { r.last.add(4); throw Exception('x'); } catch (e) { r.first.removeLast(); }
  print(r);
  if (r.first.removeLast() == 1) { print(r.first); }
  void go() { r.last.insert(0, 7); }
  go();
  go();
  print(r);

  final groups = <List<int>>[];
  for (final v in [1, 1, 2, 2, 2, 3]) {
    if (groups.isEmpty || groups.last.first != v) { groups.add([]); }
    groups.last.add(v);
  }
  print(groups);

  var deep = [[[1]], [[2]]];
  if (deep.isNotEmpty) { deep.last.last.add(3); deep.first.last[0] = 9; }
  print(deep);
  final table = Table();
  table.put(1);
  table.put(2);
  table.put(3);
  print(table.rows);
  hold(1);
  hold(0);
  print(held);

  final pair = Pair();
  if (pair.first.length == 1) { pair.last.add(3); pair.first.add(4); }
  print('${pair.first} ${pair.last}');
}
";

const PERHAPS: &str = r"
class Box {
  List<int> xs = [];
  List<int>? spare;
  Box? next;
  void put(int v) => spare?.add(v);
}

Box? shown;
Set<String>? seen;
List<int>? sizes = [0];
void note(String s) { if (seen?.add(s) ?? false) { sizes?.add(s.length); } }

void main() {
  List<List<int>>? rows = [[1], [2]];
  rows?.last.add(3);
  void go(int v) { rows?.last.add(v); }
  for (final v in [5, 6]) { go(v); rows?.first.insert(0, v); }
  print(rows);
  print(rows?.last.removeLast());
  while ((rows?.last.length ?? 0) > 1) { rows?.last.removeLast(); }
  print(rows);

  List<int>? xs = [3, 1, 2];
  final kept = xs?.length;
  xs?.sort();
  final add = () => xs?.add(8);
  add();
  print([xs?.removeAt(0), xs?.length, kept]);
  var sum = 0;
  do { sum += xs?.removeLast() ?? 0; } while ((xs?.length ?? 0) > 0);
  print('$sum $xs');

  final m = {'a': {'b': [1]}};
  m['a']?['b']?.add(2);
  m['a']?['c']?.add(3);
  m['z']?['b']?.add(4);
  if (m.isNotEmpty) { m['a']?['b']?.add(5); }
  print(m);
  print(m['a']?['b']?.removeLast());
  print(m['z']?['b']?.removeLast());
  print(m);

  shown?.xs.add(1);
  shown = Box();
  for (var i = 0; i < 2; i++) { shown?.xs.add(i); }
  print(shown?.xs);
  final box = Box();
  box.put(1);
  box.spare = [5];
  box.put(2);
  box.next = Box();
  box.next?.xs.add(3);
  box.next?.spare?.add(4);
  print('${box.spare} ${box.next?.xs} ${box.next?.spare}');

  note('x');
  seen = {'a'};
  note('a');
  note('bcd');
  print('$seen $sizes');
}
";

#[test]
fn a_write_to_the_first_or_last_item_is_kept() {
    assert_flavored_output(
        "dart_writes_to_ends",
        "dart",
        ENDS,
        "[[5, 1], [2, 9, 9]]\n[[0, 0, 1, 5], [2, 9, 9, 0, 1, 2]]\n[[0, 0, 1], [4]]\n\
         [0, 0]\n[[0, 0], [7, 7, 4]]\n[[1, 1], [2, 2, 2], [3]]\n[[[9]], [[2, 3]]]\n[[2, 3]]\n\
         [[1], [2, 1]]\n[1, 4] [2, 3]\n",
    );
}

#[test]
fn a_write_after_a_null_check_is_kept() {
    assert_flavored_output(
        "dart_writes_perhaps",
        "dart",
        PERHAPS,
        "[[6, 5, 1], [2, 3, 5, 6]]\n6\n[[6, 5, 1], [2]]\n[1, 3, 3]\n13 []\n\
         {a: {b: [1, 2, 5]}}\n5\nnull\n{a: {b: [1, 2]}}\n[0, 1]\n[5, 2] [3] null\n\
         {a, bcd} [0, 3]\n",
    );
}
