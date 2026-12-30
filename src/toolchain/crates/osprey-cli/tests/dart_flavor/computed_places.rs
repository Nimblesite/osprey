//! A change made through a computed index or key works it out once
//! ([FLAVOR-DART-COLLECTION-WRITES]): `rows[i++].cells.add(5)` ran `i++` twice,
//! and `rows[next()].last.add(7)` was lost. The expected output is Dart SDK 3.14.3's (`dart run`).
use super::effect_execution::assert_flavored_output;

const COMPUTED: &str = r"
class Row {
  List<int> cells = [0];
}
int calls = 0;
int next() => calls++;
void main() {
  final rows = [Row(), Row()];
  var i = 0;
  rows[i++].cells.add(5);
  rows[i++].cells[0] = 6;
  print('${rows[0].cells} ${rows[1].cells} $i');
  final table = [
    [
      [1]
    ],
    [
      [2]
    ]
  ];
  table[next()].last.add(7);
  table[next()].first[0] = 9;
  print('$table $calls');
  for (var k = 0; k < 2; k++) {
    table[k].last.add(k);
  }
  print(table[1].last.removeLast());
  print(table);
  final named = {
    'a': [
      [1]
    ]
  };
  for (final name in ['A', 'a']) {
    named[name.toLowerCase()]!.last.add(3);
    named[name.toLowerCase()]?.first.add(4);
  }
  print(named);
}
";

const COMPUTED_PRINTS: &str = "\
[0, 5] [6] 2
[[[1, 7]], [[9]]] 2
1
[[[1, 7, 0]], [[9]]]
{a: [[1, 3, 4, 3, 4]]}
";

const GUARDED: &str = r"
class Row {
  List<int> cells = [0];
}
void main() {
  var calls = 0;
  int next() => calls++;
  final m = {
    0: [1],
    1: [2]
  };
  m[next()]?.add(6);
  print('$m $calls');
  final last = m[next()]?.removeLast();
  print('$last $m $calls');
  m[next()]?.add(7);
  print('$m $calls');
  var step = 0;
  m[step++]?.add(8);
  print('$m $step');
  final rows = {'a': Row()};
  String key() {
    calls++;
    return 'a';
  }
  rows[key()]!.cells.add(5);
  rows[key()]?.cells.add(6);
  print('${rows['a']!.cells} $calls');
}
";

const GUARDED_PRINTS: &str = "\
{0: [1, 6], 1: [2]} 1
2 {0: [1, 6], 1: []} 2
{0: [1, 6], 1: []} 3
{0: [1, 6, 8], 1: []} 1
[0, 5, 6] 5
";

/// The index runs once, and the change stays in the collection.
#[test]
fn a_computed_index_runs_once() {
    assert_flavored_output("dart_place_computed", "dart", COMPUTED, COMPUTED_PRINTS);
}

/// So does a key before `?.`, whether or not the map has it.
#[test]
fn a_computed_key_before_a_null_check_runs_once() {
    assert_flavored_output("dart_place_guarded", "dart", GUARDED, GUARDED_PRINTS);
}
