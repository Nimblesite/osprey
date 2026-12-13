// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// Osprey port; modifications Copyright (c) 2026 NIMBLESITE PTY LTD, Australia, MIT (see LICENSE).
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
  static const Duration zero = Duration();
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

/// The platform that user interaction should adapt to target, ported from
/// `packages/flutter/lib/src/foundation/platform.dart`.
enum TargetPlatform {
  android,
  fuchsia,
  iOS,
  linux,
  macOS,
  windows,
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

/// A key that is not a `GlobalKey`, ported from `foundation/key.dart`.
typedef LocalKey = Key;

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

/// A key that is only equal to itself, ported from
/// `packages/flutter/lib/src/foundation/key.dart`.
class UniqueKey extends Key {
  final int id;
  const UniqueKey({this.id = 0});
}

/// A key that is unique across the entire app, ported from
/// `packages/flutter/lib/src/widgets/framework.dart`.
class GlobalKey extends Key {
  final String? debugLabel;
  const GlobalKey({this.debugLabel});
}

/// A key that takes its identity from the object used as its value.
class GlobalObjectKey extends Key {
  final Object value;
  const GlobalObjectKey(this.value);
}

/// A key that takes its identity from the object used as its value (local).
class ObjectKey extends Key {
  final Object? value;
  const ObjectKey(this.value);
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
    UniqueKey(id: _) => '',
    GlobalKey(debugLabel: final lbl) => lbl ?? '',
    GlobalObjectKey(value: _) => '',
    ObjectKey(value: _) => '',
  };
}

/// The current target platform.
const TargetPlatform defaultTargetPlatform = TargetPlatform.iOS;

/// A constant that is true if the application was compiled to run on the web,
/// ported from `packages/flutter/lib/src/foundation/constants.dart`.
const bool kIsWeb = false;

/// An object that maintains a list of listeners, ported from
/// `packages/flutter/lib/src/foundation/change_notifier.dart`.
abstract class Listenable {
  const Listenable();
  void addListener(void Function() listener);
  void removeListener(void Function() listener);
}

/// An interface for objects that expose a `value` and notify listeners, ported
/// from `packages/flutter/lib/src/foundation/change_notifier.dart`.
abstract class ValueListenable<T> {
  const ValueListenable();
  T get value;
  void addListener(void Function() listener) {
    final _ = listener;
  }
  void removeListener(void Function() listener) {
    final _ = listener;
  }
}

/// A `ChangeNotifier` that holds a single value, ported from
/// `packages/flutter/lib/src/foundation/change_notifier.dart`.
class ValueNotifier<T> extends ChangeNotifier {
  T value;
  ValueNotifier(this.value);
}

/// A class that can be extended or mixed in that provides a change notification
/// API, ported from `packages/flutter/lib/src/foundation/change_notifier.dart`.
class ChangeNotifier {
  const ChangeNotifier();
  bool get hasListeners => false;
  void addListener(void Function() listener) {
    final _ = listener;
  }
  void removeListener(void Function() listener) {
    final _ = listener;
  }
  void notifyListeners() {}
  void dispose() {}
}

/// Details for a Flutter framework error report, ported from
/// `packages/flutter/lib/src/foundation/assertions.dart`.
class FlutterErrorDetails {
  final Object? exception;
  final StackTrace? stack;
  final String? library;
  final DiagnosticsNode? context;
  const FlutterErrorDetails({
    required this.exception,
    this.stack,
    this.library,
    this.context,
  });
}

/// Synchronous `Future.delayed` shim for Dart-flavor Osprey where `async`/`await`
/// lowers synchronously ([FLAVOR-DART-ASYNC]).
class Future {
  static void delayed(Duration duration, [void Function()? computation]) {
    final _ = duration;
    switch (computation) {
      case Success(value: final fn):
        fn();
      case Error(message: _):
        return;
    }
  }
}

/// Base node for Flutter diagnostics trees, ported from
/// `packages/flutter/lib/src/foundation/diagnostics.dart`.
abstract class DiagnosticsNode {
  final String? name;
  const DiagnosticsNode({this.name});
}

/// Typed property node for `DiagnosticPropertiesBuilder`.
class DiagnosticsProperty<T> extends DiagnosticsNode {
  final T? value;
  const DiagnosticsProperty(String? name, this.value) : super(name: name);
}

/// String property node for `DiagnosticPropertiesBuilder`.
class StringProperty extends DiagnosticsNode {
  final String? value;
  const StringProperty(String? name, this.value, {String? ifNull}) : super(name: name);
}

/// Boolean flag property node for `DiagnosticPropertiesBuilder`.
class FlagProperty extends DiagnosticsNode {
  final bool? value;
  const FlagProperty(String? name, {this.value, String? ifTrue, String? ifFalse})
      : super(name: name);
}

/// Human-readable description node for `FlutterError`.
class ErrorDescription extends DiagnosticsNode {
  final String message;
  const ErrorDescription(this.message) : super(name: null);
}

/// Collector for `Diagnosticable.debugFillProperties`.
class DiagnosticPropertiesBuilder {
  const DiagnosticPropertiesBuilder();
  void add(DiagnosticsNode property) {
    final _ = property;
  }
}

/// Mixin providing diagnostic tree metadata, ported from
/// `packages/flutter/lib/src/foundation/diagnostics.dart`.
mixin Diagnosticable {
  void debugFillProperties(DiagnosticPropertiesBuilder properties) {
    final _ = properties;
  }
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
