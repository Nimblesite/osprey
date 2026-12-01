// osprey: namespace=flutter_test_tests
// osprey: module=TextTest

import 'package:flutter/painting.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

List<TestOutcome> textTests() {
  final styled = textStyle(20.0, Colors.blue, 600);
  final tester = pumpWidget(
    Center<int>(child: Text(data: 'Hello', style: styled)),
    size(200.0, 100.0),
  );
  final empty = pumpWidget(
    Center<int>(child: Text(data: '', style: defaultTextStyle())),
    size(200.0, 100.0),
  );
  final texts = drawTextOps(paintOps(tester));
  return [
    outcome(expectSize(tester, findText('Hello'), size(58.0, 28.0))),
    outcome(expectWidget(tester, findText('Hello'), findsOneWidget())),
    outcome(expectWidget(tester, findTextContaining('ell'), findsOneWidget())),
    outcome(expectWidget(tester, findTextContaining('missing'), findsNothing())),
    outcome(expectSize(empty, findText(''), size(0.0, 19.6))),
    outcome(bindResult(atIndex(texts, 0), (op) {
      return switch (op) {
        DrawText(text: final text, x: final x, y: final y, fontSize: final fontSize, color: final color, weight: final weight) =>
          checkAll([
            outcome(checkString(text, 'Hello')),
            outcome(checkDouble(fontSize, 20.0, 0.0001)),
            outcome(checkInt(color, Colors.blue)),
            outcome(checkInt(weight, 600)),
            outcome(checkDouble(x, 100.0, 0.0001)),
            outcome(checkDouble(y, 50.0, 0.0001)),
          ]),
        _ => Error(message: 'Expected DrawText'),
      };
    })),
  ];
}
