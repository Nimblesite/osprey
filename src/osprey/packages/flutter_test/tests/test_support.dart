// osprey: namespace=flutter_test_tests
// osprey: module=TestSupport

import 'package:flutter/painting.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';

class TestOutcome {
  final bool passed;
  final String message;
  const TestOutcome(this.passed, this.message);
}

TestOutcome outcome(Result<String, String> result) {
  return switch (result) {
    Success(value: final message) => TestOutcome(passed: true, message: message),
    Error(message: final message) => TestOutcome(passed: false, message: message),
  };
}

/// Idiomatic Flutter `testWidgets` runner returning a named `TestOutcome`.
TestOutcome testWidgets(String description, Result<String, String> Function() body) {
  return switch (body()) {
    Success(value: final message) => TestOutcome(passed: true, message: '$description: $message'),
    Error(message: final message) => TestOutcome(passed: false, message: '$description -> $message'),
  };
}

Result<T, String> atIndex<T>(List<T> values, int index) {
  return switch (listGet(values, index)) {
    Success(value: final value) => Success(value: value),
    Error(message: _) => Error(message: 'No value at index $index'),
  };
}

bool containsString(List<String> values, String expected) {
  return foldList(values, false, (found, value) => found || value == expected);
}

Result<R, String> bindResult<T, R>(Result<T, String> result, Result<R, String> Function(T) next) {
  return switch (result) {
    Success(value: final value) => next(value),
    Error(message: final message) => Error(message: message),
  };
}

Result<String, String> checkAll(List<TestOutcome> checks) {
  final failed = filterList(checks, (check) => !check.passed);
  return switch (listGet(failed, 0)) {
    Success(value: final first) => Error(message: first.message),
    Error(message: _) => Success(value: 'All checks passed'),
  };
}

Result<String, String> expectSize<S, A>(WidgetTester<S, A> tester, Finder finder, Size expected) {
  return bindResult(getSize(tester, finder), (actual) => checkSize(actual, expected));
}

Result<String, String> expectTopLeft<S, A>(WidgetTester<S, A> tester, Finder finder, Offset expected) {
  return bindResult(getTopLeft(tester, finder), (actual) => checkOffset(actual, expected));
}

Result<String, String> expectCenter<S, A>(WidgetTester<S, A> tester, Finder finder, Offset expected) {
  return bindResult(getCenter(tester, finder), (actual) => checkOffset(actual, expected));
}

Result<String, String> expectBottomRight<S, A>(WidgetTester<S, A> tester, Finder finder, Offset expected) {
  return bindResult(getBottomRight(tester, finder), (actual) => checkOffset(actual, expected));
}

Result<String, String> expectAnyError<T>(Result<T, String> result) {
  return switch (result) {
    Error(message: _) => Success(value: 'Operation failed cleanly'),
    Success(value: _) => Error(message: 'Expected a clean Error, got Success'),
  };
}

List<DrawOp> drawTextOps(List<DrawOp> ops) {
  return filterList(ops, (op) {
    return switch (op) {
      DrawText() => true,
      _ => false,
    };
  });
}

List<DrawOp> drawRectOps(List<DrawOp> ops) {
  return filterList(ops, (op) {
    return switch (op) {
      DrawRect() => true,
      _ => false,
    };
  });
}
