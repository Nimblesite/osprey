//! Collections that Dart does not let a program change
//! ([FLAVOR-DART-CONSTANT-COLLECTIONS], #969): each write to one is refused,
//! and a copy, or a new collection under the same name, may change.
use super::{assert_flavored_output, refused_errors};

const MAY_CHANGE: &str = r"
const names = ['a', 'b'];
class Bag {
  static const start = [1, 2];
  List<int> held;
  Bag([this.held = const []]);
  void put(int x) { held = [...held, x]; }
}
class Late {
  List<int> v = const [];
  void add(int x) { if (v.isEmpty) { v = []; } v = [...v, x]; }
}
List<int> grown([List<int> xs = const [7]]) { final ys = [...xs]; ys.add(8); return ys; }
List<int> fill([List<int>? xs, List<int> other = const []]) => [...?xs, other.length];
int size({List<int> xs = const [1, 2, 3]}) => xs.length;

void main() {
  const c = [1, 2];
  final d = [...c];
  d.add(3);
  print('$c $d');
  final e = c.toList();
  e.removeLast();
  print('$c $e');
  final f = List.of(c);
  f[0] = 9;
  print('$c $f');
  var g = const <int>[];
  g = [4];
  g.add(5);
  print(g);
  final rows = List.unmodifiable([[1], [2]]);
  print(rows.length);
  final bag = Bag();
  bag.put(1);
  bag.put(2);
  print('${bag.held} ${Bag.start} $names');
  final l = Late();
  l.add(3);
  print(l.v);
  print('${grown()} ${grown([1])}');
  print('${fill([0], [1, 2])} ${fill()} ${size()} ${size(xs: [1])}');
  const Map<String, int> m = {'a': 1};
  final n = {...m};
  n['b'] = 2;
  print('$m $n');
}
";

#[test]
fn copies_of_constant_collections_change_as_in_dart() {
    assert_flavored_output(
        "dart_constant_copies",
        "dart",
        MAY_CHANGE,
        concat!(
            "[1, 2] [1, 2, 3]\n",
            "[1, 2] [1]\n",
            "[1, 2] [9, 2]\n",
            "[4, 5]\n",
            "2\n",
            "[1, 2] [1, 2] [a, b]\n",
            "[3]\n",
            "[7, 8] [1, 8]\n",
            "[0, 2] [0] 3 1\n",
            "{a: 1} {a: 1, b: 2}\n",
        ),
    );
}

const FILL: &str = "void fill(List<int> xs) { xs.add(1); }\n";
const EMPTY: &str = "void fill([List<int> xs = const []]) { xs.add(1); }\n";
const NAMED: &str = "void fill({int n = 0, List<int> xs = const [1]}) { xs.add(n); }\n";
const TOP: &str = "const xs = [1];\nconst ys = xs;\nfinal zs = const [2];\nfinal List<int> us = List.unmodifiable([1]);\n";
const STATIC: &str = "class S { static const xs = [1]; static const rows = [[1]]; static void go() { xs.add(2); } }\n";
const FIELD: &str = "class F { List<int> v = const []; void go() { v.add(1); } }\n";
const FORMAL: &str = "class G { List<int> v; G([this.v = const []]); void go() { v.add(1); } }\n";
const ANSWERS: &str = "List<int> made() => const [1];\nList<int> get got => const [1];\n";

/// What each program changes, by its name, its `main` and what is around it.
const REFUSED: [(&str, &str, &str, &str); 28] = [
    (
        "local",
        "const c = [1, 2]; c.add(3); print(c);",
        "",
        "`c` may be a constant",
    ),
    (
        "typed",
        "const List<int> c = [1, 2]; c.add(3); print(c);",
        "",
        "`c` may be a constant",
    ),
    (
        "literal",
        "final c = const [1, 2]; c.add(3); print(c);",
        "",
        "`c` may be a constant",
    ),
    (
        "second",
        "const a = [1], b = [2]; b.add(3); print(a);",
        "",
        "`b` may be a constant",
    ),
    (
        "empty",
        "final c = const <int>[]; c.add(3); print(c);",
        "",
        "`c` may be a constant",
    ),
    (
        "item",
        "const c = [1, 2]; c[0] = 3; print(c);",
        "",
        "`c` may be a constant",
    ),
    (
        "sorted",
        "const c = [2, 1]; c.sort(); print(c);",
        "",
        "`c` may be a constant",
    ),
    (
        "shortened",
        "const c = [2, 1]; c.length = 0; print(c);",
        "",
        "`c` may be a constant",
    ),
    (
        "map",
        "const m = {'a': 1}; m['b'] = 2; print(m);",
        "",
        "`m` may be a constant",
    ),
    (
        "empty_map",
        "final m = const <String, int>{}; m['b'] = 2; print(m);",
        "",
        "`m` may be a constant",
    ),
    (
        "set",
        "const s = {1, 2}; s.add(3); print(s);",
        "",
        "`s` may be a constant",
    ),
    (
        "inner",
        "const r = [[1], [2]]; r[0].add(3); print(r);",
        "",
        "`r` may be a constant",
    ),
    (
        "alias",
        "const c = [1]; final d = c; d.add(2); print(d);",
        "",
        "`d` may be a constant",
    ),
    (
        "either",
        "var c = const [1]; if (c.length > 4) { c = [2]; } c.add(3); print(c);",
        "",
        "`c` may be a constant",
    ),
    (
        "unmodifiable",
        "final c = List.unmodifiable([1]); c.add(2); print(c);",
        "",
        "`c` may be a constant",
    ),
    (
        "unmodifiable_map",
        "final c = Map<String, int>.unmodifiable({'a': 1}); c['b'] = 2; print(c);",
        "",
        "`c` may be a constant",
    ),
    (
        "given",
        "const c = [1]; fill(c); print(c);",
        FILL,
        "what `fill` is given and changes may be a constant",
    ),
    (
        "default",
        "fill();",
        EMPTY,
        "what `fill` is given and changes may be a constant",
    ),
    (
        "named_default",
        "fill(n: 2);",
        NAMED,
        "what `fill` is given and changes may be a constant",
    ),
    (
        "local_default",
        "void put([List<int> xs = const []]) { xs.add(1); print(xs); } put();",
        "",
        "may be a constant",
    ),
    (
        "top",
        "xs.add(2); print(xs);",
        TOP,
        "`xs` may be a constant",
    ),
    (
        "top_alias",
        "ys.add(2); print(ys);",
        TOP,
        "`ys` is changed in place, and `xs` would not see that",
    ),
    (
        "top_final",
        "zs.add(2); print(zs);",
        TOP,
        "`zs` may be a constant",
    ),
    (
        "top_unmodifiable",
        "us.add(2); print(us);",
        TOP,
        "`us` may be a constant",
    ),
    (
        "static",
        "S.go(); print(S.xs);",
        STATIC,
        "`xs` may be a constant",
    ),
    (
        "static_inner",
        "S.rows[0].add(1); print(S.rows);",
        "class S { static const List<List<int>> rows = [[1]]; }\n",
        "`rows` may be a constant",
    ),
    (
        "field",
        "final f = F(); f.go(); print(f.v);",
        FIELD,
        "`v`, which `go` changes, may be a constant",
    ),
    (
        "formal",
        "final g = G(); g.go(); print(g.v);",
        FORMAL,
        "`v`, which `go` changes, may be a constant",
    ),
];

const ANSWERED: [(&str, &str); 2] = [
    ("made", "final a = made(); a.add(2); print(a);"),
    ("got", "final a = got; a.add(2); print(a);"),
];

#[test]
fn a_change_to_a_constant_collection_is_refused() -> std::io::Result<()> {
    let answered = ANSWERED.map(|(name, main)| (name, main, ANSWERS, "`a` may be a constant"));
    let mut accepted = Vec::new();
    for (name, main, around, told) in REFUSED.into_iter().chain(answered) {
        let source = format!("{around}void main() {{ {main} }}\n");
        let checked = super::compile(&format!("dart_constant_{name}"), &source, &["--check"])?;
        let errors = String::from_utf8_lossy(&checked.stderr).into_owned();
        if checked.status.success() || !errors.contains(told) {
            accepted.push(format!("{name}: {errors}"));
        }
    }
    assert!(accepted.is_empty(), "{}", accepted.join("\n"));
    let errors = refused_errors(
        "dart_constant_why",
        "void main() { const c = [1]; c.add(2); }\n",
    )?;
    assert!(
        errors.contains("Dart throws `Unsupported operation`"),
        "{errors}"
    );
    Ok(())
}

/// Items a loop adds hide no other item a name holds: Dart prints `[3, 1]`.
const HIDDEN: [(&str, &str); 4] = [
    ("local", "final g = [[3]]; var l = g[0]; for (var i = 0; i < 2; i++) { g.add([6]); } g[0].add(1); print(l);"),
    ("first", "final a = [3]; final g = [a]; for (var i = 0; i < 2; i++) { g.add([6]); } g.first.add(1); print(a);"),
    ("before", "final a = [3]; final g = <List<int>>[]; for (var i = 0; i < 2; i++) { g.add([6]); } g.insert(0, a); g[0].add(1); print(a);"),
    ("field", "final h = H(); final g = [h.v]; for (var i = 0; i < 2; i++) { g.add([6]); } g[0].add(1); print(h.v);"),
];

#[test]
fn a_loop_that_adds_items_hides_no_item_that_a_name_holds() -> std::io::Result<()> {
    for (name, main) in HIDDEN {
        let source = format!("class H {{ List<int> v = [3]; }}\nvoid main() {{ {main} }}\n");
        let errors = refused_errors(&format!("dart_hidden_{name}"), &source)?;
        assert!(
            errors.contains("`g` here would not change the other"),
            "{name}: {errors}"
        );
    }
    Ok(())
}
