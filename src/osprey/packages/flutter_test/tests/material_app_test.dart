// osprey: namespace=flutter_test_tests
// osprey: module=MaterialAppTest

import 'package:flutter/material.dart';
import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'test_support.dart';

class TestState {
  final int count;
  final bool dark;
  const TestState(this.count, this.dark);
}

enum TestAction {
  increment,
  toggleTheme,
}

TestState _update(TestState state, TestAction action) {
  return switch (action) {
    TestAction.increment => TestState(count: satAdd(state.count, 1), dark: state.dark),
    TestAction.toggleTheme => TestState(count: state.count, dark: !state.dark),
  };
}

Widget<TestAction> _build(BuildContext _context, TestState state) {
  return MaterialApp(
    title: 'Test app',
    theme: state.dark ? themeDark() : themeLight(),
    home: Scaffold(
      appBar: AppBar(
        title: Text(data: 'Dashboard', style: defaultTextStyle()),
        backgroundColor: Colors.deepPurple,
      ),
      body: Center(
        child: Column(
          mainAxisAlignment: MainAxisAlignment.center,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            Text(data: 'Count ${state.count}', style: defaultTextStyle()),
            ElevatedButton(label: 'Increment', onPressed: TestAction.increment),
            ElevatedButton(label: 'Theme', onPressed: TestAction.toggleTheme),
          ],
        ),
      ),
      floatingActionButton: FloatingActionButton(
        tooltip: 'Add item',
        child: Icon(iconName: Icons.add, iconSize: 24.0),
        onPressed: TestAction.increment,
      ),
    ),
  );
}

FlutterApp<TestState, TestAction> _app() {
  return FlutterApp(initialState: TestState(count: 0, dark: false), update: _update, build: _build, theme: themeLight());
}

WidgetTester<TestState, TestAction> _tester() => pumpApp(_app(), size(800.0, 600.0));

Result<String, String> _tapText() {
  return bindResult(tap(_tester(), findText('Increment')), (next) {
    return expectWidget(next, findText('Count 1'), findsOneWidget());
  });
}

Result<String, String> _tapTooltip() {
  return bindResult(tap(_tester(), findByTooltip('Add item')), (next) {
    return checkAll([
      outcome(expectWidget(next, findText('Count 1'), findsOneWidget())),
      outcome(checkInt(next.session.state.count, 1)),
      outcome(checkInt(next.session.frameCount, 2)),
    ]);
  });
}

Result<String, String> _tapCoordinates() {
  final tester = _tester();
  return bindResult(getCenter(tester, findText('Increment')), (point) {
    return bindResult(tapAt(tester, point), (next) {
      return expectWidget(next, findText('Count 1'), findsOneWidget());
    });
  });
}

TestOutcome _resizeAfterTap() {
  return outcome(bindResult(tap(_tester(), findText('Increment')), (next) {
    final resized = setSurfaceSize(next, size(400.0, 300.0));
    return checkAll([
      outcome(expectWidget(resized, findText('Count 1'), findsOneWidget())),
      outcome(expectSize(resized, findByKind('MaterialApp'), size(400.0, 300.0))),
      outcome(expectBottomRight(resized, findByTooltip('Add item'), offset(380.0, 268.0))),
      outcome(checkInt(resized.session.frameCount, 3)),
    ]);
  }));
}

TestOutcome _switchTheme() {
  final initial = _tester();
  return outcome(bindResult(tap(initial, findText('Theme')), (next) {
    return checkAll([
      outcome(checkInt(initial.session.root.fillColor, Colors.lightSurface)),
      outcome(checkInt(next.session.root.fillColor, Colors.darkSurface)),
      outcome(checkBool(next.session.state.dark, true)),
      outcome(checkBool(next.session.root.inkColor == Colors.white, true)),
    ]);
  }));
}

List<TestOutcome> materialAppTests() {
  final tester = _tester();
  return [
    outcome(expectWidget(tester, findByKind('MaterialApp'), findsOneWidget())),
    outcome(expectWidget(tester, findByKind('Scaffold'), findsOneWidget())),
    outcome(expectWidget(tester, findByKind('AppBar'), findsOneWidget())),
    outcome(expectWidget(tester, findByKind('ElevatedButton'), findsNWidgets(2))),
    outcome(expectWidget(tester, findByKind('FloatingActionButton'), findsOneWidget())),
    outcome(expectWidget(tester, findText('Absent'), findsNothing())),
    outcome(expectWidget(tester, findText('Dashboard'), findsOneWidget())),
    outcome(expectWidget(tester, findByKind('Text'), findsWidgets())),
    outcome(expectWidget(tester, findByKind('Text'), findsAtLeastNWidgets(2))),
    outcome(_tapText()),
    outcome(_tapTooltip()),
    outcome(_tapCoordinates()),
    outcome(expectAnyError(tapAt(tester, offset(-1.0, -1.0)))),
    outcome(expectAnyError(tap(tester, findText('Absent')))),
    _resizeAfterTap(),
    _switchTheme(),
  ];
}
