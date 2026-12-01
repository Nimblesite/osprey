// osprey: namespace=flutter_test_tests
// osprey: module=PaintingAndConstraintsTest

import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/matchers.dart';
import 'test_support.dart';

/// Exhaustive tests for Flutter `foundation` & `painting` primitives:
/// `Key`, `DiagnosticLevel`, `Color`, `EdgeInsets`, `BoxConstraints`, `ThemeData`.

List<TestOutcome> paintingAndConstraintsTests() {
  final tight = boxConstraintsTight(300.0, 200.0);
  final loose = boxConstraintsLoose(300.0, 200.0);
  final all16 = edgeInsetsAll(16.0);
  final sym = edgeInsetsSymmetric(20.0, 10.0);
  final zero = edgeInsetsZero();
  final deflatedTight = deflateConstraints(tight, all16);
  final deflatedOversized = deflateConstraints(boxConstraintsTight(10.0, 10.0), edgeInsetsAll(20.0));
  final light = themeLight();
  final dark = themeDark();

  return [
    // Foundation Keys
    outcome(checkString(keyLabel(valueKey('hero-card')), 'hero-card')),
    outcome(checkString(keyLabel(valueKey('')), '')),
    outcome(checkString(keyLabel(noKey()), '')),

    // DiagnosticLevel names
    outcome(checkString(diagnosticLevelName(DiagnosticLevel.hidden), 'hidden')),
    outcome(checkString(diagnosticLevelName(DiagnosticLevel.fine), 'fine')),
    outcome(checkString(diagnosticLevelName(DiagnosticLevel.debug), 'debug')),
    outcome(checkString(diagnosticLevelName(DiagnosticLevel.info), 'info')),
    outcome(checkString(diagnosticLevelName(DiagnosticLevel.warning), 'warning')),
    outcome(checkString(diagnosticLevelName(DiagnosticLevel.hint), 'hint')),
    outcome(checkString(diagnosticLevelName(DiagnosticLevel.summary), 'summary')),
    outcome(checkString(diagnosticLevelName(DiagnosticLevel.error), 'error')),
    outcome(checkString(diagnosticLevelName(DiagnosticLevel.off), 'off')),

    // EdgeInsets arithmetic
    outcome(checkDouble(edgeInsetsHorizontal(all16), 32.0, 0.0001)),
    outcome(checkDouble(edgeInsetsVertical(all16), 32.0, 0.0001)),
    outcome(checkDouble(edgeInsetsHorizontal(sym), 40.0, 0.0001)),
    outcome(checkDouble(edgeInsetsVertical(sym), 20.0, 0.0001)),
    outcome(checkDouble(edgeInsetsHorizontal(zero), 0.0, 0.0001)),
    outcome(checkDouble(edgeInsetsVertical(zero), 0.0, 0.0001)),

    // BoxConstraints tight clamping (forces exact size regardless of candidate)
    outcome(checkSize(constrainSize(tight, size(10.0, 10.0)), size(300.0, 200.0))),
    outcome(checkSize(constrainSize(tight, size(999.0, 999.0)), size(300.0, 200.0))),

    // BoxConstraints loose clamping (0..max)
    outcome(checkSize(constrainSize(loose, size(150.0, 80.0)), size(150.0, 80.0))),
    outcome(checkSize(constrainSize(loose, size(500.0, 80.0)), size(300.0, 80.0))),
    outcome(checkSize(constrainSize(loose, size(50.0, 500.0)), size(50.0, 200.0))),
    outcome(checkSize(constrainSize(loose, size(-10.0, -5.0)), size(0.0, 0.0))),

    // Deflating constraints
    outcome(checkDouble(deflatedTight.minWidth, 268.0, 0.0001)),
    outcome(checkDouble(deflatedTight.maxWidth, 268.0, 0.0001)),
    outcome(checkDouble(deflatedTight.minHeight, 168.0, 0.0001)),
    outcome(checkDouble(deflatedTight.maxHeight, 168.0, 0.0001)),
    outcome(checkDouble(deflatedOversized.minWidth, 0.0, 0.0001)),
    outcome(checkDouble(deflatedOversized.maxWidth, 0.0, 0.0001)),
    outcome(checkDouble(deflatedOversized.minHeight, 0.0, 0.0001)),
    outcome(checkDouble(deflatedOversized.maxHeight, 0.0, 0.0001)),

    // MainAxisAlignment names & ThemeData
    outcome(checkString(mainAxisName(mainAxisStart()), 'start')),
    outcome(checkString(mainAxisName(mainAxisCenter()), 'center')),
    outcome(checkString(mainAxisName(mainAxisEnd()), 'end')),
    outcome(checkString(mainAxisName(mainAxisSpaceBetween()), 'spaceBetween')),
    outcome(checkBool(light.colorScheme.isDark, false)),
    outcome(checkBool(dark.colorScheme.isDark, true)),
    outcome(checkInt(light.colorScheme.surface, Colors.lightSurface)),
    outcome(checkInt(dark.colorScheme.surface, Colors.darkSurface)),
    outcome(checkInt(colorValue(Colors.deepPurple).value, Colors.deepPurple)),
  ];
}
