// osprey: namespace=flutter_test
// osprey: module=WidgetTester

import 'package:flutter/material.dart';
import 'package:flutter/painting.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'finders.dart';
import 'matchers.dart';

/// An immutable, fully laid-out Flutter widget test session.
class WidgetTester<S, A> {
  final FlutterSession<S, A> session;
  const WidgetTester(this.session);
}

/// Mount a stateful application and produce its first laid-out frame.
WidgetTester<S, A> pumpApp<S, A>(FlutterApp<S, A> app, Size viewport) {
  return WidgetTester(session: runApp(app, viewport));
}

/// Mount a stateless widget with a convenience integer state.
WidgetTester<int, A> pumpWidget<A>(Widget<A> widget, Size viewport) {
  final app = FlutterApp<int, A>(
    initialState: 0,
    update: (state, _action) => state,
    build: (_context, _state) => widget,
    theme: themeLight(),
  );
  return pumpApp(app, viewport);
}

/// Rebuild at a new viewport, preserving application state.
WidgetTester<S, A> setSurfaceSize<S, A>(WidgetTester<S, A> tester, Size viewport) {
  final session = tester.session;
  final ctx = buildContext(session.app.theme, viewport);
  final tree = session.app.build(ctx, session.state);
  final constraints = boxConstraintsTight(viewport.width, viewport.height);
  final laidOut = layoutWidget(tree, constraints, []);
  return WidgetTester(
    session: FlutterSession(
      app: session.app,
      state: session.state,
      viewportSize: viewport,
      root: laidOut.node,
      bindings: laidOut.bindings,
      frameCount: satAdd(session.frameCount, 1),
    ),
  );
}

/// Re-lay out and repaint the current widget tree.
WidgetTester<S, A> pump<S, A>(WidgetTester<S, A> tester) {
  return setSurfaceSize(tester, tester.session.viewportSize);
}

Result<PlacedNode, String> _onePlaced<S, A>(WidgetTester<S, A> tester, Finder finder) {
  final matches = findPlacedNodes(tester.session.root, finder);
  if (length(matches) != 1) {
    return Error(message: 'Expected exactly one widget, found ${length(matches)}');
  }
  return switch (listGet(matches, 0)) {
    Success(value: final placed) => Success(value: placed),
    Error(message: _) => Error(message: 'Expected exactly one widget, found none'),
  };
}

Result<WidgetTester<S, A>, String> _dispatchPoint<S, A>(
  WidgetTester<S, A> tester,
  double x,
  double y,
) {
  final ordinal = hitTestRenderTree(tester.session.root, x, y);
  if (ordinal < 0) {
    return Error(message: 'No interactive widget at ($x, $y)');
  }
  return switch (tapControl(tester.session, ordinal)) {
    Success(value: final next) => Success(value: WidgetTester(session: next)),
    Error(message: final message) => Error(message: message),
  };
}

/// Tap the exact absolute center of the single matched widget.
Result<WidgetTester<S, A>, String> tap<S, A>(WidgetTester<S, A> tester, Finder finder) {
  return switch (_onePlaced(tester, finder)) {
    Error(message: final message) => Error(message: message),
    Success(value: final placed) => _dispatchPoint(
      tester,
      placed.absX + placed.node.boxSize.width / 2.0,
      placed.absY + placed.node.boxSize.height / 2.0,
    ),
  };
}

/// Feed raw screen coordinates through the real render-tree hit tester.
Result<WidgetTester<S, A>, String> tapAt<S, A>(WidgetTester<S, A> tester, Offset point) {
  return _dispatchPoint(tester, point.dx, point.dy);
}

Result<String, String> expectWidget<S, A>(
  WidgetTester<S, A> tester,
  Finder finder,
  WidgetMatcher matcher,
) {
  final count = length(findPlacedNodes(tester.session.root, finder));
  return matchCount(count, matcher);
}

Result<Size, String> getSize<S, A>(WidgetTester<S, A> tester, Finder finder) {
  return switch (_onePlaced(tester, finder)) {
    Success(value: final placed) => Success(value: placed.node.boxSize),
    Error(message: final message) => Error(message: message),
  };
}

Result<Offset, String> getTopLeft<S, A>(WidgetTester<S, A> tester, Finder finder) {
  return switch (_onePlaced(tester, finder)) {
    Success(value: final placed) => Success(value: Offset(dx: placed.absX, dy: placed.absY)),
    Error(message: final message) => Error(message: message),
  };
}

Result<Offset, String> getCenter<S, A>(WidgetTester<S, A> tester, Finder finder) {
  return switch (_onePlaced(tester, finder)) {
    Success(value: final placed) => Success(
      value: Offset(
        dx: placed.absX + placed.node.boxSize.width / 2.0,
        dy: placed.absY + placed.node.boxSize.height / 2.0,
      ),
    ),
    Error(message: final message) => Error(message: message),
  };
}

Result<Offset, String> getBottomRight<S, A>(WidgetTester<S, A> tester, Finder finder) {
  return switch (_onePlaced(tester, finder)) {
    Success(value: final placed) => Success(
      value: Offset(dx: placed.absX + placed.node.boxSize.width, dy: placed.absY + placed.node.boxSize.height),
    ),
    Error(message: final message) => Error(message: message),
  };
}

/// Bounding box of a rendered widget in absolute viewport coordinates.
class TestRect {
  final double left;
  final double top;
  final double right;
  final double bottom;
  final double width;
  final double height;
  const TestRect(this.left, this.top, this.right, this.bottom, this.width, this.height);
}

Result<TestRect, String> getRect<S, A>(WidgetTester<S, A> tester, Finder finder) {
  return switch (_onePlaced(tester, finder)) {
    Success(value: final placed) => Success(
      value: TestRect(
        left: placed.absX,
        top: placed.absY,
        right: placed.absX + placed.node.boxSize.width,
        bottom: placed.absY + placed.node.boxSize.height,
        width: placed.node.boxSize.width,
        height: placed.node.boxSize.height,
      ),
    ),
    Error(message: final message) => Error(message: message),
  };
}

Result<RenderNode, String> firstRenderNode<S, A>(WidgetTester<S, A> tester, Finder finder) {
  final matches = findPlacedNodes(tester.session.root, finder);
  return switch (listGet(matches, 0)) {
    Success(value: final placed) => Success(value: placed.node),
    Error(message: _) => Error(message: 'Expected at least 1 widget, found 0'),
  };
}

List<DrawOp> paintOps<S, A>(WidgetTester<S, A> tester) {
  return paintRenderTree(tester.session.root);
}
