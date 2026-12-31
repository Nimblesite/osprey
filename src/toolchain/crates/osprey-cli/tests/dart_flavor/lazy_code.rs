//! Code that Dart runs item by item ([FLAVOR-DART-LAZY-CODE], #963). It runs at
//! once here, so a call where that shows is refused by name, and any other
//! prints what Dart prints. The expected output is worked out from Dart's rules.
use super::{assert_flavored_output, refused_errors};

const DECLARATIONS: &str = "int k = 0;
int f(int x) { print('f$x'); return x; }
int g(int x) => f(x) + 1;
int pure(int x) => x * 2;
int boom(int x) { if (x > 1) { throw StateError('no'); } return x; }
class Noisy { final int x; Noisy(this.x) { print('new$x'); } }
class Tool { int get loud { print('loud'); return 1; } int twice(int x) => x * loud; }
Iterable<int> gen(int n) sync* { for (var i = 0; i < n; i++) { print('y$i'); yield i; } }
Iterable<int> calm(int n) sync* { for (var i = 0; i < n; i++) { yield i; } }
Iterable<int> ever() sync* { var i = 0; while (true) { yield i; i++; } }
";

fn program(body: &str) -> String {
    format!("{DECLARATIONS}void main() {{\n  final xs = [1, 2, 3];\n  {body}\n}}\n")
}

/// Never walked, walked in part, walked twice, with a function that throws,
/// and two functions that take turns in Dart.
const SHOWS: [(&str, &str); 18] = [
    (
        "final b = xs.where((x) => f(x) > 1); print(b.first);",
        "the function given to `where`",
    ),
    ("final b = xs.map(f); print('never');", "`f`"),
    (
        "final b = xs.map(g); print(b.toList()); print(b.toList());",
        "`g`",
    ),
    ("print(xs.map(f).first);", "`f`"),
    ("print(xs.map(f).length);", "`f`"),
    ("final b = xs.map(boom); print('made');", "`boom`"),
    (
        "print(xs.map(f).where((x) => g(x) > 0).toList());",
        "the function given to `where`",
    ),
    ("print(xs.map(f).take(1).toList());", "`f`"),
    ("print(xs.map(f).skip(1).toList());", "`f`"),
    ("xs.map(f).forEach(print);", "`f`"),
    ("for (final x in xs.map(f)) { print(x); }", "`f`"),
    (
        "final b = xs.map((x) { k += x; return k; }); print(k);",
        "the function given to `map`",
    ),
    (
        "final b = xs.map((x) => Noisy(x)); print('never');",
        "the function given to `map`",
    ),
    ("final b = xs.map(Tool().twice); print('never');", "`twice`"),
    (
        "final b = xs.expand((x) => [f(x), x]); print(b.first);",
        "the function given to `expand`",
    ),
    (
        "for (final x in gen(3)) { print(x); if (x == 1) break; }",
        "the body of `gen`",
    ),
    ("final b = gen(3); print('never');", "the body of `gen`"),
    ("print(ever().take(3).toList());", "the body of `ever`"),
];

#[test]
fn code_that_shows_when_it_runs_early_is_refused() -> std::io::Result<()> {
    for (at, (body, late)) in SHOWS.iter().enumerate() {
        let said = refused_errors(&format!("dart_early_code_{at}"), &program(body))?;
        let wanted = format!("Dart flavor: {late} would run for every item at once.");
        assert!(said.contains(&wanted), "{body}: {said}");
    }
    Ok(())
}

/// Each runs for every item in order, or only computes.
const AS_IN_DART: &str = "print(xs.map(g).toList());
  print(xs.map(f).map(pure).toList());
  print([...xs.map(f), 4]);
  print(List.of(xs.map(f)).length);
  print(gen(2).toList());
  print(calm(3).first);
  xs.map(pure).forEach(print);
  for (final x in xs.map(pure)) { print(x); if (x == 4) break; }
  final sums = xs.map((x) { var s = 0; s += x; return s; }); print(sums.length);
  final made = xs.map((x) => Tool()); print(made.length);
  final m = {1: 2}.map((a, b) { print(a); return MapEntry(a, b); }); print(m);";

#[test]
fn code_that_runs_as_in_dart_is_kept() {
    assert_flavored_output(
        "dart_late_code_kept",
        "dart",
        &program(AS_IN_DART),
        "f1\nf2\nf3\n[2, 3, 4]\nf1\nf2\nf3\n[2, 4, 6]\nf1\nf2\nf3\n[1, 2, 3, 4]\nf1\nf2\nf3\n3\n\
         y0\ny1\n[0, 1]\n0\n2\n4\n6\n2\n4\n3\n3\n1\n{1: 2}\n",
    );
}
