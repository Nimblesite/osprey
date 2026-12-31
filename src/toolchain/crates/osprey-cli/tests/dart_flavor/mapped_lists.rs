//! Lists, sets and maps made by handing each item to a function, shown as Dart
//! shows them ([FLAVOR-DART-SHOW]): `people.map((p) => p.name)` printed
//! `["ann"]` for `(ann)`. The expected output is Dart SDK 3.14.3's (`dart run`).
use super::assert_flavored_output;

const BODIES: &str = r"
class Tool {
  final String name;
  final int uses;
  Tool(this.name, this.uses);
  Tool twin() => Tool(name, uses);
  String get loud => name.toUpperCase();
  String toString() => 'T$uses';
}

enum Hue { red, blue }

String nameOf(Tool tool) => tool.name;
int twice(int x) => x * 2;

void main() {
  final tools = [Tool('saw', 1), Tool('axe', 2)];
  print(tools.map((e) => e.name));
  print(tools.map((e) => e.uses).toList());
  print(tools.map((e) => e).toList());
  print(tools.map((e) => e.loud).toList());
  print(tools.map((e) => e.twin().name).toList());
  print(tools.map((e) => Tool(e.name, e.uses + 5)).toList());
  print(tools.map((e) => [e.name, e.loud]).toList());
  print(tools.map((e) => {e.name: e.uses}).toList());
  print(tools.map((e) => {e.name}).toList());
  print(tools.map((e) => e.uses > 1 ? e.name : 'none').toList());
  print(tools.map((e) => e.uses > 1 ? null : e.name).toList());
  print(tools.map((e) => switch (e.uses) { 1 => 'one', _ => 'many' }).toList());
  print(tools.where((e) => e.uses > 1).map((e) => e.name));
  print(tools.expand((e) => [e.name, e.name]).toList());
  print(tools.map((e) => tools.map((o) => o.uses + e.uses).toList()).toList());
  print(tools.map(nameOf));
  print([1, 2].map(twice).toList());
  print(['a'].map((s) => Hue.blue).toList());
  print(List.generate(3, (i) => 'v$i'));
  print(List.generate(2, (i) => Tool('t', i)));
  print([3, 1, 3].toSet().map((n) => n / 2));
}
";

const BODIES_PRINTS: &str = "\
(saw, axe)
[1, 2]
[T1, T2]
[SAW, AXE]
[saw, axe]
[T6, T7]
[[saw, SAW], [axe, AXE]]
[{saw: 1}, {axe: 2}]
[{saw}, {axe}]
[none, axe]
[saw, null]
[one, many]
(axe)
[saw, saw, axe, axe]
[[2, 3], [3, 4]]
(saw, axe)
[2, 4]
[Hue.blue]
[v0, v1, v2]
[T0, T1]
(1.5, 0.5)
";

const BLOCKS: &str = r"
class Tool {
  final String name;
  final int uses;
  Tool(this.name, this.uses);
  String toString() => 'T$uses';
}

void main() {
  final tools = [Tool('saw', 1), Tool('axe', 2)];
  print(tools.map((e) {
    final short = e.name;
    return short;
  }).toList());
  print(tools.map((e) {
    if (e.uses > 1) {
      return 'big';
    }
    return 'small';
  }).toList());
  print(tools.map((e) {
    var sum = 0;
    for (var i = 0; i < e.uses; i++) {
      sum += i;
    }
    return sum;
  }).toList());
  print(tools.map((e) {
    final a = e.uses, b = a + 1;
    return [a, b];
  }).toList());
  for (final e in tools) {
    print(tools.map((f) => '${e.name}${f.uses}').toList());
    print(tools.map((f) => e).toList());
  }
}
";

const BLOCKS_PRINTS: &str = "\
[saw, axe]
[small, big]
[0, 1]
[[1, 2], [2, 3]]
[saw1, saw2]
[T1, T1]
[axe1, axe2]
[T2, T2]
";

const OUTER: &str = r"
class Tool {
  final String name;
  final int uses;
  Tool(this.name, this.uses);
  String toString() => 'T$uses';
}

class Shed {
  final List<Tool> tools;
  Shed(this.tools);
  String mark(Tool tool) => 'm${tool.uses}';
  int size(int n) => n;
  void show() {
    print(tools.map(mark).toList());
    print(tools.map((tool) => mark(tool)).toList());
    String size(int n) => 's$n';
    print([1, 2].map(size).toList());
    print([1, 2].map((n) => size(n)).toList());
  }
}

void main() {
  final e = 5;
  final tools = [Tool('saw', 1)];
  print(tools.map((e) => e).toList());
  print([for (final e in tools) e]);
  print([for (final e in tools) e.name]);
  print({for (final e in tools) 'a': e});
  print({for (final e in tools) e.name: e.uses});
  print({for (final e in tools) e.name});
  print('$e');
  Shed([Tool('saw', 1), Tool('axe', 2)]).show();
}
";

const OUTER_PRINTS: &str = "\
[T1]
[T1]
[saw]
{a: T1}
{saw: 1}
{saw}
5
[m1, m2]
[m1, m2]
[s1, s2]
[s1, s2]
";

const MAPS: &str = r"
class Tool {
  final String name;
  final int uses;
  Tool(this.name, this.uses);
  String toString() => 'T$uses';
}

void main() {
  final kinds = {
    'cut': [Tool('saw', 1)]
  };
  print(kinds.map((k, v) => MapEntry(k, v.length)));
  print(kinds.entries.map((e) => e.key).toList());
  for (final e in kinds.entries) {
    print(e.value.map((t) => t.uses).toList());
    print('${e.value}');
  }
  print(kinds.values.map((v) => v.length));
  final counts = {'z': 4, 'x': 3};
  print(counts.map((k, v) => MapEntry(v, k)));
  print(Map.of(counts));
  print(Map.fromEntries(counts.entries));
  print(Map.fromEntries(['p', 'qq'].map((s) => MapEntry(s, s.length))));
  print({...counts, 'k': 1});
  print({if (counts.isEmpty) 'n': 1, ...counts});
  print({for (final e in counts.entries) e.value: e.key});
}
";

const MAPS_PRINTS: &str = "\
{cut: 1}
[cut]
[1]
[T1]
(1)
{4: z, 3: x}
{z: 4, x: 3}
{z: 4, x: 3}
{p: 1, qq: 2}
{z: 4, x: 3, k: 1}
{z: 4, x: 3}
{4: z, 3: x}
";

/// Functions of one expression, and functions handed over by name.
#[test]
fn items_made_by_an_expression_are_shown() {
    assert_flavored_output("dart_mapped_bodies", "dart", BODIES, BODIES_PRINTS);
}

/// Functions with a body: names of their own, several answers, loops.
#[test]
fn items_made_by_a_body_are_shown() {
    assert_flavored_output("dart_mapped_blocks", "dart", BLOCKS, BLOCKS_PRINTS);
}

/// A parameter hides an outer name of another type, and a local function
/// hides a method.
#[test]
fn a_parameter_hides_an_outer_name() {
    assert_flavored_output("dart_mapped_outer", "dart", OUTER, OUTER_PRINTS);
}

/// Maps made from the entries of others, and copies.
#[test]
fn maps_made_from_entries_are_shown() {
    assert_flavored_output("dart_mapped_maps", "dart", MAPS, MAPS_PRINTS);
}
