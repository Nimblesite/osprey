//! Dart flavor programs compiled and run end to end under GC and ARC.
//! Implements [FLAVOR-DART-NULLABLE].

#[path = "common/effect_execution.rs"]
mod effect_execution;

use effect_execution::assert_flavored_output;

/// Flutter's public API passes `null` for an absent value and a plain `T`
/// wherever `T?` is expected: an omitted nullable named parameter is `null`,
/// `??` falls back, `== null`/`!= null` test presence, and a nullable callback
/// is present only when one was passed.
#[test]
fn nullable_types_accept_plain_values_null_and_omitted_parameters() {
    assert_flavored_output(
        "dart_nullable",
        "dart",
        r"
class Button {
  final String label;
  final String? tooltip;
  final void Function()? onPressed;
  const Button(this.label, {this.tooltip, this.onPressed});
}

String describe(Button b) {
  final tip = b.tooltip ?? 'no tooltip';
  final state = b.onPressed == null ? 'disabled' : 'enabled';
  return '${b.label}: $tip, $state';
}

String greet(String? name) => 'hello ${name ?? 'stranger'}';

void main() {
  print(describe(Button('Save')));
  print(describe(Button('Open', tooltip: 'Open a file', onPressed: () {})));
  print(describe(Button('Close', tooltip: null)));
  final String? missing = null;
  final String? present = 'Ada';
  print(missing ?? 'fallback');
  print(present ?? 'fallback');
  print('${missing == null} ${present == null} ${missing != null} ${present != null}');
  print(greet('Grace'));
  print(greet(null));
}
",
        "Save: no tooltip, disabled\nOpen: Open a file, enabled\nClose: no tooltip, disabled\nfallback\nAda\ntrue false false true\nhello Grace\nhello stranger\n",
    );
}
