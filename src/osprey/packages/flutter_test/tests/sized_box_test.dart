// osprey: namespace=flutter_test_tests
// osprey: module=SizedBoxTest

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

WidgetTester<int, int> _boxTester(double width, double height) {
  return pumpWidget(
    Center<int>(
      child: SizedBox(
        width: width,
        height: height,
        child: Text(data: 'Box', style: defaultTextStyle()),
      ),
    ),
    size(200.0, 100.0),
  );
}

List<TestOutcome> sizedBoxTests() {
  final explicit = _boxTester(120.0, 70.0);
  final zero = _boxTester(0.0, 0.0);
  final mixed = _boxTester(40.0, 0.0);
  return [
    outcome(expectSize(explicit, findByKind('SizedBox'), size(120.0, 70.0))),
    outcome(expectSize(explicit, findText('Box'), size(120.0, 70.0))),
    outcome(expectTopLeft(explicit, findText('Box'), offset(40.0, 15.0))),
    outcome(expectSize(zero, findByKind('SizedBox'), size(200.0, 100.0))),
    outcome(expectSize(zero, findText('Box'), size(200.0, 100.0))),
    outcome(expectSize(mixed, findByKind('SizedBox'), size(40.0, 100.0))),
    outcome(expectSize(mixed, findText('Box'), size(40.0, 100.0))),
  ];
}
