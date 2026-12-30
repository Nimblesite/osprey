//! A condition, a `switch` value, the items of a `for`, a `try` body and the
//! value of an in-place write run before what follows them, so a change a
//! function makes there to a collection it is given shows
//! ([FLAVOR-DART-COLLECTION-ALIASES]). Those programs are refused; they printed
//! the old items. The expected output is Dart SDK 3.14.3's (`dart run`).
use super::{assert_flavored_output, refused_errors};

const SEEN: &str = r"
bool put(List<int> xs, int n) {
  if (xs.contains(n)) return false;
  xs.add(n);
  return true;
}

int pop(List<int> xs) => xs.isEmpty ? -1 : xs.removeLast();
int size(List<int> xs) => xs.length;
String kept(Map<int, String> m, int k) {
  return m[k] ??= '${k * 2}';
}

class Bag {
  final List<int> xs = [1, 2];
  int take() => xs.removeLast();
  bool add(int n) {
    if (xs.contains(n)) return false;
    xs.add(n);
    return true;
  }
}

void main() {
  final a = [1];
  final b = [7];
  if (put(b, 2)) {
    print('added $a');
  }
  final c = [1, 2, 3];
  if (c.remove(2)) {
    print('left $c');
  }
  final seen = <int>{};
  for (final n in [3, 3, 4]) {
    if (seen.add(n)) print('new $n of $seen');
  }
  switch (c.removeLast()) {
    case 3:
      print('three, left $c');
    default:
      print('other');
  }
  final bag = Bag();
  if (bag.add(5)) print('bag ${bag.xs}');
  try {
    bag.xs.add(6);
    throw StateError('x');
  } catch (e) {
    print('caught ${bag.xs}');
  } finally {
    print('last ${bag.xs}');
  }
  a[0] = size(a) + 4;
  print(a);
  final d = [5];
  try {
    d[0] = d.removeLast();
    print('no');
  } catch (e) {
    print('past the end of $d');
  }
  try {
    bag.xs[3] = bag.take();
    print('no');
  } catch (e) {
    print('past the end of ${bag.xs}');
  }
  final m = <int, int>{};
  m[1] = pop([8]);
  print(m);
  final texts = <int, String>{};
  print('${kept(texts, 4)} ${kept(texts, 4)} ${kept(texts, 5)}');
}
";

const SEEN_PRINTS: &str = "\
added [1]
left [1, 3]
new 3 of {3}
new 4 of {3, 4}
three, left [1]
bag [1, 2, 5]
caught [1, 2, 5, 6]
last [1, 2, 5, 6]
[5]
past the end of []
past the end of [1, 2, 5]
{1: 8}
8 8 10
";

const HELPERS: &str = r"
List<int> grow(List<int> xs, int n) {
  xs.add(n);
  return xs;
}

int pop(List<int> xs) => xs.isEmpty ? -1 : xs.removeLast();
bool put(List<int> xs, int n) {
  if (xs.contains(n)) return false;
  xs.add(n);
  return true;
}

bool visit(Set<int> seen, int n) {
  if (seen.contains(n)) return false;
  seen.add(n);
  return true;
}

String kept(Map<double, String> m, double k) {
  return m[k] ??= '${1 / k}';
}
";

/// A program, the body of its `main`, and what it is told.
#[rustfmt::skip]
const REFUSED: [(&str, &str, &str); 21] = [
    ("if_body", r"final a = [1]; if (put(a, 2)) { print('added ${a.length}'); }", "`put` changes a collection it is given, and `a` would not see that"),
    ("if_set", r"final s = <int>{}; if (visit(s, 1)) { print(s.length); }", "`visit` changes a collection it is given, and `s` would not see that"),
    ("if_else", r"final a = [1, 2]; if (pop(a) == 9) { print('no'); } else { print(a); }", "`pop` changes a collection it is given, and `a` would not see that"),
    ("else_if", r"final a = [1]; if (a.isEmpty) { print(0); } else if (put(a, 2)) { print(a); }", "`put` changes a collection it is given, and `a` would not see that"),
    ("if_item", r"final a = [[1]]; if (put(a[0], 2)) { print(a); }", "`put` changes a collection it is given, and `a` would not see that"),
    ("if_in_loop", r"final a = [1]; for (var i = 0; i < 2; i++) { if (put(a, i)) { print(a); } }", "`put` changes a collection it is given, and `a` would not see that"),
    ("if_closure", r"final a = [1]; final f = () { if (put(a, 2)) { print(a); } }; f();", "`put` changes a collection it is given, and `a` would not see that"),
    ("switch_body", r"final a = [1, 2, 3]; switch (pop(a)) { case 3: print(a); default: print('no'); }", "`pop` changes a collection it is given, and `a` would not see that"),
    ("switch_arm", r"final a = [1]; print(switch (pop(a)) { 1 => a.length, _ => 9 });", "`pop` changes a collection it is given, and `a` would not see that"),
    ("for_in", r"final a = [1]; for (final e in grow(a, 2)) { print(e + a.length); }", "`grow` changes a collection it is given, and `a` would not see that"),
    ("list_if", r"final a = [1]; print([if (put(a, 2)) a.length]);", "`put` changes a collection it is given, and `a` would not see that"),
    ("list_else", r"final a = [1]; print([if (put(a, 1)) 0 else if (put(a, 2)) a.length]);", "`put` changes a collection it is given, and `a` would not see that"),
    ("list_for_in", r"final a = [1]; print([for (final e in grow(a, 2)) e + a.length]);", "`grow` changes a collection it is given, and `a` would not see that"),
    ("map_for_in", r"final a = [1]; print({for (final e in grow(a, 2)) e: a.length});", "`grow` changes a collection it is given, and `a` would not see that"),
    ("list_for", r"final a = [1]; print([for (var i = pop(a); i < 3; i++) a.length]);", "`pop` changes a collection it is given, and `a` would not see that"),
    ("catch_body", r"final a = [1]; try { put(a, 2); throw StateError('x'); } catch (e) { print(a); }", "`put` changes a collection it is given, and `a` would not see that"),
    ("finally_body", r"final a = [1]; try { put(a, 2); } finally { print(a); }", "`put` changes a collection it is given, and `a` would not see that"),
    ("catch_finally", r"final a = [1]; try { throw StateError('x'); } catch (e) { put(a, 2); } finally { print(a); }", "`put` changes a collection it is given, and `a` would not see that"),
    ("past_the_end", r"final a = [5]; a[0] = pop(a); print('after');", "`pop` changes a collection it is given, and `a` would not see that"),
    ("past_an_item", r"final a = [[5]]; a[0][0] = pop(a[0]); print('after');", "`pop` changes a collection it is given, and `a` would not see that"),
    ("kept_by_number", r"final m = <double, String>{}; print(kept(m, 0.0)); print(kept(m, -0.0));", "`kept` changes a collection it is given, and `m` would not see that"),
];

/// Changes a condition makes in place, or to what nothing reads again.
#[test]
fn changes_in_a_condition_are_seen() {
    assert_flavored_output("dart_condition_writes", "dart", SEEN, SEEN_PRINTS);
}

/// A function that changes a collection the code after it reads.
#[test]
fn a_change_the_body_would_miss_is_refused() -> std::io::Result<()> {
    for (name, body, wanted) in REFUSED {
        let source = format!("{HELPERS}void main() {{ {body} }}");
        let said = refused_errors(&format!("dart_condition_{name}"), &source)?;
        assert!(said.contains(wanted), "{name}: {said}");
        assert_eq!(said.matches("Dart flavor:").count(), 1, "{name}: {said}");
    }
    Ok(())
}
