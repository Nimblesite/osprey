//! An operator is a method, and a text asks each object in it for its
//! `toString()` ([FLAVOR-DART-OPERATOR-CALLS]). Each of them counts as a call:
//! for what lazy code reads, for what changes under it or under a loop, and for
//! the order that things run in. What each running program prints is Dart's by
//! its language rules.
use super::assert_flavored_output;
use super::lazy_reads::{refuses, Cases, LAZY};

const LENGTH: &str = "may get another length while a loop goes over it";
const OTHER_ITEM: &str = "while a loop goes over";
const EARLY: &str = "would run for every item at once";

/// Each method reads `n`.
const READS: &str = "class V { int n; V(this.n); bool operator ==(Object o) => o is V && o.n == n; \
    int get hashCode => 1; bool operator <(V o) => n < o.n; bool operator <=(V o) => n <= o.n; \
    bool operator >(V o) => n > o.n; bool operator >=(V o) => n >= o.n; int operator [](int i) => n + i; \
    String toString() => 'v$n'; } \
    class H { V v; H(this.v); String show() => '$v'; bool has(V o) => v == o; } \
    bool same(V a, V b) => a == b; String shown<T>(T t) => '$t'; \
    Iterable<bool> each(V a, V b) sync* { yield a == b; } ";

/// `READ`, which reads an object, in lazy code, before the object changes.
macro_rules! read {
    ($read:literal) => {
        (
            LAZY,
            READS,
            concat!(
                "final v = V(1); final w = V(10); final vs = [v]; final h = H(v); final g = c.map((e) => ",
                $read,
                "); v.n = 10; print(g.toList());"
            ),
        )
    };
}

const READ: Cases<18> = [
    read!("v == w"),
    read!("v != w"),
    read!("v < w"),
    read!("v <= w"),
    read!("v > w"),
    read!("v >= w"),
    read!("v[0]"),
    read!("'$v'"),
    read!("'$vs'"),
    read!("vs.join()"),
    read!("vs.contains(w)"),
    read!("vs.indexOf(w)"),
    read!("same(v, w)"),
    read!("shown(v)"),
    read!("h.show()"),
    read!("h.has(w)"),
    read!("vs[0] == w"),
    (
        LAZY,
        READS,
        "final v = V(1); final g = each(v, V(10)); v.n = 10; print(g.toList());",
    ),
];

/// Each method writes `n`.
const WRITES: &str = "int n = 0; class V { int k = 0; bool operator ==(Object o) { n = 10; return true; } \
    int get hashCode => 1; bool operator <(V o) { n = 10; return true; } int operator [](int i) { n = 10; return i; } \
    void operator []=(int i, int x) { n = x; } String toString() { n = 10; return 'v'; } } ";

/// `WRITE`, which writes `n`, before lazy code that reads that has run.
macro_rules! written {
    ($write:literal) => {
        (
            LAZY,
            WRITES,
            concat!(
                "final v = V(); final vs = [V()]; final g = c.map((e) => e + n); ",
                $write,
                " print(g.toList());"
            ),
        )
    };
}

const WRITTEN: Cases<17> = [
    written!("print(v == V());"),
    written!("if (v != V()) print(1);"),
    written!("print(v < V() ? 1 : 2);"),
    written!("print(v[0]);"),
    written!("v[0] = 10;"),
    written!("v[0] += 10;"),
    written!("v..[0] = 10;"),
    written!("print('$v');"),
    written!("print('$vs');"),
    written!("print(v);"),
    written!("print(vs);"),
    written!("print(vs.join());"),
    written!("final b = StringBuffer(); b.write(v); print(b);"),
    written!("print(vs.contains(v));"),
    written!("print({v, V()}.length);"),
    written!("print([v, V()].toSet().length);"),
    written!("while (v == V()) { break; }"),
];

/// Each method changes the list that a loop goes over.
const GROWS: &str = "final l = [3, 1, 2]; class V implements Comparable<V> { int k = 0; \
    bool operator ==(Object o) { l.add(5); return true; } int get hashCode => 1; \
    bool operator >=(V o) { l.add(5); return true; } int operator [](int i) { l.add(5); return i; } \
    void operator []=(int i, int x) { l.add(5); } String toString() { l.add(5); return 'v'; } \
    int compareTo(V o) { l.add(5); return 0; } } \
    class W extends V {} enum K { a; String toString() { l.add(5); return 'k'; } } ";

macro_rules! looped {
    ($told:expr, $ahead:expr, $body:literal) => {
        (
            $told,
            $ahead,
            concat!(
                "final v = V(); final vs = [V(), V()]; for (final x in l) { ",
                $body,
                " print(x); }"
            ),
        )
    };
}

const LOOPED: Cases<16> = [
    looped!(LENGTH, GROWS, "print(v == V());"),
    looped!(LENGTH, GROWS, "print(v != V());"),
    looped!(LENGTH, GROWS, "print(v >= V());"),
    looped!(LENGTH, GROWS, "print(v[x]);"),
    looped!(LENGTH, GROWS, "v[x] = 1;"),
    looped!(LENGTH, GROWS, "final s = 'a$v'; print(s);"),
    looped!(LENGTH, GROWS, "print(v);"),
    looped!(LENGTH, GROWS, "print(W());"),
    looped!(LENGTH, GROWS, "print('${K.a}');"),
    looped!(LENGTH, GROWS, "print(vs.join());"),
    looped!(LENGTH, GROWS, "print(vs.contains(v));"),
    looped!(LENGTH, GROWS, "vs.sort();"),
    looped!(LENGTH, GROWS, "print({1: v});"),
    (
        LENGTH,
        GROWS,
        "final v = V(); l.forEach((x) { print('$v $x'); });",
    ),
    (
        LENGTH,
        GROWS,
        "final v = V(); print(l.any((x) => v == V() && x > 5));",
    ),
    looped!(
        OTHER_ITEM,
        "final l = [3, 1, 2]; class V { bool operator ==(Object o) { l[2] = 5; return true; } int get hashCode => 1; }",
        "print(v == V());"
    ),
];

const SHOWS: &str =
    "class V { int k = 0; bool operator ==(Object o) { print('eq'); return true; } \
    int get hashCode => 1; int operator [](int i) { print('at'); return i; } \
    String toString() { print('text'); return 'v'; } } ";

const SHOWN: Cases<4> = [
    (EARLY, SHOWS, "final v = V(); final g = c.map((e) => v == V()); print('before'); print(g.toList());"),
    (EARLY, SHOWS, "final v = V(); final g = c.map((e) => v[e]); print('before'); print(g.toList());"),
    (EARLY, SHOWS, "final v = V(); final g = c.map((e) => '$v'); print('before'); print(g.toList());"),
    (EARLY, SHOWS, "final v = V(); final g = c.where((e) => [v].contains(V())); print('before'); print(g.toList());"),
];

#[test]
fn what_an_operator_or_a_text_reads_in_lazy_code_stays_the_same() -> std::io::Result<()> {
    refuses("operator_read", READ)
}

#[test]
fn an_operator_or_a_text_that_writes_changes_what_lazy_code_reads() -> std::io::Result<()> {
    refuses("operator_written", WRITTEN)
}

#[test]
fn an_operator_or_a_text_may_not_change_what_a_loop_goes_over() -> std::io::Result<()> {
    refuses("operator_looped", LOOPED)
}

#[test]
fn an_operator_or_a_text_that_prints_shows_when_lazy_code_runs() -> std::io::Result<()> {
    refuses("operator_shown", SHOWN)
}

#[test]
fn an_operator_or_a_text_that_changes_a_list_is_told_to_its_other_names() -> std::io::Result<()> {
    refuses("operator_alias", [
        (
            "would not see that, as it does in Dart",
            "class V { final List<int> l = [1]; bool operator ==(Object o) { l.add(2); return true; } int get hashCode => 1; }",
            "final v = V(); final a = v.l; if (v == V()) print(a); print(c);",
        ),
        (
            "would not see that, as it does in Dart",
            "class V { final List<int> l; V(this.l); String toString() { l.add(2); return 'v'; } }",
            "final a = [1]; final v = V(a); print('$v'); print(a); print(c);",
        ),
    ])
}

/// The classes above are there, but numbers and texts have operators of their
/// own, whatever a class declares.
const RUNS: &str = r"
class C {
  int n;
  C(this.n);
  C operator +(int o) => C(n + o);
  int operator [](int i) => n + i;
  bool operator <(C o) => n < o.n;
  bool operator ==(Object o) => o is C && o.n == n;
  int get hashCode => n;
  String toString() => 'C$n';
}
class P { final String name; final int id; P(this.name, this.id); String get label => '$name#$id'; int twice() => id * 2; }
int add(int a, int b) => a + b;
Iterable<String> all(List<P> ps) sync* { for (final p in ps) { if (p.id == 0) continue; yield '${p.name}${p.id}'; } }
void main() {
  final c = C(1);
  final xs = [3, 1, 2];
  final ps = [P('a', 1), P('b', 2)];
  final set = {1, 2};
  final b = StringBuffer();
  final sums = xs.map((e) => e + 1);
  final calls = xs.map((e) => add(e, 2));
  final texts = xs.map((e) => 'i$e');
  final labels = ps.map((p) => '${p.id} ${p.label} ${p.twice()}');
  final ones = xs.where((e) => e == 1);
  final few = ps.where((p) => p.id < 2 && p.name != 'b').map((p) => p.name);
  final items = [0, 1].map((i) => xs[i] + xs[i + 1]);
  final known = xs.where((e) => set.contains(e));
  final gen = all(ps);
  final made = List.generate(2, (i) => 'r$i');
  c.n = 9;
  b.write('x');
  for (final t in texts) { b.write(t); }
  print('${sums.toList()} ${calls.toList()} ${labels.toList()}');
  print('${ones.toList()} ${few.toList()} ${items.toList()} ${known.toList()}');
  print('${gen.toList()} $made $b $c');
  for (final x in xs) { print('$x ${c == C(9)} ${c < C(x)} ${c[x]}'); }
}
";

const RUNS_SAY: &str = "\
[4, 2, 3] [5, 3, 4] [1 a#1 2, 2 b#2 4]
[1] [a] [4, 3] [1, 2]
[a1, b2] [r0, r1] xi3i1i2 C9
3 true false 12
1 true false 10
2 true false 11
";

#[test]
fn operators_of_plain_values_call_nothing() {
    assert_flavored_output("dart_operator_plain", "dart", RUNS, RUNS_SAY);
}

/// Each operator and text runs once, in its turn. A text whose `toString` changes
/// what a later value reads is refused: that is in `text_order.rs`.
const ORDER: &str = r"
final c = [3, 1, 2];
int n = 0;
class V {
  bool operator ==(Object o) { n = n + 1; c.add(n); return true; }
  int get hashCode => 1;
  int operator [](int i) { n = n + 1; return i; }
  String toString() { n = n + 1; c.add(n); return 'v'; }
}
void two(int a, int b) { print('$a $b'); }
void main() {
  final v = V();
  print('$v');
  print('$n $v');
  print('$n');
  print('$v $c');
  print('$c ${v == V()} $n');
  print([n, v[1], n]);
  two(n, v[1]);
  two(v[1], n);
}
";

const ORDER_SAYS: &str = "\
v
1 v
2
v [3, 1, 2, 1, 2, 3]
[3, 1, 2, 1, 2, 3, 4] true 4
[4, 1, 5]
5 1
1 7
";

#[test]
fn an_operator_and_a_text_run_in_their_turn() {
    assert_flavored_output("dart_operator_order", "dart", ORDER, ORDER_SAYS);
}
