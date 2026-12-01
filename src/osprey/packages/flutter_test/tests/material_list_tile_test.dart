// osprey: namespace=flutter_test_tests
// osprey: module=MaterialListTileTest

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

/// Ported from Flutter `test/material/list_tile_test.dart`
/// ([FLAVOR-DART-FLUTTER-TEST-WIDGETS]).

const _tileKind = 'ListTile';

int _selectTile(int _prev, int next) => next;

List<TestOutcome> materialListTileTests() {
  return [
    testWidgets('ListTile single-line height is 56.0, two-line is 72.0, dense is 48.0', () {
      final single = pumpWidget(
        Center<int>(
          child: ListTile(title: 'Inbox', subtitle: '', leadingIcon: '', selected: false, enabled: true, dense: false, onTap: 1),
        ),
        size(400.0, 200.0),
      );
      final twoLine = pumpWidget(
        Center<int>(
          child: ListTile(title: 'Inbox', subtitle: '3 unread messages', leadingIcon: Icons.home, selected: false, enabled: true, dense: false, onTap: 1),
        ),
        size(400.0, 200.0),
      );
      final dense = pumpWidget(
        Center<int>(
          child: ListTile(title: 'Compact', subtitle: 'Small row', leadingIcon: '', selected: false, enabled: true, dense: true, onTap: 1),
        ),
        size(400.0, 200.0),
      );
      return checkAll([
        outcome(expectSize(single, findByType(_tileKind), size(400.0, 56.0))),
        outcome(expectSize(twoLine, findByType(_tileKind), size(400.0, 72.0))),
        outcome(expectSize(dense, findByType(_tileKind), size(400.0, 48.0))),
        outcome(expectWidget(twoLine, findText('Inbox'), findsOneWidget())),
        outcome(expectWidget(twoLine, findText('3 unread messages'), findsOneWidget())),
        outcome(expectWidget(twoLine, findByIcon(Icons.home), findsOneWidget())),
      ]);
    }),

    testWidgets('ListTile tap selects item, disabled ListTile refuses tap', () {
      final app = FlutterApp<int, int>(
        initialState: 0,
        update: _selectTile,
        build: (_ctx, selectedIdx) => Center(
          child: Column(
            mainAxisAlignment: mainAxisStart(),
            crossAxisAlignment: crossAxisCenter(),
            children: [
              ListTile(title: 'First Row', subtitle: '', leadingIcon: '', selected: selectedIdx == 1, enabled: true, dense: false, onTap: 1),
              ListTile(title: 'Locked Row', subtitle: '', leadingIcon: '', selected: false, enabled: false, dense: false, onTap: 2),
            ],
          ),
        ),
        theme: themeLight(),
      );
      final t0 = pumpApp(app, size(400.0, 300.0));
      return bindResult(tap(t0, findText('First Row')), (t1) {
        return bindResult(firstRenderNode(t1, findFirst(findByType(_tileKind))), (node) {
          return checkAll([
            outcome(checkInt(t1.session.state, 1)),
            outcome(checkInt(node.inkColor, themeLight().colorScheme.primary)),
            outcome(expectAnyError(tap(t1, findText('Locked Row')))),
          ]);
        });
      });
    }),
  ];
}
