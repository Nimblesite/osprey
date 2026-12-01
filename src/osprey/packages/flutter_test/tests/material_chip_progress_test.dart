// osprey: namespace=flutter_test_tests
// osprey: module=MaterialChipProgressTest

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

/// Ported from Flutter `test/material/chip_test.dart` and `progress_indicator_test.dart`
/// ([FLAVOR-DART-FLUTTER-TEST-WIDGETS]).

const _barKind = 'ProgressBar';
const _indicatorKind = 'LinearProgressIndicator';

int _markDeleted(int _prev, int action) => action;

List<TestOutcome> materialChipProgressTests() {
  return [
    testWidgets('Chip renders 32.0 height pill, deletable triggers onDeleted, static refuses tap', () {
      final app = FlutterApp<int, int>(
        initialState: 0,
        update: _markDeleted,
        build: (_ctx, _s) => Center(
          child: Row(
            mainAxisAlignment: mainAxisCenter(),
            crossAxisAlignment: crossAxisCenter(),
            children: [
              Chip(label: 'Removable', backgroundColor: Colors.blue, deletable: true, onDeleted: 7),
              Chip(label: 'ReadOnly', backgroundColor: Colors.grey, deletable: false, onDeleted: 9),
            ],
          ),
        ),
        theme: themeLight(),
      );
      final t0 = pumpApp(app, size(400.0, 200.0));
      return bindResult(tap(t0, findText('Removable')), (t1) {
        return bindResult(getSize(t0, findText('Removable')), (chipSz) {
          return checkAll([
            outcome(expectWidget(t0, findByType('Chip'), findsNWidgets(2))),
            outcome(checkDouble(chipSz.height, 32.0, 0.0001)),
            outcome(checkInt(t1.session.state, 7)),
            outcome(expectAnyError(tap(t1, findText('ReadOnly')))),
          ]);
        });
      });
    }),

    testWidgets('LinearProgressIndicator sizes bar proportionally and clamps out-of-range values', () {
      final half = pumpWidget(
        Center<int>(child: LinearProgressIndicator(value: 0.5, minHeight: 0.0, color: Colors.blue, backgroundColor: Colors.grey)),
        size(200.0, 100.0),
      );
      final quarter = pumpWidget(
        Center<int>(child: LinearProgressIndicator(value: 0.25, minHeight: 8.0, color: Colors.green, backgroundColor: Colors.grey)),
        size(200.0, 100.0),
      );
      final over = pumpWidget(
        Center<int>(child: LinearProgressIndicator(value: 1.5, minHeight: 4.0, color: Colors.red, backgroundColor: Colors.grey)),
        size(200.0, 100.0),
      );
      final under = pumpWidget(
        Center<int>(child: LinearProgressIndicator(value: -0.3, minHeight: 4.0, color: Colors.red, backgroundColor: Colors.grey)),
        size(200.0, 100.0),
      );
      return checkAll([
        outcome(expectSize(half, findByType(_indicatorKind), size(200.0, 4.0))),
        outcome(expectSize(half, findByType(_barKind), size(100.0, 4.0))),
        outcome(expectSize(quarter, findByType(_indicatorKind), size(200.0, 8.0))),
        outcome(expectSize(quarter, findByType(_barKind), size(50.0, 8.0))),
        outcome(expectSize(over, findByType(_barKind), size(200.0, 4.0))),
        outcome(expectSize(under, findByType(_barKind), size(0.0, 4.0))),
      ]);
    }),
  ];
}
