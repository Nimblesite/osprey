// osprey: namespace=flutter_test_tests
// osprey: module=FlexTest

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

Widget<int> _label(String value) => Text(data: value, style: textStyle(10.0, Colors.black, 400));

List<TestOutcome> flexTests() {
  final column = pumpWidget(
    Column<int>(
      mainAxisAlignment: MainAxisAlignment.start,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [_label('A'), _label('BB')],
    ),
    size(200.0, 100.0),
  );
  final row = pumpWidget(
    Row<int>(
      mainAxisAlignment: MainAxisAlignment.start,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [_label('A'), _label('BB')],
    ),
    size(200.0, 100.0),
  );
  final rowInColumn = pumpWidget(
    Column<int>(
      mainAxisAlignment: MainAxisAlignment.start,
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        _label('top'),
        Row(
          mainAxisAlignment: MainAxisAlignment.start,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [_label('L'), _label('R')],
        ),
      ],
    ),
    size(200.0, 100.0),
  );
  final columnInRow = pumpWidget(
    Row<int>(
      mainAxisAlignment: MainAxisAlignment.start,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _label('left'),
        Column(
          mainAxisAlignment: MainAxisAlignment.start,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [_label('U'), _label('D')],
        ),
      ],
    ),
    size(200.0, 100.0),
  );
  return [
    outcome(expectTopLeft(column, findText('A'), offset(2.9, 0.0))),
    outcome(expectTopLeft(column, findText('BB'), offset(0.0, 30.0))),
    outcome(expectTopLeft(row, findText('A'), offset(0.0, 0.0))),
    outcome(expectTopLeft(row, findText('BB'), offset(17.8, 0.0))),
    outcome(expectTopLeft(column, findFirst(findByKind('Text')), offset(2.9, 0.0))),
    outcome(expectTopLeft(column, findLast(findByKind('Text')), offset(0.0, 30.0))),
    outcome(expectTopLeft(rowInColumn, findText('top'), offset(3.1, 0.0))),
    outcome(expectTopLeft(rowInColumn, findDescendant(findByKind('Row'), findText('R')), offset(17.8, 30.0))),
    outcome(expectTopLeft(columnInRow, findDescendant(findByKind('Column'), findText('U')), offset(35.2, 0.0))),
    outcome(expectTopLeft(columnInRow, findDescendant(findByKind('Column'), findText('D')), offset(35.2, 30.0))),
  ];
}
