//! The value of a closure's last statement ([FLAVOR-DART-VOID-ARROW]).
use super::assert_flavored_output;

const DROPPED_VALUES: &str = r"
int seen = 0;
int next(int v) {
  seen++;
  return v;
}

void run(void Function() f) {
  f();
}

void main() {
  run(() {
    next(1);
  });
  print(seen);
  run(() {
    print('a');
    next(1);
  });
  print(seen);
}
";

/// A block body that returns nowhere answers nothing.
#[test]
fn dropped_values_run_as_in_dart() {
    assert_flavored_output(
        "dart_dropped_values",
        "dart",
        DROPPED_VALUES,
        concat!("1\n", "a\n", "2\n",),
    );
}
