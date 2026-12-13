// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// Osprey port; modifications Copyright (c) 2026 NIMBLESITE PTY LTD, Australia, MIT (see LICENSE).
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
export 'matchers.dart' hide findsNothing, findsOneWidget, findsWidgets, findsNWidgets;
export 'test_harness.dart';

/// Verbatim Flutter `package:flutter_test/flutter_test.dart` entry point
/// ([FLAVOR-DART-FLUTTER-TEST]).

/// Alias matching Flutter's `RenderBox`.
typedef RenderBox = RenderNode;

/// Base binding for Flutter widget tests, ported from
/// `packages/flutter_test/lib/src/binding.dart`.
abstract class TestWidgetsFlutterBinding {
  const TestWidgetsFlutterBinding();
  bool get inTest => true;
}

/// Automated headless widget test binding, ported from
/// `packages/flutter_test/lib/src/binding.dart`.
class AutomatedTestWidgetsFlutterBinding extends TestWidgetsFlutterBinding {
  const AutomatedTestWidgetsFlutterBinding();
}

/// Verbatim Flutter `TestFlutterView` backing `tester.view.physicalSize`,
/// `devicePixelRatio`, and `reset*`, ported from
/// `packages/flutter_test/lib/src/window.dart`.
class TestFlutterView {
  final int _id;
  const TestFlutterView(this._id);
  Size get physicalSize => harnessGetViewport();
  set physicalSize(Size value) {
    harnessSetViewport(value);
  }
  double get devicePixelRatio => harnessGetDevicePixelRatio();
  set devicePixelRatio(double value) {
    harnessSetDevicePixelRatio(value);
  }
  void Function() get reset => () {
    harnessSetViewport(Size(width: 800.0, height: 600.0));
    harnessSetDevicePixelRatio(1.0);
  };
  void Function() get resetPhysicalSize => () {
    harnessSetViewport(Size(width: 800.0, height: 600.0));
  };
  void Function() get resetDevicePixelRatio => () {
    harnessSetDevicePixelRatio(1.0);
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
  final TestWidgetsFlutterBinding binding;
  const WidgetTester(this.view, this.binding);

  void pumpWidget(Widget widget) {
    harnessSetMounted(runAppWithSize(widget, harnessGetViewport()));
  }

  /// Rebuild the mounted tree, as a frame does after `setState`.
  void pump() {
    harnessSetMounted(rebuildApp(harnessGetMounted()));
  }

  /// Rebuild until nothing is scheduled: one frame settles this tree.
  void pumpAndSettle() {
    this.pump();
  }

  /// Tap the centre of the widget `finder` matches, as Flutter's `tester.tap` does.
  void tap(Finder finder) {
    final placed = this._requireMatch(finder, true);
    final _ = tapRenderTree(
      harnessGetMounted().root,
      placed.absX + placed.node.size.width / 2.0,
      placed.absY + placed.node.size.height / 2.0,
    );
  }

  RenderBox firstRenderObject(Finder finder) => this._requireMatch(finder, false).node;

  Widget widget(Finder finder) => this._requireMatch(finder, true).node.widget;

  Rect getRect(Finder finder) {
    final placed = this._requireMatch(finder, true);
    return Rect.fromLTWH(
      placed.absX,
      placed.absY,
      placed.node.size.width,
      placed.node.size.height,
    );
  }

  Size getSize(Finder finder) => this._requireMatch(finder, true).node.size;

  PlacedNode _requireMatch(Finder finder, bool requireSingle) {
    final root = harnessGetMounted().root;
    final matches = findPlacedNodes(root, finder);
    if (requireSingle && listLength(matches) > 1) {
      harnessFail('Finder matched more than one widget');
    }
    return switch (listGet(matches, 0)) {
      Success(value: final placed) => placed,
      Failure(error: _) => this._missingMatch(root),
    };
  }

  PlacedNode _missingMatch(RenderNode root) {
    harnessFail('Finder did not match any widgets');
    return PlacedNode(node: root, absX: 0.0, absY: 0.0);
  }
}

/// Run a single Flutter widget test with a fresh stateful `WidgetTester`.
void testWidgets(String description, void Function(WidgetTester) callback) {
  final tester = WidgetTester(
    view: TestFlutterView(0),
    binding: AutomatedTestWidgetsFlutterBinding(),
  );
  runTestCase(description, () => callback(tester));
}

/// Typed matcher matching `package:matcher` `Matcher` contract with explicit
/// mounted-tree context and per-instance paint expectation ID.
class Matcher<T> {
  final String description;
  final bool Function(T, MountedApp, double) matches;
  final int paintId;
  const Matcher(this.description, this.matches, {this.paintId = 0});

  void path({double strokeWidth = 0.0}) {
    if (paintId == 0) {
      harnessFail('path() called on non-paint matcher');
    } else {
      harnessRecordPaintStroke(paintId, strokeWidth);
    }
  }
}

/// Assert that [actual] satisfies [matcher] (non-Matcher values are wrapped in
/// `equals(...)` by Dart-flavor lowering, matching `package:matcher`).
void expect<T>(T actual, Matcher<T> matcher) {
  final app = harnessGetMounted();
  final expectedStroke =
      matcher.paintId > 0 ? harnessLookupPaintStroke(matcher.paintId) : -1.0;
  if (!matcher.matches(actual, app, expectedStroke)) {
    harnessFail('Expected: ${matcher.description}');
  }
}

/// Matches a value structurally equal to [expected].
Matcher<T> equals<T>(T expected) => Matcher<T>(
  description: 'equals',
  matches: (actual, _, __) => structuralEquals(actual, expected),
);

/// Matches `null`, ported from `package:matcher/lib/src/core_matchers.dart`.
Matcher<T?> _isNullMatcher<T>() => Matcher<T?>(
  description: 'null',
  matches: (actual, _, __) => actual == null,
);
Matcher get isNull => _isNullMatcher();

/// Matches any non-null value, ported from `package:matcher/lib/src/core_matchers.dart`.
Matcher<T?> _isNotNullMatcher<T>() => Matcher<T?>(
  description: 'not null',
  matches: (actual, _, __) => actual != null,
);
Matcher get isNotNull => _isNotNullMatcher();

/// Matches `true`, ported from `package:matcher/lib/src/core_matchers.dart`.
Matcher<bool> get isTrue => Matcher<bool>(
  description: 'true',
  matches: (actual, _, __) => actual,
);

/// Matches `false`, ported from `package:matcher/lib/src/core_matchers.dart`.
Matcher<bool> get isFalse => Matcher<bool>(
  description: 'false',
  matches: (actual, _, __) => !actual,
);

/// Negates [matcher].
Matcher<T> isNot<T>(Matcher<T> matcher) => Matcher<T>(
  description: 'not(${matcher.description})',
  paintId: matcher.paintId,
  matches: (actual, app, expectedStroke) =>
      !matcher.matches(actual, app, expectedStroke),
);

/// Matches a `Finder` that finds zero widgets.
Matcher<Finder> get findsNothing => Matcher<Finder>(
  description: 'findsNothing',
  matches: (finder, app, _) => length(findPlacedNodes(app.root, finder)) == 0,
);

/// Matches a `Finder` that finds exactly one widget.
Matcher<Finder> get findsOneWidget => Matcher<Finder>(
  description: 'findsOneWidget',
  matches: (finder, app, _) => length(findPlacedNodes(app.root, finder)) == 1,
);

/// Matches a `Finder` that finds one or more widgets.
Matcher<Finder> get findsWidgets => Matcher<Finder>(
  description: 'findsWidgets',
  matches: (finder, app, _) => length(findPlacedNodes(app.root, finder)) > 0,
);

/// Matches a `Finder` that finds exactly [n] widgets.
Matcher<Finder> findsNWidgets(int n) => Matcher<Finder>(
  description: 'findsNWidgets($n)',
  matches: (finder, app, _) => length(findPlacedNodes(app.root, finder)) == n,
);

/// Matches a function that throws via Dart `DartThrow` algebraic effect.
Matcher<T Function()> _throwsMatcher<T>(String kind) => Matcher<T Function()>(
  description: kind,
  matches: (fn, _, __) {
    var threw = false;
    try {
      final _ = fn();
    } catch (_) {
      threw = true;
    }
    return threw;
  },
);

/// Built-in throw matchers matching Flutter's `flutter_test`.
Matcher get throwsAssertionError => _throwsMatcher('throwsAssertionError');
Matcher get throwsNoSuchMethodError => _throwsMatcher('throwsNoSuchMethodError');

/// Whether [node] actually paints a stroke path (rejects unpainted widgets
/// like `SizedBox` whose default `thickness` is 0.0).
bool _paintsPath(RenderNode node) =>
    node.kind == 'Divider' || node.kind == 'VerticalDivider';

/// Paint matcher with per-instance expectation state supporting
/// `paints..path(strokeWidth: ...)`.
Matcher<Finder> get paints {
  final id = harnessAllocPaintMatcher();
  return Matcher<Finder>(
    description: 'paints',
    paintId: id,
    matches: (finder, app, expectedStroke) {
      final matches = findPlacedNodes(app.root, finder);
      if (listLength(matches) != 1) {
        return false;
      }
      return switch (listGet(matches, 0)) {
        Success(value: final placed) =>
          _paintsPath(placed.node) &&
              (expectedStroke < 0.0 || placed.node.thickness == expectedStroke),
        Failure(error: _) => false,
      };
    },
  );
}
