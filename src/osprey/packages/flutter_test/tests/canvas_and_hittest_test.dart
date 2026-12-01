// osprey: namespace=flutter_test_tests
// osprey: module=CanvasAndHittestTest

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

/// Exhaustive tests for Flutter `Canvas` (`DrawOp` paint stream) and raw
/// pointer `hitTestRenderTree` boundary precision ([FLAVOR-DART-FLUTTER-RENDERING]).

int _countRects(List<DrawOp> ops) {
  return length(filterList(ops, (op) {
    return switch (op) {
      DrawRect() => true,
      _ => false,
    };
  }));
}

int _countCircles(List<DrawOp> ops) {
  return length(filterList(ops, (op) {
    return switch (op) {
      DrawCircle() => true,
      _ => false,
    };
  }));
}

int _countTexts(List<DrawOp> ops) {
  return length(filterList(ops, (op) {
    return switch (op) {
      DrawText() => true,
      _ => false,
    };
  }));
}

Widget<int> _interactiveScaffold() {
  final style = defaultTextStyle();
  return MaterialApp(
    title: 'HitTest App',
    theme: themeLight(),
    home: Scaffold(
      appBar: AppBar(
        title: Text(data: 'Bar', style: style),
        backgroundColor: Colors.deepPurple,
      ),
      body: Center(
        child: Row(
          mainAxisAlignment: mainAxisCenter(),
          crossAxisAlignment: crossAxisCenter(),
          children: [
            ElevatedButton(label: 'Left', onPressed: 10),
            ElevatedButton(label: 'Right', onPressed: 20),
          ],
        ),
      ),
      floatingActionButton: FloatingActionButton(
        tooltip: 'Fab',
        child: Icon(iconName: Icons.add, iconSize: 24.0),
        onPressed: 30,
      ),
    ),
  );
}

int _updateLast(int _prev, int action) => action;

List<TestOutcome> canvasAndHitTestTests() {
  final app = FlutterApp(
    initialState: 0,
    update: _updateLast,
    build: (_, __) => _interactiveScaffold(),
    theme: themeLight(),
  );
  final tester = pumpApp(app, size(400.0, 600.0));
  final ops = paintOps(tester);

  // Hit-testing exact centers and edges of Left (ordinal 0), Right (ordinal 1), FAB (ordinal 2)
  final leftHit = bindResult(getCenter(tester, findText('Left')), (pt) {
    return bindResult(tapAt(tester, pt), (next) => checkInt(next.session.state, 10));
  });
  final rightHit = bindResult(getCenter(tester, findText('Right')), (pt) {
    return bindResult(tapAt(tester, pt), (next) => checkInt(next.session.state, 20));
  });
  final fabHit = bindResult(getCenter(tester, findByTooltip('Fab')), (pt) {
    return bindResult(tapAt(tester, pt), (next) => checkInt(next.session.state, 30));
  });
  final topLeftEdgeHit = bindResult(getTopLeft(tester, findText('Left')), (pt) {
    return bindResult(tapAt(tester, pt), (next) => checkInt(next.session.state, 10));
  });
  final bottomRightEdgeHit = bindResult(getBottomRight(tester, findText('Right')), (pt) {
    return bindResult(tapAt(tester, pt), (next) => checkInt(next.session.state, 20));
  });
  final missAboveLeft = bindResult(getTopLeft(tester, findText('Left')), (pt) {
    return expectAnyError(tapAt(tester, offset(pt.dx, pt.dy - 2.0)));
  });
  final missLeftOfLeft = bindResult(getTopLeft(tester, findText('Left')), (pt) {
    return expectAnyError(tapAt(tester, offset(pt.dx - 2.0, pt.dy + 10.0)));
  });
  final missAppBar = expectAnyError(tapAt(tester, offset(20.0, 20.0)));

  // mapDrawOps sink maps all DrawOp variants cleanly
  final tags = mapDrawOps(
    ops,
    (_, __, ___, ____, _____, ______) => 'rect',
    (_, __, ___, ____, _____) => 'circle',
    (_, __, ___, ____, _____, ______, _______) => 'text',
  );

  return [
    // Canvas paint verification: MaterialApp + Scaffold + AppBar + 2 ElevatedButtons = 5 rects, 1 FAB circle, 4 texts (Bar, Left, Right, +)
    outcome(checkInt(_countRects(ops), 5)),
    outcome(checkInt(_countCircles(ops), 1)),
    outcome(checkInt(_countTexts(ops), 4)),
    outcome(checkInt(length(tags), length(ops))),

    // Pointer hit-testing verification
    outcome(leftHit),
    outcome(rightHit),
    outcome(fabHit),
    outcome(topLeftEdgeHit),
    outcome(bottomRightEdgeHit),
    outcome(missAboveLeft),
    outcome(missLeftOfLeft),
    outcome(missAppBar),
  ];
}
