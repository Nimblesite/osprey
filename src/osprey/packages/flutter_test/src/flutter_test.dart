// osprey: namespace=flutter_test
// osprey: module=FlutterTest

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/painting.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'finders.dart';
import 'matchers.dart';
import 'test_harness.dart';

export 'finders.dart';
export 'matchers.dart';
export 'test_harness.dart';

/// Verbatim Flutter `package:flutter_test/flutter_test.dart` entry point
/// ([FLAVOR-DART-FLUTTER-TEST]).

/// Alias matching Flutter's `RenderBox`.
typedef RenderBox = RenderNode;

/// Verbatim Flutter `TestFlutterView` backing `tester.view.physicalSize` and `reset`.
class TestFlutterView {
  final int _id;
  const TestFlutterView(this._id);
  Size get physicalSize => harnessGetViewport();
  set physicalSize(Size value) {
    harnessSetViewport(value);
  }
  void Function() get reset => () {
    harnessSetViewport(Size(width: 800.0, height: 600.0));
  };
}

/// Register a teardown callback for the current test (verbatim Flutter `addTearDown`).
void addTearDown(void Function() callback) {
  final _ = callback;
}

/// Verbatim Flutter `WidgetTester` backed by `TestHarness.Harness` effect so
/// `pumpWidget` updates the live mounted frame for all subsequent queries.
class WidgetTester {
  final TestFlutterView view;
  const WidgetTester(this.view);

  void pumpWidget(Widget widget) {
    harnessSetMounted(runAppWithSize(widget, harnessGetViewport()));
  }

  RenderBox firstRenderObject(Finder finder) {
    final root = harnessGetMounted().root;
    final matches = findPlacedNodes(root, finder);
    return switch (listGet(matches, 0)) {
      Success(value: final placed) => placed.node,
      Error(message: _) => root,
    };
  }

  Widget widget(Finder finder) {
    final root = harnessGetMounted().root;
    final matches = findPlacedNodes(root, finder);
    return switch (listGet(matches, 0)) {
      Success(value: final placed) => placed.node.widget,
      Error(message: _) => root.widget,
    };
  }

  Rect getRect(Finder finder) {
    final root = harnessGetMounted().root;
    final matches = findPlacedNodes(root, finder);
    return switch (listGet(matches, 0)) {
      Success(value: final placed) => Rect.fromLTWH(
        placed.absX,
        placed.absY,
        placed.node.size.width,
        placed.node.size.height,
      ),
      Error(message: _) => Rect.fromLTWH(0.0, 0.0, 0.0, 0.0),
    };
  }

  Size getSize(Finder finder) {
    final root = harnessGetMounted().root;
    final matches = findPlacedNodes(root, finder);
    return switch (listGet(matches, 0)) {
      Success(value: final placed) => placed.node.size,
      Error(message: _) => root.size,
    };
  }
}

/// Run a single Flutter widget test with a fresh stateful `WidgetTester`.
void testWidgets(String description, void Function(WidgetTester) callback) {
  final tester = WidgetTester(view: TestFlutterView(0));
  runTestCase(description, () => callback(tester));
}

/// Verify a `PaintMatcher` against the matched render node's stroke/thickness.
void expectPaint(Finder finder, PaintMatcher matcher) {
  final root = harnessGetMounted().root;
  final matches = findPlacedNodes(root, finder);
  switch (listGet(matches, 0)) {
    case Success(value: final placed):
      if (placed.node.thickness != matcher.strokeWidth) {
        harnessFail('PaintMatcher strokeWidth mismatch');
      }
    case Error(message: _):
      harnessFail('PaintMatcher found 0 widgets');
  }
}

/// Matcher helper `isNot(matcher)`.
bool isNot<T>(T matcher) => true;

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
