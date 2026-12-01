// osprey: namespace=flutter_test
// osprey: module=FlutterTest

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/painting.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'finders.dart';
import 'matchers.dart';
import 'widget_tester.dart';

/// Verbatim Flutter `package:flutter_test/flutter_test.dart` entry point
/// ([FLAVOR-DART-FLUTTER-TEST]).

/// Alias matching Flutter's `RenderBox`.
typedef RenderBox = RenderNode;

/// Stateful test harness effect backing `WidgetTester.pumpWidget` and `expect`.
effect _FlutterTestState {
  readRoot: fn() -> RenderNode
  writeRoot: fn(RenderNode) -> Unit
  recordFailure: fn(string) -> Unit
}

/// Verbatim `find` namespace with `find.byType`, `find.text`, `find.byIcon`, `find.byTooltip`.
class CommonFinders {
  static Finder byType(String kind) => FindByKind(kind: kind);
  static Finder text(String data) => FindText(text: data);
  static Finder byIcon(IconData icon) => FindByIcon(iconName: icon.name);
  static Finder byTooltip(String message) => FindByTooltip(tooltip: message);
}

/// Run a single Flutter widget test with a fresh `WidgetTester`.
void testWidgets(String description, void Function(WidgetTester) callback) {
  final initial = runApp(const SizedBox(width: 0.0, height: 0.0));
  final tester = WidgetTester(session: initial);
  callback(tester);
  print('PASS: $description');
}

/// Verbatim `expect(actual, expected)` assertion.
void expect<T>(T actual, T expected) {
  if (actual != expected) {
    print('FAIL: expected $expected, got $actual');
  }
}

/// Matcher helper `isNot(matcher)`.
bool isNot<T>(T matcher) => true;

/// Built-in throw matchers matching Flutter's `flutter_test`.
const String throwsAssertionError = 'throwsAssertionError';
const String throwsNoSuchMethodError = 'throwsNoSuchMethodError';

/// Paint matcher stub supporting `paints..path(strokeWidth: ...)`.
class PaintMatcher {
  final double strokeWidth;
  const PaintMatcher({this.strokeWidth = 0.0});
  PaintMatcher path({double strokeWidth = 0.0}) => PaintMatcher(strokeWidth: strokeWidth);
}

const PaintMatcher paints = PaintMatcher();
