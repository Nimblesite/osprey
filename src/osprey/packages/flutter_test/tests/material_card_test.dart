// osprey: namespace=flutter_test_tests
// osprey: module=MaterialCardTest

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

/// Ported from Flutter `test/material/card_test.dart` ([FLAVOR-DART-FLUTTER-TEST-WIDGETS]).

const _cardKind = 'Card';
const _surfaceKind = 'CardSurface';

List<TestOutcome> materialCardTests() {
  return [
    testWidgets('Material3 - Card defaults (4.0 margin, surface color)', () {
      final theme = themeLight();
      final tester = pumpWidget(
        MaterialApp<int>(
          title: 'Card Test',
          theme: theme,
          home: Center(
            child: Card(
              color: Colors.transparent,
              margin: edgeInsetsAll(4.0),
              child: SizedBox(width: 100.0, height: 60.0, child: Text(data: 'Card Body', style: defaultTextStyle())),
            ),
          ),
        ),
        size(400.0, 300.0),
      );
      return bindResult(firstRenderNode(tester, findByType(_surfaceKind)), (surface) {
        return checkAll([
          outcome(expectWidget(tester, findByType(_cardKind), findsOneWidget())),
          outcome(expectWidget(tester, findText('Card Body'), findsOneWidget())),
          outcome(expectSize(tester, findByType(_cardKind), size(108.0, 68.0))),
          outcome(expectSize(tester, findByType(_surfaceKind), size(100.0, 60.0))),
          outcome(checkInt(surface.fillColor, theme.colorScheme.surface)),
        ]);
      });
    }),

    testWidgets('Card custom color and custom margin', () {
      final tester = pumpWidget(
        Center<int>(
          child: Card(
            color: Colors.blue,
            margin: edgeInsetsSymmetric(16.0, 12.0),
            child: SizedBox(width: 80.0, height: 40.0, child: Text(data: 'Blue Card', style: defaultTextStyle())),
          ),
        ),
        size(400.0, 300.0),
      );
      return bindResult(firstRenderNode(tester, findByType(_surfaceKind)), (surface) {
        return bindResult(getRect(tester, findByType(_cardKind)), (cardRect) {
          return bindResult(getRect(tester, findByType(_surfaceKind)), (surfRect) {
            return checkAll([
              outcome(checkInt(surface.fillColor, Colors.blue)),
              outcome(checkDouble(cardRect.width, 112.0, 0.0001)),
              outcome(checkDouble(cardRect.height, 64.0, 0.0001)),
              outcome(checkDouble(surfRect.left - cardRect.left, 16.0, 0.0001)),
              outcome(checkDouble(surfRect.top - cardRect.top, 12.0, 0.0001)),
            ]);
          });
        });
      });
    }),

    testWidgets('Nested Cards stack margins and surface colors', () {
      final tester = pumpWidget(
        Center<int>(
          child: Card(
            color: Colors.lightSurface,
            margin: edgeInsetsAll(8.0),
            child: Card(
              color: Colors.green,
              margin: edgeInsetsAll(6.0),
              child: SizedBox(width: 50.0, height: 30.0, child: Text(data: 'Inner', style: defaultTextStyle())),
            ),
          ),
        ),
        size(400.0, 300.0),
      );
      return checkAll([
        outcome(expectWidget(tester, findByType(_cardKind), findsNWidgets(2))),
        outcome(expectWidget(tester, findText('Inner'), findsOneWidget())),
        outcome(expectSize(tester, findFirst(findByType(_cardKind)), size(78.0, 58.0))),
        outcome(expectSize(tester, findLast(findByType(_cardKind)), size(62.0, 42.0))),
      ]);
    }),

    testWidgets('Card with zero margin matches child size exactly', () {
      final tester = pumpWidget(
        Center<int>(
          child: Card(
            color: Colors.white,
            margin: edgeInsetsZero(),
            child: SizedBox(width: 120.0, height: 48.0, child: Text(data: 'Flush', style: defaultTextStyle())),
          ),
        ),
        size(400.0, 300.0),
      );
      return checkAll([
        outcome(expectSize(tester, findByType(_cardKind), size(120.0, 48.0))),
        outcome(expectSize(tester, findByType(_surfaceKind), size(120.0, 48.0))),
      ]);
    }),
  ];
}
