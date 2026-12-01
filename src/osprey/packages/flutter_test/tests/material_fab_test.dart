// osprey: namespace=flutter_test_tests
// osprey: module=MaterialFabTest

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

/// Ported from Flutter `test/material/floating_action_button_test.dart`
/// ([FLAVOR-DART-FLUTTER-TEST-WIDGETS]).

int _bumpFab(int count, int _action) => satAdd(count, 1);

List<TestOutcome> materialFabTests() {
  return [
    testWidgets('Floating Action Button control test (tap by Icon)', () {
      final app = FlutterApp<int, int>(
        initialState: 0,
        update: _bumpFab,
        build: (_ctx, _s) => Center(
          child: FloatingActionButton(
            tooltip: 'Add',
            child: Icon(iconName: Icons.add, iconSize: 24.0),
            onPressed: 1,
          ),
        ),
        theme: themeLight(),
      );
      final t0 = pumpApp(app, size(400.0, 400.0));
      return bindResult(tap(t0, findByType('Icon')), (t1) {
        return checkAll([
          outcome(checkInt(t0.session.state, 0)),
          outcome(checkInt(t1.session.state, 1)),
          outcome(expectSize(t0, findByType('FloatingActionButton'), size(56.0, 56.0))),
        ]);
      });
    }),

    testWidgets('Floating Action Button tooltip and circle Canvas paint', () {
      final tester = pumpWidget(
        MaterialApp<int>(
          title: 'FAB Paint',
          theme: themeLight(),
          home: Scaffold(
            appBar: AppBar(title: Text(data: 'Home', style: defaultTextStyle()), backgroundColor: Colors.blue),
            body: Center(child: Text(data: 'Body', style: defaultTextStyle())),
            floatingActionButton: FloatingActionButton(
              tooltip: 'Create Note',
              child: Icon(iconName: Icons.add, iconSize: 24.0),
              onPressed: 1,
            ),
          ),
        ),
        size(400.0, 600.0),
      );
      final circles = filterList(paintOps(tester), (op) {
        return switch (op) {
          DrawCircle() => true,
          _ => false,
        };
      });
      return bindResult(atIndex(circles, 0), (circle) {
        return switch (circle) {
          DrawCircle(cx: final cx, cy: final cy, radius: final r) => checkAll([
            outcome(expectWidget(tester, findByTooltip('Create Note'), findsOneWidget())),
            outcome(checkDouble(r, 28.0, 0.0001)),
            outcome(checkDouble(cx, 352.0, 0.0001)),
            outcome(checkDouble(cy, 540.0, 0.0001)),
          ]),
          _ => Error(message: 'Expected DrawCircle for FAB'),
        };
      });
    }),

    testWidgets('Floating Action Button right edge hit-test succeeds and outside misses', () {
      final app = FlutterApp<int, int>(
        initialState: 0,
        update: _bumpFab,
        build: (_ctx, _s) => Center(
          child: FloatingActionButton(
            tooltip: 'Edge',
            child: Icon(iconName: Icons.add, iconSize: 24.0),
            onPressed: 1,
          ),
        ),
        theme: themeLight(),
      );
      final t0 = pumpApp(app, size(300.0, 300.0));
      return bindResult(getRect(t0, findByTooltip('Edge')), (rect) {
        return bindResult(tapAt(t0, offset(rect.right - 1.0, rect.top + 28.0)), (t1) {
          return checkAll([
            outcome(checkInt(t1.session.state, 1)),
            outcome(expectAnyError(tapAt(t1, offset(rect.right + 4.0, rect.top + 28.0)))),
          ]);
        });
      });
    }),
  ];
}
