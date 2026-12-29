//! Collections that may not get another length ([FLAVOR-DART-FIXED-LENGTH],
//! [FLAVOR-DART-CHANGED-WHILE-LOOPING]): a list made with a fixed one, and what
//! a loop still goes over. Dart throws for each program that is refused here,
//! and prints what is expected for each that runs.
use super::{assert_flavored_output, refused_errors};

const MAY_CHANGE: &str = r"
final board = List.filled(3, 0);
class Row {
  final List<String> cells = List.filled(2, '-');
  final List<String> names = List.filled(1, 'a', growable: true);
  void mark(int at) { cells[at] = 'x'; names.add('b'); }
}

void main() {
  final c = List.filled(3, 1);
  c[0] = 5;
  c.first = 4;
  c.last = 2;
  c.sort();
  c.setAll(0, [7]);
  c.setRange(0, 2, [2, 7]);
  print(c);
  final d = List.filled(1, 0, growable: true);
  d.add(1);
  d.insert(0, 2);
  d.add(9);
  d.removeLast();
  print(d);
  final e = c.toList();
  e.add(3);
  final f = [...c];
  f.clear();
  final g = List.of(c);
  g.add(9);
  print('$e $f $g');
  final h = List.generate(2, (i) => i);
  h.add(2);
  print(h);
  var i = List.filled(1, 0);
  i = [1];
  i.add(2);
  print(i);
  final rows = List.filled(2, 0).map((_) => <int>[]).toList();
  rows[0].add(1);
  rows.add([2]);
  print(rows);
  final row = Row();
  row.mark(1);
  print('$board ${row.cells} ${row.names}');
}
";

#[test]
fn a_list_with_a_fixed_length_changes_its_items_as_in_dart() {
    assert_flavored_output(
        "dart_fixed_length_items",
        "dart",
        MAY_CHANGE,
        concat!(
            "[2, 7, 4]\n",
            "[2, 0, 1]\n",
            "[2, 7, 4, 3] [] [2, 7, 4, 9]\n",
            "[0, 1, 2]\n",
            "[1, 2]\n",
            "[[1], [], [2]]\n",
            "[0, 0, 0] [-, x] [a, b]\n",
        ),
    );
}

const FILL: &str =
    "void fill(List<int> xs) { xs.add(1); }\nvoid pass(List<int> xs) { fill(xs); }\n";
const TOP: &str = "final List<int> top = List.filled(2, 0);\n";
const FIELD: &str = "class F { final List<int> v = List.filled(2, 0); void go() { v.add(1); } }\n";

/// What each program changes, by its name, its `main` and what is around it.
const FIXED: [(&str, &str, &str, &str); 24] = [
    (
        "add",
        "c.add(3);",
        "",
        "`c` may be a list with a fixed length",
    ),
    (
        "add_all",
        "c.addAll([3]);",
        "",
        "`c` may be a list with a fixed length",
    ),
    (
        "insert",
        "c.insert(0, 3);",
        "",
        "`c` may be a list with a fixed length",
    ),
    (
        "insert_all",
        "c.insertAll(0, [3]);",
        "",
        "`c` may be a list with a fixed length",
    ),
    (
        "remove",
        "c.remove(0);",
        "",
        "`c` may be a list with a fixed length",
    ),
    (
        "remove_at",
        "c.removeAt(0);",
        "",
        "`c` may be a list with a fixed length",
    ),
    (
        "remove_last",
        "c.removeLast();",
        "",
        "`c` may be a list with a fixed length",
    ),
    (
        "remove_range",
        "c.removeRange(0, 1);",
        "",
        "`c` may be a list with a fixed length",
    ),
    (
        "remove_where",
        "c.removeWhere((x) => x > 3);",
        "",
        "`c` may be a list with a fixed length",
    ),
    (
        "retain_where",
        "c.retainWhere((x) => x > 3);",
        "",
        "`c` may be a list with a fixed length",
    ),
    (
        "replace_range",
        "c.replaceRange(0, 1, [3]);",
        "",
        "`c` may be a list with a fixed length",
    ),
    (
        "clear",
        "c.clear();",
        "",
        "`c` may be a list with a fixed length",
    ),
    (
        "length",
        "c.length = 0;",
        "",
        "`c` may be a list with a fixed length",
    ),
    (
        "cascade",
        "c..[0] = 1..add(2);",
        "",
        "`c` may be a list with a fixed length",
    ),
    (
        "function",
        "void put() { c.add(2); } put();",
        "",
        "`c` may be a list with a fixed length",
    ),
    (
        "said",
        "final d = List.filled(2, 0, growable: false); d.add(1); print(d);",
        "",
        "`d` may be",
    ),
    (
        "asked",
        "final d = List.filled(2, 0, growable: c.isEmpty); d.add(1); print(d);",
        "",
        "`d` may be",
    ),
    (
        "generated",
        "final List<int> d = List.generate(2, (i) => i, growable: false); d.add(1); print(d);",
        "",
        "`d` may be",
    ),
    (
        "copied",
        "final List<int> d = List.of(c, growable: false); d.add(1); print(d);",
        "",
        "`d` may be",
    ),
    (
        "either",
        "var d = List.filled(2, 0); if (c.isEmpty) { d = [2]; } d.add(3); print(d);",
        "",
        "`d` may be",
    ),
    (
        "given",
        "fill(c);",
        FILL,
        "what `fill` adds to or removes from may be a list with a fixed length",
    ),
    (
        "passed",
        "pass(c);",
        FILL,
        "what `pass` adds to or removes from may be a list with a fixed length",
    ),
    (
        "top",
        "top.add(1); print(top);",
        TOP,
        "`top` may be a list with a fixed length",
    ),
    (
        "field",
        "final f = F(); f.go(); print(f.v);",
        FIELD,
        "what `go` adds to or removes from may be",
    ),
];

#[test]
fn another_length_for_a_list_with_a_fixed_one_is_refused() -> std::io::Result<()> {
    for (name, main, around, told) in FIXED {
        let source =
            format!("{around}void main() {{ final c = List.filled(2, 0); {main} print(c); }}\n");
        let errors = refused_errors(&format!("dart_fixed_{name}"), &source)?;
        assert!(errors.contains(told), "{name}: {errors}");
        let why = "Dart throws `Unsupported operation` when an item is added or removed";
        assert!(errors.contains(why), "{name}: {errors}");
    }
    Ok(())
}

const LOOPS: &str = r"
class Bag {
  List<int> items = [1, 2, 3];
  void drop(int x) { items.remove(x); }
  bool take(int x) { for (final y in items) { if (y == x) { drop(y); return true; } } return false; }
}
int firstOver(List<int> xs, int most) {
  for (final x in xs) { if (x > most) { xs.remove(x); return x; } }
  return 0;
}
void main() {
  final c = [1, 2, 3, 4];
  for (final x in c) { if (x == 2) { c.remove(x); break; } }
  for (final x in c.toList()) { if (x == 3) c.remove(x); }
  for (final x in [...c]) { c.add(x); }
  for (var i = 0; i < c.length; i++) { if (c[i] == 4) c.removeAt(i); }
  print(c);
  final d = <int>[];
  for (final x in c) { d.add(x * 2); c[0] = 7; }
  c.forEach((x) { d.add(x); });
  print('$c $d');
  final m = {'a': 1, 'b': 2};
  for (final k in m.keys) { m[k] = (m[k] ?? 0) + 1; }
  for (final e in m.entries) { m[e.key] = e.value * 2; }
  m.forEach((k, v) { m[k] = v + 1; });
  for (final k in m.keys.toList()) { if (k == 'a') m.remove(k); m['c'] = 5; }
  print(m);
  for (final x in c) {
    while (true) { c.clear(); break; }
    break;
  }
  final waiting = <void Function()>[];
  for (final x in d) { waiting.add(() { d.clear(); }); }
  print('$c ${waiting.length}');
  final bag = Bag();
  print('${bag.take(2)} ${bag.items}');
  final f = [1, 5];
  print('${firstOver(f, 3)}');
  final g = [1, 2, 3];
  final gone = g.any((x) { if (x == 2) { g.remove(x); return true; } return false; });
  final kept = g.every((x) { if (x == 3) { g.add(4); return false; } return true; });
  final found = g.firstWhere((x) => x > 9, orElse: () { g.add(9); return g.last; });
  print('$gone $kept $found $g');
  final at = g.indexWhere((x) { if (x == 3) { g.add(8); return true; } return false; });
  g.remove(8);
  g.sort((a, b) { d.add(0); return a - b; });
  print('$at $g');
  final seen = <int>[];
  void see(int x) { seen.add(x); }
  g.forEach(see);
  print('$seen');
  final odd = g.where((x) => x.isOdd).map((x) { d.add(x); return x * 2; }).toList();
  print('$odd ${g.fold(0, (a, b) => a + b)}');
  for (final x in [1, 2]) { final own = [x]; for (final y in own) { print(y); } own.add(x); }
}
";

const LOOPS_SAY: &str = "\
[1, 1]
[7, 1] [2, 2, 7, 1]
{b: 7, c: 5}
[] 4
true [1, 3]
5
true false 9 [1, 3, 4, 9]
1 [1, 3, 4, 9]
[1, 3, 4, 9]
[2, 6, 18] 17
1
2
";

#[test]
fn a_loop_that_ends_or_goes_over_a_copy_may_change_the_collection() {
    assert_flavored_output("dart_loop_copies", "dart", LOOPS, LOOPS_SAY);
}

const AROUND: &str = r"
final top = [1, 2];
void reset() { top.add(1); }
void grow(List<int> xs) { xs.add(1); }
void more(int x) { top.add(x); }
class Many { final own = [1, 2]; void more(int x) { own.add(x); } }
void put(Map<String, int> m) { m['z'] = 1; }
";
const BAG: &str = r"
class Bag {
  List<int> items = [1, 2];
  void drop(int x) { items.remove(x); }
  void all() { for (final x in items) { drop(x); } }
}
";

/// A loop that goes on after its collection got another length.
const LOOPED: [(&str, &str, &str); 41] = [
    (
        "named",
        "bool by(int x) { c.add(x); return false; } c.any(by);",
        "what `by` adds to or removes from",
    ),
    (
        "held",
        "final by = (int x) { c.add(x); }; c.forEach(by);",
        "what `by` adds to or removes from",
    ),
    (
        "top",
        "top.forEach(more);",
        "what `more` adds to or removes from",
    ),
    (
        "method",
        "final b = Many(); b.own.forEach(b.more);",
        "what `more` adds to or removes from",
    ),
    (
        "updated",
        "m.updateAll((k, v) { m['z'] = 7; return v + 1; });",
        "`m`",
    ),
    (
        "add",
        "for (final x in c) { c.add(x); if (c.length > 6) break; }",
        "`c`",
    ),
    (
        "remove",
        "for (final x in c) { if (x == 1) { c.remove(x); } }",
        "`c`",
    ),
    ("clear", "for (final x in c) { c.clear(); }", "`c`"),
    ("length", "for (final x in c) { c.length = 1; }", "`c`"),
    (
        "on",
        "for (final x in c) { if (x == 1) { c.add(x); continue; } break; }",
        "`c`",
    ),
    (
        "inner",
        "for (final x in c) { for (final y in [1]) { c.add(y); } }",
        "`c`",
    ),
    (
        "outer",
        "for (final x in c) { for (final y in c) { c.add(y); break; } }",
        "`c`",
    ),
    (
        "while",
        "for (final x in c) { while (c.length < 9) { c.add(1); } }",
        "`c`",
    ),
    (
        "alias",
        "final d = c; for (final x in d) { d.add(x); }",
        "`d`",
    ),
    (
        "view",
        "for (final x in c.where((x) => x > 0)) { c.add(x); }",
        "`c`",
    ),
    (
        "reversed",
        "for (final x in c.reversed) { c.add(x); }",
        "`c`",
    ),
    (
        "caught",
        "for (final x in c) { try { c.add(x); throw 'no'; } catch (e) { print(e); } }",
        "`c`",
    ),
    ("callback", "c.forEach((x) { c.add(x); });", "`c`"),
    ("any", "c.any((x) { c.add(x); return false; });", "`c`"),
    ("any_on", "c.any((x) { c.add(x); return x > 1; });", "`c`"),
    ("every", "c.every((x) { c.add(x); return true; });", "`c`"),
    (
        "fold",
        "c.fold(0, (a, b) { c.add(b); return a + b; });",
        "`c`",
    ),
    (
        "reduce",
        "c.reduce((a, b) { c.add(b); return a + b; });",
        "`c`",
    ),
    (
        "first",
        "c.firstWhere((x) { c.remove(x); return false; }, orElse: () => 1);",
        "`c`",
    ),
    (
        "last",
        "c.lastWhere((x) { c.add(x); return false; }, orElse: () => 1);",
        "`c`",
    ),
    (
        "single",
        "c.singleWhere((x) { c.add(x); return true; });",
        "`c`",
    ),
    (
        "dropped",
        "c.removeWhere((x) { c.add(x); return true; });",
        "`c`",
    ),
    (
        "retained",
        "s.retainWhere((x) { s.add(x + 9); return true; });",
        "`s`",
    ),
    (
        "map",
        "print(c.map((x) { c.add(x); return x; }).toList());",
        "`c`",
    ),
    (
        "where",
        "print(c.where((x) { c.add(x); return true; }).toList());",
        "`c`",
    ),
    (
        "expand",
        "print(c.expand((x) { c.add(x); return [x]; }).toList());",
        "`c`",
    ),
    (
        "taken",
        "print(c.takeWhile((x) { c.add(x); return true; }).toList());",
        "`c`",
    ),
    (
        "chain",
        "print(c.where((x) => x > 0).map((x) { c.add(x); return x; }).toList());",
        "`c`",
    ),
    (
        "else_outer",
        "for (final x in c) { c.firstWhere((y) => y > 9, orElse: () { c.add(x); return x; }); }",
        "`c`",
    ),
    ("keys", "for (final k in m.keys) { m['b$k'] = 2; }", "`m`"),
    (
        "entries",
        "for (final e in m.entries) { m.remove(e.key); }",
        "`m`",
    ),
    (
        "absent",
        "for (final v in m.values) { m.putIfAbsent('c', () => v); }",
        "`m`",
    ),
    ("set", "for (final x in s) { s.add(x + 1); }", "`s`"),
    (
        "given",
        "for (final x in c) { grow(c); }",
        "what `grow` adds to or removes from",
    ),
    (
        "top",
        "for (final x in top) { reset(); }",
        "what `reset` adds to or removes from",
    ),
    (
        "map_given",
        "for (final k in m.keys) { put(m); }",
        "what `put` adds to or removes from",
    ),
];

/// Changes that Dart makes without a word, and that a loop over a copy would miss.
const MISSED: [(&str, &str, &str); 8] = [
    (
        "index",
        "c.indexWhere((x) { if (c.length < 6) c.add(9); return x == 9; });",
        INDEX,
    ),
    (
        "index_less",
        "c.indexWhere((x) { c.remove(x); return false; });",
        INDEX,
    ),
    (
        "sort",
        "c.sort((a, b) { if (c.length < 6) c.add(0); return a - b; });",
        SORT,
    ),
    (
        "sort_less",
        "c.sort((a, b) { c.clear(); return a - b; });",
        SORT,
    ),
    (
        "sort_item",
        "c.sort((a, b) { c[0] = 9; return a - b; });",
        SORT,
    ),
    (
        "sort_first",
        "c.sort((a, b) { c.first = 9; return a - b; });",
        SORT,
    ),
    (
        "sort_by",
        "int by(int a, int b) { c.add(0); return a - b; } c.sort(by);",
        SORT_BY,
    ),
    (
        "sort_by_item",
        "int by(int a, int b) { c[0] = 9; return a - b; } c.sort(by);",
        SORT_BY,
    ),
];
const INDEX: &str = "`c` may get another length while `indexWhere` goes over it";
const SORT_BY: &str = "what `by` adds to or removes from may change while `sort` puts it in order";
const SORT: &str = "`c` may change while `sort` puts it in order";

#[test]
fn a_change_that_a_loop_over_a_copy_would_miss_is_refused() -> std::io::Result<()> {
    for (name, main, told) in MISSED {
        let source = format!("void main() {{ final c = [1, 2]; {main} print(c); }}\n");
        let errors = refused_errors(&format!("dart_missed_{name}"), &source)?;
        assert!(errors.contains(told), "{name}: {errors}");
        assert!(!errors.contains("Dart throws"), "{name}: {errors}");
    }
    Ok(())
}

#[test]
fn a_loop_that_goes_on_after_another_length_is_refused() -> std::io::Result<()> {
    let field = (
        "field",
        "Bag().all();",
        "what `drop` adds to or removes from",
    );
    for (name, main, told) in LOOPED.into_iter().chain([field]) {
        let made = "final c = [1, 2]; final m = {'a': 1}; final s = {1, 2};";
        let around = if name == "field" { BAG } else { AROUND };
        let source = format!("{around}void main() {{ {made} {main} print('$c $m $s'); }}\n");
        let errors = refused_errors(&format!("dart_looped_{name}"), &source)?;
        let told = format!("{told} may get another length while a loop goes over it");
        for told in [&told, "Dart throws `Concurrent modification`"] {
            assert!(errors.contains(told), "{name}: {errors}");
        }
    }
    Ok(())
}
