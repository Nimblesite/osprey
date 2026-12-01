// osprey: namespace=flutter_test_tests
// osprey: module=PaddingTest

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

WidgetTester<int, int> _paddingTester(EdgeInsets insets, String label, Size viewport) {
  return pumpWidget(
    Padding<int>(padding: insets, child: Text(data: label, style: defaultTextStyle())),
    viewport,
  );
}

List<TestOutcome> paddingTests() {
  final uniform = _paddingTester(edgeInsetsAll(10.0), 'Pad', size(200.0, 100.0));
  final symmetric = _paddingTester(edgeInsetsSymmetric(20.0, 12.0), 'Pad', size(200.0, 100.0));
  final zero = _paddingTester(edgeInsetsZero(), 'Pad', size(200.0, 100.0));
  final deflated = _paddingTester(edgeInsetsSymmetric(60.0, 40.0), 'A long label', size(200.0, 100.0));
  final clamped = _paddingTester(edgeInsetsAll(80.0), 'Pad', size(100.0, 60.0));
  return [
    outcome(expectTopLeft(uniform, findText('Pad'), offset(10.0, 10.0))),
    outcome(expectTopLeft(symmetric, findText('Pad'), offset(20.0, 12.0))),
    outcome(expectTopLeft(zero, findText('Pad'), offset(0.0, 0.0))),
    outcome(expectSize(deflated, findText('A long label'), size(80.0, 20.0))),
    outcome(expectSize(clamped, findText('Pad'), size(0.0, 0.0))),
    outcome(expectTopLeft(clamped, findText('Pad'), offset(80.0, 80.0))),
    outcome(expectSize(clamped, findByKind('Padding'), size(100.0, 60.0))),
  ];
}
