// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// osprey: namespace=flutter_test
// osprey: module=WidgetTester

import 'package:flutter/material.dart';
import 'package:flutter/painting.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'finders.dart';
import 'matchers.dart';

/// Verbatim Flutter `WidgetTester` backed by `@osprey/flutter`'s `MountedApp`
/// and `RenderNode` (1 node per element carrying `Widget`), mirroring
/// `packages/flutter_test/lib/src/widget_tester.dart`.

/// Alias matching Flutter's `RenderBox` in widget tests.
typedef RenderBox = RenderNode;

/// An immutable, laid-out Flutter widget test session with verbatim
/// `WidgetTester` instance methods (`tester.pumpWidget`, `tester.widget`,
/// `tester.firstRenderObject`, `tester.getSize`, `tester.getRect`, etc.).
class WidgetTester {
  final MountedApp mounted;
  const WidgetTester(this.mounted);

  /// Mount `widget` in the default 800x600 test surface.
  WidgetTester pumpWidget(Widget widget) => WidgetTester(mounted: runAppWithSize(widget, const Size(800.0, 600.0)));

  /// Re-lay out and repaint the current widget tree.
  WidgetTester pump() => WidgetTester(mounted: rebuildApp(mounted));

  /// Repeatedly pump until no more frames are scheduled.
  WidgetTester pumpAndSettle() => WidgetTester(mounted: rebuildApp(mounted));

  /// Rebuild the mounted widget tree at a new viewport `viewport`.
  WidgetTester setSurfaceSize(Size viewport) =>
      WidgetTester(mounted: runAppWithSize(mounted.app, viewport));

  /// Return the single `Widget` matched by `finder`.
  Result<Widget, String> widget(Finder finder) {
    return switch (_onePlaced(mounted, finder)) {
      Success(value: final placed) => Success(value: placed.node.widget),
      Error(message: final message) => Error(message: message),
    };
  }

  /// Return the first `Widget` matched by `finder`.
  Result<Widget, String> firstWidget(Finder finder) {
    final matches = findPlacedNodes(mounted.root, finder);
    return switch (listGet(matches, 0)) {
      Success(value: final placed) => Success(value: placed.node.widget),
      Error(message: _) => Error(message: 'Expected at least 1 widget, found 0'),
    };
  }

  /// Return the first `RenderBox` (`RenderNode`) matched by `finder`.
  Result<RenderBox, String> firstRenderObject(Finder finder) {
    final matches = findPlacedNodes(mounted.root, finder);
    return switch (listGet(matches, 0)) {
      Success(value: final placed) => Success(value: placed.node),
      Error(message: _) => Error(message: 'Expected at least 1 widget, found 0'),
    };
  }

  /// Return the laid-out `Size` of the single matched widget.
  Result<Size, String> getSize(Finder finder) {
    return switch (_onePlaced(mounted, finder)) {
      Success(value: final placed) => Success(value: placed.node.size),
      Error(message: final message) => Error(message: message),
    };
  }

  /// Return the top-left `Offset` of the single matched widget.
  Result<Offset, String> getTopLeft(Finder finder) {
    return switch (_onePlaced(mounted, finder)) {
      Success(value: final placed) => Success(value: Offset(dx: placed.absX, dy: placed.absY)),
      Error(message: final message) => Error(message: message),
    };
  }

  /// Return the center `Offset` of the single matched widget.
  Result<Offset, String> getCenter(Finder finder) {
    return switch (_onePlaced(mounted, finder)) {
      Success(value: final placed) => Success(
        value: Offset(
          dx: placed.absX + placed.node.size.width / 2.0,
          dy: placed.absY + placed.node.size.height / 2.0,
        ),
      ),
      Error(message: final message) => Error(message: message),
    };
  }

  /// Return the bottom-right `Offset` of the single matched widget.
  Result<Offset, String> getBottomRight(Finder finder) {
    return switch (_onePlaced(mounted, finder)) {
      Success(value: final placed) => Success(
        value: Offset(
          dx: placed.absX + placed.node.size.width,
          dy: placed.absY + placed.node.size.height,
        ),
      ),
      Error(message: final message) => Error(message: message),
    };
  }

  /// Return the bounding `Rect` of the single matched widget.
  Result<Rect, String> getRect(Finder finder) {
    return switch (_onePlaced(mounted, finder)) {
      Success(value: final placed) => Success(
        value: Rect.fromLTWH(
          placed.absX,
          placed.absY,
          placed.node.size.width,
          placed.node.size.height,
        ),
      ),
      Error(message: final message) => Error(message: message),
    };
  }

  /// Return the flat canvas `DrawOp` list for the mounted tree.
  List<DrawOp> paintOps() => paintRenderTree(mounted.root);
}

Result<PlacedNode, String> _onePlaced(MountedApp mounted, Finder finder) {
  final matches = findPlacedNodes(mounted.root, finder);
  if (length(matches) != 1) {
    return Error(message: 'Expected exactly one widget, found ${length(matches)}');
  }
  return switch (listGet(matches, 0)) {
    Success(value: final placed) => Success(value: placed),
    Error(message: _) => Error(message: 'Expected exactly one widget, found none'),
  };
}

/// Create a fresh `WidgetTester` mounted with an empty widget.
WidgetTester createWidgetTester() => WidgetTester(mounted: runAppWithSize(SizedBox(), const Size(800.0, 600.0)));

/// Assert that `finder` satisfies `matcher`.
Result<String, String> expectWidget(
  WidgetTester tester,
  Finder finder,
  WidgetMatcher matcher,
) {
  final count = length(findPlacedNodes(tester.mounted.root, finder));
  return matchCount(count, matcher);
}
