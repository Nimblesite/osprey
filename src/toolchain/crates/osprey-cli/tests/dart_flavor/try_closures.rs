//! Closures a `try` makes, and writes a `throw` would lose
//! ([FLAVOR-DART-THROW], #896).
use super::{assert_flavored_output, refused_errors};

const TRY_CLOSURES: &str = r"
class Button {
  int Function() tap = () => 0;
}

class Row {
  final int Function() width;
  Row(this.width);
}

int run(int Function() work) => work();

int parameter(int size) {
  final later = <int Function()>[];
  try {
    size = size * 2;
    later.addAll([() => size * 10]);
    later.add(() => size);
  } catch (e) {
    print('never');
  }
  return later[0]() + later[1]();
}

int Function() returned() {
  var count = 1;
  try {
    count = 2;
    return () => count;
  } catch (e) {
    return () => 0;
  }
}

void main() {
  var count = 1;
  var word = 'a';
  final numbers = <int Function()>[() => 0];
  final words = <String, String Function()>{};
  final button = Button();
  try {
    count = 2;
    word = 'bc';
    numbers[0] = () => count * 7;
    numbers.add(() => count);
    numbers.addAll([() => count + 1, () => count + word.length]);
    numbers
      ..add(() => count + 50)
      ..add(() => count + 60);
    words['set'] = () => word;
    words['chosen'] = count == 2 ? () => word + word : () => 'none';
    words.putIfAbsent('put', () => () => '$word!');
    words.putIfAbsent('set', () => () => 'never');
    button.tap = () => count + 100;
  } catch (e) {
    print('never');
  }
  try {
    count = 3;
    numbers.insert(1, () => count);
  } catch (e) {
    print('never');
  }
  for (final number in numbers) {
    print(number());
  }
  for (final key in ['set', 'chosen', 'put']) {
    print(words[key]!());
  }
  print(button.tap());
  try {
    count = 8;
    print(run(() => count));
    count = 9;
    print(run(() => count));
  } catch (e) {
    print('never');
  }
  print(parameter(3));
  print(returned()());
  final rows = <Row>[];
  var width = 5;
  try {
    width = 6;
    rows.add(Row(() => width));
    final next = Row(() => width + 1);
    rows.add(next);
  } finally {
    print(width);
  }
  print(rows.map((row) => row.width()).toList());
  final names = <String>[];
  var prefix = 'p';
  try {
    prefix = 'q';
    names.addAll(['a', 'b', 'c'].map((name) => prefix + name));
    names.removeWhere((name) => name == prefix + 'a');
    names.sort((a, b) => b.compareTo(a) * prefix.length);
  } catch (e) {
    print('never');
  }
  print(names);
}
";

/// A closure stored inside a `try` sees the write before it.
#[test]
fn try_closures_run_as_in_dart() {
    assert_flavored_output(
        "dart_try_closures",
        "dart",
        TRY_CLOSURES,
        concat!(
            "21\n",
            "3\n",
            "3\n",
            "4\n",
            "5\n",
            "53\n",
            "63\n",
            "bc\n",
            "bcbc\n",
            "bc!\n",
            "103\n",
            "8\n",
            "9\n",
            "66\n",
            "2\n",
            "6\n",
            "[6, 7]\n",
            "[qc, qb]\n",
        ),
    );
}

/// Each program loses a write in 0.51.2 without a word.
const LOST: [(&str, &str, &str); 5] = [
    (
        "added",
        "void main() {
  final later = <int Function()>[];
  try { later.add(() => 2); fail(1); } catch (e) { print('caught'); }
  print(later.length);
}",
        "`later`",
    ),
    (
        "assigned",
        "void main() {
  int Function() work = () => 1;
  try { work = () => 2; int.parse('x'); } on FormatException { print('caught'); }
  print(work());
}",
        "`work`",
    ),
    (
        "generic",
        "T pick<T>(T first, T Function() next) {
  T result = first;
  try { result = next(); throw 'x'; } catch (e) { print('caught'); }
  return result;
}
void main() { print(pick(1, () => 2)); }",
        "`result`",
    ),
    (
        "looped",
        "void main() {
  final later = <int Function()>[];
  for (var i = 0; i < 2; i++) {
    try { later.add(() => i); throw 'x'; } catch (e) { print('caught'); }
  }
}",
        "`later`",
    ),
    (
        "cleaned",
        "void main() {
  final later = <int Function()>[];
  try {
    try { later.add(() => 1); fail(1); } finally { print(later.length); }
  } catch (e) { print('caught'); }
}",
        "`later`",
    ),
];

const FAIL: &str = "void fail(int count) { if (count > 0) throw 'z'; }\n";

#[test]
fn a_write_a_throw_would_lose_is_refused() -> std::io::Result<()> {
    for (name, source, local) in LOST {
        let source = format!("{FAIL}{source}");
        let said = refused_errors(&format!("dart_lost_{name}"), &source)?;
        let wanted = format!("a `throw` in this `try` would lose the change it makes to {local}");
        assert!(said.contains(&wanted), "{name}: {said}");
    }
    Ok(())
}

/// What a number throws for: bounds in the wrong order, a value no `int` is,
/// a shift by a negative number and a digit count out of range (#969).
#[test]
fn a_number_that_throws_after_a_write_is_refused() -> std::io::Result<()> {
    let throwing = [
        "5.clamp(9, n)",
        "nan.floor()",
        "nan.ceil()",
        "nan.truncate()",
        "nan.round()",
        "nan.toInt()",
        "1 << n",
        "1 >> n",
        "1 >>> n",
        "5.remainder(n + 1)",
        "5.toRadixString(n)",
        "1.5.toStringAsFixed(n)",
        "[1].take(n)",
    ];
    for (at, value) in throwing.iter().enumerate() {
        let source = format!(
            "void main() {{
  int Function() work = () => 1;
  final n = -1; final nan = 0.0 / 0.0;
  try {{ work = () => 2; print({value}); }} catch (e) {{ print('caught $nan $n'); }}
  print(work());
}}"
        );
        let said = refused_errors(&format!("dart_number_throws_{at}"), &source)?;
        let wanted = "a `throw` in this `try` would lose the change it makes to `work`";
        assert!(said.contains(wanted), "{value}: {said}");
    }
    Ok(())
}

/// Nothing can throw after the write, or nothing reads the local after a throw.
#[test]
fn a_write_no_throw_can_lose_is_kept() {
    let source = "void fail(int count) { if (count > 0) throw 'z'; }
int same(int value) => value;
T pick<T>(T first, T Function() next) {
  T result = first;
  try { result = next(); print(result); } catch (e) { rethrow; }
  return result;
}
void main() {
  final later = <int Function()>[];
  try { same(1); later.add(() => 2); print(later.length << 1 >> 1); } catch (e) { print('never'); }
  print(later[0]());
  final unread = <int Function()>[];
  try { unread.add(() => 2); fail(1); } catch (e) { print('caught'); }
  print(pick(1, () => 7));
}";
    assert_flavored_output("dart_kept_writes", "dart", source, "1\n2\ncaught\n7\n7\n");
}
