//! A collection with two names ([FLAVOR-DART-COLLECTION-ALIASES], #901).
//! Changing it through one would leave the other as it was, so the compiler
//! refuses the change and says how to write it.
use super::{assert_flavored_output, refused_errors};

#[path = "kept_functions.rs"]
mod kept_functions;

const LONE_NAMES: &str = r"
class Box { List<int> items; Box(this.items); }
void main() {

  final a = <int>[]; a.add(1); print(a);
  final out = <List<int>>[];
  var cur = <int>[];
  for (final x in [1, 2, 3, 4, 5]) {
    if (x.isOdd && cur.isNotEmpty) { out.add(cur); cur = <int>[]; }
    cur.add(x);
  }
  out.add(cur);
  print(out);
  for (var i = 0; i < 2; i++) { final row = <int>[]; row.add(i); out.add(row); }
  out[0][0] = 9; out[1].add(7);
  print(out);
  print([1, 2, 3].fold<List<int>>(<int>[], (acc, x) { acc.add(x * 2); return acc; }));
  final m = <String, List<int>>{};
  m.putIfAbsent('a', () => []).add(1);
  (m['b'] ??= []).add(2);
  m['a']!.add(3);
  m.update('a', (v) { v.add(4); return v; });
  print(m['a']); print(m['b']);
  final copy = [...a]; copy.add(5); print(copy); print(a);
  final c2 = a.toList()..sort(); c2.add(8); print(c2);
  final b = Box([1]); b.items.add(2); print(b.items);
  final board = [[0, 0], [0, 0]];
  final old = board[0][1]; board[0][1] = old + 1; board[1][0] = board[0][1]; print(board);
  final xs = [3, 1, 2];
  for (var i = 0; i < xs.length; i++) { for (var j = 0; j + 1 < xs.length; j++) {
    if (xs[j] > xs[j + 1]) { final t = xs[j]; xs[j] = xs[j + 1]; xs[j + 1] = t; } } }
  print(xs);
  for (final x in xs) { if (x == 1) { out.add(cur); break; } cur = []; }
  cur = [1]; cur.add(2); print(cur);
}
";

/// `make` ends in two ways, each with new lists beside `y`. `LAST` is the last
/// list of the second way.
const TWO_WAYS_OUT: &str = r"
class Box { List<int> a, b, c, d; Box(this.a, this.b, this.c, this.d); }
Box make(bool early) {
  final y = [1];
  if (early) { return Box(y, [2], [3], [4]); }
  return Box(y, [5], [6], LAST);
}
void main() {
  for (final early in [false, true]) {
    final box = make(early);
    box.a.add(9);
    print(box.a); print(box.b); print(box.c); print(box.d);
  }
}
";

/// The new lists of one way out are not taken for those of another.
#[test]
fn new_lists_of_two_ways_out_are_told_apart() -> std::io::Result<()> {
    assert_flavored_output(
        "dart_two_ways_out",
        "dart",
        &TWO_WAYS_OUT.replace("LAST", "[7]"),
        "[1, 9]\n[5]\n[6]\n[7]\n[1, 9]\n[2]\n[3]\n[4]\n",
    );
    let twice = TWO_WAYS_OUT.replace("LAST", "y");
    let said = refused_errors("dart_two_ways_out_twice", &twice)?;
    assert!(
        said.contains("`a` is changed in place, and `d` would not see that"),
        "{said}"
    );
    assert!(said.contains("changing `a` here"), "{said}");
    assert_eq!(said.matches("Dart flavor:").count(), 2, "{said}");
    Ok(())
}

/// Each round changes the list `make` answers, then keeps it.
const KEPT_EACH_ROUND: &str = r"
class Bag { List<List<int>> rows = []; List<int> last = [0]; }
List<int> make() { return [1]; }
List<int> logged(Bag bag) { final row = [1]; bag.rows.add([...row]); return row; }
void main() {
  final all = <List<int>>[];
  for (var i = 0; i < 3; i++) { final row = make(); row.add(i); all.add(row); }
  print(all);
  final bag = Bag();
  for (var i = 0; i < 3; i++) { final row = make(); row.add(i); print(bag.last); bag.last = row; }
  for (var i = 5; i < 7; i++) { final row = logged(bag); row.add(i); bag.last = row; }
  print(bag.last); print(bag.rows);
  final named = <String, List<int>>{};
  List<int> local() => [1];
  for (final name in ['a', 'b']) { final row = local(); row.add(2); named[name] = row; }
  print(named);
}
";

/// What a call makes is not what the same call made a round before.
#[test]
fn a_list_kept_in_an_earlier_round_is_another_list() {
    assert_flavored_output(
        "dart_kept_each_round",
        "dart",
        KEPT_EACH_ROUND,
        "[[1, 0], [1, 1], [1, 2]]\n[0]\n[1, 0]\n[1, 1]\n[1, 6]\n[[1], [1]]\n{a: [1, 2], b: [1, 2]}\n",
    );
}

/// Changes nothing else could miss are allowed.
#[test]
fn lone_names_run_as_in_dart() {
    assert_flavored_output(
        "dart_lone_names",
        "dart",
        LONE_NAMES,
        concat!(
            "[1]\n",
            "[[1, 2], [3, 4], [5]]\n",
            "[[9, 2], [3, 4, 7], [5], [0], [1]]\n",
            "[2, 4, 6]\n",
            "[1, 3, 4]\n",
            "[2]\n",
            "[1, 5]\n",
            "[1]\n",
            "[1, 8]\n",
            "[1, 2]\n",
            "[[0, 1], [1, 0]]\n",
            "[1, 2, 3]\n",
            "[1, 2]\n",
        ),
    );
}

/// A program that changes a collection another name holds, and what it is
/// told.
type Refusal = (&'static str, &'static str, &'static str);

const REFUSED: [Refusal; 9] = [
    (
        "fill_seen",
        "void fill(List<int> xs) { xs.add(1); }\n\
         void main() { final o = <int>[]; fill(o); print(o); }",
        "`fill` changes a collection it is given, and `o` would not see that",
    ),
    (
        "second_name",
        "void main() { final a = [1]; final b = a; b.add(2); print(a); }",
        "changing `b` here",
    ),
    (
        "field_holds",
        "class Box { final List<int> items; Box(this.items); void push(int x) { items.add(x); } }\n\
         void main() { final a = [1]; final b = Box(a); b.push(2); print(a); }",
        "`Box` changes a collection it is given, and `a` would not see that",
    ),
    (
        "element",
        "void main() { final g = [[1], [2]]; var r = g[0]; r.add(1); print(g); }",
        "changing `r` here",
    ),
    (
        "kept_in_list",
        "void main() { final a = [1]; final all = [a]; a.add(2); print(all); }",
        "changing `a` here",
    ),
    (
        "tear_off",
        "void f(List<int> xs) { xs.add(1); }\n\
         void main() { final g = [[1], [2]]; g.forEach(f); print(g); }",
        "Call `f` directly",
    ),
    (
        "through_two",
        "List<int> s(List<int> xs) { xs.sort(); return xs; } List<int> t(List<int> xs) { return s(xs); }\n\
         void main() { final l = [2, 1]; print(t(l)); print(l); }",
        "`t` changes a collection it is given, and `l`",
    ),
    (
        "map_second",
        "void main() { final m = {'a': 1}; final n = m; n['b'] = 2; print(m.length); }",
        "changing `n` here",
    ),
    (
        "set_second",
        "void main() { final s = {1}; final t = s; t.add(2); print(s); }",
        "changing `t` here",
    ),
];

/// Dart would show each change through the other name.
#[test]
fn a_change_another_name_would_miss_is_refused() -> std::io::Result<()> {
    for (name, source, wanted) in REFUSED {
        let said = refused_errors(&format!("dart_alias_{name}"), source)?;
        assert!(said.contains(wanted), "{name}: {said}");
        assert_eq!(said.matches("Dart flavor:").count(), 1, "{name}: {said}");
    }
    Ok(())
}

/// Shadowing or reassigning a variable narrowed by `is` / `is!` must never hide
/// a collection change (#973).
const NARROWED_SHADOW_REFUSED: [Refusal; 11] = [
    (
        "shadow_each",
        "void f(Object x, List<int> a) { if (x is int) { for (final x in [a]) { x.add(2); } } print(a.length); }\n\
         void main() { final a = <int>[1]; f(3, a); }",
        "changing `x` here",
    ),
    (
        "shadow_foreach",
        "void f(Object x, List<int> a) { if (x is int) { [a].forEach((x) { x.add(2); }); } print(a.length); }\n\
         void main() { final a = <int>[1]; f(3, a); }",
        "changing `x` here",
    ),
    (
        "shadow_map",
        "void f(Object x, List<int> a) { if (x is int) { final r = [a].map((x) { x.add(2); return 1; }).toList(); print(r.length); } print(a.length); }\n\
         void main() { final a = <int>[1]; f(3, a); }",
        "changing `x` here",
    ),
    (
        "shadow_closure",
        "void f(Object x, List<int> a) { if (x is int) { final g = (List<int> x) { x.add(2); }; g(a); } print(a.length); }\n\
         void main() { final a = <int>[1]; f(3, a); }",
        "`g` changes a collection it is given, and `a` would not see that",
    ),
    (
        "shadow_local_fn",
        "void f(Object x, List<int> a) { if (x is int) { void g(List<int> x) { x.add(2); } g(a); } print(a.length); }\n\
         void main() { final a = <int>[1]; f(3, a); }",
        "`g` changes a collection it is given, and `a` would not see that",
    ),
    (
        "shadow_block",
        "void f(Object x, List<int> a) { if (x is int) { { final x = a; x.add(2); } } print(a.length); }\n\
         void main() { final a = <int>[1]; f(3, a); }",
        "changing `x` here",
    ),
    (
        "shadow_switch",
        "void f(Object x, List<int> a) { if (x is int) { switch (a) { case final List<int> x: x.add(2); } } print(a.length); }\n\
         void main() { final a = <int>[1]; f(3, a); }",
        "changing `x` here",
    ),
    (
        "shadow_catch",
        "class C { void go(List<int> l) { l.add(2); } }\n\
         void f(Object x, List<int> a) { if (x is int) { try { throw C(); } catch (x) { x.go(a); } } print(a.length); }\n\
         void main() { final a = <int>[1]; f(3, a); }",
        "`go` changes a collection it is given, and `a` would not see that",
    ),
    (
        "captured_reassigned",
        "void f(Object o, List<int> a) { var x = o; if (x is int) { final cb = () { final z = x as List<int>; z.add(2); }; x = a; cb(); } print(a.length); }\n\
         void main() { final a = <int>[1]; f(3, a); }",
        "changing `z` here",
    ),
    (
        "nested_reassign",
        "void f(Object o, List<int> a) { var x = o; if (x is! int) return; if (x is int) { x = a; } final y = x as List<int>; y.add(2); print(a.length); }\n\
         void main() { final a = <int>[1]; f(3, a); }",
        "changing `y` here",
    ),
    (
        "type_param_shadow",
        "class C { void go(List<int> l) {} }\n\
         class D { void go(List<int> l) { l.add(2); } }\n\
         class Box<C> { void f(Object x, List<int> a) { if (x is C) { x.go(a); } print(a.length); } }\n\
         void main() { final a = <int>[1]; Box<D>().f(D(), a); }",
        "`go` changes a collection it is given, and `a` would not see that",
    ),
];

/// Inner bindings, captures, and type parameters are not narrowed by an outer `is` check (#973).
#[test]
fn is_narrowing_never_leaks_across_scopes() -> std::io::Result<()> {
    for (name, source, wanted) in NARROWED_SHADOW_REFUSED {
        let said = refused_errors(&format!("dart_alias_narrow_{name}"), source)?;
        assert!(said.contains(wanted), "{name}: {said}");
    }
    let enum_src = "enum K { a, b; void go(List<int> l) { l.add(2); } }\n\
        void f(Object x, List<int> a) { if (x is K) x.go(a); print(a.length); }\n\
        void main() { final a = <int>[1]; final b = a; f(K.a, b); print(b.length); }";
    let enum_said = refused_errors("dart_alias_narrow_enum", enum_src)?;
    assert!(
        enum_said.contains("`go` changes a collection it is given, and `a` would not see that"),
        "enum: {enum_said}"
    );
    Ok(())
}

/// Throwing a collection or object holding a collection into `catch (e)` must
/// not hide writes made through `e` (#1013).
const THROWN_ALIAS_REFUSED: [Refusal; 9] = [
    (
        "direct_throw",
        "class E { final List<int> l; E(this.l); }\n\
         void main() { final a = <int>[1]; try { throw E(a); } on E catch (e) { e.l.add(2); } print(a.length); }",
        "changing `l` here",
    ),
    (
        "indirect_fn_throw",
        "class E { final List<int> l; E(this.l); }\n\
         void fail(List<int> l) { throw E(l); }\n\
         void main() { final a = <int>[1]; try { fail(a); } on E catch (e) { e.l.add(2); } print(a.length); }",
        "changing `l` here",
    ),
    (
        "catch_field_alias",
        "class E { final List<int> l; E(this.l); }\n\
         void main() { final a = <int>[1]; try { throw E(a); } on E catch (e) { final k = e.l; k.add(2); } print(a.length); }",
        "changing `k` here",
    ),
    (
        "rethrow_nested",
        "class E { final List<int> l; E(this.l); }\n\
         void main() { final a = <int>[1]; try { try { throw E(a); } on E catch (inner) { print(inner.l.length); rethrow; } } on E catch (outer) { outer.l.add(2); } print(a.length); }",
        "changing `l` here",
    ),
    (
        "uncaught_inner_try",
        "class E { final List<int> l; E(this.l); }\n\
         class Other {}\n\
         void main() { final a = <int>[1]; try { try { throw E(a); } on Other catch (_) {} } on E catch (e) { e.l.add(2); } print(a.length); }",
        "changing `l` here",
    ),
    (
        "direct_list_throw",
        "void main() { final a = <int>[1]; try { throw a; } catch (e) { final k = e as List<int>; k.add(2); } print(a.length); }",
        "changing `k` here",
    ),
    (
        "maybe_fail",
        "class E { final List<int> l; E(this.l); }\n\
         int maybeFail(List<int> l, bool bad) { if (bad) { throw E(l); } return l.length; }\n\
         void main() { final a = <int>[1]; try { print(maybeFail(a, true)); } on E catch (e) { e.l.add(2); } print(a.length); }",
        "changing `l` here",
    ),
    (
        "local_fn_throw",
        "class E { final List<int> l; E(this.l); }\n\
         void main() { final a = <int>[1]; void f() { throw E(a); } try { f(); } on E catch (e) { e.l.add(2); } print(a.length); }",
        "changing `l` here",
    ),
    (
        "escaped_cb_throw",
        "class E { final List<int> l; E(this.l); }\n\
         void run(void Function() cb) { cb(); }\n\
         void main() { final a = <int>[1]; try { run(() { throw E(a); }); } on E catch (e) { e.l.add(2); } print(a.length); }",
        "changing `l` here",
    ),
];

/// Fresh non-aliased collections inside thrown exceptions remain allowed (#1013).
const THROWN_FRESH_ALLOWED: &str = r"
class E { final List<int> l; E(this.l); }
void failFresh() { throw E(<int>[1]); }
void safe(List<int> l) { try { throw E(l); } on E catch (_) {} }
void main() {
  try { throw E(<int>[1]); } on E catch (e) { e.l.add(2); print(e.l); }
  try { failFresh(); } on E catch (e) { e.l.add(3); print(e.l); }
  final a = <int>[9];
  try { safe(a); throw E(<int>[4]); } on E catch (e) { e.l.add(5); print(e.l); }
  print(a.length);
}
";

/// Writes through caught exceptions that alias live collections are refused (#1013).
#[test]
fn thrown_collection_aliases_are_refused() -> std::io::Result<()> {
    for (name, source, wanted) in THROWN_ALIAS_REFUSED {
        let said = refused_errors(&format!("dart_alias_throw_{name}"), source)?;
        assert!(said.contains(wanted), "{name}: {said}");
    }
    assert_flavored_output(
        "dart_alias_throw_fresh_allowed",
        "dart",
        THROWN_FRESH_ALLOWED,
        "[1, 2]\n[1, 3]\n[4, 5]\n1\n",
    );
    Ok(())
}
