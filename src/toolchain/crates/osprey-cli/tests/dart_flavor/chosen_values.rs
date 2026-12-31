//! An operand that runs only sometimes, or once for each item, changes a list
//! exactly then, and the operands beside it see what Dart shows them
//! ([FLAVOR-DART-IMPERATIVE]). The expected output is Dart SDK 3.14.3's (`dart run`).
use super::assert_flavored_output;

const LITERALS: &str = r"
int n = 0;
int tick() {
  n = n + 1;
  return n;
}

int two(List<int> xs, int x) => xs.length * 10 + x;

class Bag {
  final List<int> xs = [1, 2, 3];
  int? kept;
  int pop() => xs.removeLast();
  int none() => n == 99 ? two(xs, xs.removeLast()) : 9;
  List<int> each() => [for (final i in [1, 2]) two(xs, xs.removeLast()) + i];
}

class Sum {
  int k = 3;
  int go(List<int> xs, int v) => two(xs, v) + k;
}

void main() {
  final a = [1, 2, 3, 4, 5, 6, 7, 8, 9];
  print([if (n == 5) two(a, a.removeLast())]);
  print([if (n == 5) a.removeLast()]);
  print([if (n == 0) 1 else two(a, a.removeLast())]);
  print([for (final e in <int>[]) two(a, a.removeLast()) + e]);
  print(a);
  print([if (n == 0) two(a, a.removeLast())]);
  print([for (final i in [1, 2]) i + a.length + a.removeLast()]);
  print([for (var i = 0; i < 2; i++) two(a, a.removeLast())]);
  print(a);
  print({if (n == 5) 'k': a.removeLast(), if (n == 0) 'z': two(a, a.removeLast())});
  print({if (n == 5) a.removeLast(), if (n == 0) a.removeLast()});
  print([if (n == 5) ...[two(a, a.removeLast())], ...[two(a, a.removeLast())]]);
  print(a);
  final b = [1, 2, 3, 4, 5, 6, 7];
  print([for (final i in [1, 2]) [for (final j in [1, 2]) if (i != j) two(b, b.removeLast()) + i * j]]);
  print([if (n == 5) '$b ${b.removeLast()}', if (n == 0) '$b ${b.removeLast()}']);
  print({for (var i = 0; i < 2; i++) i: two(b, b.removeLast())});
  print(b);
  final bag = Bag();
  var i = 0;
  print([if (n == 5) bag.pop() + (i = bag.pop()), i]);
  print('${bag.none()} ${bag.xs}');
  print('${bag.each()} ${bag.xs}');
  final c = [1, 2, 3];
  List<int>? gone;
  Sum? sum;
  print(gone?.indexOf(c.removeLast()));
  print(sum?.go(c, c.removeLast()));
  print(c);
  sum = Sum();
  final Sum? here = n == 0 ? sum : null;
  print(here?.go(c, c.removeLast()));
  print(c);
  String? s;
  print('${s?.substring(tick())} $n');
}
";

const LITERALS_PRINTS: &str = "\
[]
[]
[1]
[]
[1, 2, 3, 4, 5, 6, 7, 8, 9]
[89]
[17, 16]
[56, 45]
[1, 2, 3, 4]
{z: 34}
{3}
[12]
[1]
[[69], [58]]
[[1, 2, 3, 4] 5]
{0: 34, 1: 23}
[1, 2]
[0]
9 [1, 2, 3]
[24, 14] [1]
null
null
[1, 2, 3]
26
[1, 2]
null 0
";

const CHOSEN: &str = r"
int n = 0;
int tick() {
  n = n + 1;
  return n;
}

int two(List<int> xs, int x) => xs.length * 10 + x;
int popped(List<int> xs) => two(xs, xs.removeLast());

final outer = [1, 2, 3, 4, 5, 6];
final counted = [1, 2, 3];
final int first = two(counted, counted.removeLast());

class Bag {
  final List<int> xs = [];
  int n = 0;
  int up() {
    n = n + 1;
    return n;
  }

  int add(int v) {
    xs.add(v);
    return xs.length;
  }

  @override
  String toString() => 'Bag$xs';
}

void main() {
  final a = [1, 2, 3, 4, 5, 6, 7, 8, 9];
  print(n == 5 ? two(a, a.removeLast()) : 0);
  print(n == 5 && two(a, a.removeLast()) == 23);
  print(n == 0 || two(a, a.removeLast()) == 23);
  print(switch (n) { 5 => two(a, a.removeLast()), _ => 0 });
  print(a);
  print(n == 0 ? two(a, a.removeLast()) : 0);
  print(n == 0 && two(a, a.removeLast()) == 78);
  print(switch (n) { 0 => two(a, a.removeLast()), _ => 0 });
  int? none;
  print(none ?? two(a, a.removeLast()));
  print(a);
  final run = () => two(a, a.removeLast());
  print('${run()} ${a.length}');
  print(n == 5 ? two(outer, outer.removeLast()) : 9);
  print([for (final i in [1, 2]) two(outer, outer.removeLast()) + i]);
  print('$outer $first');
  for (var i = 0; i < 2; i += two(a, a.removeLast()) > 0 ? 1 : 1) {
    print(i);
  }
  print(a);

  final bag = Bag();
  var i = 0;
  print('${bag.up()} ${(i = bag.n)} $i');
  print([bag.up(), i = bag.n, i]);
  print('${i > 0 ? i : 0} ${i++} $i');
  print('$bag ${bag.add(4)} $bag');
  print('${bag.xs} ${bag.add(5)} ${bag.xs}');
  print([if (n == 5) tick() + i, i]);
  print([for (final e in [1, 2]) e + i + tick()]);
}
";

const CHOSEN_PRINTS: &str = "\
0
false
true
0
[1, 2, 3, 4, 5, 6, 7, 8, 9]
89
true
67
56
[1, 2, 3, 4, 5]
45 4
9
[57, 47]
[1, 2, 3, 4] 23
0
1
[1, 2]
1 1 1
[2, 2, 2]
2 2 3
Bag[4] 1 Bag[4]
[4, 5] 2 [4, 5]
[3]
[5, 7]
";

/// Lists, sets and maps with `if` and `for` elements, and `?.`.
#[test]
fn elements_change_a_list_when_they_run() {
    assert_flavored_output("dart_chosen_literals", "dart", LITERALS, LITERALS_PRINTS);
}

/// `?:`, `&&`, `||`, `??`, `switch`, closures, top-level variables, the update
/// of a `for`, assignments and objects inside texts.
#[test]
fn choices_change_a_list_when_they_run() {
    assert_flavored_output("dart_chosen_values", "dart", CHOSEN, CHOSEN_PRINTS);
}
