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
