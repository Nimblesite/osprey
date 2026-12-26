//! Library calls that search or build inside a `catch` or a `finally`
//! ([FLAVOR-DART-THROW]).
//!
//! A `catch` is a handler arm, and what an arm calls must be seen to end. Each
//! of these walks a collection or a text, so each is written as a walk the
//! checker can count.
use super::assert_flavored_output;

/// A call, and what Dart prints for it.
const CALLS: [(&str, &str); 24] = [
    ("ys.add(6)", "true"),
    ("ys.add(1)", "false"),
    ("xs.any((e) => e > 6)", "true"),
    ("xs.any((e) => e > 9)", "false"),
    ("xs.every((e) => e > 4)", "true"),
    ("xs.every((e) => e > 5)", "false"),
    ("xs.firstWhere((e) => e > 5)", "6"),
    ("xs.firstWhere((e) => e > 9, orElse: () => 0)", "0"),
    ("xs.indexWhere((e) => e > 5)", "1"),
    ("xs.indexWhere((e) => e > 9)", "-1"),
    ("xs.indexOf(7)", "2"),
    ("xs.indexOf(9)", "-1"),
    ("xs.asMap()", "{0: 5, 1: 6, 2: 7}"),
    ("<int>[].asMap()", "{}"),
    ("s.split(',')", "[a, b, a]"),
    ("s.split('a')", "[, ,b,, ]"),
    ("s.split('z')", "[a,b,a]"),
    ("'aé'.split('')", "[a, é]"),
    ("''.split('')", "[]"),
    ("s.lastIndexOf('a')", "4"),
    ("s.lastIndexOf('z')", "-1"),
    ("s.lastIndexOf('')", "5"),
    ("String.fromCharCodes([97, 55357, 56832, 98])", "a😀b"),
    ("String.fromCharCodes([])", ""),
];

/// Every call, where `CALLS` is in `frame`.
fn assert_calls(name: &str, frame: &str) {
    let prints = CALLS.iter().map(|(call, _)| format!("print({call}); "));
    let inside = frame.replace("CALLS", &prints.collect::<String>());
    let source = format!(
        "void main() {{ final xs = [5, 6, 7]; final ys = {{1}}; final s = 'a,b,a';\n  {inside}\n  print(ys); }}\n"
    );
    let shown = CALLS.iter().map(|(_, shown)| format!("{shown}\n"));
    let expected = shown.collect::<String>() + "{1, 6}\n";
    assert_flavored_output(&format!("dart_calls_{name}"), "dart", &source, &expected);
}

#[test]
fn library_calls_run_in_a_catch() {
    assert_calls("catch", "try { throw 5; } catch (e) { CALLS }");
}

#[test]
fn library_calls_run_in_a_finally() {
    assert_calls(
        "finally",
        "try { if (xs.isEmpty) throw 5; } finally { CALLS }",
    );
}

#[test]
fn library_calls_run_outside_a_handler() {
    assert_calls("plain", "CALLS");
}

const SEARCHES: &str = r"
void main() {
  final xs = [5, 6, 7];
  bool seen(int e) { print('see $e'); return e == 6; }
  try { throw 5; } catch (e) {
    print(xs.any(seen)); print(xs.every(seen)); print(xs.indexWhere(seen)); print(xs.firstWhere(seen));
  }
}
";

/// A search asks about no element past the one that settles it.
#[test]
fn a_search_in_a_catch_stops_where_dart_does() {
    assert_flavored_output(
        "dart_calls_stop",
        "dart",
        SEARCHES,
        "see 5\nsee 6\ntrue\nsee 5\nfalse\nsee 5\nsee 6\n1\nsee 5\nsee 6\n6\n",
    );
}
