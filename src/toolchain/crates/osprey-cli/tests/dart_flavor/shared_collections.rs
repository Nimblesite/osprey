//! Which names may hold one collection at a point of a Dart program
//! ([FLAVOR-DART-COLLECTION-ALIASES], #901): programs in which nothing else
//! could miss a change run, and each way to lose one is refused.
use super::{assert_flavored_output, refused_errors};

#[path = "constant_collections.rs"]
mod constant_collections;

const GIVEN_AND_TAKEN: &str = r"
List<int> grow(List<int> xs) { xs.add(1); return xs; }
int count(List<int> xs) { var ys = xs; ys.add(1); return ys.length; }
class Bag { int n = 0; void fill(int x) { n += x; } }
class Tin { int n = 0; void fill(List<int> xs) { n += xs.length; } }
class Jar { void fill(List<int> xs) { xs.add(1); } }
class Node {
  List<int> v = [];
  Node? up;
  Node next() { final n = Node(); n.up = this; return n; }
}

void main() {
  var a = [0];
  a = grow(a);
  a = grow(grow(a));
  print(a);
  var b = a;
  b.add(5);
  print(b);
  print(count([1, 2]));
  final bag = Bag();
  final k = 3;
  bag.fill(k);
  print(bag.n + k);
  final tin = Tin();
  final held = [3];
  tin.fill(held);
  print('${tin.n} $held');
  Jar().fill([1]);
  final spare = [1];
  var two = [2];
  if (spare.length > 5) { two = spare; }
  two.add(3);
  print(two);
  var one = [1];
  for (var i = 0; i < 3; i++) { one = grow(one); }
  print(one);
  var n = Node();
  for (var i = 0; i < 3; i++) { n.v.add(i); n = n.next(); }
  Node? at = n;
  while (at != null) { print(at.v); at = at.up; }
}
";

const IN_PIECES: &str = r"
class Chunks {
  List<List<int>> out = [];
  List<int> cur = [];
  void flush() { if (cur.isEmpty) return; out.add(cur); cur = []; }
  void add(int x) { if (x.isOdd) flush(); cur.add(x); }
}

class Grid {
  List<List<int>> rows = [];
  void line(int n) {
    final r = <int>[];
    for (var i = 0; i < n; i++) r.add(i);
    rows.add(r);
  }
}

class Shelf {
  Object? last;
  List<Object> seen = [];
  void keep(Object e) { last = e; seen.add(e); }
}

void main() {
  final chunks = Chunks();
  for (final x in [1, 2, 3, 4, 5]) { chunks.add(x); }
  chunks.flush();
  print(chunks.out);
  final out = <List<int>>[];
  var row = <int>[];
  void flush() { if (row.isNotEmpty) { out.add(row); row = []; } }
  for (var i = 0; i < 5; i++) { if (i.isEven) flush(); row.add(i); }
  flush();
  print(out);
  final grid = Grid();
  for (var i = 0; i < 3; i++) { grid.line(i); grid.rows[i].add(7); grid.rows.last.add(8); }
  print(grid.rows);
  final log = <String>[];
  void note(String m) { log.add(m); }
  void both(List<int> xs) { note('a${xs.length}'); note('b'); }
  final a = [1];
  both(a);
  a.add(2);
  both(a);
  print(log);
  final groups = <int, List<int>>{};
  for (final x in [1, 2, 3]) { groups.putIfAbsent(x % 2, () => []).add(x); }
  print(groups[1]);
  print(groups[0]);
  final shelf = Shelf();
  shelf.keep('a');
  shelf.keep(2);
  print('${shelf.last} ${shelf.seen.length}');
}
";

const PASSED_ON: &str = r"
class Obj { List<int> v = [1]; void go() { v.add(9); } }
class Box { dynamic o; Box(this.o); }
class Holder { Box b; Holder(this.b); }
int size(List<int> x) => x.length;
int run(int Function(List<int>) f, List<int> a) => f(a);
List<int> twice(List<int> x) => [...x, ...x];
int inc(int x) => x + 1;
List<int> make() => [1];

class Index {
  final Map<String, List<int>> lists = {};
  void fill() { lists.putIfAbsent('a', make); lists.putIfAbsent('b', () => make()); }
}

void main() {
  final o = Obj();
  final h = Holder(Box('x'));
  final xs = o.v;
  print(xs);
  o.go();
  print('${o.v} ${h.b.o}');
  final q = Obj();
  final r = Holder(Box(q));
  q.go();
  final ys = [...(r.b.o as Obj).v];
  q.go();
  print('$ys ${q.v}');
  final a = [1];
  final n = run(size, a);
  a.add(n);
  print(a);
  final g = twice;
  List<int> b = g(a);
  b.add(3);
  print('$b $a');
  final List<int> m = a.map(inc).toList();
  a.add(4);
  m.add(5);
  print('$m $a');
  final rows = [[1], [2]];
  final sizes = rows.map(size).toList();
  rows[0].add(7);
  print('$sizes $rows');
  final index = Index();
  index.fill();
  index.lists.putIfAbsent('b', make).add(9);
  print('${index.lists['a']} ${index.lists['b']}');
  final fresh = () => [1];
  final held = <String, List<int>>{};
  held.putIfAbsent('a', fresh);
  held.putIfAbsent('b', fresh);
  held['a']!.add(2);
  print('${held['a']} ${held['b']}');
}
";

#[test]
fn collections_given_and_taken_run_as_in_dart() {
    assert_flavored_output(
        "dart_given_and_taken",
        "dart",
        GIVEN_AND_TAKEN,
        concat!(
            "[0, 1, 1, 1]\n",
            "[0, 1, 1, 1, 5]\n",
            "3\n",
            "6\n",
            "1 [3]\n",
            "[2, 3]\n",
            "[1, 1, 1, 1]\n",
            "[]\n",
            "[2]\n",
            "[1]\n",
            "[0]\n",
        ),
    );
}

#[test]
fn collections_built_in_pieces_run_as_in_dart() {
    assert_flavored_output(
        "dart_in_pieces",
        "dart",
        IN_PIECES,
        concat!(
            "[[1, 2], [3, 4], [5]]\n",
            "[[0, 1], [2, 3], [4]]\n",
            "[[7, 8], [0, 7, 8], [0, 1, 7, 8]]\n",
            "[a1, b, a2, b]\n",
            "[1, 3]\n",
            "[2]\n",
            "2 2\n",
        ),
    );
}

#[test]
fn collections_passed_on_by_functions_and_untyped_fields_run_as_in_dart() {
    assert_flavored_output(
        "dart_passed_on",
        "dart",
        PASSED_ON,
        concat!(
            "[1]\n",
            "[1, 9] x\n",
            "[1, 9] [1, 9, 9]\n",
            "[1, 1]\n",
            "[1, 1, 1, 1, 3] [1, 1]\n",
            "[2, 2, 5] [1, 1, 4]\n",
            "[1, 1] [[1, 7], [2]]\n",
            "[1] [1, 9]\n",
            "[1, 2] [1]\n",
        ),
    );
}

/// A program that would lose a change, and what it is told.
type Lost = (&'static str, &'static str, &'static str);

const A: &str = "class A { List<int> v; A(this.v); void go() { v.add(4); } }\n";
const B: &str = "class B { List<int> i = [1]; List<int> all() => i; void go() { i.add(2); } }\n";
const PICK: &str = "List<int> pick(List<List<int>> r, int i) => r[i];\n";
const TOP: &str = "List<int> g = [1]; void bump() { g.add(2); }\n";

/// One collection with two names, or in two places.
const HELD_TWICE: [(Lost, &str); 21] = [
    (("in_list", "var a = [1]; var rows = [a]; rows[0].add(2); print(a);", "changing an item of `rows` here"), ""),
    (("in_list_first", "var a = [1]; var rows = [a]; rows.first.add(2); print(a);", "changing an item of `rows` here"), ""),
    (("added", "var a = [1]; var out = <List<int>>[]; out.add(a); out[0].add(2); print(a);", "changing an item of `out` here"), ""),
    (("added_twice", "var out = <List<int>>[]; var a = [1]; out.add(a); out.add(a); out[0].add(2); print(out);", "the other place in `out`"), ""),
    (("in_map", "var a = [1]; var m = <String, List<int>>{}; m['k'] = a; m['k']!.add(2); print(a);", "changing an item of `m` here"), ""),
    (("copied_rows", "var a = [[1]]; var b = [...a]; b[0].add(3); print(a);", "changing an item of `b` here"), ""),
    (("each_time", "var row = [0]; var out = <List<int>>[]; for (var i = 0; i < 3; i++) { row.add(i); out.add(row); } print(out);", "changing `row` here"), ""),
    (("chosen", "var a = [1]; var b = [2]; var c = a.length == 1 ? a : b; c.add(3); print(a);", "changing `c` here"), ""),
    (("cascade", "var a = [1]; var c = a..add(2); c.add(3); print(a);", "changing `c` here"), ""),
    (("swapped", "var a = [1]; var b = [2]; var t = a; a = b; b = t; b.add(8); print(t);", "changing `b` here"), ""),
    (("captured", "var a = [1]; var b = a; void go() { a.add(2); } go(); print(b);", "changing `a` here"), ""),
    (("collected", "var cur = <int>[]; final out = <List<int>>[]; void flush() { out.add(cur); } cur = [1]; flush(); cur.add(2); print(out);", "changing `cur` here"), ""),
    (("answered", "var r = [[1], [2]]; pick(r, 0).add(5); print(r);", "changing what `pick` answers"), PICK),
    (("answered_name", "var r = [[1], [2]]; var x = pick(r, 0); x.add(5); print(r);", "changing `x` here"), PICK),
    (("method_answers", "var b = B(); var c = b.all(); c.add(2); print(b.all());", "changing `c` here"), B),
    (("field_read", "var x = B(); var c = x.i; x.go(); print(c);", "`c` would not see that"), B),
    (("two_objects", "var a = [1]; var x = A(a); var y = A(a); x.go(); print(y.v);", "`v` would not see that"), A),
    (("field_to_field", "var x = B(); var y = B(); y.i = x.i; x.i.add(4); print(y.i);", "changing `i` here"), B),
    (("top_level", "var c = g; bump(); print(c);", "`bump` changes `g` in place, and `c` would not see that"), TOP),
    (("removed_whole", "var a = {'x': 1}; var b = a; b.remove('x'); print(a);", "changing `b` here"), ""),
    (("shortened", "var a = [1, 2]; var b = a; b.length = 1; print(a);", "changing `b` here"), ""),
];

/// Changes to what a constructor, a setter or a function was given.
const GIVEN: [(Lost, &str); 9] = [
    (("initializer", "var a = [1]; var x = I(a); a.add(2); print(x.v);", "changing `a` here"), "class I { List<int> v; I(List<int> z) : v = z; }\n"),
    (("body", "var a = [1]; var x = C(a); a.add(2); print(x.v);", "changing `a` here"), "class C { late List<int> v; C(List<int> z) { v = z; } }\n"),
    (("factory", "var a = [1]; var x = F.of(a); a.add(2); print(x.v);", "changing `a` here"), "class F { List<int> v; F(this.v); factory F.of(List<int> z) => F(z); }\n"),
    (("above", "var a = [1]; var x = S(a); x.go(); print(a);", "`a` would not see that"), "class P { List<int> v; P(this.v); void go() { v.add(4); } }\nclass S extends P { S(super.v); }\n"),
    (("setter", "var a = [1]; var x = T(); x.v = a; x.go(); print(a);", "`a` would not see that"), "class T { List<int> _v = []; set v(List<int> x) { _v = x; } void go() { _v.add(4); } }\n"),
    (("top_setter", "var a = [5]; k = a; go(); print(a);", "`go` changes `_k` in place, and `a` would not see that"), "List<int> _k = []; set k(List<int> v) { _k = v; } void go() { _k.add(1); }\n"),
    (("put_away", "var a = [1]; var r = R(); r.put(a); a.add(2); print(r.rows);", "changing `a` here"), "class R { List<List<int>> rows = []; void put(List<int> r) { rows.add(r); } }\n"),
    (("same", "var a = [1]; var b = same(a); b.add(2); print(a);", "changing `b` here"), "List<int> same(List<int> x) => x;\n"),
    (("kept_by_function", "var a = [1]; var f = make(a); a.add(2); print(f());", "changing `a` here"), "List<int> Function() make(List<int> x) => () => x;\n"),
];

/// Lazy collections, which Dart reads again each time.
const LAZY: [(Lost, &str); 7] = [
    (
        (
            "keys",
            "var m = {'a': 1}; var ks = m.keys; m['b'] = 2; print(ks);",
            "`ks` would not show this change to `m`",
        ),
        "",
    ),
    (
        (
            "values",
            "var m = {'a': 1}; var vs = m.values; m['b'] = 2; print(vs.toList());",
            "`vs` would not show this change to `m`",
        ),
        "",
    ),
    (
        (
            "where",
            "var a = [1, 2]; var it = a.where((x) => x > 1); a.add(3); print(it.toList());",
            "`it` would not show this change to `a`",
        ),
        "",
    ),
    (
        (
            "map",
            "var a = [1, 2]; var it = a.map((x) => x * 2); a.add(3); print(it.toList());",
            "`it` would not show this change to `a`",
        ),
        "",
    ),
    (
        (
            "reversed",
            "var a = [1, 2]; var it = a.reversed; a.add(3); print(it.toList());",
            "`it` would not show this change to `a`",
        ),
        "",
    ),
    (
        (
            "skip",
            "var a = [1, 2]; var it = a.skip(1); a.add(3); print(it.toList());",
            "`it` would not show this change to `a`",
        ),
        "",
    ),
    (
        (
            "each_value",
            "var m = {'a': [1], 'b': [2]}; for (final v in m.values) { v.add(3); } print(m);",
            "changing `v` here",
        ),
        "",
    ),
];

/// Objects that hold a collection, made where only the collection around them
/// tells their class.
const MADE_INSIDE: &str = r"
class C { final String n; List<int> xs = []; C(this.n); }
C made(String n) => C(n);

void main() {
  final m = {'a': C('a'), 'b': C('b')};
  m['a']!.xs.add(1);
  for (final c in m.values) { c.xs.add(2); }
  m.forEach((k, c) { c.xs.add(3); });
  for (final e in m.entries) { e.value.xs.add(4); }
  final one = m['b']!;
  one.xs.add(5);
  print('${m['a']!.xs} ${one.xs}');

  final cs = ['b', 'a'].map((n) => C(n)).toList();
  cs[0].xs.add(1);
  cs.forEach((c) => c.xs.add(2));
  cs.sort((x, y) => x.n.compareTo(y.n));
  cs[0].xs.add(3);
  print(cs.map((c) { c.xs.add(4); return c.xs.length; }).toList());
  print('${cs[0].n} ${cs[0].xs} ${cs.last.xs}');
  final more = [...cs, made('c')];
  more[2].xs.add(6);
  more.first.xs.add(7);
  print('${more.last.xs} ${cs.first.xs}');
}
";

/// A closure that changes the collection, after a second name for it.
const CLOSURE_AFTER: [Lost; 5] = [
    ("closure_box", "var a = [1]; var b = Box(a); void f(int v) { a.add(v); } b.xs.add(5); print(a);", "changing `xs` here"),
    ("closure_list", "var a = [1]; var b = [a]; void f() { a.add(4); } b[0].add(3); print(a);", "changing an item of `b` here"),
    ("closure_names", "var a = [1]; var b = a; void f(int v) { a.add(v); } b.add(5); a.add(2); print(a); print(b);", "changing `b` here"),
    ("closure_kept", "var a = [1]; var b = Box(a); final f = (int v) { a.add(v); }; b.xs.add(5); f(2); print(a);", "changing `xs` here"),
    ("closure_other", "var a = [1]; var b = Box(a); void f(int v) { b.xs.add(v); } a.add(5); f(1); print(b.xs);", "changing `a` here"),
];
const BOX: &str = "class Box { List<int> xs; Box(this.xs); }\n";

/// The same through an object only the collection around it gives a type.
const TYPED_BY_ITEMS: [Lost; 4] = [
    ("each_kept", "final l = [Box([])]; final keep = l[0].xs; l.forEach((c) { c.xs.add(1); }); print(keep);", "changing `xs` here"),
    ("each_given", "final l = [Box([])]; final a = [0]; l.forEach((c) { c.xs = a; }); l[0].xs.add(1); print(a);", "changing `xs` here"),
    ("in_a_map", "final a = Box([]); final keep = a.xs; final m = {'a': a}; m['a']!.xs.add(2); print(keep);", "changing `xs` here"),
    ("perhaps", "final c = Box([]); final keep = c.xs; Box? d = c; d?.xs.add(1); print(keep);", "changing `xs` here"),
];

const O: &str = "class Obj { List<int> v = [1]; void go() { v.add(9); } }\n";
const KEEP: &str = "List<int> keep = [1]; List<int> give() => keep;\n";
const SAME: &str = "List<int> same(List<int> x) => x;\nList<int> apply(List<int> Function(List<int>) f, List<int> a) => f(a);\n";
const WALK: &str = r"
class Tree { int v; List<Tree> kids = []; Tree(this.v); }
void walk(Tree t, List<int> path, List<List<int>> out) {
  final p = [...path, t.v];
  if (t.kids.isEmpty) { out.add(p); }
  for (final k in t.kids) { walk(k, p, out); }
}
void main() {
  final root = Tree(1);
  root.kids.add(Tree(2));
  final out = <List<int>>[];
  walk(root, [], out);
  print(out);
}
";

/// Function values, which may answer or keep what they are given.
const FUNCTIONS: [(Lost, &str); 9] = [
    (("torn_off", "final g = give; final xs = g(); keep.add(2); print(xs);", "changing `keep` here"), KEEP),
    (("torn_off_same", "final g = same; final a = [1]; final xs = g(a); a.add(2); print(xs);", "changing `a` here"), SAME),
    (("applied", "final a = [1]; final xs = apply(same, a); a.add(2); print(xs);", "changing `a` here"), SAME),
    (("applied_literal", "final a = [1]; final xs = apply((q) => q, a); a.add(2); print(xs);", "changing `a` here"), SAME),
    (("absent_twice", "final z = [0]; final f = () => z; final m = <String, List<int>>{}; m.putIfAbsent('a', f); m.putIfAbsent('b', f); m['a']!.add(2); print(m);", "the other place in `m`"), ""),
    (("absent_named", "final m = <String, List<int>>{}; m.putIfAbsent('a', give); m['a']!.add(2); print(keep);", "changing `m` here"), KEEP),
    (("callback", "final a = [1]; apply(a, () { a.add(2); });", "a function given to other code may change `a`"), "void apply(List<int> xs, void Function() f) { final b = xs; f(); print(b); }\n"),
    (("answers_holder", "final a = [1]; final x = hold((q) => Foo(q), a); a.add(2); print(x.v);", "changing `a` here"), "class Foo { List<int> v; Foo(this.v); }\nFoo hold(Foo Function(List<int>) f, List<int> a) => f(a);\n"),
    (("thrown_past", "final a = [1]; List<int> b = []; try { b = a; throw 'x'; } catch (e) { b.add(2); } print(a);", "changing `b` here"), ""),
];

/// Objects reached through fields whose type does not say what they hold.
const UNTYPED: [(Lost, &str); 6] = [
    (("dynamic", "final o = Obj(); final h = Holder(Box(o)); final xs = (h.b.o as Obj).v; o.go(); print(xs);", "`go` changes `v` in place, and `xs` would not see that"), "class Box { dynamic o; Box(this.o); }\nclass Holder { Box b; Holder(this.b); }\n"),
    (("object", "final o = Obj(); final t = Top(Holder(o)); final xs = (t.h.o as Obj).v; o.go(); print(xs);", "`xs` would not see that"), "class Holder { Object o; Holder(this.o); }\nclass Top { Holder h; Top(this.h); }\n"),
    (("generic", "final b = Obj(); final t = Far(Down(b)); final xs = t.d.x.v; b.go(); print(xs);", "`xs` would not see that"), "class Up<T> { T x; Up(this.x); }\nclass Down extends Up<Obj> { Down(super.x); }\nclass Far { Down d; Far(this.d); }\n"),
    (("initialized", "final t = Top(); final xs = t.h.b.v; t.h.b.go(); print(xs);", "`xs` would not see that"), "class Holder { final b = Obj(); }\nclass Top { final h = Holder(); }\n"),
    (("function_field", "final t = Top(Holder(give)); final xs = t.h.b().v; kept.go(); print(xs);", "`xs` would not see that"), "class Holder { Obj Function() b; Holder(this.b); }\nclass Top { Holder h; Top(this.h); }\nObj kept = Obj();\nObj give() => kept;\n"),
    (("typedef_field", "final b = Obj(); final t = Top(Holder(() => b)); final xs = t.h.m().v; b.go(); print(xs);", "`xs` would not see that"), "typedef Made = Obj Function();\nclass Holder { Made m; Holder(this.m); }\nclass Top { Holder h; Top(this.h); }\n"),
];

fn assert_lost(programs: &[(Lost, &str)]) -> std::io::Result<()> {
    for ((name, body, wanted), before) in programs {
        let source = format!("{before}void main() {{ {body} }}");
        let said = refused_errors(&format!("dart_shared_{name}"), &source)?;
        assert!(said.contains(wanted), "{name}: {said}");
        assert_eq!(said.matches("Dart flavor:").count(), 1, "{name}: {said}");
    }
    Ok(())
}

#[test]
fn a_change_to_what_is_held_twice_is_refused() -> std::io::Result<()> {
    assert_lost(&HELD_TWICE)
}

#[test]
fn a_change_to_what_was_given_away_is_refused() -> std::io::Result<()> {
    assert_lost(&GIVEN)
}

#[test]
fn a_change_a_lazy_collection_would_show_is_refused() -> std::io::Result<()> {
    assert_lost(&LAZY)
}

#[test]
fn a_change_a_function_value_would_lose_is_refused() -> std::io::Result<()> {
    assert_lost(&FUNCTIONS)
}

#[test]
fn a_change_through_an_untyped_field_is_refused() -> std::io::Result<()> {
    let with_object = |((name, body, wanted), before): &(Lost, &str)| {
        let before = format!("{O}{before}");
        assert_lost(&[((name, body, wanted), &before)])
    };
    UNTYPED.iter().try_for_each(with_object)
}

#[test]
fn an_object_in_an_untyped_collection_keeps_its_own() {
    assert_flavored_output(
        "dart_shared_made_inside",
        "dart",
        MADE_INSIDE,
        "[1, 2, 3, 4] [2, 3, 4, 5]\n[3, 3]\na [2, 3, 4] [1, 2, 4]\n[6] [2, 3, 4, 7]\n",
    );
}

#[test]
fn a_closure_after_the_second_name_hides_nothing() -> std::io::Result<()> {
    let programs = CLOSURE_AFTER.iter().chain(&TYPED_BY_ITEMS);
    programs
        .map(|lost| (*lost, BOX))
        .try_for_each(|program| assert_lost(&[program]))
}

#[test]
fn a_change_deep_in_a_walk_that_calls_itself_is_refused() -> std::io::Result<()> {
    let said = refused_errors("dart_shared_walk", WALK)?;
    assert!(
        said.contains("`walk` changes a collection it is given"),
        "{said}"
    );
    assert!(said.contains("`out` would not see that"), "{said}");
    Ok(())
}
