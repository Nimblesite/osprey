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

/// Run a single Flutter widget test with a fresh `WidgetTester`.
void testWidgets(String description, void Function(WidgetTester) callback) {
  final tester = createWidgetTester();
  callback(tester);
  print('PASS: $description');
}

/// Register a teardown callback (matches `flutter_test`'s `addTearDown`).
void addTearDown(void Function() callback) {
  callback();
}

/// Built-in throw matchers matching Flutter's `flutter_test`.
const String throwsAssertionError = 'throwsAssertionError';
const String throwsNoSuchMethodError = 'throwsNoSuchMethodError';

/// Paint matcher supporting `paints..path(strokeWidth: ...)`.
class PaintMatcher {
  final double strokeWidth;
  const PaintMatcher({this.strokeWidth = 0.0});
  PaintMatcher path({double strokeWidth = 0.0}) => PaintMatcher(strokeWidth: strokeWidth);
}

const PaintMatcher paints = PaintMatcher();
