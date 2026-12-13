// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// Osprey port; modifications Copyright (c) 2026 NIMBLESITE PTY LTD, Australia, MIT (see LICENSE).
// osprey: namespace=flutter_test
// osprey: module=Matchers

import 'package:flutter/painting.dart';

/// Expected cardinality of a finder query.
sealed class WidgetMatcher {}

class FindsNothing extends WidgetMatcher {
  const FindsNothing();
}

class FindsOneWidget extends WidgetMatcher {
  const FindsOneWidget();
}

class FindsNWidgets extends WidgetMatcher {
  final int count;
  const FindsNWidgets(this.count);
}

class FindsWidgets extends WidgetMatcher {
  const FindsWidgets();
}

class FindsAtLeastNWidgets extends WidgetMatcher {
  final int count;
  const FindsAtLeastNWidgets(this.count);
}

WidgetMatcher findsNothing() => FindsNothing();
WidgetMatcher findsOneWidget() => FindsOneWidget();
WidgetMatcher findsNWidgets(int count) => FindsNWidgets(count: count);
WidgetMatcher findsWidgets() => FindsWidgets();
WidgetMatcher findsAtLeastNWidgets(int count) => FindsAtLeastNWidgets(count: count);

/// Check a match count without throwing or aborting.
Result<String, String> matchCount(int count, WidgetMatcher matcher) {
  final matches = switch (matcher) {
    FindsNothing() => count == 0,
    FindsOneWidget() => count == 1,
    FindsNWidgets(count: final expected) => count == expected,
    FindsWidgets() => count > 0,
    FindsAtLeastNWidgets(count: final minimum) => count >= minimum,
  };
  return matches
      ? Success(value: 'Matched $count widget(s)')
      : Failure(error: 'Widget count $count did not satisfy matcher');
}

Result<String, String> checkBool(bool actual, bool expected) {
  return actual == expected
      ? Success(value: 'Boolean matched')
      : Failure(error: 'Expected bool $expected, got $actual');
}

Result<String, String> checkInt(int actual, int expected) {
  return actual == expected
      ? Success(value: 'Integer matched')
      : Failure(error: 'Expected int $expected, got $actual');
}

double _absDouble(double value) => value < 0.0 ? 0.0 - value : value;

/// Compare floating-point values within an explicit inclusive epsilon.
Result<String, String> checkDouble(double actual, double expected, double epsilon) {
  return _absDouble(actual - expected) <= epsilon
      ? Success(value: 'Double matched')
      : Failure(error: 'Expected double $expected ±$epsilon, got $actual');
}

Result<String, String> checkString(String actual, String expected) {
  return actual == expected
      ? Success(value: 'String matched')
      : Failure(error: "Expected string '$expected', got '$actual'");
}

Result<String, String> checkSize(Size actual, Size expected) {
  return switch (checkDouble(actual.width, expected.width, 0.0001)) {
    Failure(error: final message) => Failure(error: 'Size width: $message'),
    Success(value: _) => switch (checkDouble(actual.height, expected.height, 0.0001)) {
      Failure(error: final message) => Failure(error: 'Size height: $message'),
      Success(value: _) => Success(value: 'Size matched'),
    },
  };
}

Result<String, String> checkOffset(Offset actual, Offset expected) {
  return switch (checkDouble(actual.dx, expected.dx, 0.0001)) {
    Failure(error: final message) => Failure(error: 'Offset dx: $message'),
    Success(value: _) => switch (checkDouble(actual.dy, expected.dy, 0.0001)) {
      Failure(error: final message) => Failure(error: 'Offset dy: $message'),
      Success(value: _) => Success(value: 'Offset matched'),
    },
  };
}
