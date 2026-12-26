//! A map literal whose values are of different types
//! ([FLAVOR-DART-MAP-ELEMENTS], #918).
use super::assert_flavored_output;

/// A value of each type, and what `print` shows for it.
const VALUES: [(&str, &str); 6] = [
    ("1", "1"),
    ("2.5", "2.5"),
    ("true", "true"),
    ("'t'", "t"),
    ("[3]", "[3]"),
    ("null", "null"),
];

/// Every pair of value types in a map declared with `declared`: each value is
/// read, and then replaced by the other one.
fn assert_pairs(name: &str, declared: &str) {
    let pairs: Vec<_> = VALUES
        .iter()
        .flat_map(|first| VALUES.iter().map(move |second| (first, second)))
        .enumerate()
        .collect();
    let functions = pairs.iter().map(|(at, ((first, _), (second, _)))| {
        format!(
            "void pair{at}() {{ {declared} m = {{'a': {first}, 'b': {second}}};
  print(m['a']); print(m['b']); print(m);
  m['a'] = {second}; m['b'] = {first}; print(m['a']); print(m); }}\n"
        )
    });
    let calls = (0..pairs.len()).map(|at| format!("pair{at}(); "));
    let source = format!(
        "{}void main() {{ {}}}\n",
        functions.collect::<String>(),
        calls.collect::<String>()
    );
    let expected = pairs.iter().map(|(_, ((_, first), (_, second)))| {
        format!(
            "{first}\n{second}\n{{a: {first}, b: {second}}}\n{second}\n{{a: {second}, b: {first}}}\n"
        )
    });
    assert_flavored_output(
        &format!("dart_mixed_map_{name}"),
        "dart",
        &source,
        &expected.collect::<String>(),
    );
}

#[test]
fn an_inferred_map_holds_every_pair_of_value_types() {
    assert_pairs("inferred", "final");
}

#[test]
fn a_dynamic_map_holds_every_pair_of_value_types() {
    assert_pairs("dynamic", "Map<String, dynamic>");
}

#[test]
fn an_object_map_holds_every_pair_of_value_types() {
    assert_pairs("object", "Map<String, Object?>");
}

const OBJECTS: &str = r"
class Own { final int n; Own(this.n); String toString() => 'own$n'; }
void main() {
  final m = {'one': 1, 'own': Own(2), 'map': {'k': 3}, 'none': null, 'text': 't'};
  print('${m['one']} ${m['none']} ${m['text']} ${m.length} ${m.keys.toList()}');
  final own = m['own'] as Own; print('$own ${own.n}'); print(m['own'] is Own);
  final map = m['map'] as Map<String, int>; print('$map ${map['k']}');
  m['one'] = Own(4); m['own'] = {'j': 5}; m['map'] = 6;
  print('${(m['one'] as Own).n} ${(m['own'] as Map<String, int>)['j']} ${m['map']}');
}
";

/// An object and a map stand beside values of other types too, and a cast
/// gives them back.
#[test]
fn a_mixed_map_holds_objects_and_maps() {
    assert_flavored_output(
        "dart_mixed_map_objects",
        "dart",
        OBJECTS,
        "1 null t 5 [one, own, map, none, text]\nown2 2\ntrue\n{k: 3} 3\n4 5 6\n",
    );
}

const NULLS: &str = r"
int? number(bool there) => there ? 5 : null;
String? word(bool there) => there ? 'w' : null;
void main() {
  final Map<String, dynamic> m = {'a': number(true), 'b': number(false), 'c': word(true), 'd': word(false)};
  print('$m ${m['a'] == null} ${m['b'] == null} ${m['c'] == null} ${m['d'] == null}');
  print('${m['b'] ?? 'none'} ${m['a'] ?? 'none'} ${m['d'] ?? 1.5} ${m['z'] ?? 'gone'}');
  m['a'] = null; m['b'] = 7; m['b'] ??= 8; m['a'] ??= 9; m['z'] ??= null;
  print('$m ${m.containsKey('z')} ${m['z'] == null}');
  final Map<String, int?> n = {'a': 1, 'b': null}; final a = n['a'];
  print('$n ${n['b'] == null} ${n['b'] ?? 7} ${a == null} ${n['z']} ${n['a']! + 1}');
  final Map<int, Object?> o = {1: null, 2: 'b', if (m.isNotEmpty) 3: null, for (var i = 4; i < 6; i++) i: i.isEven ? i : null};
  print('$o ${o[4]} ${o[5] == null}');
  print({...m, 'y': null, 'x': 2}); print({...n, 'y': null}); print({...o, 6: 1.5, 7: null});
}
";

/// A `null` a map holds reads as one: `m[k]` is `null` for it, as it is for a
/// key that is not there.
#[test]
fn a_null_in_a_map_reads_as_null() {
    assert_flavored_output(
        "dart_mixed_map_nulls",
        "dart",
        NULLS,
        "{a: 5, b: null, c: w, d: null} false true false true\n\
         none 5 1.5 gone\n\
         {a: 9, b: 7, c: w, d: null, z: null} true true\n\
         {a: 1, b: null} true 7 false null 2\n\
         {1: null, 2: b, 3: null, 4: 4, 5: null} 4 true\n\
         {a: 9, b: 7, c: w, d: null, z: null, y: null, x: 2}\n\
         {a: 1, b: null, y: null}\n\
         {1: null, 2: b, 3: null, 4: 4, 5: null, 6: 1.5, 7: null}\n",
    );
}

const UNTYPED: &str = r"
String name(dynamic of) => of['name'] as String;
void main() {
  dynamic j = {'a': 1}; print('${j['a']} ${j['z']}');
  j = {'a': 'x'}; print(j['a']); j = {'a': 1.5}; print(j['a']); j = {'a': true}; print(j['a']);
  j = {'a': 2, 'b': null}; print('${j['a']} ${j['b']} ${j['b'] ?? 'none'}');
  j = {'a': 'y', 'b': null}; print('${j['a']} ${j['b'] == null}');
  j = {'a': 3, 'b': 'z', 'c': null}; print('${j['a']} ${j['b']} ${j['c'] == null}');
  final Map<String, dynamic> m = {'a': {'k': 4}, 'b': 5, 'c': {'k': 'v', 'j': 6}};
  print('${m['a']['k']} ${m['c']['k']} ${m['a']['z'] == null}');
  final v = m['c']['j']; if (v is int) print(v + 1);
  print('${name({'name': 'x', 'n': 1})} ${name({'name': 'y'})}');
  try { print(m['none']['k']); } catch (e) { print('caught'); }
}
";

/// A map in an `Object` or a `dynamic` is read by the type the run finds. The
/// lookup answered `null` for all but one type of map.
#[test]
fn a_map_of_no_known_type_answers_its_values() {
    assert_flavored_output(
        "dart_untyped_map",
        "dart",
        UNTYPED,
        "1 null\nx\n1.5\ntrue\n2 null none\ny true\n3 z true\n4 v true\n7\nx y\ncaught\n",
    );
}
