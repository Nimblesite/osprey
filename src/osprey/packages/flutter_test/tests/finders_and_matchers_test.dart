// osprey: namespace=flutter_test_tests
// osprey: module=FindersAndMatchersTest

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

/// Exhaustive tests for `flutter_test` Finders and Matchers
/// ([FLAVOR-DART-FLUTTER-TEST-FINDERS], [FLAVOR-DART-FLUTTER-TEST-MATCHERS]).

Widget<int> _sampleTree() {
  final style = defaultTextStyle();
  return MaterialApp(
    title: 'Finder Demo',
    theme: themeLight(),
    home: Scaffold(
      appBar: AppBar(
        title: Text(data: 'Header Title', style: style),
        backgroundColor: Colors.blue,
      ),
      body: Center(
        child: Column(
          mainAxisAlignment: mainAxisCenter(),
          crossAxisAlignment: crossAxisCenter(),
          children: [
            Text(data: 'Alpha item', style: style),
            Text(data: 'Beta item', style: style),
            Text(data: 'Gamma unique', style: style),
            Row(
              mainAxisAlignment: mainAxisCenter(),
              crossAxisAlignment: crossAxisCenter(),
              children: [
                ElevatedButton(label: 'Save', onPressed: 1),
                ElevatedButton(label: 'Cancel', onPressed: 2),
                ElevatedButton(label: 'Delete', onPressed: 3),
              ],
            ),
          ],
        ),
      ),
      floatingActionButton: FloatingActionButton(
        tooltip: 'Compose Message',
        child: Icon(iconName: Icons.add, iconSize: 24.0),
        onPressed: 4,
      ),
    ),
  );
}

const _btnKind = 'ElevatedButton';

List<TestOutcome> findersAndMatchersTests() {
  final tester = pumpWidget(_sampleTree(), size(600.0, 800.0));
  return [
    // Exact text matching
    outcome(expectWidget(tester, findText('Header Title'), findsOneWidget())),
    outcome(expectWidget(tester, findText('Alpha item'), findsOneWidget())),
    outcome(expectWidget(tester, findText('Beta item'), findsOneWidget())),
    outcome(expectWidget(tester, findText('Gamma unique'), findsOneWidget())),
    outcome(expectWidget(tester, findText('Save'), findsOneWidget())),
    outcome(expectWidget(tester, findText('Cancel'), findsOneWidget())),
    outcome(expectWidget(tester, findText('Delete'), findsOneWidget())),
    outcome(expectWidget(tester, findText('Nonexistent'), findsNothing())),

    // Substring textContaining matching
    outcome(expectWidget(tester, findTextContaining('item'), findsNWidgets(2))),
    outcome(expectWidget(tester, findTextContaining('Gamma'), findsOneWidget())),
    outcome(expectWidget(tester, findTextContaining('Title'), findsOneWidget())),
    outcome(expectWidget(tester, findTextContaining('zzz'), findsNothing())),

    // Kind matching
    outcome(expectWidget(tester, findByKind('Text'), findsNWidgets(4))),
    outcome(expectWidget(tester, findByKind(_btnKind), findsNWidgets(3))),
    outcome(expectWidget(tester, findByKind('FloatingActionButton'), findsOneWidget())),
    outcome(expectWidget(tester, findByKind('Icon'), findsOneWidget())),
    outcome(expectWidget(tester, findByKind('Column'), findsOneWidget())),
    outcome(expectWidget(tester, findByKind('Row'), findsOneWidget())),
    outcome(expectWidget(tester, findByKind('AppBar'), findsOneWidget())),
    outcome(expectWidget(tester, findByKind('Scaffold'), findsOneWidget())),
    outcome(expectWidget(tester, findByKind('MaterialApp'), findsOneWidget())),
    outcome(expectWidget(tester, findByKind('Padding'), findsNothing())),

    // Tooltip & Icon finders
    outcome(expectWidget(tester, findByTooltip('Compose Message'), findsOneWidget())),
    outcome(expectWidget(tester, findByTooltip('Other Tooltip'), findsNothing())),
    outcome(expectWidget(tester, findByIcon(Icons.add), findsOneWidget())),
    outcome(expectWidget(tester, findByIcon(Icons.home), findsNothing())),

    // Indexed & point finders: findFirst, findLast, findAt(Offset)
    outcome(expectWidget(tester, findFirst(findByKind(_btnKind)), findsOneWidget())),
    outcome(expectWidget(tester, findLast(findByKind(_btnKind)), findsOneWidget())),
    outcome(expectWidget(tester, findAt(offset(10.0, 10.0)), findsWidgets())),
    outcome(expectWidget(tester, findAt(offset(-50.0, -50.0)), findsNothing())),
    outcome(expectWidget(tester, findFirst(findText('Missing')), findsNothing())),
    outcome(expectWidget(tester, findLast(findText('Missing')), findsNothing())),

    // Descendant scoped finders
    outcome(expectWidget(tester, findDescendant(findByKind('AppBar'), findByKind('Text')), findsOneWidget())),
    outcome(expectWidget(tester, findDescendant(findByKind('Column'), findByKind('Text')), findsNWidgets(3))),
    outcome(expectWidget(tester, findDescendant(findByKind('Row'), findByKind(_btnKind)), findsNWidgets(3))),
    outcome(expectWidget(tester, findDescendant(findByKind('AppBar'), findByKind(_btnKind)), findsNothing())),
    outcome(expectWidget(tester, findDescendant(findByKind('FloatingActionButton'), findByKind('Icon')), findsOneWidget())),

    // Matcher permutations & failure detection
    outcome(expectWidget(tester, findByKind('Text'), findsWidgets())),
    outcome(expectWidget(tester, findByKind('Text'), findsAtLeastNWidgets(1))),
    outcome(expectWidget(tester, findByKind('Text'), findsAtLeastNWidgets(4))),
    outcome(expectAnyError(expectWidget(tester, findByKind('Text'), findsAtLeastNWidgets(5)))),
    outcome(expectAnyError(expectWidget(tester, findByKind('Text'), findsOneWidget()))),
    outcome(expectAnyError(expectWidget(tester, findByKind('Text'), findsNothing()))),
    outcome(expectAnyError(expectWidget(tester, findText('Missing'), findsWidgets()))),
    outcome(expectAnyError(expectWidget(tester, findText('Missing'), findsOneWidget()))),
  ];
}
