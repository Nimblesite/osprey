//! `e is T` on an `Object`/`Object?` value for the scalar types, with the
//! tested local promoted to `T` in the `if` branch it guards
//! ([FLAVOR-DART-RUNTIME-TYPE], [TYPE-ANY-REIFIED]): logging's
//! `if (message is String) { msg = message; }`. A plain class an `is` test
//! names carries a runtime tag, so a same-shaped untagged record never
//! passes for it ([FLAVOR-DART-RUNTIME-TAG]).
use super::effect_execution::assert_flavored_output;

const PROGRAM: &str = r"
String describe(Object? value) {
  String text;
  if (value is String) {
    text = 'string ${value.length} $value';
  } else if (value is int) {
    text = 'int ${value + 1}';
  } else if (value is bool) {
    text = 'bool ${!value}';
  } else if (value is double) {
    text = 'double ${value * 2}';
  } else {
    text = 'other';
  }
  return text;
}
bool isText(Object o) => o is String;
bool notInt(Object o) => o is! int;
bool maybeBool(Object? o) => o is bool;
String shout(Object? o) {
  if (o is! String) {
    return 'none';
  }
  return o.toUpperCase();
}
class GoException implements Exception {
  GoException(this.message);
  final String message;
}
class Point {
  Point(this.x, this.y);
  final int x;
  final int y;
}
class Coord {
  Coord(this.x, this.y);
  final int x;
  final int y;
}
abstract mixin class Marker {}
bool marked(Object o) => o is Marker;
bool unmarked(Object? o) => o is! Marker;
bool isPoint(Object o) => o is Point;
bool isGo(Object? o) => o is GoException;
bool isException(Object o) => o is Exception;
String messageOf(Object? o) {
  if (o is! GoException) {
    return 'none';
  }
  return o.message.toUpperCase();
}
String caught(bool go) {
  try {
    if (go) {
      throw GoException('boom');
    }
    throw 'plain';
  } catch (e) {
    return e is GoException ? 'go ${e.message}' : 'other';
  }
}
void main() {
  print(describe('ab'));
  print(describe(41));
  print(describe(true));
  print(describe(1.25));
  print(describe(null));
  print(describe('dyn' + 'amic'));
  print('${isText('x')} ${isText(3)} ${notInt(3)} ${notInt('3')}');
  print('${maybeBool(false)} ${maybeBool(null)} ${maybeBool(0)}');
  print('${shout('hello there')} ${shout(7)} ${shout(null)}');
  print('${isPoint(Point(1, 2))} ${isPoint(Coord(1, 2))} ${isPoint(4)}');
  print('${isGo(GoException('x'))} ${isGo(null)} ${isGo(Point(1, 2))}');
  print('${isException(GoException('y'))} ${isException('y')}');
  print('${caught(true)} ${caught(false)}');
  print('${marked(Point(1, 2))} ${marked('m')} ${unmarked(null)}');
  print('${messageOf(GoException('up'))} ${messageOf(Point(1, 2))} ${messageOf(null)}');
}";

const EXPECTED: &str = "string 2 ab\nint 42\nbool false\ndouble 2.5\nother\nstring 7 dynamic\ntrue false false true\ntrue false false\nHELLO THERE none none\ntrue false false\ntrue false false\ntrue false\ngo boom other\nfalse false true\nUP none none\n";

#[test]
fn scalar_type_tests_on_object_values_check_and_promote() {
    assert_flavored_output("dart_erased_scalar_is", "dart", PROGRAM, EXPECTED);
}

/// `is List`, `is Map` and `is Function` test the family of an `Object`
/// ([TYPE-ANY-FAMILY]); a collection of scalars is tested exactly and
/// promoted ([TYPE-ANY-REIFIED]).
const COLLECTIONS: &str = r"
String shape(Object value) {
  if (value is List<int>) {
    return 'ints ${value.length}';
  }
  if (value is List) {
    return 'list';
  }
  if (value is Map<String, int>) {
    return 'int map ${value.length}';
  }
  if (value is Map) {
    return 'map';
  }
  if (value is Function) {
    return 'function';
  }
  return 'other';
}
bool isList(Object? o) => o is List;
bool notMap(Object o) => o is! Map;
int twice(int x) => x * 2;
void main() {
  print(shape([1, 2, 3]));
  print(shape(['a']));
  print(shape({'a': 1}));
  print(shape({'a': 'b'}));
  print(shape(twice));
  print(shape(4));
  print('${isList([1.5])} ${isList(null)} ${isList(3)} ${notMap({'k': 1})} ${notMap(2)}');
}";

const COLLECTIONS_EXPECTED: &str =
    "ints 3\nlist\nint map 1\nmap\nfunction\nother\ntrue false false false true\n";

#[test]
fn collection_and_function_type_tests_on_object_values() {
    assert_flavored_output(
        "dart_erased_collection_is",
        "dart",
        COLLECTIONS,
        COLLECTIONS_EXPECTED,
    );
}

/// Dart's collections are covariant: a `List<int>` is a `List<num>`. A test for a
/// collection of a type with subtypes asked only whether the value was a list, so
/// a `List<String>` passed for a `List<num>`. The expected answers are Dart's.
const COVARIANT: &str = r"
class A { final int x; const A(this.x); }
class B { final int x; const B(this.x); }
abstract class Shape { int area(); }
class Sq extends Shape { final int s; Sq(this.s); int area() => s * s; }
class Ci extends Shape { final int r; Ci(this.r); int area() => r * 3; }
bool number(Object o) => o is num;
bool numbers(Object? o) => o is List<num>;
bool notNumbers(Object? o) => o is! List<num>;
bool nullable(Object o) => o is List<int?>;
bool nested(Object o) => o is List<List<int>>;
bool nestedNumbers(Object o) => o is List<List<num>>;
bool prices(Object o) => o is Map<String, num>;
bool json(Object o) => o is Map<String, dynamic>;
bool classes(Object o) => o is List<A>;
bool shapes(Object o) => o is List<Shape>;
String size(Object o) => o is List<List<int>> ? 'rows ${o.length}' : 'none';
int calls = 0;
Object next() {
  calls = calls + 1;
  return ['a'];
}
void main() {
  final List<num> nums = [1.5, 2.5];
  final List<Shape> all = [Sq(1), Ci(2)];
  final List<Sq> squares = [Sq(1)];
  print('${number(1)} ${number(1.5)} ${number('a')} ${number([1])}');
  print('${numbers([1])} ${numbers([1.5])} ${numbers(nums)} ${numbers(['a'])} ${numbers(null)}');
  print('${numbers([[1]])} ${numbers({'a': 1})} ${notNumbers(['a'])} ${notNumbers([1])}');
  print('${nullable([1])} ${nullable(['a'])}');
  print('${nested([[1]])} ${nested([['a']])} ${nested([1])}');
  print('${nestedNumbers([[1]])} ${nestedNumbers([[1.5]])} ${nestedNumbers([['a']])}');
  print('${prices({'a': 1})} ${prices({'a': 1.5})} ${prices({'a': 'b'})}');
  print('${json({'a': 1})} ${json({'a': 'b'})} ${json([1])}');
  print('${classes([A(1)])} ${classes([B(1)])} ${classes([1])}');
  print('${shapes(all)} ${shapes(squares)} ${shapes([1])}');
  print('${size([[1], [2]])} ${size([1])}');
  print('${next() is List<num>} ${next() is! List<num>} $calls');
}";

const COVARIANT_EXPECTED: &str = "true true false false\n\
true true true false false\n\
false false true false\n\
true false\n\
true false false\n\
true true false\n\
true true false\n\
true true false\n\
true false false\n\
true true false\n\
rows 2 none\n\
false true 2\n";

#[test]
fn a_collection_test_answers_for_every_subtype_of_its_element() {
    assert_flavored_output(
        "dart_erased_covariant_is",
        "dart",
        COVARIANT,
        COVARIANT_EXPECTED,
    );
}

/// A family is held at its root and a map keeps its keys as text, so these tests
/// have no answer yet. They were answered `true` for every list and every map.
#[test]
fn a_collection_test_that_has_no_answer_is_refused() {
    let family = "abstract class Shape { int area(); }\n\
class Sq extends Shape { final int s; Sq(this.s); int area() => s; }\n\
bool squares(Object o) => o is List<Sq>;\n\
void main() { print(squares([Sq(1)])); }\n";
    let keys = "bool byNumber(Object o) => o is Map<int, String>;\n\
void main() { print(byNumber({'a': 'b'})); }\n";
    for (source, tested) in [(family, "is List<Sq>"), (keys, "is Map<")] {
        let parsed = osprey_syntax::parse_program_with_flavor(source, osprey_syntax::Flavor::Dart);
        let errors = format!("{:?}", parsed.errors);
        assert!(errors.contains(tested), "{tested}: {errors}");
    }
}

/// The promoted local exists only where the branch reads the tested one: a
/// text that spells its name, and another variable that hides it, do not.
#[test]
fn a_guarded_branch_that_never_reads_the_local_reports_no_unused_variable() {
    let source = "String kind(Object o) {
  if (o is List<int>) { return 'o'; }
  if (o is String) {
    final names = [1, 2].map((o) => o + 1).toList();
    return 'o has ${names.length}';
  }
  if (o is int) { return 'number ${o + 1}'; }
  return 'other';
}
void main() { print(kind([1])); print(kind('x')); print(kind(4)); print(kind(true)); }
";
    let parsed = osprey_syntax::parse_program_with_flavor(source, osprey_syntax::Flavor::Dart);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let unused = osprey_types::unused_symbols_for(&parsed.program, &|_| false);
    assert!(unused.is_empty(), "{unused:?}");
    assert_flavored_output(
        "dart_erased_guard_unread",
        "dart",
        source,
        "o\no has 2\nnumber 5\nother\n",
    );
}
