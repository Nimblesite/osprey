//! `a ?? b` where `a` can be `null`, and where it never is.
use super::assert_flavored_output;

const NEVER: &str = r"
int asked = 0;
int other() { asked = asked + 1; return 9; }
class S { double? _h; double? get h => _h; set h(double? x) { _h = x; } int? _t; int? get t => _t; set t(int? v) { _t = v; } }
int? maybe(bool b) => b ? 6 : null;
void main() {
  int x = 5; final y = 'a'; var z = 2.5; final s = S(); int? n; final l = [1, 2];
  print(x ?? other()); print(y ?? 'b'); z = z ?? 1.5; print(z); print((x + 1) ?? other()); print(l[0] ?? other());
  final h = (s.h = 7); print(h ?? -1.0); final t = (s.t = 4); print(t + 1); print((s.t = 8) ?? other()); print((n = 4) ?? other());
  print(asked);
  print((s.t = maybe(false)) ?? other()); final u = (s.t = null); print(u ?? other()); print((s.t = maybe(true)) ?? other());
  print(asked);
}
";

/// A value that is never `null` is the whole of `a ?? b`: `b` does not run,
/// and what was assigned to a nullable setter keeps its own type.
#[test]
fn a_fallback_of_a_value_that_is_never_null_does_not_run() {
    assert_flavored_output(
        "dart_fallback_never",
        "dart",
        NEVER,
        "5\na\n2.5\n6\n1\n7.0\n5\n8\n4\n0\n9\n9\n6\n2\n",
    );
}

const GENERIC: &str = r"
T pass<T>(T v) => v;
T? some<T>(T v, bool b) => b ? v : null;
class G<T> { T v; G(this.v); }
int? maybe(bool b) => b ? 6 : null;
abstract class V { R go<R>(R r); }
class W extends V { R go<R>(R r) => r; }
class U extends V { R go<R>(R r) { return r; } }
void main() {
  print(pass(maybe(false)) ?? 3); print(pass(maybe(true)) ?? 3); print(pass(5) ?? 3);
  final p = pass(maybe(false)); print(p ?? 4); print(p == null); print(pass(maybe(true))! + 1);
  print(some(3, false) ?? 1); print(some(3, true) ?? 1); print(G<int?>(null).v ?? 2); print(G(maybe(true)).v ?? 2);
  final V w = maybe(true) == 6 ? W() : U(); print(w.go(maybe(false)) ?? 8); print(w.go(3)); print(w.go('s'));
}
";

/// A type argument told by a value that may be `null` takes a `null` too.
#[test]
fn a_fallback_of_a_generic_answer_runs_for_null() {
    assert_flavored_output(
        "dart_fallback_generic",
        "dart",
        GENERIC,
        "3\n6\n5\n4\ntrue\n7\n1\n3\n2\n6\n8\n3\ns\n",
    );
}

/// `var` and `final` bind a name whatever its first letter is, over an enum and
/// a class as over a number. [PATTERN-CASE-NAMES]
#[test]
fn a_capitalised_variable_binds_in_a_case() {
    assert_flavored_output(
        "dart_capitalised_binder",
        "dart",
        "enum Side { left, right }\nclass Dot { final int r; Dot(this.r); }\nint n(int v) => switch (v) { 0 => 9, final N => N + 1 };\nbool same(Side s) => switch (s) { var S => S == Side.right };\nint r(Dot d) => switch (d) { Dot(r: var R) => R };\nvoid main() {\n  print('${n(0)} ${n(4)} ${n(-3)}');\n  print('${same(Side.left)} ${same(Side.right)}');\n  print('${r(Dot(7))}');\n}\n",
        "9 5 -2\nfalse true\n7\n",
    );
}
