//! A collection `for` inside another one, or inside a closure, knows the type
//! of its items ([FLAVOR-DART-LIST-FOR-IN]): showing them stopped the program.
//! The expected output is Dart SDK 3.14.3's (`dart run`).
use super::assert_flavored_output;

const NESTED: &str = r"
class P {
  final int x;
  P(this.x);
  @override
  String toString() => 'P$x';
}

List<List<P>> grid(int n) => [
      for (var i = 0; i < n; i++) [for (var j = 0; j <= i; j++) P(i * 10 + j)]
    ];

void main() {
  final rows = [[1, 2], [3]];
  print(grid(3));
  print([for (final r in rows) [for (final c in r) c * 2]]);
  print([for (final r in rows) [for (final c in r) P(c)]]);
  print([for (final r in rows) for (final c in r) P(c)]);
  print([for (final r in rows) if (r.length > 1) [for (final c in r) P(c)]]);
  print([for (var i = 0; i < 2; i++) for (final c in rows[i]) P(c + i)]);
  print({for (final r in rows) r.length: [for (final c in r) P(c)]});
  print({for (final r in rows) for (final c in r) c: P(c)});
  print({for (var i = 0; i < 2; i++) i: {for (final c in rows[i]) 'k$c': P(c)}});
  print([for (final r in rows) {for (final c in r) 'n$c'}]);
  print(rows.map((r) => [for (final c in r) P(c)]).toList());
  print(rows.map((r) => {for (final c in r) c: P(c)}).toList());
  print([1, 2].map((n) => [for (var i = 0; i < n; i++) P(i)]).toList());
  print([1, 2].map((n) => [n, ...[for (final c in [n]) c + 1]]).toList());
  print(rows.map((r) => [for (final c in r) if (c.isOdd) P(c) else P(-c)]).toList());
  print([for (final r in rows) [for (final r in r) P(r)]]);
  final made = [for (final r in rows) [for (final c in r) P(c)]];
  print(made.last.first.x + made[0][1].x);
}
";

const NESTED_PRINTS: &str = "\
[[P0], [P10, P11], [P20, P21, P22]]
[[2, 4], [6]]
[[P1, P2], [P3]]
[P1, P2, P3]
[[P1, P2]]
[P1, P2, P4]
{2: [P1, P2], 1: [P3]}
{1: P1, 2: P2, 3: P3}
{0: {k1: P1, k2: P2}, 1: {k3: P3}}
[{n1, n2}, {n3}]
[[P1, P2], [P3]]
[{1: P1, 2: P2}, {3: P3}]
[[P0], [P0, P1]]
[[1, 2], [2, 3]]
[[P1, P-2], [P3]]
[[P1, P2], [P3]]
5
";

/// Lists, sets and maps of objects, over `in` and over counting loops, in
/// each other, after an `if`, in a spread and in the callback of `map`.
#[test]
fn items_of_nested_loops_keep_their_type() {
    assert_flavored_output("dart_nested_loops", "dart", NESTED, NESTED_PRINTS);
}
