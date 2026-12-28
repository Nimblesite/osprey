//! `null` in a `dynamic` ([FLAVOR-DART-NULLABLE]). A `dynamic` is held as an
//! `any`, which hides whether it is `null`, so `v == null` was refused at the
//! line above it as a pattern nobody wrote. The expected answers are Dart's.
use super::effect_execution::assert_flavored_output;
use std::fmt::Write;

/// Each value, and whether it is `null`.
const VALUES: [(&str, bool); 22] = [
    ("null", true),
    ("0", false),
    ("-1", false),
    ("1.5", false),
    ("0.0", false),
    ("''", false),
    ("'null'", false),
    ("true", false),
    ("false", false),
    ("<int>[]", false),
    ("[1, 2]", false),
    ("[maybe(0)]", false),
    ("<String, int>{}", false),
    ("{'a': 1}", false),
    ("{1: 'a'}", false),
    ("Box(null)", false),
    ("Box(null).item", true),
    ("Box(3).item", false),
    ("maybe(1)", false),
    ("maybe(0)", true),
    ("word(true)", false),
    ("word(false)", true),
];

/// Each way to ask, and whether it is `true` for `null`.
const ASKS: [(&str, bool); 12] = [
    ("v == null", true),
    ("null == v", true),
    ("v != null", false),
    ("null != v", false),
    ("!(v == null)", false),
    ("v == null ? true : false", true),
    ("(v ?? null) == null", true),
    ("v == null && null == v", true),
    ("v != null || v == null && false", false),
    ("held(v) == null", true),
    ("Box(v).item != null", false),
    ("(() => v == null)()", true),
];

const DECLARATIONS: &str = "class Box { final dynamic item; const Box(this.item); }
int? maybe(int x) => x > 0 ? x : null;
String? word(bool there) => there ? 'w' : null;
dynamic held(dynamic v) => v;
";

#[test]
fn a_dynamic_says_whether_it_is_null_wherever_it_is_asked() {
    let mut source = DECLARATIONS.to_owned();
    let mut prints = String::new();
    let mut expected = String::new();
    for (index, (ask, of_null)) in ASKS.iter().enumerate() {
        writeln!(source, "bool ask{index}(dynamic v) => {ask};").expect("text");
        for (at, (value, is_null)) in VALUES.iter().enumerate() {
            writeln!(prints, "  print('{index} {at} ${{ask{index}({value})}}');").expect("text");
            writeln!(expected, "{index} {at} {}", is_null == of_null).expect("text");
        }
    }
    writeln!(source, "void main() {{\n{prints}}}").expect("text");
    assert_flavored_output("dart_dynamic_null_asks", "dart", &source, &expected);
}

/// A `dynamic` with no written value starts as `null`, in every place one is
/// declared, and takes a value, and `null` again, like any other.
const LIFE: &str = r"dynamic top;
class Slot { dynamic item; Slot(); }
String tell(dynamic v) {
  if (v == null) { return 'none'; } else if (v is int) { return 'int ${v + 1}'; }
  return 'some';
}
int filled(List<dynamic> items) {
  int n = 0;
  for (final item in items) { if (item != null) { n = n + 1; } }
  return n;
}
void main() {
  dynamic a, b = 2;
  print('${a == null} ${b == null} ${top == null} ${Slot().item == null}');
  a ??= 4;
  b ??= 5;
  print('$a $b');
  a = null;
  print('${a == null} ${tell(a)} ${tell(b)} ${tell('x')}');
  a ??= 'late';
  print('$a ${a == null}');
  final slot = Slot();
  slot.item = 7;
  print('${slot.item == null} ${tell(slot.item)}');
  slot.item = null;
  print('${slot.item == null} ${tell(slot.item)}');
  dynamic left = 3;
  int turns = 0;
  while (left != null) {
    turns = turns + 1;
    if (turns == 3) { left = null; }
  }
  print('$turns ${left == null}');
  final Map<String, dynamic> table = {'a': null, 'b': 1};
  print('${table['a'] == null} ${table['b'] == null} ${table['c'] == null}');
  print('${filled(<dynamic>[1, 2])} ${filled(<dynamic>[])}');
}
";

const LIFE_EXPECTED: &str = "true false true true
4 2
true none int 3 some
late false
false int 8
true none
3 true
true false true
2 0
";

#[test]
fn a_dynamic_starts_as_null_and_can_be_null_again() {
    assert_flavored_output("dart_dynamic_null_life", "dart", LIFE, LIFE_EXPECTED);
}
