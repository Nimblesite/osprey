//! A collection with two names ([FLAVOR-DART-COLLECTION-ALIASES], #901).
//! Changing it through one would leave the other as it was, so the compiler
//! refuses the change and says how to write it.
use super::{assert_flavored_output, refused_errors};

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
