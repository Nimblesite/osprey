// osprey: namespace=flutter_test_tests
// osprey: module=ContainerTest

import 'package:flutter/painting.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

List<TestOutcome> containerTests() {
  final tester = pumpWidget(
    Container<int>(
      backgroundColor: Colors.red,
      padding: edgeInsetsAll(10.0),
      child: Text(data: 'Inside', style: defaultTextStyle()),
    ),
    size(200.0, 100.0),
  );
  final nested = pumpWidget(
    Container<int>(
      backgroundColor: Colors.red,
      padding: edgeInsetsAll(5.0),
      child: Container(
        backgroundColor: Colors.blue,
        padding: edgeInsetsAll(7.0),
        child: Text(data: 'Nested', style: defaultTextStyle()),
      ),
    ),
    size(200.0, 100.0),
  );
  final rects = drawRectOps(paintOps(tester));
  final nestedRects = drawRectOps(paintOps(nested));
  return [
    outcome(expectWidget(tester, findByKind('Container'), findsOneWidget())),
    outcome(expectTopLeft(tester, findText('Inside'), offset(10.0, 10.0))),
    outcome(bindResult(atIndex(rects, 0), (rect) {
      return switch (rect) {
        DrawRect(x: final x, y: final y, w: final w, h: final h, color: final color) => checkAll([
          outcome(checkInt(color, Colors.red)),
          outcome(checkDouble(x, 0.0, 0.0001)),
          outcome(checkDouble(y, 0.0, 0.0001)),
          outcome(checkDouble(w, 200.0, 0.0001)),
          outcome(checkDouble(h, 100.0, 0.0001)),
        ]),
        _ => Error(message: 'Expected DrawRect'),
      };
    })),
    outcome(expectWidget(nested, findByKind('Container'), findsNWidgets(2))),
    outcome(expectTopLeft(nested, findText('Nested'), offset(12.0, 12.0))),
    outcome(checkInt(length(nestedRects), 2)),
    outcome(bindResult(atIndex(nestedRects, 1), (rect) {
      return switch (rect) {
        DrawRect(color: final color) => checkInt(color, Colors.blue),
        _ => Error(message: 'Expected DrawRect'),
      };
    })),
  ];
}
