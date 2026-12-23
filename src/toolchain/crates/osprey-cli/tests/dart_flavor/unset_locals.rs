//! [FLAVOR-DART-DEFINITE-ASSIGNMENT] A local whose class has no default value,
//! assigned on paths the lowering can't follow, runs as Dart runs it (#865).
use super::assert_flavored_output;

const SOURCE: &str = r"class R { final int w; R(this.w); }
abstract class A { int n(); }
class B extends A { final int v; B(this.v); int n() => v; }
class C extends A { int n() => 0; }
sealed class S {}
class P extends S { final int q; P(this.q); }
class Q extends S {}
class Tap { final void Function() on; Tap(this.on); }
R make(int k) => R(k * 2);
int sw(int k) { R r; switch (k) { case 1: r = R(10); break; default: r = make(20); } return r.w; }
int er(int k) { R r; if (k == 0) { return -1; } else { r = make(k); } return r.w; }
int tr(int k) { R r; try { if (k < 0) { throw 'neg'; } r = R(k); } catch (e) { print(e); r = R(9); } return r.w + r.w; }
int sh(int k) { R r; { int r = 5; print(r); } r = R(k); return r.w; }
int sv(int k) { late R r; if (k > 5) { r = R(k); } var n = 0; if (n == 0) { var r = 7; n = r; } if (k > 5) { n += r.w; } return n; }
int lo(int k) { late R r; for (var i = 0; i < k; i++) { r = make(i); } return r.w; }
int wh(int k) { late R r; var i = 0; while (i < k) { r = R(i); i++; if (r.w > 3) { break; } } return r.w; }
int cl(int k) { late R r; final set = (int v) { r = R(v); }; set(k); return r.w; }
int kept(int k) { late R r; final t = Tap(() { r = R(k); }); t.on(); return r.w; }
int rd(int k) { late R r; if (k > 0) { r = R(k); } return r.w; }
int po(int k) { late A a; switch (k) { case 0: a = B(4); break; case 1: a = C(); break; default: a = B(k); } return a.n(); }
int se(int k) { late S s; if (k > 0) { if (k > 1) { s = P(k); } else { s = Q(); } } return switch (s) { P(q: final q) => q, Q() => -5 }; }
int fu(int k) { late int Function(int) f; if (k > 0) { f = (int x) => x + k; } return f(1); }
String li(int k) { late R r; final xs = <int>[1, 2, 3]; for (final x in xs) { if (x == k) { r = R(x * 100); } } return 'got ${r.w}'; }
String fails(int Function(int) f) { try { return '${f(0)}'; } catch (e) { return '$e'; } }
void main() {
  print('${sw(1)} ${sw(2)} ${er(0)} ${er(7)} ${tr(4)} ${tr(-1)} ${sh(4)} ${sv(2)} ${sv(8)}');
  print('${lo(3)} ${wh(3)} ${wh(9)} ${cl(4)} ${kept(6)} ${rd(2)} ${po(0)} ${po(1)} ${po(8)}');
  print('${se(1)} ${se(3)} ${fu(5)} ${li(2)}');
  print(fails(rd));
  print(fails(lo));
  print(fails(fu));
  print(fails(se));
}
";

const EXPECTED: &str = "neg\n5\n10 40 -1 14 8 18 4 7 15\n4 2 4 4 6 2 4 0 8\n-5 3 6 got 200\nLateInitializationError: a local was read before it was given a value\nLateInitializationError: a local was read before it was given a value\nLateInitializationError: a local was read before it was given a value\nLateInitializationError: a local was read before it was given a value\n";

/// A `switch`, an early return, a `try`, a shadowing block, every loop, a
/// closure, one a constructor keeps, a family, a sealed class and a function
/// type: each reads what it was given, and only a read of nothing throws.
#[test]
fn a_local_without_a_value_throws_only_when_it_is_read() {
    assert_flavored_output("dart_unset_locals", "dart", SOURCE, EXPECTED);
}
