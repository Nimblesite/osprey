//! An optional value where an `Object?` is wanted, and a `null` held as one
//! ([FLAVOR-DART-MAP-ELEMENTS], [TYPE-ANY], #935). `dart run` (Dart SDK 3.14.3) printed
//! every expected text here.
use super::assert_flavored_output;

const HELD: &str = r"
void show(Object? v) { if (v == null) { print('nil'); } else { print('is $v'); } }
void named({Object? v}) { print(v == null); }
Object? give(dynamic d) => d;
class H { final Object? v; H(this.v); }
void main() {
  final Map<String, dynamic> m = {'a': null, 'b': 2, 'c': 'x', 'd': 2.5};
  for (final v in m.values) { show(v); named(v: v); print(give(v)); print(H(v).v == null); }
  for (final e in m.entries) { show(e.value); } m.forEach((k, v) { show(v); });
  for (final v in m.values) { final Object? p = v; print(p ?? 'none'); }
  final l = m.values.toList(); show(l[0]); show(l[1]);
  dynamic d = 3; show(d); d = 'q'; show(d); d = null; show(d);
}
";

/// Each `null` among the values of a `dynamic` map equals `null` once it is
/// passed, returned or stored as an `Object?`.
#[test]
fn a_null_of_an_untyped_map_is_null_wherever_it_goes() {
    assert_flavored_output(
        "dart_held",
        "dart",
        HELD,
        "nil\ntrue\nnull\ntrue\nis 2\nfalse\n2\nfalse\nis x\nfalse\nx\nfalse\n\
         is 2.5\nfalse\n2.5\nfalse\nnil\nis 2\nis x\nis 2.5\nnil\nis 2\nis x\n\
         is 2.5\nnone\n2\nx\n2.5\nnil\nis 2\nis 3\nis q\nnil\n",
    );
}

const BOXES: &str = r"
class User { final int? age; User(this.age); Map<String, Object?> toJson() => {'age': age}; }
Map<String, dynamic> row(int? n) => {'a': n, 'b': 2};
Map<String, Object?> both(int? n, String? s) { return {'n': n, 's': s, 'l': 1.5}; }
void main() {
  print(User(3).toJson()); print(User(null).toJson()); print(row(1)); print(row(null)['a'] == null); print(both(null, 'x'));
  final int? n = 5; final Map<String, Object?> m = {'n': n}; print(m['n']); print(User(4).toJson()['age']);
}
";

/// A map literal returned as a `Map<String, Object?>` holds its values boxed.
/// One given an `int?` was read as if it did, and the read crashed.
#[test]
fn a_returned_map_boxes_the_optional_values_it_is_given() {
    assert_flavored_output(
        "dart_boxes",
        "dart",
        BOXES,
        "{age: 3}\n{age: null}\n{a: 1, b: 2}\ntrue\n{n: null, s: x, l: 1.5}\n5\n\
         4\n",
    );
}
