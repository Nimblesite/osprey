//! `e is T` on an `Object`/`Object?` value for the scalar types, with the
//! tested local promoted to `T` in the `if` branch it guards
//! ([FLAVOR-DART-RUNTIME-TYPE], [TYPE-ANY-SCALAR-ARMS]): logging's
//! `if (message is String) { msg = message; }`.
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
}";

const EXPECTED: &str = "string 2 ab\nint 42\nbool false\ndouble 2.5\nother\nstring 7 dynamic\ntrue false false true\ntrue false false\nHELLO THERE none none\n";

#[test]
fn scalar_type_tests_on_object_values_check_and_promote() {
    assert_flavored_output("dart_erased_scalar_is", "dart", PROGRAM, EXPECTED);
}
