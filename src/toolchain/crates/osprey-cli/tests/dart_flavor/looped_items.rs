//! Items that change while a loop goes over them
//! ([FLAVOR-DART-CHANGED-WHILE-LOOPING]). Dart reads each item when the loop comes
//! to it: `this[i]` in `sdk/lib/collection/list.dart`, and in `ListIterator`. What
//! is expected here is worked out from that by hand.
use super::{assert_flavored_output, refused_errors};

const LIVE: &str = r"
void main() {
  final seen = <int>[];
  final a = [3, 1, 2];
  for (final x in a) { a[2] = 5; seen.add(x); }
  print('$a $seen');
  final b = [3, 1, 2];
  for (final x in b) { b.sort(); print(x); }
  final d = [1, 2, 3];
  for (final x in d) { d.first = 7; d.last = d.last + x; print(x); }
  final e = [1, 2, 3, 4];
  for (final x in e) { e.fillRange(1, 3, 9); e.setAll(3, [x]); print(x); }
  final f = [1, 2, 3];
  for (final x in f) { f.setRange(1, 3, [x + 1, x + 2]); print(x); }
  final g = [1, 2, 3];
  for (final (i, x) in g.indexed) { g[2] += i; print(x); }
  final h = [1, 2, 3];
  void last() { h[2] = h[2] * 2; }
  for (final x in h) { last(); print(x); }
  final k = [1, 2, 3];
  for (final x in k) { for (final y in k) { k[2] = k[2] + y; } print(x); }
  print(k);
  final m = [1, 2, 3, 4];
  for (final x in m) {
    if (x == 2) continue;
    try { m[3] = m[3] * 10; } finally { print(x); }
    if (x == 3) break;
  }
  print(m);
  final n = ['a', 'b', 'c'];
  var at = 0;
  for (final x in n) { n[at] = '$x$x'; at++; if (at < 3) n[at] = '${n[at]}!'; }
  print(n);
  final o = <List<int>>[[1], [2]];
  for (final x in o) { o[1] = [9]; print(x); }
  final q = [1, 2, 3];
  for (var x in q) { x = x + 1; q[2] = x; if (x == 2) { final q = [0]; q[0] = 1; print(q); } print(x); }
}
";

const LIVE_SAYS: &str = "\
[3, 1, 5] [3, 1, 5]
3
2
3
1
2
6
1
9
9
9
1
2
4
1
2
4
1
2
12
1
2
30
[1, 2, 66]
1
3
[1, 2, 3, 400]
[aa, b!b!, c!c!]
[1]
[9]
[1]
2
3
4
";

#[test]
fn a_loop_over_a_list_reads_each_item_as_it_is_by_then() {
    assert_flavored_output("dart_looped_live", "dart", LIVE, LIVE_SAYS);
}

const PAST: &str = r"
void main() {
  final c = [3, 1, 2];
  for (final (i, x) in c.indexed) { c[i] = x * 2; }
  for (final x in c) { if (x == 2) { c[1] = 9; break; } }
  for (final x in c.toList()) { c[2] = c[2] + x; }
  for (var i = 0; i < c.length; i++) { c[i] = c[i] + 1; }
  print(c);
  final m = {'a': 1, 'b': 2};
  for (final k in m.keys) { m[k] = 5; m.update('a', (v) => v + 1); }
  m.keys.forEach((k) { m.update(k, (v) => v + 1); });
  for (final e in m.entries) { m[e.key] = e.value + 1; }
  m.forEach((k, v) { m[k] = v + 1; });
  m.updateAll((k, v) => v * 2);
  print(m);
  print(c.any((x) { if (x == 10) { c[2] = 0; return true; } return false; }));
  print(c.firstWhere((x) => x > 99, orElse: () { c[0] = 8; return 0; }));
  m.update('a', (v) { m['b'] = 7; return v + 1; });
  m.putIfAbsent('z', () { m['a'] = 1; return 3; });
  print('$c $m');
}
";

#[test]
fn an_item_that_the_loop_is_past_may_change() {
    let says = "[7, 10, 24]\n{a: 20, b: 16}\ntrue\n0\n[8, 10, 0] {a: 1, b: 7, z: 3}\n";
    assert_flavored_output("dart_looped_past", "dart", PAST, says);
}

const C: &str = "`c`";
const M: &str = "`m`";

/// Loops that Osprey runs on the items as they were.
const ITEMS: [(&str, &str); 31] = [
    (C, "for (final x in c.reversed) { c[0] = 9; print(x); }"),
    (
        C,
        "for (final x in c.where((x) => x > 0)) { c[2] = 9; print(x); }",
    ),
    (C, "for (final x in c.skip(1)) { c.last = 9; print(x); }"),
    (C, "for (final x in top) { top[1] = 9; print(x); }"),
    (C, "Bag().all();"),
    (C, "for (final x in d) { d[1] = 9; print(x); d = [5, 6]; }"),
    (C, "c.any((x) { c[2] = 9; return x == 9; });"),
    (C, "c.every((x) { c[2] = 9; return x < 9; });"),
    (C, "c.firstWhere((x) { c[2] = 9; return x == 9; });"),
    (C, "c.lastWhere((x) { c[0] = 9; return x == 9; });"),
    (C, "c.singleWhere((x) { c[2] = 9; return x == 9; });"),
    (C, "c.indexWhere((x) { c[2] = 9; return x == 9; });"),
    (C, "c.fold(0, (a, x) { c[2] = 9; return a + x; });"),
    (C, "c.reduce((a, b) { c[2] = 9; return a + b; });"),
    (C, "c.reduce((a, b) { c[a] = 9; return a + b; });"),
    (C, "c.forEach((x) { c[2] = 9; print(x); });"),
    (C, "c.forEach((x) { c.sort(); print(x); });"),
    (C, "c.forEach((x) { c.fillRange(0, 2, x); });"),
    (C, "c.removeWhere((x) { c[2] = 9; return x == 9; });"),
    (C, "c.retainWhere((x) { c[2] = 9; return x == 9; });"),
    (C, "c.map((x) { c[2] = 9; return x; }).toList();"),
    (C, "c.where((x) { c[2] = 9; return x == 9; }).toList();"),
    (C, "c.expand((x) { c[2] = 9; return [x]; }).toList();"),
    (C, "c.takeWhile((x) { c[2] = 9; return x < 9; }).toList();"),
    (C, "c.skipWhile((x) { c[2] = 9; return x < 9; }).toList();"),
    (
        "what `by` changes",
        "bool by(int x) { c[2] = 9; return false; } c.any(by);",
    ),
    (
        M,
        "for (final v in m.values) { m.update('b', (x) => 9); print(v); }",
    ),
    (
        M,
        "for (final e in m.entries) { m.updateAll((k, v) => 9); print(e.value); }",
    ),
    (
        M,
        "m.forEach((k, v) { m.update('b', (x) => 9); print(v); });",
    ),
    (M, "m.removeWhere((k, v) { m[k] = 9; return false; });"),
    (
        M,
        "m.updateAll((k, v) { m.update('b', (x) => 9); return v; });",
    ),
];

#[test]
fn a_change_of_an_item_that_a_loop_would_miss_is_refused() -> std::io::Result<()> {
    let around = "final top = [1, 2];
class Bag { final own = [1, 2]; void all() { for (final x in own) { own[1] = 9; print(x); } } }";
    for (at, (what, main)) in ITEMS.into_iter().enumerate() {
        let made = "final c = [1, 2, 3]; var d = [1, 2]; final m = {'a': 1, 'b': 2};";
        let source = format!("{around}\nvoid main() {{ {made} {main} print('$c $d $m'); }}\n");
        let errors = refused_errors(&format!("dart_looped_item_{at}"), &source)?;
        let told = "may get another item while a loop goes over it";
        assert!(errors.contains(told), "{main}: {errors}");
        let known = what != C || !main.contains("c[") || errors.contains("`c` may get");
        assert!(known, "{main}: {errors}");
        assert!(
            what == C || errors.contains(&format!("{what} may get")),
            "{main}: {errors}"
        );
    }
    Ok(())
}
