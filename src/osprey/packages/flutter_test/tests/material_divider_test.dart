// osprey: namespace=flutter_test_tests
// osprey: module=MaterialDividerTest

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

/// Ported from Flutter `test/material/divider_test.dart` ([FLAVOR-DART-FLUTTER-TEST-WIDGETS]).

const _dividerKind = 'Divider';
const _lineKind = 'DividerLine';

List<TestOutcome> materialDividerTests() {
  return [
    testWidgets('Material3 - Divider control test (default height 16.0, thickness 1.0)', () {
      final tester = pumpWidget(
        Center<int>(
          child: Divider(height: 0.0, thickness: 0.0, indent: 0.0, endIndent: 0.0, color: Colors.transparent),
        ),
        size(400.0, 200.0),
      );
      return checkAll([
        outcome(expectWidget(tester, findByType(_dividerKind), findsOneWidget())),
        outcome(expectSize(tester, findByType(_dividerKind), size(400.0, 16.0))),
        outcome(expectSize(tester, findByType(_lineKind), size(400.0, 1.0))),
      ]);
    }),

    testWidgets('Divider custom thickness and height', () {
      final tester = pumpWidget(
        Center<int>(
          child: Divider(height: 24.0, thickness: 5.0, indent: 0.0, endIndent: 0.0, color: Colors.red),
        ),
        size(300.0, 200.0),
      );
      return bindResult(firstRenderNode(tester, findByType(_lineKind)), (line) {
        return checkAll([
          outcome(expectSize(tester, findByType(_dividerKind), size(300.0, 24.0))),
          outcome(expectSize(tester, findByType(_lineKind), size(300.0, 5.0))),
          outcome(checkInt(line.fillColor, Colors.red)),
        ]);
      });
    }),

    testWidgets('Horizontal divider custom indent', () {
      final tester = pumpWidget(
        Center<int>(
          child: Divider(height: 16.0, thickness: 1.0, indent: 10.0, endIndent: 0.0, color: Colors.grey),
        ),
        size(400.0, 200.0),
      );
      return bindResult(getRect(tester, findByType(_dividerKind)), (divRect) {
        return bindResult(getRect(tester, findByType(_lineKind)), (lineRect) {
          return checkAll([
            outcome(checkDouble(lineRect.left, divRect.left + 10.0, 0.0001)),
            outcome(checkDouble(lineRect.right, divRect.right, 0.0001)),
          ]);
        });
      });
    }),

    testWidgets('Horizontal divider custom endIndent', () {
      final tester = pumpWidget(
        Center<int>(
          child: Divider(height: 16.0, thickness: 1.0, indent: 0.0, endIndent: 15.0, color: Colors.grey),
        ),
        size(400.0, 200.0),
      );
      return bindResult(getRect(tester, findByType(_dividerKind)), (divRect) {
        return bindResult(getRect(tester, findByType(_lineKind)), (lineRect) {
          return checkAll([
            outcome(checkDouble(lineRect.left, divRect.left, 0.0001)),
            outcome(checkDouble(lineRect.right, divRect.right - 15.0, 0.0001)),
          ]);
        });
      });
    }),

    testWidgets('Horizontal divider combined indent and endIndent', () {
      final tester = pumpWidget(
        Center<int>(
          child: Divider(height: 16.0, thickness: 2.0, indent: 20.0, endIndent: 30.0, color: Colors.blue),
        ),
        size(400.0, 200.0),
      );
      return bindResult(getRect(tester, findByType(_dividerKind)), (divRect) {
        return bindResult(getRect(tester, findByType(_lineKind)), (lineRect) {
          return checkAll([
            outcome(checkDouble(lineRect.left, divRect.left + 20.0, 0.0001)),
            outcome(checkDouble(lineRect.right, divRect.right - 30.0, 0.0001)),
            outcome(checkDouble(lineRect.width, 350.0, 0.0001)),
          ]);
        });
      });
    }),

    testWidgets('Divider clamps line width to zero when indents exceed available width', () {
      final tester = pumpWidget(
        Center<int>(
          child: Divider(height: 16.0, thickness: 1.0, indent: 80.0, endIndent: 80.0, color: Colors.grey),
        ),
        size(100.0, 100.0),
      );
      return expectSize(tester, findByType(_lineKind), size(0.0, 1.0));
    }),
  ];
}
