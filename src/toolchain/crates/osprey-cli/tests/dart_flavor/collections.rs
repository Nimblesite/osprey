//! Dart collection views. `List<T>.asMap()` is `Map<int, T>` keyed by `0..n-1`
//! (#733): desugared onto the core library's index-keyed `mapSet` walk, never
//! a new AST node ([FLAVOR-DART-TYPES]).

use super::assert_flavored_output;

/// The Dart SDK's output for [`AS_MAP`] (`dart run`, Dart 3). Every assertion
/// is iteration-order independent: a Dart map iterates in insertion order,
/// while this flavor's maps iterate in hash order (a pre-existing gap of every
/// Dart `Map` here, not of `asMap`), so keys and values are characterised by
/// `length`, `contains` and a `where` that must keep every element.
const AS_MAP_DART_OUTPUT: &str = "2\n2\n\
7 8 9 null\n\
true false true false\n\
2 false true\n\
2 true true false\n\
2\n\
true\n\
2 true true false\n\
one:1=8\n\
2\n\
3 b C\n\
last:2=c\n\
2\n\
0 true 0 true\n\
2\n\
40 0 78 null\n\
40 true false\n\
40\n\
40\n\
end:39=>78\n\
42\n\
direct:0:7\n\
8 2 false\n";

const AS_MAP: &str = r"
int visits = 0;

class Box {
  final int v;
  Box(this.v);
}

void main() {
  print([7, 8].asMap().length);
  print([7, 8].map((x) => x + 1).toList().length);
  final m = [7, 8].asMap();
  print('${m[0]} ${m[1]} ${m[1]! + 1} ${m[5]}');
  print('${m.containsKey(1)} ${m.containsKey(2)} ${m.containsValue(8)} ${m.containsValue(9)}');
  print('${m.length} ${m.isEmpty} ${m.isNotEmpty}');
  print('${m.keys.length} ${m.keys.contains(0)} ${m.keys.contains(1)} ${m.keys.contains(2)}');
  print(m.keys.where((k) => k >= 0 && k <= 1).length);
  print(m.keys.every((k) => k < 2));
  print('${m.values.length} ${m.values.contains(7)} ${m.values.contains(8)} ${m.values.contains(9)}');
  m.forEach((i, v) {
    visits++;
    if (i == 1) print('one:$i=$v');
  });
  print(visits);
  final words = <String>['a', 'b', 'c'].asMap();
  print('${words.length} ${words[1]} ${words[2]!.toUpperCase()}');
  words.forEach((i, w) {
    if (i == 2) print('last:$i=$w');
  });
  final boxes = <Box>[Box(1), Box(2)].asMap();
  print(boxes[1]!.v);
  final none = <int>[].asMap();
  print('${none.length} ${none.isEmpty} ${none.keys.length} ${none.values.isEmpty}');
  none.forEach((i, v) {
    visits++;
  });
  print(visits);
  final List<int> tones = List<int>.generate(40, (i) => i * 2);
  final big = tones.asMap();
  print('${big.length} ${big[0]} ${big[39]} ${big[40]}');
  print('${big.keys.length} ${big.keys.contains(39)} ${big.keys.contains(40)}');
  print(big.keys.where((k) => k >= 0 && k < 40).length);
  print(big.values.where((v) => v % 2 == 0 && v < 80).length);
  big.forEach((i, v) {
    visits++;
    if (i == 39) print('end:$i=>$v');
  });
  print(visits);
  [7, 8].asMap().forEach((i, v) {
    if (i == 0) print('direct:$i:$v');
  });
  print('${[7, 8].asMap()[1]} ${[7, 8].asMap().keys.length} ${[7, 8].asMap().isEmpty}');
}
";

/// #733: `[7, 8].asMap()` is a `Map<int, int>` with `length`, `[]` by index,
/// `containsKey`/`containsValue`, `keys` as ints, `values`, and a `forEach`
/// whose key is an `int`; the same for `List<String>`, a list of objects, an
/// empty list and 40 elements, under GC and ARC.
#[test]
fn list_as_map_keys_every_element_by_its_index() {
    assert_flavored_output("dart_list_as_map", "dart", AS_MAP, AS_MAP_DART_OUTPUT);
}
