//! `dart:core` calls on strings and `Uri` behave as the Dart SDK's, checked against `dart run`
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

/// The Dart SDK's output for [`CORE_CALLS`] (`dart run`, Dart 3).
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
