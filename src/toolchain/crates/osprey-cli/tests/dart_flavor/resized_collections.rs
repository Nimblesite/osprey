//! Lists that are made with a fixed length ([FLAVOR-DART-FIXED-LENGTH]). Dart
//! throws for each program that is refused here, and prints what is expected for
//! each that runs.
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
