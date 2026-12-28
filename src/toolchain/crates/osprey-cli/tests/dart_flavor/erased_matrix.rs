//! Every type test of an erased value against every kind of value it can meet
//! ([FLAVOR-DART-RUNTIME-TYPE], [TYPE-ANY-REIFIED], [TYPE-ANY-FAMILY]).
//!
//! `HOLDS` is written by hand from Dart's subtyping rules: a type argument is
//! covariant, `int` and `double` are the two `num`s, `T` is a `T?`, a class is
//! its superclass, and every type is a `dynamic` and an `Object?`.
use super::effect_execution::assert_flavored_output;
use std::fmt::Write;

const DECLARATIONS: &str = "class A { final int x; const A(this.x); }
class B { final int x; const B(this.x); }
abstract class Shape { int area(); }
class Sq extends Shape { final int s; Sq(this.s); int area() => s * s; }
class Big extends Sq { Big(int s) : super(s); int area() => s * 10; }
int twice(int x) => x * 2;
Object box(Object o) => o;
int? maybe(int x) => x > 0 ? x : null;
";

const LOCALS: &str = "  final List<num> mixed = [1.5, 2.5];
  final List<int?> holes = [maybe(1), maybe(0)];
  final List<Object> things = [box(1), box('a')];
  final List<List<int>> rows = [[1], []];
  final List<Shape> shapes = [Sq(1), Big(2)];
";

/// A name for each value, and the Dart expression that makes it.
const VALUES: [(&str, &str); 28] = [
    ("one", "1"),
    ("half", "1.5"),
    ("text", "'a'"),
    ("yes", "true"),
    ("none", "null"),
    ("fn", "twice"),
    ("noInts", "<int>[]"),
    ("noDoubles", "<double>[]"),
    ("noTexts", "<String>[]"),
    ("ints", "[1, 2]"),
    ("doubles", "[1.5]"),
    ("texts", "['a']"),
    ("mixed", "mixed"),
    ("holes", "holes"),
    ("things", "things"),
    ("rows", "rows"),
    ("deep", "[[[1]]]"),
    ("textRows", "[['a']]"),
    ("noMap", "<String, int>{}"),
    ("ages", "{'a': 1}"),
    ("prices", "{'a': 1.5}"),
    ("names", "{'a': 'b'}"),
    ("table", "{'a': [1]}"),
    ("squares", "[Sq(1)]"),
    ("bigs", "[Big(1)]"),
    ("shapes", "shapes"),
    ("plains", "[A(1)]"),
    ("others", "[B(1)]"),
];

const LISTS: &str = "noInts noDoubles noTexts ints doubles texts mixed holes things rows deep textRows squares bigs shapes plains others";
const MAPS: &str = "noMap ages prices names table";

/// Each tested type, and the values that are one. Every other value is not.
const HOLDS: [(&str, &str); 32] = [
    ("int", "one"),
    ("num", "one half"),
    ("double", "half"),
    ("String", "text"),
    ("bool", "yes"),
    ("Function", "fn"),
    ("List", LISTS),
    ("Iterable", LISTS),
    ("Map", MAPS),
    ("List<int>", "noInts ints"),
    ("List<double>", "noDoubles doubles"),
    ("List<num>", "noInts noDoubles ints doubles mixed"),
    ("Iterable<num>", "noInts noDoubles ints doubles mixed"),
    ("List<String>", "noTexts texts"),
    ("List<int?>", "noInts ints holes"),
    ("List<num?>", "noInts noDoubles ints doubles mixed holes"),
    ("List<Object?>", LISTS),
    ("List<dynamic>", LISTS),
    ("List<List<int>>", "rows"),
    ("List<List<num>>", "rows"),
    ("List<List<List<num>>>", "deep"),
    ("List<List<String>>", "textRows"),
    ("Map<String, int>", "noMap ages"),
    ("Map<String, num>", "noMap ages prices"),
    ("Map<String, double>", "prices"),
    ("Map<String, String>", "names"),
    ("Map<String, List<int>>", "table"),
    ("Map<String, List<num>>", "table"),
    ("Map<String, dynamic>", MAPS),
    ("List<Shape>", "squares bigs shapes"),
    ("List<A>", "plains"),
    ("List<B>", "others"),
];

/// Dart says a `List<num>` is no `List<double>`. A `num` is held as a double
/// here, so the value cannot tell: open in docs/plans/language/any-type-matching.md.
const NOT_ANSWERED: (&str, &str) = ("List<double>", "mixed");

#[test]
fn every_test_answers_for_every_value_as_dart_does() {
    let mut functions = String::new();
    let mut prints = String::new();
    let mut expected = String::new();
    for (index, (tested, holds)) in HOLDS.iter().enumerate() {
        writeln!(functions, "bool is{index}(Object? o) => o is {tested};").expect("text");
        writeln!(functions, "bool not{index}(dynamic o) => o is! {tested};").expect("text");
        for (name, value) in VALUES {
            if (*tested, name) == NOT_ANSWERED {
                continue;
            }
            let line = format!("{tested} {name}");
            let answers = format!("${{is{index}({value})}} ${{not{index}({value})}}");
            writeln!(prints, "  print('{line} {answers}');").expect("text");
            let held = holds.split(' ').any(|held| held == name);
            writeln!(expected, "{line} {held} {}", !held).expect("text");
        }
    }
    let source = format!("{DECLARATIONS}{functions}void main() {{\n{LOCALS}{prints}}}\n");
    assert_flavored_output("dart_erased_matrix", "dart", &source, &expected);
}

/// A row of `HOLDS` that names no value of `VALUES` would check nothing.
#[test]
fn the_table_names_only_values_that_exist() {
    for (tested, holds) in HOLDS {
        for held in holds.split(' ') {
            assert!(
                VALUES.iter().any(|(name, _)| *name == held),
                "{tested}: {held}"
            );
        }
    }
}

/// The same test in every place an expression can stand, over values that came
/// out of a list, a map, a field and a closure, past 32 elements, and after a
/// change to the collection.
const PLACES: &str = r"class Held { final Object item; const Held(this.item); }
bool numbers(Object? o) => o is List<num>;
bool loose(dynamic o) => o is List<num>;
Object boxed(Object o) => o;
int count(List<Object> items) {
  int found = 0;
  int at = 0;
  while (at < items.length && found < 2) {
    if (items[at] is List<num>) { found = found + 1; }
    at = at + 1;
  }
  return found;
}
String both(Object a, Object b) {
  if (a is List<num> && b is Map<String, num>) { return 'both'; }
  if (a is List<num> || b is Map<String, num>) { return 'one'; }
  return 'none';
}
String kind(Object o) => o is List<num> ? 'numbers' : !(o is List<String>) ? 'other' : 'texts';
int wide(Object o) {
  if (o is List<int>) {
    int sum = 0;
    for (final x in o) { sum = sum + x; }
    return sum;
  }
  return -1;
}
void main() {
  final many = <int>[];
  for (int i = 0; i < 100; i++) { many.add(i); }
  final table = <String, Object>{'n': many, 't': ['a']};
  final held = Held(many);
  final late = () => boxed(['x']);
  print('${loose([1])} ${loose(['a'])} ${loose(null)} ${loose(3)}');
  print('${count([boxed([1]), boxed('a'), boxed([1.5]), boxed([2])])} ${count([boxed('a')])} ${count([])}');
  print('${both([1], {'a': 1})} ${both([1], 2)} ${both('a', {'a': 1.5})} ${both('a', 'b')}');
  print('${kind([1])} ${kind(['a'])} ${kind(3)}');
  print('${numbers(table['n'])} ${numbers(table['t'])} ${numbers(table['z'])}');
  print('${numbers(held.item)} ${numbers(Held('a').item)} ${numbers(late())}');
  print('${wide(many)} ${wide(['a'])} ${wide(<int>[])}');
  many.add(5);
  print('${numbers(many)} ${wide(many)} ${many.length}');
}
";

const PLACES_EXPECTED: &str = "true false false false
2 0 0
both one one none
numbers texts other
true false false
true false false
4950 -1 0
true 4955 101
";

#[test]
fn a_test_answers_the_same_wherever_it_stands() {
    assert_flavored_output("dart_erased_places", "dart", PLACES, PLACES_EXPECTED);
}

/// A test the held value cannot answer is refused where it is written, never
/// answered `true` for every list or map.
#[test]
fn a_test_without_an_answer_is_refused_at_its_place() {
    let refused = |name: &str| {
        format!("Dart flavor: `is {name}` (needs [FLAVOR-DART-RUNTIME-TYPE]) is not supported yet")
    };
    for (tested, shown) in [
        ("List<Sq>", "List<Sq>"),
        ("List<List<Sq>>", "List<List<Sq>>"),
        ("Map<String, Sq>", "Map<string, Sq>"),
        ("Map<int, String>", "Map<string, string>"),
        ("Map<Object, int>", "Map<string, int>"),
        ("List<Object>", "List<any>"),
        ("Map<String, Object>", "Map<string, any>"),
        ("List<List>", "List<List>"),
        ("List<int Function(int)>", "List<fn(int) -> int>"),
    ] {
        let source = format!("{DECLARATIONS}bool asks(Object? o) =>\n    o is {tested};\nvoid main() {{ print(asks(1)); }}\n");
        let parsed = osprey_syntax::parse_program_with_flavor(&source, osprey_syntax::Flavor::Dart);
        let found: Vec<_> = parsed
            .errors
            .iter()
            .map(|error| {
                (
                    error.message.clone(),
                    error.position.line,
                    error.position.column,
                )
            })
            .collect();
        assert_eq!(found, [(refused(shown), 10, 6)], "{tested}");
    }
}
