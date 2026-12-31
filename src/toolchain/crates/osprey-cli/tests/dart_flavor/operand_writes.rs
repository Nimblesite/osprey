//! The operands of one expression run from the left, and each is what it was
//! given: a change that a later operand makes to a collection is seen in the
//! earlier ones ([FLAVOR-DART-COLLECTION-ALIASES]). Where that cannot be kept the
//! program is refused; it printed something else than Dart. The expected output
//! is Dart SDK 3.14.3's (`dart run`).
use super::{assert_flavored_output, refused_errors};

const ORDER: &str = r"
List<int> same(List<int> xs) => xs;
List<int> grow(List<int> xs, int n) {
  xs.add(n);
  return xs;
}

int pop(List<int> xs) => xs.removeLast();
int one(List<int> a, int b) => a.length * 100 + b;
int two(List<int> a, List<int> b) => a.length * 10 + b.length;
int named({required List<int> a, required int b}) => a.length * 100 + b;
List<int> total(List<int> row) {
  row.add(row.length);
  return row;
}

int lookup(Map<String, int> kept, String key) {
  return kept[key] ??= key.length;
}

class Bag {
  List<int> items = [1, 2, 3];
  int take() {
    final v = items.removeLast();
    return v;
  }

  int size(int x) => items.length * 10 + x;
}

class Pair {
  final List<int> a;
  final int b;
  Pair(this.a, this.b);
}

List<int> top = [1, 2, 3];
int popTop() => top.removeLast();

void operands() {
  var a = [1, 2, 3];
  a.add(a.length + a.removeLast());
  print(a);
  a.add(a.removeAt(0));
  print('$a ${a.removeLast()} $a ${a.length}');
  a = [2, 1, 0];
  print(a[a.removeLast()]);
  a[0] += a.removeLast();
  print(a);
  a = [1, 2, 3];
  print(a.contains(a.removeLast()));
  a.insert(0, a.removeLast());
  print(a);
  a = [1, 2, 3];
  print([a, [a.removeLast()]]);
  final c = [1, 2, 3];
  print([...c, pop(c)]);
  var b = [1, 2];
  print(b + [b.removeLast()]);
  b = [3, 1, 2];
  b.addAll([b.removeLast(), b.removeLast()]);
  print(b);
  print(b.length > pop(b));
}

void arguments() {
  var a = [1, 2, 3];
  print(one([...a], a.removeLast()));
  print(one(a, a.removeLast()));
  a = [1, 2, 3];
  print(named(a: a, b: a.removeLast()));
  final p = Pair(a, a.removeLast());
  print('${p.a} ${p.b}');
  final b = [1];
  print(two(b.toList(), grow(b, 1)));
  print(two(grow([1], 2), grow([1], 3)));
  print(one(top, popTop()));
  print('$top ${popTop()}');
  top.add(popTop());
  print(top);
}

void fields() {
  final bag = Bag();
  bag.items.add(bag.take());
  print('${bag.items} ${bag.take()}');
  print(one(bag.items, bag.take()));
  final other = Bag();
  print(other.size(other.take()));
  print([other.items.length, other.take(), other.items.length]);
  final bags = [Bag(), Bag()];
  print([bags[0].take(), bags[0].take(), bags[1].size(0)]);
  print([for (final each in bags) each.take()]);
}

void closures() {
  final left = [1, 2, 3];
  int next() => left.removeLast();
  print('$left ${next()} $left');
  print(one(left, next()));
  final rows = [[1], [2]];
  print([for (final row in rows) grow(row, 9)]);
  final more = [[1], [2]];
  print(more.map((row) => grow(row, 8)).toList());
  print([for (var i = 0; i < 3; i++) grow([i], i)]);
  print([1, 2, 3].fold<List<int>>([], (acc, x) => grow(acc, x)));
  print(List.generate(3, (i) => total([i])));
  final seen = <int>{};
  print([1, 1, 2].where((x) => seen.add(x)).toList());
  final log = <String>[];
  int step(int n) {
    log.add('s$n');
    return n;
  }

  log.add('${step(1)}+${step(2)}');
  print(log);
}

void caches() {
  final kept = {'a': 9};
  print('${lookup(kept, 'a')} ${lookup(kept, 'abc')} ${lookup(kept, 'abc')}');
  final short = lookup(kept, 'ab');
  final long = lookup(kept, 'abcd');
  print(short + long + lookup(kept, 'a'));
}

void main() {
  caches();
  operands();
  arguments();
  fields();
  closures();
}
";

const ORDER_PRINTS: &str = "\
9 3 3
15
[1, 2, 6]
[2, 6] 1 [2, 6] 2
2
[3]
false
[2, 1]
[[1, 2], [3]]
[1, 2, 3, 3]
[1, 2]
[3, 2, 1]
true
303
102
203
[1] 2
12
22
203
[1] 2
[1]
[1, 2] 3
102
23
[2, 2, 1]
[3, 2, 30]
[1, 3]
[1, 2] 3 [1, 2]
102
[[1, 9], [2, 9]]
[[1, 8], [2, 8]]
[[0, 0], [1, 1], [2, 2]]
[1, 2, 3]
[[0, 1], [1, 1], [2, 1]]
[1, 2]
[s1, s2, 1+2]
";

const HELPERS: &str = r"
List<int> grow(List<int> xs, int n) { xs.add(n); return xs; }
int pop(List<int> xs) => xs.removeLast();
int two(List<int> a, List<int> b) => a.length * 10 + b.length;
int lookup(Map<String, int> kept, String key) { return kept[key] ??= key.length; }
int put(Map<String, int> kept, String key, int n) { return kept[key] ??= n; }
int next(Map<String, int> kept) { kept['n'] = (kept['n'] ?? 0) + 1; return kept['n']!; }
class Bag { List<int> items = [1, 2, 3]; int take() { final v = items.removeLast(); return v; } List<int> all() => items; }
";

/// A program, the body of its `main`, and what it is told.
#[rustfmt::skip]
const REFUSED: [(&str, &str, &str); 20] = [
    ("argument", r"final a = [1]; print(two(a, grow(a, 2)));", "`grow` changes a collection it is given, and what stands to its left would not see that"),
    ("added", r"final a = [1, 2]; a.add(pop(a)); print(a);", "`pop` changes a collection it is given, and what stands to its left would not see that"),
    ("text", r"final a = [1]; print('$a ${grow(a, 2)}');", "`grow` changes a collection it is given, and what stands to its left would not see that"),
    ("plus", r"final a = [1, 2]; print(a + [pop(a)]);", "`pop` changes a collection it is given, and what stands to its left would not see that"),
    ("index", r"final a = [1, 0]; print(a[pop(a)]);", "`pop` changes a collection it is given, and what stands to its left would not see that"),
    ("assigned", r"final a = [1, 2]; a[0] = pop(a); print(a);", "`pop` changes a collection it is given, and `a` would not see that"),
    ("compound", r"final a = [1, 2]; a[0] += pop(a); print(a);", "`pop` changes a collection it is given, and `a` would not see that"),
    ("listed_first", r"final a = [1]; print([a, grow(a, 2)]);", "`grow` changes a collection it is given, and what stands to its left would not see that"),
    ("listed_last", r"final a = [1]; print([grow(a, 2), a]);", "`grow` changes a collection it is given, and `a` would not see that"),
    ("map", r"final a = [1]; print({'x': a, 'y': grow(a, 2)});", "`grow` changes a collection it is given, and what stands to its left would not see that"),
    ("record", r"final a = [1]; final r = (a, grow(a, 2)); print(r.$1);", "`grow` changes a collection it is given, and what stands to its left would not see that"),
    ("object", r"final b = Bag(); print([b.all(), [b.take()]]);", "`take` changes `items` in place, and what stands to its left would not see that"),
    ("repeated", r"final a = [1]; print([for (final i in [2, 3]) grow(a, i)]);", "`grow` changes a collection it is given, and what stands to its left would not see that"),
    ("counted", r"final a = [1]; print([for (var i = 2; i < 4; i++) grow(a, i)]);", "`grow` changes a collection it is given, and what stands to its left would not see that"),
    ("mapped", r"final a = [1]; print([2, 3].map((i) => grow(a, i)).toList());", "`grow` changes a collection it is given, and `a` would not see that"),
    ("spread", r"final rows = [[1], [2]]; print([...rows, grow(rows[0], 9)]);", "`grow` changes a collection it is given, and what stands to its left would not see that"),
    ("kept_and_read", r"final m = <String, int>{}; print('${lookup(m, 'a')} ${m.length}');", "`lookup` changes a collection it is given, and `m` would not see that"),
    ("kept_twice", r"final m = <String, int>{}; print('${put(m, 'a', 1)} ${put(m, 'a', 2)}');", "`put` changes a collection it is given, and `m` would not see that"),
    ("counted_on", r"final m = <String, int>{}; print('${next(m)} ${next(m)}');", "`next` changes a collection it is given, and `m` would not see that"),
    ("contained", r"final a = [1, 2]; print(a.contains(pop(a)));", "`pop` changes a collection it is given, and what stands to its left would not see that"),
];

/// An operand sees what the ones after it change, as in Dart.
#[test]
fn operands_see_what_later_ones_change() {
    assert_flavored_output("dart_operand_order", "dart", ORDER, ORDER_PRINTS);
}

/// A function that changes a collection an earlier operand names, or holds.
#[test]
fn a_change_an_earlier_operand_would_miss_is_refused() -> std::io::Result<()> {
    for (name, body, wanted) in REFUSED {
        let source = format!("{HELPERS}void main() {{ {body} }}");
        let said = refused_errors(&format!("dart_operand_{name}"), &source)?;
        assert!(said.contains(wanted), "{name}: {said}");
        assert_eq!(said.matches("Dart flavor:").count(), 1, "{name}: {said}");
    }
    Ok(())
}
