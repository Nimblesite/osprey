//! A constructor body's writes reach the object it builds.

use super::assert_flavored_output;

/// Dart scopes a `this.n` formal to the initializer list, so in the body `n` is
/// the field: assigned, compounded, nested, captured or reached by `this.n`.
#[test]
fn a_constructor_body_writes_the_fields_it_names() {
    assert_flavored_output("dart_ctor_writes", "dart", WRITES, WRITTEN);
}

const WRITES: &str = r"class Early {
  final int x;
  Early(this.x) {
    if (x < 0) return;
    print('ran $x');
  }
}
class Same {
  int n;
  Same(this.n);
  Same.of(this.n) { n = n + 1; }
}
class OnlyNamed {
  int n;
  OnlyNamed.of(this.n) { n = n + 1; }
}
class Clash {
  int n;
  Clash(this.n) { print('param $n'); }
}
class ThisDot {
  int n;
  ThisDot(int k) : n = k * 10 { this.n = k + 1; }
}
class Looped {
  int n;
  Looped(this.n) { for (var i = 0; i < 3; i++) { n += i; } }
}
class Items {
  List<int> xs;
  Items(this.xs) { xs.add(9); xs = [...xs, 10]; }
}
class Closes {
  int n;
  Closes(this.n) { final up = () { n = n + 1; }; up(); up(); }
}
class Swap { int a; int b; Swap(this.a, this.b) { final t = a; a = b; b = t; } }
class Named { int n; Named({this.n = 4}) { n = n * 2; } }
void main() {
  Early(-1); Early(2);
  print(Same.of(1).n); print(Same(1).n); print(OnlyNamed.of(1).n);
  print(Clash(2).n); print(ThisDot(2).n); print(Looped(1).n);
  final src = [1]; print(Items(src).xs); 
  print(Closes(1).n);
  final s = Swap(1, 2); print('${s.a} ${s.b}');
  print(Named().n); print(Named(n: 5).n);
}
";

const WRITTEN: &str = "ran 2\n2\n1\n2\nparam 2\n2\n3\n4\n[1, 9, 10]\n3\n2 1\n8\n10\n";
