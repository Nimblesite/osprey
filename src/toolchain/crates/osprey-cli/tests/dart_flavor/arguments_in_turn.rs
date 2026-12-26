//! Operands and arguments run and are read in the order they are written
//! ([FLAVOR-DART-IMPERATIVE]).
use super::assert_flavored_output;

const CALLS: &str = r"
int s(int v) { print('s$v'); return v; }
class Box { int n = 0; int up(int k) { n += k; return n; } @override String toString() => 'Box$n'; }
class Pair { final int z; final int a; Pair.of({required int q, required int c}) : z = q, a = c; }
int h({required int z, required int a}) => z * 3 - a;
String show(Object? a, Object? b, [Object? c, Object? d]) => '<$a $b $c $d>';
bool put(List<int> a, int v) { a.add(v); return true; }
void condition() { var i = 1; print(show(i++, i > 1 && i < 9, i = 20)); }
void named() { final b = Box(); var i = 1; print(show(h(a: b.up(1), z: s(i)), ++i)); }
void constructed() { final k = Pair.of(c: s(1), q: s(2)); print('${k.z} ${k.a}'); }
void local() {
  int g({required int z, required int a}) => z * 3 - a;
  final b = Box(); var i = 1; print(i > 0 ? g(a: b.up(3), z: i++) : 1); print(i);
}
void chosen() { var i = 1; print('${i++} ${i > 1 ? i : -1} ${i++}'); }
void shown() { final b = Box(); var i = 1; print('$i $b ${b.up(i++)}'); }
void indexed() { final l = [0, 0, 0]; l[s(1)] = 5; var i = 1; l[i] = i = 2; print(l); }
void replaced() { var a = [1]; if (put(a, 2)) { a = [7]; print(a); } }
String two({required int b, required int a}) => '$b$a';
void thrown() { try { print(two(a: throw 'x', b: s(1))); } catch (e) { print(e); } }
void main() {
  condition(); named(); constructed(); local(); chosen(); shown(); indexed(); replaced(); thrown();
}
";

#[test]
fn arguments_run_and_are_read_in_turn() {
    assert_flavored_output(
        "dart_arguments_in_turn",
        "dart",
        CALLS,
        "<1 true 20 null>\ns1\n<2 2 null null>\ns1\ns2\n2 1\n0\n2\n1 2 2\n1 Box1 1\ns1\n[0, 2, 0]\n[7]\nx\n",
    );
}
