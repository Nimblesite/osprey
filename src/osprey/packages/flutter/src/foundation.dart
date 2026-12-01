// osprey: namespace=flutter
// osprey: module=Foundation

/// Foundational Flutter primitives: keys, callbacks, durations, and diagnostic
/// levels ([FLAVOR-DART-FLUTTER-FOUNDATION]).

/// Signature of callbacks that have no arguments and return no data.
typedef VoidCallback = void Function();

/// Signature for callbacks that report that an underlying value has changed.
typedef ValueChanged<T> = void Function(T value);

/// A span of time, matching `dart:core`'s `Duration`.
class Duration {
  final int days;
  final int hours;
  final int minutes;
  final int seconds;
  final int milliseconds;
  final int microseconds;
  const Duration({
    this.days = 0,
    this.hours = 0,
    this.minutes = 0,
    this.seconds = 0,
    this.milliseconds = 0,
    this.microseconds = 0,
  });
}

/// Severity level for diagnostic output, matching Flutter's `DiagnosticLevel`.
enum DiagnosticLevel {
  hidden,
  fine,
  debug,
  info,
  warning,
  hint,
  summary,
  error,
  off,
}

/// Stable semantic identity for widgets and elements ([UI-REGIONS]).
sealed class Key {}

/// A key that identifies a widget by a string value.
class ValueKey extends Key {
  final String value;
  const ValueKey(this.value);
}

/// A key that carries no explicit identifier.
class NoKey extends Key {
  final int unused;
  const NoKey(this.unused);
}

/// Construct a semantic string key.
Key valueKey(String value) => ValueKey(value: value);

/// Construct an absent key.
Key noKey() => NoKey(unused: 0);

/// Extract the string label of a key (empty for `NoKey`).
String keyLabel(Key key) {
  return switch (key) {
    ValueKey(value: final v) => v,
    NoKey(unused: _) => '',
  };
}

/// Diagnostic label string for a `DiagnosticLevel`.
String diagnosticLevelName(DiagnosticLevel level) {
  return switch (level) {
    DiagnosticLevel.hidden => 'hidden',
    DiagnosticLevel.fine => 'fine',
    DiagnosticLevel.debug => 'debug',
    DiagnosticLevel.info => 'info',
    DiagnosticLevel.warning => 'warning',
    DiagnosticLevel.hint => 'hint',
    DiagnosticLevel.summary => 'summary',
    DiagnosticLevel.error => 'error',
    DiagnosticLevel.off => 'off',
  };
}
