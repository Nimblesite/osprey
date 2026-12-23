//! A local declared without a value holds the one it is given later (#865)
//! ([FLAVOR-DART-DEFINITE-ASSIGNMENT]).
use super::assert_flavored_output;
use std::process::Command;

const SOURCE: &str = r"
class Rect {
  final double top;
  const Rect(this.top);
}

double pick(bool high) {
  Rect r;
  if (high) {
    r = const Rect(9.0);
  } else {
    r = const Rect(1.0);
  }
  return r.top;
}

double early(bool stop) {
  double r;
  if (stop) {
    return -1.0;
  } else {
    r = 2.0;
  }
  return r;
}

int number(bool set) {
  int n;
  n = 4;
  if (set) {
    n = n + 1;
  }
  return n;
}

double nested() {
  Rect outer;
  {
    outer = const Rect(7.0);
  }
  Rect first, second;
  first = const Rect(1.5);
  second = Rect(first.top + 1.0);
  return outer.top + first.top + second.top;
}

double looped() {
  Rect last;
  last = const Rect(0.0);
  for (final top in [1.0, 2.0, 3.0]) {
    last = Rect(last.top + top);
  }
  return last.top;
}

class Box {
  final double width;
  const Box(this.width);
}

void check(String name, void Function(Box box) body) {
  print(name);
  body(const Box(3.0));
}

class Entry {
  final int index;
  final List<int> ancestors;
  const Entry(this.index, this.ancestors);
}

int below(List<Entry> entries) {
  final kept = filterList(entries, (entry) => entry.index > 0);
  return foldList(kept, 0, (found, Entry d) => found + length(d.ancestors));
}

void main() {
  Rect a;
  a = Rect(1.0);
  print('${a.top}');
  print('${pick(true)} ${pick(false)}');
  print('${early(true)} ${early(false)}');
  print('${number(true)} ${number(false)}');
  print('${nested()} ${looped()}');
  check('typed parameter', (Box box) {
    double seen;
    seen = box.width;
    print('$seen');
    seen = box.width + 1.0;
    print('$seen');
  });
  for (final width in [393.0, 240.0]) {
    print('$width');
  }
  for (final next in [2, 1]) {
    print('$next');
  }
  print('${below(const [Entry(1, [0]), Entry(2, [0, 1])])}');
}
";

const EXPECTED: &str =
    "1.0\n9.0 1.0\n-1.0 2.0\n5 4\n11.0 6.0\ntyped parameter\n3.0\n4.0\n393.0\n240.0\n2\n1\n3\n";

/// Straight assignment, both branches of an `if`, a nested block, two locals
/// in one declaration, a loop and a closure each read the assigned value.
#[test]
fn a_local_assigned_after_its_declaration_reads_what_it_was_given() {
    assert_flavored_output("dart_late_locals", "dart", SOURCE, EXPECTED);
}

/// The same program has nothing to warn about: no local in it is unused, and
/// no `for`-`in` or closure type is one the author could remove (#861).
#[test]
fn late_locals_typed_closures_and_for_in_raise_no_warning() -> std::io::Result<()> {
    let path = std::env::temp_dir().join(format!("dart_late_locals_{}.dart", std::process::id()));
    std::fs::write(&path, SOURCE)?;
    let checked = Command::new(env!("CARGO_BIN_EXE_osprey"))
        .arg(&path)
        .args(["--check", "--warnings-as-errors"])
        .output();
    std::fs::remove_file(&path)?;
    let checked = checked?;
    let errors = String::from_utf8_lossy(&checked.stderr);
    assert!(checked.status.success(), "{errors}");
    assert!(!errors.contains("warning"), "{errors}");
    Ok(())
}
