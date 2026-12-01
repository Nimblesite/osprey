// osprey: namespace=flutter_test_tests
// osprey: module=IconTest

import 'package:flutter/painting.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

Widget<int> _icon(String name) => Icon(iconName: name, iconSize: 24.0);

List<TestOutcome> iconTests() {
  final tester = pumpWidget(
    Center<int>(
      child: Row(
        mainAxisAlignment: MainAxisAlignment.start,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          _icon(Icons.add),
          _icon(Icons.remove),
          _icon(Icons.refresh),
          _icon(Icons.home),
          _icon(Icons.settings),
          _icon(Icons.check),
          _icon(Icons.close),
        ],
      ),
    ),
    size(400.0, 100.0),
  );
  final glyphs = mapList(drawTextOps(paintOps(tester)), (op) {
    return switch (op) {
      DrawText(text: final text) => text,
      _ => '',
    };
  });
  return [
    outcome(expectSize(tester, findByIcon(Icons.add), size(24.0, 24.0))),
    outcome(expectSize(tester, findByIcon(Icons.remove), size(24.0, 24.0))),
    outcome(expectSize(tester, findByIcon(Icons.refresh), size(24.0, 24.0))),
    outcome(expectSize(tester, findByIcon(Icons.home), size(24.0, 24.0))),
    outcome(expectSize(tester, findByIcon(Icons.settings), size(24.0, 24.0))),
    outcome(expectSize(tester, findByIcon(Icons.check), size(24.0, 24.0))),
    outcome(expectSize(tester, findByIcon(Icons.close), size(24.0, 24.0))),
    outcome(expectWidget(tester, findByKind('Icon'), findsNWidgets(7))),
    outcome(checkInt(length(glyphs), 7)),
    outcome(checkBool(containsString(glyphs, '+'), true)),
    outcome(checkBool(containsString(glyphs, 'remove'), true)),
    outcome(checkBool(containsString(glyphs, 'refresh'), true)),
    outcome(checkBool(containsString(glyphs, 'home'), true)),
    outcome(checkBool(containsString(glyphs, 'settings'), true)),
    outcome(checkBool(containsString(glyphs, 'check'), true)),
    outcome(checkBool(containsString(glyphs, 'close'), true)), 
  ];
}
