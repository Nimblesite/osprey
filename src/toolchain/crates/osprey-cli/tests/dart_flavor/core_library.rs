//! `dart:core` calls on strings and `Uri` behave as the Dart SDK's, checked against `dart run` (Dart SDK 3.14.3)
//! output under GC and ARC. Implements [FLAVOR-DART-CORE].

use super::assert_flavored_output;

const CORE_CALLS: &str = r"
void main() {
  final word = 'osprey flavor';
  print(word.startsWith('flavor', 7));
  print(word.startsWith('osprey', 1));
  print(word.startsWith('', 3));
  final uri = Uri.parse('https://ospreylang.dev/docs/start?x=1#intro');
  print(uri.toString());
  print(uri.removeFragment().toString());
  print(uri.resolve('../blog/post').toString());
  print(uri.resolve('./a/./b/../c/').toString());
  print(uri.resolve('/root/../top').toString());
  print(uri.resolve('?y=2').toString());
  print(uri.resolve('#end').toString());
  print(uri.resolve('').toString());
  print(uri.resolve('../../../../up').toString());
  print(uri.resolve('http://other.dev/x/../y').toString());
  print(uri.resolveUri(Uri.parse('guide')).toString());
  print(Uri.parse('http://a.b').resolve('c').toString());
  print(uri.replace(path: '/packages', fragment: 'top').toString());
  print(uri.replace().toString());
  Uri? none;
  print(none.toString());
  Uri? some = Uri.parse('http://a.b/c');
  print(some.toString());
  print(List.generate(5, (i) => i * i));
  print(List.generate(0, (i) => i));
  print(List.generate(3, (i) => 'n$i').join(','));
  final nums = <int>[10, 20, 30];
  nums[1] = 99;
  nums[2] += 5;
  print(nums);
}";

/// The Dart SDK's output for [`CORE_CALLS`] (`dart run`, Dart SDK 3.14.3).
const DART_OUTPUT: &str = "true\nfalse\ntrue\n\
https://ospreylang.dev/docs/start?x=1#intro\n\
https://ospreylang.dev/docs/start?x=1\n\
https://ospreylang.dev/blog/post\n\
https://ospreylang.dev/docs/a/c/\n\
https://ospreylang.dev/top\n\
https://ospreylang.dev/docs/start?y=2\n\
https://ospreylang.dev/docs/start?x=1#end\n\
https://ospreylang.dev/docs/start?x=1\n\
https://ospreylang.dev/up\n\
http://other.dev/y\n\
https://ospreylang.dev/docs/guide\n\
http://a.b/c\n\
https://ospreylang.dev/packages?x=1#top\n\
https://ospreylang.dev/docs/start?x=1#intro\n\
null\n\
http://a.b/c\n\
[0, 1, 4, 9, 16]\n[]\nn0,n1,n2\n[10, 99, 35]\n";

#[test]
fn string_uri_and_list_calls_match_the_dart_sdk() {
    assert_flavored_output("dart_core_calls", "dart", CORE_CALLS, DART_OUTPUT);
    let run = super::effect_execution::execute("dart_core_quiet", "dart", CORE_CALLS, "arc");
    assert!(run.is_ok(), "compiler execution failed: {run:?}");
    let Ok(output) = run else { return };
    // The injected dart:core module is not the user's code: none of its lines may be reported.
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("warning"), "{stderr}");
}

const ITERATOR_FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "dart_core_iterator"
entry = "lib/main.dart"
source_roots = ["lib"]
dart_sources = ["lib/main.dart"]
"#,
    ),
    (
        "lib/main.dart",
        r"
class Tag {
  Tag(this.label, this.weight);
  final String label;
  final int weight;
}

void main() {
  final numbers = <int>[7, 8, 9];
  final words = <String>['kite', 'osprey'];
  final tags = <Tag>[Tag('first', 3), Tag('second', 4)];
  final n = numbers.iterator;
  final w = words.iterator;
  final t = tags.iterator;
  print('${n.current} ${w.current} ${t.current.label}:${t.current.weight}');
}
",
    ),
];

/// [TYPE-BUILTIN-NAMES] #672: `dart:core`'s `Iterator` is the core library's
/// namespaced `dart_core::Core::Iterator`, never Osprey's built-in one, so an
/// iterator over ints, strings and records reads its current element under GC
/// and ARC. (Osprey's `current` starts on the first element.)
#[test]
fn a_dart_iterator_reads_ints_strings_and_records() -> Result<(), Box<dyn std::error::Error>> {
    super::assert_dart_project(
        "osprey_dart_core_iterator",
        ITERATOR_FILES,
        "7 kite first:3\n",
    )
}

/// Interpolation and `print` show a value as Dart's `toString` would (#741):
/// a class's own `toString`, `Instance of 'C'` without one,
/// `E.case` for enums, `[a, b]` for lists of strings and objects, `{a}` for
/// sets and `{k: v}` for maps, nested ([FLAVOR-DART-SHOW]).
#[test]
fn interpolation_and_print_show_values_as_dart_to_string() {
    assert_flavored_output(
        "dart_show_values",
        "dart",
        r"
enum Color { red, green }

class Box {
  final int v;
  Box(this.v);
  @override
  String toString() => 'Box($v)';
}

class Bare {
  final int n;
  Bare(this.n);
}

int made = 0;
Bare fresh() {
  made++;
  return Bare(made);
}

void main() {
  final b = Box(3);
  final names = ['a', 'b'];
  final nums = [5, 7];
  final flags = [true, false];
  final boxes = [Box(1), Box(2)];
  final grid = [['x'], ['y', 'z']];
  final m = {'k': 1, 'j': 2};
  final byName = {'one': Box(1)};
  final Set<int> s = {1, 2};
  final Set<String> tags = {'p', 'q'};
  final c = Color.green;
  print('a ${b} b|e $b f|${b.toString()}|${Box(9)}');
  print('$names|$nums|$flags|$boxes|$grid');
  print('$m|$byName|$s|$tags|$c|${Color.red}');
  print('${Bare(1)}|${fresh()}|$made');
  print(b);
  print(names);
  print(boxes);
  print(c);
  print(m);
  print(nums);
  print(7);
  print('plain');
}
",
        "a Box(3) b|e Box(3) f|Box(3)|Box(9)\n[a, b]|[5, 7]|[true, false]|[Box(1), Box(2)]|[[x], [y, z]]\n{k: 1, j: 2}|{one: Box(1)}|{1, 2}|{p, q}|Color.green|Color.red\nInstance of 'Bare'|Instance of 'Bare'|1\nBox(3)\n[a, b]\n[Box(1), Box(2)]\nColor.green\n{k: 1, j: 2}\n[5, 7]\n7\nplain\n",
    );
}

/// `Map` mutators keep their writes in straight-line code, loops, a class's
/// own field and a top-level map: `remove`, `putIfAbsent`, `addAll` and
/// `clear`; `forEach` visits every entry; `isInfinite` reports infinities
/// ([FLAVOR-DART-COLLECTION-WRITES]).
#[test]
fn dart_map_mutators_and_for_each_keep_every_write() {
    assert_flavored_output(
        "dart_map_mutators",
        "dart",
        r"
final Map<String, int> registry = {};

void register(String name) {
  registry.putIfAbsent(name, () => registry.length);
}

class Cache {
  Map<String, int> _hits = {};
  void hit(String k) {
    _hits.putIfAbsent(k, () => 0);
    _hits[k] = _hits[k]! + 1;
  }
  void forget(String k) { _hits.remove(k); }
  int get size => _hits.length;
}

void main() {
  final m = <String, int>{'a': 1, 'b': 2};
  m.remove('a');
  print(m.length);
  m.putIfAbsent('b', () => 99);
  m.putIfAbsent('c', () => 3);
  print('${m['b']} ${m['c']}');
  m.addAll({'d': 4, 'e': 5});
  print(m.length);
  m.forEach((k, v) {
    if (k == 'c') {
      print('$k=$v');
    }
  });
  <String, int>{'z': 26}.forEach((k, v) => print(k.length + v));
  for (var i = 0; i < 3; i++) {
    m.remove('d');
    m.putIfAbsent('k$i', () => i);
  }
  print('${m.length} ${m['k2']}');
  m.clear();
  print(m.isEmpty);
  register('x');
  register('y');
  register('x');
  print('${registry.length} ${registry['y']}');
  final c = Cache();
  c.hit('p');
  c.hit('p');
  c.hit('q');
  print(c.size);
  c.forget('p');
  print(c.size);
  print('${(1.0 / 0.0).isInfinite} ${(-1.0 / 0.0).isInfinite} ${2.5.isInfinite} ${(0.0 / 0.0).isInfinite}');
}",
        "1\n2 3\n4\nc=3\n27\n6 2\ntrue\n2 1\n2\n1\ntrue true false false\n",
    );
}

const REACH_FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "reach_tests"
source_roots = ["lib"]
dart_sources = ["lib/palette_lib.dart", "lib/scheme_lib.dart", "lib/roles_lib.dart", "lib/main.dart"]
default_namespace = "reach_tests"
entry = "lib/main.dart"
"#,
    ),
    (
        "lib/palette_lib.dart",
        r"// osprey: namespace=pkg
// osprey: module=PaletteLib

/// A tone.
enum Tone {
  /// Light.
  light,

  /// Dark.
  dark;

  /// Its label.
  String label() => this == Tone.light ? 'L' : 'D';
}

/// A palette.
class Palette {
  /// Its base.
  final int base;

  /// A palette from [base].
  const Palette(this.base);

  /// The color at [tone].
  int at(int tone) => base + tone;

  /// Twice [at].
  int twice(int tone) => at(tone) * 2;
}

/// A counter.
class Counter {
  /// Its count.
  int count = 0;

  /// Add one.
  void bump() {
    count++;
  }
}
",
    ),
    (
        "lib/scheme_lib.dart",
        r"// osprey: namespace=pkg
// osprey: module=SchemeLib

import 'palette_lib.dart';

/// A scheme.
class Scheme {
  /// Its palette.
  final Palette palette;

  /// Its tone.
  final Tone tone;

  /// Its counter.
  final Counter counter;

  /// A scheme from its parts.
  const Scheme(this.palette, this.tone, this.counter);

  /// The palette's color at 1, called within the palette's importer.
  int first() => palette.at(1);
}
",
    ),
    (
        "lib/roles_lib.dart",
        r"// osprey: namespace=pkg
// osprey: module=RolesLib

import 'scheme_lib.dart';

/// Every role of [s], through members whose library this file does not import.
String roles(Scheme s) {
  s.counter.bump();
  s.counter.bump();
  return '${s.palette.at(40)} ${s.palette.twice(3)} ${s.tone.label()} ${s.counter.count} ${s.first()}';
}
",
    ),
    (
        "lib/main.dart",
        r"import 'package:pkg/palette_lib.dart';
import 'package:pkg/scheme_lib.dart';
import 'package:pkg/roles_lib.dart';

void main() {
  print(roles(Scheme(Palette(2), Tone.dark, Counter())));
  print(roles(Scheme(Palette(-5), Tone.light, Counter())));
}
",
    ),
];

/// #734: Dart calls a method on any value it holds, whether or not the file
/// imports the library declaring its class; the lowering imports the
/// declaring module's function for it.
#[test]
fn dart_methods_of_classes_from_unimported_libraries_resolve(
) -> Result<(), Box<dyn std::error::Error>> {
    super::assert_dart_project(
        "dart_unimported_methods",
        REACH_FILES,
        "42 10 D 2 3\n35 -4 L 2 -4\n",
    )
}

/// #736: a capitalised top-level function called with named arguments is a
/// call, not a constructor; a class of the same shape still constructs.
#[test]
fn dart_capitalised_functions_with_named_arguments_are_calls() {
    assert_flavored_output(
        "dart_capitalised_functions",
        "dart",
        r"
class Scheme {
  final int source;
  final int variant;
  Scheme({required this.source, required this.variant});
}

// ignore: non_constant_identifier_names
Scheme TonalSpot({required int source}) => Scheme(source: source, variant: 7);
// ignore: non_constant_identifier_names
Scheme Vibrant({required int source, int boost = 2}) => Scheme(source: source + boost, variant: 3);
// ignore: non_constant_identifier_names
int Twice(int x) => x * 2;

void main() {
  final s = TonalSpot(source: 21);
  print(s.variant);
  final v = Vibrant(source: 5);
  final w = Vibrant(source: 5, boost: 10);
  print('${v.source} ${v.variant} ${w.source} ${Twice(w.source)}');
  final direct = Scheme(source: 1, variant: 2);
  print('${direct.source} ${direct.variant} ${TonalSpot(source: direct.source).source}');
}",
        "7\n7 3 15 30\n1 2 1\n",
    );
}

const CLASH_FILES: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "clash_tests"
source_roots = ["lib"]
dart_sources = ["lib/hct.dart", "lib/scheme.dart", "lib/main.dart"]
default_namespace = "clash_tests"
entry = "lib/main.dart"
"#,
    ),
    (
        "lib/hct.dart",
        r"// osprey: namespace=pkg
// osprey: module=Hct

/// A color.
class Hct {
  /// Hue.
  final double hue;

  /// A color with [hue].
  const Hct(this.hue);
}
",
    ),
    (
        "lib/scheme.dart",
        r"// osprey: namespace=pkg
// osprey: module=Scheme

import 'hct.dart';

/// A scheme.
class Scheme {
  /// Its source.
  final Hct source;

  /// Its accents.
  final List<Hct> accents;

  /// A scheme from [source].
  const Scheme(this.source, this.accents);

  /// The hue of [h] plus the source's.
  double sum(Hct h) => h.hue + source.hue;

  /// A shifted color, or none.
  Hct? shifted(double by) => by == 0.0 ? null : Hct(source.hue + by);
}
",
    ),
    (
        "lib/main.dart",
        r"import 'package:pkg/hct.dart';
import 'package:pkg/scheme.dart';

void main() {
  const Scheme s = Scheme(Hct(21.0), [Hct(1.0), Hct(2.0)]);
  print(s.source.hue);
  print('${s.accents.length} ${s.sum(Hct(4.0))} ${s.shifted(1.5)?.hue} ${s.shifted(0.0)?.hue}');
}
",
    ),
];

/// #723: a class named like its file's module (`hct.dart`, `class Hct`) is a
/// type and a constructor in another module of the same namespace, in
/// fields, lists, parameters, nullable returns and calls.
#[test]
fn dart_classes_named_like_their_module_resolve_from_sibling_modules(
) -> Result<(), Box<dyn std::error::Error>> {
    super::assert_dart_project(
        "dart_module_named_classes",
        CLASH_FILES,
        "21.0\n2 25.0 22.5 null\n",
    )
}

/// A user declaration of `print` shadows dart:core's output function [FLAVOR-DART-SHOW].
#[test]
fn a_user_print_function_receives_its_declared_argument_type() {
    assert_flavored_output(
        "dart_print_shadow",
        "dart",
        r"
int print(int value) => value + 1;

void main() {
  print(5);
}
",
        "",
    );
}
