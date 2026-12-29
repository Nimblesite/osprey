//! When the initializer of a `late` field runs ([FLAVOR-DART-LATE-MEMBERS],
//! #962): at the first read of the field, and never when nothing reads it or a
//! write comes first. The expected output is worked out from Dart's rules.
use super::{assert_flavored_output, refused_errors};

/// The program of #962.
#[test]
fn a_late_field_waits_for_its_first_read() {
    assert_flavored_output(
        "dart_late_field_waits",
        "dart",
        "int load() { print('load'); return 7; }
class W { late final int n = load(); }
void main() {
  final w = W();
  print('made');
  print(w.n);
  print(w.n);
  W();
}
",
        "made\nload\n7\n7\n",
    );
}

/// Reads another field, is written first, holds `null`, throws and is read
/// again, and takes its type from what it makes.
const EVERY_KIND: &str = r"
int load() { print('load'); return 7; }
int tries = 0;
int risky() { tries++; if (tries == 1) { throw StateError('no'); } return tries; }
String? none() { print('none'); return null; }
class Pair { final int a; Pair(this.a); int get g => a; }
class One { final int base; One(this.base); late final int twice = base * 2 + load(); late int w = load(); late String? s = none(); late int r = risky(); late final self = Pair(this.base); late final text = 'b$base'; }
void main() {
  final b = One(4);
  print('made');
  print(b.twice); print(b.twice);
  b.w = 3; print(b.w); b.w += 2; print(b.w);
  print(b.s); print(b.s); b.s = 'x'; print(b.s);
  try { print(b.r); } catch (e) { print('caught'); }
  print(b.r); print(b.r);
  print(b.self.g); print(b.text);
}
";

#[test]
fn a_late_field_of_every_kind_fills_once() {
    assert_flavored_output(
        "dart_late_field_kinds",
        "dart",
        EVERY_KIND,
        "made\nload\n15\n15\n3\n5\nnone\nnull\nnull\nx\ncaught\n2\n2\n4\nb4\n",
    );
}

/// Through a superclass, a mixin and another late field.
const INHERITED: &str = r"
int load() { print('load'); return 7; }
abstract class Base { final int base; Base(this.base); late final int twice = base * 2 + load(); late int w = load(); int sum(); }
class Sub extends Base { Sub(super.base); int sum() => twice + 1; }
class Other extends Base { Other(super.base); int sum() => w; late final int own = twice + load(); }
mixin M { late int mixed = load(); }
class U with M { int up() { mixed += 1; return mixed; } }
void main() {
  final d = Sub(6); print(d.sum()); print(d.sum());
  Base c = Sub(5); print(c.twice);
  Base o = Other(1); o.w = 9; print(o.sum()); print(Other(2).own);
  print(U().up());
}
";

#[test]
fn a_late_field_waits_in_a_family_of_classes() {
    assert_flavored_output(
        "dart_late_field_family",
        "dart",
        INHERITED,
        // 6 * 2 + 7 + 1; 5 * 2 + 7; written; 2 * 2 + 7 + 7; 7 + 1
        "load\n20\n20\nload\n17\n9\nload\nload\n18\nload\n8\n",
    );
}

/// Collections, whole numbers held as doubles, a `null` that counts as a value
/// and a write inside an expression.
const HELD: &str = r"
int load() { print('load'); return 7; }
int early = 0;
class A { late final int n = load(); int get direct => n; late int m = n + load(); late final Map<String, int> kept = {'a': load()}; late bool? flag = maybe(); bool? maybe() { early++; return early > 1 ? true : null; } late final double d = 3; late double e = early + 1.5; late final A? next = null; late final int unread = load(); }
void main() {
  final a = A();
  print(a.direct); print(a.m); a.m++; print(a.m);
  print(a.kept['a']); print(a.kept.length);
  print(a.flag); print(a.flag); a.flag = false; print(a.flag);
  print(a.d); print(a.e); print(a.next == null);
  int f() => a.n + (a.m = 1) + a.m; print(f());
  print('done');
}
";

#[test]
fn a_late_field_holds_what_dart_holds() {
    assert_flavored_output(
        "dart_late_field_held",
        "dart",
        HELD,
        "load\n7\nload\n14\n15\nload\n7\n1\nnull\nnull\nfalse\n3.0\n2.5\ntrue\n9\ndone\n",
    );
}

/// Beside `==`, an initializer list, a static, `?.` and a list written in place;
/// and functions, which may read `this`.
const BESIDE: &str = r"
int load() { print('load'); return 7; }
class A { late final int n = load(); late final List<int> xs = [load(), n]; int hash() => xs.length; final int k; A(this.k); bool operator ==(Object o) => o is A && o.k == k; int get hashCode => k; }
class C { final A a; late final int z = a.n + a.xs[0]; C(this.a); C.other(int v) : a = A(v); static final C one = C(A(2)); }
void main() { final a = A(1); print(a == A(1)); a.xs.add(5); print(a.xs); print(C.other(4).z); print(C.one.z); print(C.one.z); final A? m = a; print(m?.n); final l = [A(1), A(2)]; for (final x in l) { print(x.n); } }
";

#[test]
fn a_late_field_leaves_the_rest_of_its_class_alone() {
    assert_flavored_output(
        "dart_late_field_beside",
        "dart",
        BESIDE,
        "true\nload\nload\n[7, 7, 5]\nload\nload\n14\nload\nload\n14\n14\n7\nload\n7\nload\n7\n",
    );
    assert_flavored_output(
        "dart_late_field_functions",
        "dart",
        r"
class F { final int base; F(this.base); late final int Function() f = () => base + 1; late int Function(int) h = (x) => x; }
void main() { final f = F(1); print(f.f()); print(f.h(3)); f.h = (x) => x * 2; print(f.h(3)); }
",
        "2\n3\n6\n",
    );
}

/// A field that can't wait says so instead of running early.
#[test]
fn a_late_field_that_cannot_wait_is_refused() -> std::io::Result<()> {
    let refused = [
        (
            "late final n = load();",
            "The `late` field `n` has no written type, so its initializer can't wait for the first read. Write its type before its name.",
        ),
        (
            "late final T n = same();",
            "The `late` field `n` has a type that names a type parameter of its class, so its initializer can't wait for the first read. Compute it in a getter.",
        ),
    ];
    for (at, (field, text)) in refused.iter().enumerate() {
        let source = format!(
            "int load() => 7;
class A<T> {{ final T v; A(this.v); {field} T same() => v; }}
void main() {{ print(A<int>(1).n); }}
"
        );
        let said = refused_errors(&format!("dart_late_field_refused_{at}"), &source)?;
        assert!(said.contains(text), "{field}: {said}");
    }
    Ok(())
}
