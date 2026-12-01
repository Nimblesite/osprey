// osprey: namespace=flutter_test_tests
// osprey: module=MaterialScaffoldAppbarTest

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

/// Ported from Flutter `test/material/app_bar_test.dart`, `scaffold_test.dart`,
/// `bottom_navigation_bar_test.dart`, `dialog_test.dart`, and `snack_bar_test.dart`
/// ([FLAVOR-DART-FLUTTER-TEST-WIDGETS]).

int _setTab(int _prev, int next) => next;

List<TestOutcome> materialScaffoldAppbarTests() {
  return [
    testWidgets('AppBar height is 64.0 and positions title at left 16.0', () {
      final tester = pumpWidget(
        MaterialApp<int>(
          title: 'AppBar Test',
          theme: themeLight(),
          home: Scaffold(
            appBar: AppBar(title: Text(data: 'Settings', style: defaultTextStyle()), backgroundColor: Colors.deepPurple),
            body: Center(child: Text(data: 'Content', style: defaultTextStyle())),
            floatingActionButton: FloatingActionButton(tooltip: 'Save', child: Icon(iconName: Icons.check, iconSize: 24.0), onPressed: 1),
          ),
        ),
        size(400.0, 700.0),
      );
      return bindResult(getRect(tester, findByType('AppBar')), (barRect) {
        return bindResult(getTopLeft(tester, findText('Settings')), (titlePos) {
          return checkAll([
            outcome(checkDouble(barRect.width, 400.0, 0.0001)),
            outcome(checkDouble(barRect.height, 64.0, 0.0001)),
            outcome(checkDouble(titlePos.dx, 16.0, 0.0001)),
            outcome(checkBool(titlePos.dy > 0.0 && titlePos.dy < 64.0, true)),
          ]);
        });
      });
    }),

    testWidgets('BottomNavigationBar is 80.0 tall, splits tabs evenly, and switches currentIndex on tap', () {
      final app = FlutterApp<int, int>(
        initialState: 0,
        update: _setTab,
        build: (_ctx, currentTab) => Center(
          child: BottomNavigationBar(
            labels: ['Home', 'Search', 'Profile'],
            currentIndex: currentTab,
            actions: [0, 1, 2],
          ),
        ),
        theme: themeLight(),
      );
      final t0 = pumpApp(app, size(360.0, 200.0));
      return bindResult(tap(t0, findText('Search')), (t1) {
        return bindResult(tap(t1, findText('Profile')), (t2) {
          return checkAll([
            outcome(expectSize(t0, findByType('BottomNavigationBar'), size(360.0, 80.0))),
            outcome(expectWidget(t0, findByType('BottomNavigationBarItem'), findsNWidgets(3))),
            outcome(expectSize(t0, findText('Home'), size(120.0, 80.0))),
            outcome(checkInt(t0.session.state, 0)),
            outcome(checkInt(t1.session.state, 1)),
            outcome(checkInt(t2.session.state, 2)),
          ]);
        });
      });
    }),

    testWidgets('AlertDialog lays out title, content, and dispatches action button taps', () {
      final app = FlutterApp<int, int>(
        initialState: 0,
        update: _setTab,
        build: (_ctx, _s) => Center(
          child: AlertDialog(
            title: 'Delete file?',
            content: 'This action cannot be undone.',
            actions: [
              TextButton(label: 'Cancel', enabled: true, onPressed: 1),
              ElevatedButton(label: 'Confirm', onPressed: 2),
            ],
          ),
        ),
        theme: themeLight(),
      );
      final t0 = pumpApp(app, size(400.0, 600.0));
      return bindResult(tap(t0, findText('Confirm')), (t1) {
        return bindResult(tap(t1, findText('Cancel')), (t2) {
          return checkAll([
            outcome(expectWidget(t0, findByType('AlertDialog'), findsOneWidget())),
            outcome(expectWidget(t0, findText('Delete file?'), findsOneWidget())),
            outcome(expectWidget(t0, findText('This action cannot be undone.'), findsOneWidget())),
            outcome(checkInt(t1.session.state, 2)),
            outcome(checkInt(t2.session.state, 1)),
          ]);
        });
      });
    }),

    testWidgets('SnackBar renders 48.0 banner and triggers action button', () {
      final app = FlutterApp<int, int>(
        initialState: 0,
        update: _setTab,
        build: (_ctx, _s) => Center(
          child: SnackBar(
            content: 'Message archived',
            actionLabel: 'UNDO',
            backgroundColor: Colors.darkSurface,
            hasAction: true,
            onAction: 42,
          ),
        ),
        theme: themeLight(),
      );
      final t0 = pumpApp(app, size(400.0, 200.0));
      return bindResult(tap(t0, findText('UNDO')), (t1) {
        return checkAll([
          outcome(expectSize(t0, findByType('SnackBar'), size(400.0, 48.0))),
          outcome(expectWidget(t0, findText('Message archived'), findsOneWidget())),
          outcome(expectWidget(t0, findText('UNDO'), findsOneWidget())),
          outcome(checkInt(t1.session.state, 42)),
        ]);
      });
    }),
  ];
}
