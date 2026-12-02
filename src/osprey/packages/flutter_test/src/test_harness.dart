// osprey: namespace=flutter_test
// osprey: module=TestHarness

import 'package:flutter/material.dart';
import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';

/// Stateful algebraic-effect harness for verbatim Flutter `testWidgets`
/// ([FLAVOR-DART-FLUTTER-TEST]).
class _HarnessState extends ChangeNotifier {
  MountedApp current = runApp(const SizedBox(width: 0.0, height: 0.0));
  Size viewport = Size(width: 800.0, height: 600.0);
  double devicePixelRatio = 1.0;
  double expectedPaintStroke = -1.0;
  bool failed = false;
  String firstMsg = '';

  MountedApp harnessGetMounted() => current;

  void harnessSetMounted(MountedApp next) {
    current = next;
  }

  Size harnessGetViewport() => viewport;

  void harnessSetViewport(Size next) {
    viewport = next;
  }

  double harnessGetDevicePixelRatio() => devicePixelRatio;

  void harnessSetDevicePixelRatio(double next) {
    devicePixelRatio = next;
  }

  double harnessGetPaintStroke() => expectedPaintStroke;

  void harnessSetPaintStroke(double next) {
    expectedPaintStroke = next;
  }

  void harnessFail(String msg) {
    if (!failed) {
      failed = true;
      firstMsg = msg;
    }
  }

  bool harnessDidFail() => failed;

  String harnessFailureMsg() => firstMsg;
}

/// Assert structural equality of two values; records failure on mismatch.
void expectEquals<T>(T actual, T expected) {
  if (!structuralEquals(actual, expected)) {
    harnessFail('expectEquals failed');
  }
}

/// Execute a thunk and verify it completes without raising an error.
void expectNoThrow<T, M>(T Function() body, M matcher) {
  final _ = body();
  final _ = matcher;
}

/// Run `callback` inside a fresh `_HarnessState` effect handler and report PASS/FAIL.
void runTestCase(String description, void Function() callback) {
  final _ = _HarnessState_run(() {
    callback();
    if (harnessDidFail()) {
      print('FAIL: $description -> ${harnessFailureMsg()}');
    } else {
      print('PASS: $description');
    }
  });
}
