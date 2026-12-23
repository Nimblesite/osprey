//! A closure an object keeps writes the local it captured (#870)
//! ([FLAVOR-DART-LOCAL-SLOTS]).
use super::{assert_dart_project, assert_flavored_output};

/// How almost every Flutter test checks a callback.
#[test]
fn a_callback_kept_in_a_field_writes_a_local() {
    assert_flavored_output("dart_kept_callback", "dart", SIMPLE, "true\n");
}

/// Slots of every kind of type, one per run of a block, compound writes, a
/// callback that outlives its function, loops around and inside a slot's
/// scope, and a slot, a plain local, a cell and a parameter of one name.
#[test]
fn kept_callbacks_write_locals_of_every_type_and_scope() {
    assert_flavored_output("dart_local_slots", "dart", EVERY, EXPECTED);
}

/// Two libraries each keep callbacks over locals of the same types.
#[test]
fn slots_of_one_type_in_two_libraries_stay_apart() -> Result<(), Box<dyn std::error::Error>> {
    assert_dart_project("dart_slot_project", PROJECT, "2 true\n5 true\n")
}

const PROJECT: &[(&str, &str)] = &[
    (
        "osprey.toml",
        r#"[project]
name = "slots"
source_roots = ["lib"]
dart_sources = ["lib/tap.dart", "lib/main.dart"]
entry = "lib/main.dart"
[modules]
allow_wildcard_imports = true
"#,
    ),
    (
        "lib/tap.dart",
        r"class Tap {
  final void Function() onTap;
  const Tap(this.onTap);
}

void press(Tap tap) {
  final f = tap.onTap;
  f();
}

String twice() {
  var taps = 0;
  var tapped = false;
  final tap = Tap(() {
    taps++;
    tapped = true;
  });
  press(tap);
  press(tap);
  return '$taps $tapped';
}
",
    ),
    (
        "lib/main.dart",
        r"import 'package:slots/tap.dart';

void main() {
  var taps = 4;
  var tapped = false;
  print(twice());
  press(Tap(() {
    taps++;
    tapped = true;
  }));
  print('$taps $tapped');
}
",
    ),
];

const SIMPLE: &str = r"
class Tap {
  final void Function()? onTap;
  const Tap({this.onTap});
}
void press(Tap tap) {
  final f = tap.onTap;
  if (f != null) {
    f();
  }
}
void main() {
  var tapped = false;
  press(Tap(onTap: () { tapped = true; }));
  print('$tapped');
}
";

const EVERY: &str = r"
class Tap {
  final void Function()? onTap;
  final String label;
  const Tap({this.onTap, this.label = ''});
}

class Field {
  final void Function(String text) onChanged;
  const Field(this.onChanged);
}

class Point {
  final int x;
  const Point(this.x);
}

void press(Tap tap) {
  final f = tap.onTap;
  if (f != null) {
    f();
  }
}

Tap counting(List<int> seen) {
  int taps = 10;
  return Tap(onTap: () {
    taps += 1;
    print('taps $taps ${seen.length}');
  });
}

void main() {
  var tapped = false;
  press(Tap(onTap: () { tapped = true; }));
  print('$tapped');

  int count = 0;
  double total = 0;
  String? last;
  final List<String> log = [];
  var where = Point(0);
  final field = Field((text) {
    count++;
    total += 1.5;
    last = text;
    log.add(text);
    where = Point(count * 10);
  });
  print('$count $total ${last ?? 'none'} ${log.length} ${where.x}');
  field.onChanged('one');
  field.onChanged('two');
  print('$count $total ${last ?? 'none'} ${log.length} ${where.x}');
  count = 40;
  field.onChanged('three');
  print('$count ${log.join(',')}');

  final kept = counting([1, 2]);
  final other = counting([]);
  press(kept);
  press(kept);
  press(other);

  for (final name in ['a', 'b']) {
    int inner = 0;
    final tap = Tap(label: name, onTap: () { inner = inner + 1; });
    press(tap);
    if (name == 'b') {
      press(tap);
    }
    print('${tap.label} $inner');
  }

  int held;
  held = 3;
  press(Tap(onTap: () { held *= 2; }));
  print('$held');

  shadowed(5);
  print('${looped()}');
}

/// A slot, a plain local, a cell and a parameter of one name each keep to
/// their own block.
void shadowed(int n) {
  print('parameter $n');
  {
    int n = 1;
    press(Tap(onTap: () { n = n + 1; }));
    {
      int n = 100;
      print('plain $n');
    }
    {
      int n = 200;
      void bump() { n = n + 1; }
      bump();
      print('cell $n');
    }
    {
      int n = 300;
      press(Tap(onTap: () { n = n + 1; }));
      print('slot $n');
    }
    print('outer slot $n');
  }
  print('parameter $n');
}

/// Loops read and write a slot from outside them.
int looped() {
  int sum = 0;
  final tap = Tap(onTap: () { sum += 10; });
  for (int i = 0; i < 3; i++) {
    press(tap);
    sum += i;
  }
  while (sum < 40) {
    sum += 5;
  }
  return sum;
}
";

const EXPECTED: &str = "true\n0 0.0 none 0 0\n2 3.0 two 2 20\n41 one,two,three\ntaps 11 2\ntaps 12 2\ntaps 11 0\na 1\nb 2\n6\nparameter 5\nplain 100\ncell 201\nslot 301\nouter slot 2\nparameter 5\n43\n";
