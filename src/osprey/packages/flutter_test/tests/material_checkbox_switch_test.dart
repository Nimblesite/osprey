// osprey: namespace=flutter_test_tests
// osprey: module=MaterialCheckboxSwitchTest

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

/// Ported from Flutter `test/material/checkbox_test.dart` and `switch_test.dart`
/// ([FLAVOR-DART-FLUTTER-TEST-WIDGETS]).

bool _toggleBool(bool current, int _action) => !current;

List<TestOutcome> materialCheckboxSwitchTests() {
  return [
    testWidgets('Checkbox toggles false -> true -> false on tap and keeps 48x48 touch target', () {
      final app = FlutterApp<bool, int>(
        initialState: false,
        update: _toggleBool,
        build: (_ctx, checked) => Center(
          child: Checkbox(value: checked, enabled: true, activeColor: Colors.green, onChanged: 1),
        ),
        theme: themeLight(),
      );
      final t0 = pumpApp(app, size(200.0, 200.0));
      return bindResult(tap(t0, findByType('Checkbox')), (t1) {
        return bindResult(tap(t1, findByType('Checkbox')), (t2) {
          return bindResult(firstRenderNode(t1, findByType('Checkbox')), (checkedNode) {
            return checkAll([
              outcome(expectSize(t0, findByType('Checkbox'), size(48.0, 48.0))),
              outcome(checkBool(t0.session.state, false)),
              outcome(checkBool(t1.session.state, true)),
              outcome(checkInt(checkedNode.fillColor, Colors.green)),
              outcome(checkBool(t2.session.state, false)),
            ]);
          });
        });
      });
    }),

    testWidgets('Disabled Checkbox refuses tap and preserves state', () {
      final app = FlutterApp<bool, int>(
        initialState: false,
        update: _toggleBool,
        build: (_ctx, checked) => Center(
          child: Checkbox(value: checked, enabled: false, activeColor: Colors.blue, onChanged: 1),
        ),
        theme: themeLight(),
      );
      final t0 = pumpApp(app, size(200.0, 200.0));
      return expectAnyError(tap(t0, findByType('Checkbox')));
    }),

    testWidgets('Switch toggles off -> on -> off and moves thumb circle left to right', () {
      final app = FlutterApp<bool, int>(
        initialState: false,
        update: _toggleBool,
        build: (_ctx, on) => Center(
          child: Switch(value: on, enabled: true, activeColor: Colors.deepPurple, onChanged: 1),
        ),
        theme: themeLight(),
      );
      final t0 = pumpApp(app, size(200.0, 200.0));
      final offCircles = filterList(paintOps(t0), (op) {
        return switch (op) {
          DrawCircle() => true,
          _ => false,
        };
      });
      return bindResult(tap(t0, findByType('Switch')), (t1) {
        final onCircles = filterList(paintOps(t1), (op) {
          return switch (op) {
            DrawCircle() => true,
            _ => false,
          };
        });
        return bindResult(atIndex(offCircles, 0), (c0) {
          return bindResult(atIndex(onCircles, 0), (c1) {
            return switch (c0) {
              DrawCircle(cx: final xOff) => switch (c1) {
                DrawCircle(cx: final xOn) => checkAll([
                  outcome(expectSize(t0, findByType('Switch'), size(52.0, 32.0))),
                  outcome(checkBool(t0.session.state, false)),
                  outcome(checkBool(t1.session.state, true)),
                  outcome(checkBool(xOn > xOff, true)),
                ]),
                _ => Error(message: 'Expected DrawCircle for Switch on'),
              },
              _ => Error(message: 'Expected DrawCircle for Switch off'),
            };
          });
        });
      });
    }),

    testWidgets('Disabled Switch refuses tap', () {
      final app = FlutterApp<bool, int>(
        initialState: true,
        update: _toggleBool,
        build: (_ctx, on) => Center(
          child: Switch(value: on, enabled: false, activeColor: Colors.blue, onChanged: 1),
        ),
        theme: themeLight(),
      );
      final t0 = pumpApp(app, size(200.0, 200.0));
      return expectAnyError(tap(t0, findByType('Switch')));
    }),
  ];
}
