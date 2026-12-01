// osprey: namespace=flutter_test_tests
// osprey: module=MaterialButtonsTest

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

/// Ported from Flutter `test/material/elevated_button_test.dart`,
/// `text_button_test.dart`, `outlined_button_test.dart`, and `icon_button_test.dart`
/// ([FLAVOR-DART-FLUTTER-TEST-WIDGETS]).

const _openSettings = 'Open Settings';

int _incState(int count, int delta) => satAdd(count, delta);

List<TestOutcome> materialButtonsTests() {
  return [
    testWidgets('TextButton enabled responds to tap, disabled refuses tap', () {
      final app = FlutterApp<int, int>(
        initialState: 0,
        update: _incState,
        build: (_ctx, _s) => Center(
          child: Row(
            mainAxisAlignment: mainAxisCenter(),
            crossAxisAlignment: crossAxisCenter(),
            children: [
              TextButton(label: 'Active', enabled: true, onPressed: 1),
              TextButton(label: 'Disabled', enabled: false, onPressed: 10),
            ],
          ),
        ),
        theme: themeLight(),
      );
      final t0 = pumpApp(app, size(400.0, 200.0));
      return bindResult(tap(t0, findText('Active')), (t1) {
        return checkAll([
          outcome(expectWidget(t0, findByType('TextButton'), findsNWidgets(2))),
          outcome(checkInt(t1.session.state, 1)),
          outcome(expectAnyError(tap(t1, findText('Disabled')))),
        ]);
      });
    }),

    testWidgets('OutlinedButton enabled responds to tap, disabled refuses tap', () {
      final app = FlutterApp<int, int>(
        initialState: 5,
        update: _incState,
        build: (_ctx, _s) => Center(
          child: Column(
            mainAxisAlignment: mainAxisCenter(),
            crossAxisAlignment: crossAxisCenter(),
            children: [
              OutlinedButton(label: 'Submit', enabled: true, onPressed: 3),
              OutlinedButton(label: 'Locked', enabled: false, onPressed: 99),
            ],
          ),
        ),
        theme: themeLight(),
      );
      final t0 = pumpApp(app, size(400.0, 300.0));
      return bindResult(tap(t0, findText('Submit')), (t1) {
        return checkAll([
          outcome(expectWidget(t0, findByType('OutlinedButton'), findsNWidgets(2))),
          outcome(checkInt(t1.session.state, 8)),
          outcome(expectAnyError(tap(t1, findText('Locked')))),
        ]);
      });
    }),

    testWidgets('IconButton has 48x48 minimum touch target, tooltip, and enabled/disabled behavior', () {
      final app = FlutterApp<int, int>(
        initialState: 0,
        update: _incState,
        build: (_ctx, _s) => Center(
          child: Row(
            mainAxisAlignment: mainAxisCenter(),
            crossAxisAlignment: crossAxisCenter(),
            children: [
              IconButton(iconName: Icons.settings, tooltip: _openSettings, iconSize: 24.0, enabled: true, onPressed: 1),
              IconButton(iconName: Icons.close, tooltip: 'Blocked Close', iconSize: 24.0, enabled: false, onPressed: 5),
            ],
          ),
        ),
        theme: themeLight(),
      );
      final t0 = pumpApp(app, size(400.0, 200.0));
      return bindResult(tap(t0, findByTooltip(_openSettings)), (t1) {
        return checkAll([
          outcome(expectWidget(t0, findByType('IconButton'), findsNWidgets(2))),
          outcome(expectSize(t0, findByTooltip(_openSettings), size(48.0, 48.0))),
          outcome(expectWidget(t0, findByIcon(Icons.settings), findsOneWidget())),
          outcome(checkInt(t1.session.state, 1)),
          outcome(expectAnyError(tap(t1, findByTooltip('Blocked Close')))),
        ]);
      });
    }),

    testWidgets('ElevatedButton grows width for long labels and keeps 44.0 height', () {
      final tester = pumpWidget(
        Center<int>(
          child: Column(
            mainAxisAlignment: mainAxisCenter(),
            crossAxisAlignment: crossAxisCenter(),
            children: [
              ElevatedButton(label: 'OK', onPressed: 1),
              ElevatedButton(label: 'Continue with Checkout Process', onPressed: 2),
            ],
          ),
        ),
        size(500.0, 300.0),
      );
      return bindResult(getSize(tester, findText('OK')), (shortSz) {
        return bindResult(getSize(tester, findText('Continue with Checkout Process')), (longSz) {
          return checkAll([
            outcome(checkDouble(shortSz.width, 96.0, 0.0001)),
            outcome(checkDouble(shortSz.height, 44.0, 0.0001)),
            outcome(checkBool(longSz.width > shortSz.width, true)),
            outcome(checkDouble(longSz.height, 44.0, 0.0001)),
          ]);
        });
      });
    }),
  ];
}
