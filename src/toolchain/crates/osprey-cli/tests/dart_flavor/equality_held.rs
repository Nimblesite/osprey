//! `==` on values held as `Object`, and `identical` ([FLAVOR-DART-EQUALITY]).
//! What is not known is refused: `==` on two objects was always false. The
//! expected output is Dart SDK 3.14.3's (`dart run`).
use super::effect_execution::assert_flavored_output;
use super::refused_errors;

const HELD: &str = r"
enum Hue { red, blue }
bool same(Object a, int b) => a == b;
bool named(Object? a, String b) => b == a;
void main() {
  Object held = 3;
  print('${held == 3} ${3 == held} ${held != 4} ${held == '3'} ${held == 3.0}');
  held = 3.0;
  print('${held == 3} ${held == 3.0} ${same(held, 3)}');
  held = Hue.red;
  print('${held == Hue.red} ${Hue.red == held} ${held == Hue.blue}');
  print('${named('a', 'a')} ${named(null, 'a')} ${named(1, '1')}');
  try {
    throw 'full';
  } catch (e) {
    print('${e == 'full'} ${e == 'empty'} ${e != 'full'}');
  }
  try {
    throw Hue.blue;
  } catch (e) {
    print('${e == Hue.blue} ${e == Hue.red}');
  }
  final words = <Object>['x', 'y'];
  print('${words[0] == 'x'} ${words[1] == 'x'} ${words.first == 1}');
}
";

const HELD_PRINTS: &str = "\
true true true false true
true true true
true true false
true false false
true false false
true false
true false false
";

const IDENTICAL: &str = r"
enum Hue { red, blue }
void main() {
  final hue = Hue.red;
  print('${identical(hue, Hue.red)} ${identical(hue, Hue.blue)}');
  print('${identical(1 + 1, 2)} ${identical(true, false)}');
  int? none;
  print('${identical(none, null)} ${identical(null, none)}');
}
";

const IDENTICAL_PRINTS: &str = "\
true false
true false
true true
";

const OWN_IDENTICAL: &str = r"
bool identical(String a, String b) => a.length == b.length;
void main() {
  print(identical('ab', 'cd'));
  print(identical('ab', 'c'));
}
";

const OWN_IDENTICAL_PRINTS: &str = "\
true
false
";

/// A program's name, its text, and what the compiler says of it.
type Refusal = (&'static str, &'static str, &'static str);

const REFUSED: [Refusal; 15] = [
    (
        "objects",
        r"class Tag { final int k; Tag(this.k); } void main() { print(Tag(1) == Tag(1)); }",
        "`==` on a `Tag` asks if both are the same object, which is not supported yet",
    ),
    (
        "one_object",
        r"class Tag { final int k; Tag(this.k); } void main() { final tag = Tag(1); print(tag != tag); }",
        "`==` on a `Tag` asks if both are the same object, which is not supported yet",
    ),
    (
        "changing",
        r"class Meter { int n = 0; void go() { n++; } } void main() { final m = Meter(); print(m == m); }",
        "`==` on a `Meter` asks if both are the same object, which is not supported yet",
    ),
    (
        "family",
        r"sealed class Shape {} class Dot extends Shape {} class Line extends Shape {} void main() { final Shape a = Dot(); final Shape b = Line(); print(a == b); }",
        "`==` on a `Shape` asks if both are the same object, which is not supported yet",
    ),
    (
        "maybe",
        r"class Tag { final int k; Tag(this.k); } Tag? find(int k) => k > 0 ? Tag(k) : null; void main() { print(find(1) == find(1)); }",
        "`==` on a `Tag` asks if both are the same object, which is not supported yet",
    ),
    (
        "generic",
        r"class Box<T> { final T v; Box(this.v); bool operator ==(Object other) => other is Box<T> && other.v == v; int get hashCode => 1; } void main() { print(Box(1) == Box(1)); }",
        "`==` on a `Box`, a class with type parameters, is not supported yet",
    ),
    (
        "held_object",
        r"class Tag { final int k; Tag(this.k); } void main() { final tag = Tag(1); Object held = tag; print(held == tag); }",
        "`==` on a `Tag` asks if both are the same object, which is not supported yet",
    ),
    (
        "both_held",
        r"bool same(Object a, Object b) => a == b; void main() { print(same(1, 1)); }",
        "`==` on two values held as `Object` is not supported yet",
    ),
    (
        "both_dynamic",
        r"void main() { dynamic a = 1; dynamic b = 1; print(a == b); }",
        "`==` on two values held as `Object` is not supported yet",
    ),
    (
        "lists",
        r"void main() { print([1] == [1]); }",
        "`==` on two collections asks if they are the same collection",
    ),
    (
        "maps",
        r"void main() { final m = {'a': 1}; print(m == m); }",
        "`==` on two collections asks if they are the same collection",
    ),
    (
        "sets",
        r"void main() { print({1} != {1}); }",
        "`==` on two collections asks if they are the same collection",
    ),
    (
        "identical_objects",
        r"class Tag { final int k; Tag(this.k); } void main() { final tag = Tag(1); print(identical(tag, tag)); }",
        "`identical` on these values asks if they are the same object",
    ),
    (
        "identical_texts",
        r"void main() { print(identical('a', 'a')); }",
        "`identical` on these values asks if they are the same object",
    ),
    (
        "identical_lists",
        r"void main() { print(identical([1], [1])); }",
        "`identical` on these values asks if they are the same object",
    ),
];

/// A value held as `Object` equals one of its own type, and a whole double the same int.
#[test]
fn a_held_value_equals_one_of_its_own_type() {
    assert_flavored_output("dart_equal_held", "dart", HELD, HELD_PRINTS);
}

/// Numbers, booleans, enum cases and null are identical where they are equal.
#[test]
fn plain_values_are_identical_where_they_are_equal() {
    assert_flavored_output("dart_identical", "dart", IDENTICAL, IDENTICAL_PRINTS);
}

/// A program's own `identical` is the one it calls.
#[test]
fn a_program_may_declare_its_own_identical() {
    assert_flavored_output(
        "dart_identical_own",
        "dart",
        OWN_IDENTICAL,
        OWN_IDENTICAL_PRINTS,
    );
}

/// Whether two values are the same object is refused, not answered with `false`.
#[test]
fn an_equality_that_is_not_known_is_refused() -> std::io::Result<()> {
    for (name, source, wanted) in REFUSED {
        let said = refused_errors(&format!("dart_equal_{name}"), source)?;
        assert!(said.contains(wanted), "{name}: {said}");
    }
    Ok(())
}

const REPLACED: &str = r"
class Cell { final int row; Cell(this.row); }
void main() {
  Object held = 3; held = 2.5; print(held);
  held = 'text'; print(held == 'text'); if (held is String) print(held.length);
  held = [1]; print(held);
  dynamic open = 1; open = 'x'; print('$open ${open == 'x'}'); open = 2.5; print(open is double);
  Object turned = 1;
  for (var i = 0; i < 3; i++) { if (i == 1) { turned = 'one'; } else { turned = i; } print(turned); }
  while (turned is int) { turned = Cell(4); }
  if (turned is Cell) print(turned.row);
  try { turned = 'tried'; } catch (e) { turned = 2; } print(turned);
}
";

/// A variable declared `Object` or `dynamic` stays one when it is assigned a
/// value of another type: the run tells what it holds.
#[test]
fn an_object_variable_takes_a_value_of_any_type() {
    assert_flavored_output(
        "dart_object_replaced",
        "dart",
        REPLACED,
        "2.5\ntrue\n4\n[1]\nx true\ntrue\n0\none\n2\n4\ntried\n",
    );
}
