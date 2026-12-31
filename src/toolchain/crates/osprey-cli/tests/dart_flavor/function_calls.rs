//! `f.call(x)` is `f(x)` where `f` is a function, for every check
//! ([FLAVOR-DART-FUNCTION-CALL]). A `call` that the program declares is a method
//! like any other. What each running program prints is Dart's by its language rules.
use super::{KEPT, LOOP, TEXT};
use crate::assert_flavored_output;
use crate::lazy_reads::{refuses, Cases, LAZY};

const OWN: &str = "`call` here may be a function's own or a method that this program declares";

const HOLDS: &str = "int n = 1; class S { void Function()? f; S(this.f); void go() { f?.call(); } \
    String toString() { f?.call(); return 's'; } } void run(void Function()? f) { f?.call(); } ";
const ADDER: &str = "class Adder { int call(int x) => x; } ";

const CASES: Cases<14> = [
    (LAZY, "", "var h = 1; final f = () { h = 2; }; final g = c.map((e) => e + h); f.call(); print(g.toList());"),
    (LAZY, "", "var h = 1; final void Function() f = () { h = 2; }; final g = c.map((e) => e + h); f.call(); print(g.toList());"),
    (LAZY, "", "var h = 1; final int Function(int)? f = (x) { h = 2; return x; }; final g = c.map((e) => e + h); final z = f?.call(1); print('${g.toList()} $z');"),
    (LAZY, KEPT, "var h = 1; final f = F(() { h = 2; }); final g = c.map((e) => e + h); f.f.call(); print(g.toList());"),
    (LAZY, HOLDS, "var h = 1; final s = S(() { h = 2; }); final g = c.map((e) => e + h); s.go(); print(g.toList());"),
    (LAZY, HOLDS, "var h = 1; final f = () { h = 2; }; final g = c.map((e) => e + h); run(f); print(g.toList());"),
    (LAZY, "", "var h = 1; final f = (int e) => e + h; final g = c.map((e) => f.call(e)); h = 2; print(g.toList());"),
    (LOOP, "", "final f = () { c.add(2); }; for (final x in c) { f.call(); print(x); }"),
    (LOOP, "", "final void Function()? f = () { c.add(2); }; for (final x in c) { f?.call(); print(x); }"),
    (LOOP, KEPT, "final f = F(() { c.add(2); }); for (final x in c) { f.f.call(); print(x); }"),
    (LOOP, HOLDS, "final s = S(() { c.add(2); }); for (final x in c) { s.go(); print(x); }"),
    (TEXT, HOLDS, "print('${S(() { n = 2; })} $n'); print(c);"),
    (OWN, ADDER, "final f = () { print('f'); }; f.call(); print(c);"),
    (OWN, "int call(int x) => x; ", "final f = () { print('f'); }; f.call(); print(c);"),
];

#[test]
fn the_call_of_a_function_is_a_call_for_every_check() -> std::io::Result<()> {
    refuses("function_calls", CASES)
}

const RUNS: &str = r"
class S {
  void Function()? f;
  final int Function(int) twice;
  S(this.f, this.twice);
  void go() { f?.call(); }
}
int add(int a, int b) => a + b;
String named({int a = 1, int b = 2}) => '$a $b';
void main() {
  var h = 1;
  final up = () { h = h + 1; };
  up.call();
  up.call();
  final s = S(up, (x) => x * 2);
  s.go();
  s.f?.call();
  S(null, (x) => x).go();
  print('$h ${s.twice.call(4)} ${add.call(2, 3)}');
  final int Function(int)? none = h > 9 ? (x) => x : null;
  print('${none?.call(1)} ${none?.call(1) ?? 7}');
  print([1, 2].map((e) => s.twice.call(e)).toList());
  final f = s.twice.call;
  print(f(5));
  print(named.call(b: 5, a: 4));
}
";

const RUNS_SAY: &str = "5 8 5\nnull 7\n[2, 4]\n10\n4 5\n";

const OWN_RUNS: &str = r"
class Adder {
  final int k;
  Adder(this.k);
  int call(int x) => x + k;
}
class Holder {
  final Adder adder;
  Holder(this.adder);
}
void main() {
  final a = Adder(2);
  final f = (int x) => x * 10;
  Adder? n = Adder(1);
  final h = Holder(a);
  print('${a.call(3)} ${n?.call(1)} ${h.adder.call(1)} ${f(1)}');
  print([1, 2].map((e) => a.call(e)).toList());
}
";

#[test]
fn the_call_of_a_function_runs_it() {
    assert_flavored_output("dart_function_calls", "dart", RUNS, RUNS_SAY);
    assert_flavored_output("dart_own_calls", "dart", OWN_RUNS, "5 2 3 10\n[3, 4]\n");
}
