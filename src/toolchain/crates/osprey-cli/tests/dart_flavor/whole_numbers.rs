//! What a whole number is where Dart decides it by the place it stands in
//! ([FLAVOR-DART-ARITH]). `dart run` printed every expected text here.
use super::{assert_flavored_output, refused_errors};

const UNPLACED: &str = r"
double? none; double? some = 2.5; bool f = false;
double? no() => null;
Object? ob(double? d) { return d ?? 1; }
Object ob2(double? d) => d ?? 1;
double du(double? d) => d ?? 1;
void show(Object? o) { print(o); }
void named({Object? o, double? d}) { print('$o $d'); }
class P { final Object? b; final double c; P(this.b, this.c); }
void main() {
  print(none ?? 1); show(none ?? 1); show(some ?? 1); print(no() ?? 1); print(none ?? -1);
  print(none ?? none ?? 1); print(none ?? some ?? 1); print(none ?? (f ? 2 : 3));
  print(ob(none)); print(ob(1.5)); print(ob2(none)); named(o: none ?? 1, d: none ?? 1);
  final Object o = none ?? 1; print(o); final Object? p = some ?? 1; print(p);
  final Map<String, Object?> m = {'a': none ?? 1, 'b': some ?? 1}; print(m); print(P(none ?? 2, none ?? 3).b);
  final x = none ?? 1; print(x); print(x + 1); print('${none ?? 1}'); print((none ?? 1) + 1); print((none ?? 1).toString());
  print({'a': none ?? 1}); final double z = none ?? 1; print(z); print(du(none)); print(P(none ?? 2, none ?? 3).c);
  dynamic d = none ?? 1; print(d); final l = [1.5]; l.add(none ?? 1); print(l); print((none ?? 1) == 1); print((none ?? 1.5).round());
  none ??= 1; print(none);
}
";

/// The `1` of `d ?? 1` with a `double? d` is an `int` where any object may
/// stand, and a double where a double is wanted or nothing says what is.
#[test]
fn a_whole_fallback_of_a_double_is_what_its_place_wants() {
    assert_flavored_output(
        "dart_unplaced",
        "dart",
        UNPLACED,
        "1\n1\n2.5\n1\n-1\n1\n2.5\n3\n1\n1.5\n1\n1 1.0\n1\n2.5\n{a: 1, b: 2.5}\n\
         2\n1.0\n2.0\n1.0\n2.0\n1.0\n{a: 1.0}\n1.0\n1.0\n3.0\n1.0\n[1.5, 1.0]\n\
         true\n2\n1.0\n",
    );
}

const WHOLE: &str = r"
const num k = 3; final num g = -5; num v = 7; num? z = 4; const num h = 2.5;
num w = 1;
class C { static num n = 5; static const num m = 3; static final num? q = 6; static num r = 2; }
void main() {
  print(k); print(k + 1); print(g); print(v); print(z); print(h); print(C.n); print(C.m); print(C.q); print('$k ${C.m}');
  print(k * 1.5); print(k / 2); print(k == 3); print(k == 3.0); print(k > 2.5); print({'a': k}); print(k.toDouble());
  w = 2.5; print(w); w = w + 1; print(w); C.r = 1.5; print(C.r + C.n);
  num a = 2.5; print(a); a = 7; print(a); print('$a'); num? b = 1.5; print(b); b = null; print(b);
}
";

/// A `num` constant, and a `num` static nothing writes again, shows as the
/// `int` it was given. One that is written holds a double.
#[test]
fn a_num_that_only_ever_holds_a_whole_number_is_an_int() {
    assert_flavored_output(
        "dart_whole",
        "dart",
        WHOLE,
        "3\n4\n-5\n7\n4\n2.5\n5\n3\n6\n3 3\n4.5\n1.5\ntrue\ntrue\ntrue\n{a: 3}\n\
         3.0\n2.5\n3.5\n6.5\n2.5\n7\n7\n1.5\nnull\n",
    );
}

const EQUAL: &str = r"
const int k = 3; final double d = 3; int? n;
void main() {
  final int a = 3; int b = 4; final l = [3, 4];
  print(a == 3.0); print(3.0 == a); print(a != 3.5); print(k == d); print(d == k); print(d != b); print(b == d + 1);
  print(l[1] == 4.0); print(l.length == 2.0); print((a + 1) == 4.0); print(-a == -3.0); print(a == b); print(d == 3); print(a <= d);
}
";

/// An `int` of any kind compares with a `double` by value.
#[test]
fn an_int_equals_the_double_of_its_value() {
    assert_flavored_output(
        "dart_equal",
        "dart",
        EQUAL,
        "true\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\ntrue\n\
         false\ntrue\ntrue\n",
    );
}

/// Places that want a `num`, or that do not say what they want.
const REFUSED: [(&str, &str); 4] = [
    (
        "num_local",
        "double? d; void main() { final num n = d ?? 4; print(n); }",
    ),
    (
        "num_parameter",
        "double? d; void f(num n) { print(n); } void main() { f(d ?? 1); }",
    ),
    (
        "num_answer",
        "double? d; num f() => d ?? 1; void main() { print(f()); }",
    ),
    (
        "type_parameter",
        "double? d; T f<T>(T v) => v; void main() { print(f(d ?? 1)); }",
    ),
];

/// A `num` here holds only doubles, so Dart's `4` cannot be answered there.
#[test]
fn a_whole_fallback_where_a_num_is_wanted_is_refused() -> std::io::Result<()> {
    for (name, source) in REFUSED {
        let errors = refused_errors(name, source)?;
        let told = "Write it as a double, such as `1.0`";
        assert!(errors.contains(told), "{name}: {errors}");
        assert_eq!(errors.matches(told).count(), 1, "{name}: {errors}");
    }
    Ok(())
}
