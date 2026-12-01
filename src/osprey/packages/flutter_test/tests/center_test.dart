// osprey: namespace=flutter_test_tests
// osprey: module=CenterTest

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

List<TestOutcome> centerTests() {
  final tester = pumpWidget(
    Center<int>(child: Text(data: 'Hello', style: textStyle(20.0, Colors.black, 400))),
    size(200.0, 100.0),
  );
  final clamped = pumpWidget(
    Center<int>(child: Text(data: 'Hello', style: textStyle(20.0, Colors.black, 400))),
    size(50.0, 20.0),
  );
  return [
    outcome(expectSize(tester, findText('Hello'), size(58.0, 28.0))),
    outcome(expectTopLeft(tester, findText('Hello'), offset(71.0, 36.0))),
    outcome(expectCenter(tester, findText('Hello'), offset(100.0, 50.0))),
    outcome(expectBottomRight(tester, findText('Hello'), offset(129.0, 64.0))),
    outcome(expectTopLeft(clamped, findText('Hello'), offset(0.0, 0.0))),
    outcome(expectSize(clamped, findText('Hello'), size(50.0, 20.0))),
  ];
}
