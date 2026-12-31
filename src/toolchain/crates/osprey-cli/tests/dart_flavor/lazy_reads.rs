//! Changes to what lazy code still reads ([FLAVOR-DART-LAZY-READS]): a
//! variable, a field or a list, read by the function of a `map` or by the body
//! of a `sync*`. Dart runs both when an item is asked for, so it sees the
//! change. What each running program prints is Dart's by its language rules.
use super::{assert_flavored_output, refused_errors};

pub(super) const LAZY: &str = "while lazy code may still read it";
const HELD: &str = "as it does in Dart";

/// What is refused, what stands ahead of `main`, and `main`.
pub(super) type Cases<const N: usize> = [(&'static str, &'static str, &'static str); N];

const SCALARS: Cases<17> = [
    (LAZY, "", "var n = 0; final g = c.map((e) => e + n); n = 10; print(g.toList());"),
    (LAZY, "", "var n = 0; final g = c.where((e) => e > n); n = 2; print(g.toList());"),
    (LAZY, "", "var n = 0; final g = c.expand((e) => [e, n]); n = 2; print(g.toList());"),
    (LAZY, "", "var n = 0; for (final x in c.map((e) => e + n)) { n = 10; print(x); }"),
    (LAZY, "", "var n = 0; final g = c.map((e) => e + n); n++; print(g.join(','));"),
    (LAZY, "", "var n = 0; final g = c.map((e) => e + n); n += 5; print([...g]);"),
    (LAZY, "", "var n = 0; final g = c.where((e) => e > n); n = 1; print(g.length);"),
    (LAZY, "", "var n = 0; final g = c.map((e) => e + n); if (c.length > 1) { n = 3; } print(g.first);"),
    (LAZY, "", "var n = 0; final g = c.map((e) => e + n); for (var i = 0; i < 2; i++) { print(g.toList()); n += 1; }"),
    (LAZY, "", "var n = 0; final g = c.map((e) => e + n).map((e) => e + 1); n = 10; print(g.toList());"),
    (LAZY, "", "var n = 0; final g = c.map((e) => e + n).take(2); n = 10; print(g.toList());"),
    (LAZY, "", "var n = 0; final all = [c.map((e) => e + n)]; n = 10; print(all[0].toList());"),
    (LAZY, "", "var n = 0; final g = {1: 2}.entries.map((e) => e.value + n); n = 3; print(g.toList());"),
    (LAZY, "", "var n = 0; int add(int e) => e + n; final g = c.map(add); n = 10; print(g.toList());"),
    (LAZY, "", "var n = 0; int add(int e) => e + n; final g = c.map((e) => add(e)); n = 10; print(g.toList());"),
    (LAZY, "", "var n = 0; void bump() { n = 10; } final g = c.map((e) => e + n); bump(); print(g.toList());"),
    (LAZY, "", "var c = [1]; var s = 'a'; final g = c.map((e) => '$e$s'); s = 'b'; print(g.toList());"),
];

const A: &str = "class A { int n = 0; void put(int v) { n = v; } set all(int v) { n = v; } \
    Iterable<int> over(List<int> l) => l.map((e) => e + n); \
    Iterable<int> gen() sync* { yield n; yield n + 1; } }";
const TOP: &str = "int n = 0; int add(int e) => e + n; void put() { n = 10; } \
    Iterable<int> gen() sync* { yield 1 + n; yield 2 + n; } \
    Iterable<int> both() sync* { yield* gen(); }";

const FIELDS: Cases<15> = [
    (LAZY, A, "final a = A(); final g = c.map((e) => e + a.n); a.n = 10; print(g.toList());"),
    (LAZY, A, "final a = A(); final g = c.map((e) => e + a.n); a.put(10); print(g.toList());"),
    (LAZY, A, "final a = A(); final g = c.map((e) => e + a.n); a.all = 10; print(g.toList());"),
    (LAZY, A, "final a = A(); final g = a.over(c); a.n = 10; print(g.toList());"),
    (LAZY, A, "final a = A(); final g = a.gen(); a.n = 10; print(g.toList());"),
    (LAZY, A, "var a = A(); final g = c.map((e) => e + a.n); a = A(); a.n = 7; print(g.toList());"),
    (LAZY, TOP, "final g = c.map((e) => e + n); n = 10; print(g.toList());"),
    (LAZY, TOP, "final g = c.map(add); n = 10; print(g.toList());"),
    (LAZY, TOP, "final g = c.map((e) => add(e)); put(); print(g.toList());"),
    (LAZY, TOP, "for (final x in gen()) { n = 10; print(x); }"),
    (LAZY, TOP, "for (final x in gen()) { put(); print(x); }"),
    (LAZY, TOP, "final g = both(); n = 10; print(g.toList());"),
    (
        LAZY,
        "class S { static int n = 0; }",
        "final g = c.map((e) => e + S.n); S.n = 10; print(g.toList());",
    ),
    (
        LAZY,
        "class B { final List<int> l = [1]; Iterable<int> g() => [1, 2].where((e) => l.contains(e)); }",
        "final b = B(); final g = b.g(); b.l.add(2); print(g.toList()); print(c);",
    ),
    (
        LAZY,
        "int n = 0; void use(Iterable<int> i) { for (final x in i) { n = 10; print(x); } }",
        "use(c.map((e) => e + n));",
    ),
];

const ALL: &str = "Iterable<int> all(List<int> a) sync* { for (final x in a) { yield x; } } \
    Iterable<int> star(List<int> a) sync* { yield* a; }";
const HOLDER: &str = "class B { List<int> v = [3, 1, 2]; \
    Iterable<int> all() sync* { for (final x in v) { yield x; } } }";

const LISTS: Cases<9> = [
    (LAZY, ALL, "for (final x in all(c)) { c[2] = 5; print(x); }"),
    (LAZY, ALL, "for (final x in all(c)) { c.add(x); print(x); }"),
    (HELD, ALL, "final g = star(c); c[2] = 5; print(g.toList());"),
    (HELD, ALL, "final g = all(c); c.add(5); print(g.toList());"),
    (
        LAZY,
        HOLDER,
        "final b = B(); for (final x in b.all()) { b.v[2] = 5; print(x); } print(c);",
    ),
    (
        HELD,
        "",
        "final o = [5]; final g = c.map((e) => e + o[0]); o[0] = 9; print(g.toList());",
    ),
    (
        HELD,
        "",
        "final o = [5]; final g = c.map((e) => e + o.length); o.add(9); print(g.toList());",
    ),
    (
        HELD,
        "",
        "final o = {1: 5}; final g = c.map((e) => e + (o[1] ?? 0)); o[1] = 9; print(g.toList());",
    ),
    (
        HELD,
        "",
        "final o = {1}; final g = c.where((e) => o.contains(e)); o.add(2); print(g.toList());",
    ),
];

const LEND: &str = "Iterable<int> ap(List<int> l, int Function(int) f) => l.map(f); \
    Iterable<int> twice(List<int> l, int Function(int) f) => l.map((e) => f(e) * 2); \
    Iterable<int> gen(List<int> l, int Function(int) f) sync* { for (final x in l) { yield f(x); } } \
    Iterable<int> far(List<int> l, int Function(int) f) => ap(l, f);";

const GIVEN: Cases<6> = [
    (
        LAZY,
        LEND,
        "var n = 0; final g = ap(c, (e) => e + n); n = 3; print(g.toList());",
    ),
    (
        LAZY,
        LEND,
        "var n = 0; final g = twice(c, (e) => e + n); n = 3; print(g.toList());",
    ),
    (
        LAZY,
        LEND,
        "var n = 0; final g = gen(c, (e) => e + n); n = 3; print(g.toList());",
    ),
    (
        LAZY,
        LEND,
        "var n = 0; final g = far(c, (e) => e + n); n = 3; print(g.toList());",
    ),
    (
        LAZY,
        LEND,
        "var n = 0; for (final x in ap(c, (e) => e + n)) { n = 3; print(x); }",
    ),
    (
        HELD,
        LEND,
        "final o = [1]; final g = ap(c, (e) => e + o[0]); o[0] = 3; print(g.toList());",
    ),
];

const KEPT: &str = "class V { int Function(int) f; V(this.f); \
    Iterable<int> g(List<int> l) => l.map(f); \
    Iterable<int> h(List<int> l) => l.map((e) => f(e) * 2); \
    int go(int e) => f(e); \
    Iterable<int> gen() sync* { yield f(1); } }";

const FROM_FIELDS: Cases<7> = [
    (LAZY, "typedef F = int Function(int); class T { final F f; T(this.f); Iterable<int> g(List<int> l) => l.map(f); }", "var n = 0; final v = T((e) => e + n); final g = v.g(c); n = 3; print(g.toList());"),
    (LAZY, KEPT, "var n = 0; final v = V((e) => e + n); final g = v.g(c); n = 3; print(g.toList());"),
    (LAZY, KEPT, "var n = 0; final v = V((e) => e + n); final g = v.h(c); n = 3; print(g.toList());"),
    (LAZY, KEPT, "var n = 0; final v = V((e) => e + n); final g = v.gen(); n = 3; print('$c${g.toList()}');"),
    (LAZY, KEPT, "var n = 0; final v = V((e) => e + n); final g = c.map((e) => v.f(e)); n = 3; print(g.toList());"),
    (LAZY, KEPT, "var n = 0; final v = V((e) => e); v.f = (e) => e * n; final g = v.g(c); n = 3; print(g.toList());"),
    (LAZY, KEPT, "final v = V((e) => e); final g = v.g(c); v.f = (e) => 7; print(g.toList());"),
];

const LISTED: &str =
    "Iterable<int> ap(List<int> l, List<int Function(int)> fs) => l.map((e) => fs[0](e)); \
    Iterable<int> gen(List<int Function(int)> fs) sync* { for (final f in fs) { yield f(3); } } \
    int Function(int) pick(int Function(int) f) => f; \
    class B { final List<int Function(int)> fs; B(this.fs); \
    Iterable<int> g(List<int> l) => l.map((e) => fs[0](e)); }";
const USE: &str = "void use(Iterable<int> i, void Function() f) { f(); print(i.toList()); }";

const NOT_FOLLOWED: Cases<20> = [
    (LAZY, "", "var n = 0; final fs = [(int e) => e + n]; final g = c.map((e) => fs[0](e)); n = 10; print(g.toList());"),
    (LAZY, "", "var n = 0; final fs = {'a': (int e) => e + n}; final g = c.map((e) => fs['a']!(e)); n = 10; print(g.toList());"),
    (LAZY, "", "var n = 0; final fs = [(int e) => e + n]; final f = fs[0]; final g = c.map((e) => f(e)); n = 10; print(g.toList());"),
    (LAZY, "", "var n = 0; final fs = [(int e) => e + n]; final g = c.map((e) { final f = fs[0]; return f(e); }); n = 10; print(g.toList());"),
    (LAZY, "", "var n = 0; final fs = [(int e) => e + n]; final g = fs.map((f) => f(3)); print(c); n = 10; print(g.toList());"),
    (LAZY, "", "var n = 0; final fs = [(int e) => e > n]; final g = c.where((e) => fs[0](e)); n = 10; print(g.toList());"),
    (LAZY, "", "var n = 0; final fs = [[(int e) => e + n]]; final g = c.map((e) => fs[0][0](e)); n = 10; print(g.toList());"),
    (LAZY, "", "var n = 0; final fs = <int Function(int)>[]; fs.add((e) => e + n); final g = c.map((e) => fs[0](e)); n = 10; print(g.toList());"),
    (LAZY, "", "var n = 0; final fs = [(int e) => e + n]; void put() { n = 10; } final g = c.map((e) => fs[0](e)); put(); print(g.toList());"),
    (LAZY, "", "var n = 0; final fs = [(int e) => e + n]; for (final x in c.map((e) => fs[0](e))) { n = 10; print(x); }"),
    (LAZY, "", "final o = [1]; final fs = [(int e) => e + o[0]]; final g = c.map((e) => fs[0](e)); o[0] = 5; print(g.toList());"),
    (LAZY, LISTED, "var n = 0; final g = ap(c, [(e) => e + n]); n = 10; print(g.toList());"),
    (LAZY, LISTED, "var n = 0; final g = gen([(e) => e + n]); print(c); n = 10; print(g.toList());"),
    (LAZY, LISTED, "var n = 0; final h = pick((x) => x + n); final g = c.map((e) => h(e)); n = 10; print(g.toList());"),
    (LAZY, LISTED, "var n = 0; final g = B([(e) => e + n]).g(c); n = 10; print(g.toList());"),
    (LAZY, KEPT, "var n = 0; final vs = [V((e) => e + n)]; final g = c.map((e) => vs[0].f(e)); n = 10; print(g.toList());"),
    (LAZY, KEPT, "var n = 0; final vs = [V((e) => e + n)]; final g = vs.map((v) => v.f(3)); print(c); n = 10; print(g.toList());"),
    (LAZY, KEPT, "var n = 0; final vs = [V((e) => e + n)]; final g = c.map((e) => vs[0].go(e)); n = 10; print(g.toList());"),
    (LAZY, USE, "var n = 0; use(c.map((e) => e + n), () { n = 10; });"),
    (LAZY, USE, "var n = 0; final fs = [(int e) => e + n]; use(c.map((e) => fs[0](e)), () { n = 10; });"),
];

pub(super) fn refuses<const N: usize>(name: &str, cases: Cases<N>) -> std::io::Result<()> {
    for (at, (told, ahead, main)) in cases.into_iter().enumerate() {
        let list = if main.contains("var c =") {
            ""
        } else {
            "final c = [3, 1, 2];"
        };
        let source = format!("{ahead}\nvoid main() {{ {list} {main} }}\n");
        let errors = refused_errors(&format!("dart_lazy_{name}_{at}"), &source)?;
        assert!(errors.contains(told), "{main}: {errors}");
    }
    Ok(())
}

#[test]
fn a_variable_that_a_lazy_function_reads_stays_the_same() -> std::io::Result<()> {
    refuses("scalar", SCALARS)
}

#[test]
fn a_field_or_a_variable_outside_that_lazy_code_reads_stays_the_same() -> std::io::Result<()> {
    refuses("field", FIELDS)
}

#[test]
fn a_list_that_lazy_code_reads_stays_the_same() -> std::io::Result<()> {
    refuses("list", LISTS)
}

#[test]
fn a_function_handed_on_to_lazy_code_counts_as_its_own() -> std::io::Result<()> {
    refuses("given", GIVEN)
}

#[test]
fn a_function_that_lazy_code_calls_from_a_field_is_followed() -> std::io::Result<()> {
    refuses("kept", FROM_FIELDS)
}

#[test]
fn a_function_that_can_not_be_followed_may_read_anything() -> std::io::Result<()> {
    refuses("unknown", NOT_FOLLOWED)
}

const RUNS: &str = r"
class A { int n = 0; A(int v) { n = v; } int sum(List<int> l) { for (final x in l.where((e) => e > n)) { return x; } return 0; } }
int top = 1;
Iterable<int> all(List<int> a) sync* { for (final x in a) { yield x; } }
Iterable<int> gen() sync* { yield top; }
Iterable<int> upTo(int m) sync* { var i = 0; while (i < m) { yield i; i++; } }
Iterable<int> ap(List<int> l, int Function(int) f) => l.map(f);
class V { int Function(int) f; V(this.f); Iterable<int> g(List<int> l) => l.map(f); }
int run(int Function() f) => f();
void main() {
  final c = [3, 1, 2];
  final kept = all(c).toList();
  c[2] = 5;
  print('$kept $c');
  var n = 0;
  final g = c.map((e) => e + n).toList();
  final s = c.where((e) => e > n).toSet();
  final h = ap(c, (e) => e + n).toList();
  n = 10;
  print('$g $s $h $n');
  final f = () => n;
  n = 4;
  print(run(f));
  var count = 0;
  for (final x in c.map((e) => e * 2)) { count++; print('$x $count'); }
  for (var i = 1; i < 3; i++) { final m = c.map((e) => e * i); print(m.toList()); }
  for (final x in [1, 2]) { var k = x; final m = [1].map((e) => e * k); print(m.toList()); }
  var again = [1].map((e) => e + n);
  print(again.toList());
  n = 5;
  again = [1].map((e) => e + n);
  print(again.toList());
  final first = gen().toList();
  top = 2;
  print('$first ${gen().toList()}');
  print('${upTo(3).toList()} ${upTo(2).toList()}');
  final a = A(0);
  print(a.sum([1, 2]));
  a.n = 1;
  print(a.sum([1, 2]));
  final v = V((e) => e + n);
  var other = 0;
  final held = v.g([1]);
  other = 4;
  print('${held.toList()} $other');
  n = 3;
  print(v.g([1]).toList());
  final fs = [(int e) => e + n];
  final now = c.map((e) => fs[0](e)).toList();
  final later = c.map((e) => fs[0](e));
  other = 5;
  print('${later.toList()} $other');
  n = 1;
  print('$now ${c.map((e) => fs[0](e)).toList()}');
  var turns = 0;
  final out = <int>[];
  for (final x in c.map((e) => fs[0](e))) { turns++; out.add(x); }
  print('$out $turns');
}
";

const RUNS_SAY: &str = "\
[3, 1, 2] [3, 1, 5]
[3, 1, 5] {3, 1, 5} [3, 1, 5] 10
4
6 1
2 2
10 3
[3, 1, 5]
[6, 2, 10]
[1]
[2]
[5]
[6]
[1] [2]
[0, 1, 2] [0, 1]
1
2
[6] 4
[4]
[6, 4, 8] 5
[6, 4, 8] [4, 2, 6]
[4, 2, 6] 3
";

#[test]
fn what_lazy_code_has_read_may_change() {
    assert_flavored_output("dart_lazy_reads", "dart", RUNS, RUNS_SAY);
}
