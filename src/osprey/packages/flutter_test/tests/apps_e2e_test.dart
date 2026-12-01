// osprey: namespace=flutter_test_tests
// osprey: module=AppsE2eTest

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/finders.dart';
import 'package:flutter_test/matchers.dart';
import 'package:flutter_test/widget_tester.dart';
import 'package:counter/app.dart';
import 'package:todo/app.dart';
import 'package:calc/app.dart';
import 'package:stopwatch/app.dart';
import 'test_support.dart';

/// Full interactive `WidgetTester` E2E journeys for all four Flutter apps:
/// Counter, Todo, Calculator, and Stopwatch ([FLAVOR-DART-FLUTTER-TEST-WIDGETS]).

Result<WidgetTester<S, A>, String> _tapSeq<S, A>(
  WidgetTester<S, A> start,
  List<Finder> steps,
) {
  return foldList(steps, Success(value: start), (acc, finder) {
    return bindResult(acc, (t) => tap(t, finder));
  });
}

TestOutcome _counterAppJourney() {
  final app = FlutterApp(
    initialState: initialCounterState(),
    update: updateCounter,
    build: (_, s) => buildCounterApp(s),
    theme: themeLight(),
  );
  final t0 = pumpApp(app, size(393.0, 852.0));
  final res = bindResult(
    _tapSeq(t0, [
      findByTooltip('+ Increment'),
      findByTooltip('+ Increment'),
      findByTooltip('+ Increment'),
      findText('- 1'),
      findText('Dark Theme'),
    ]),
    (t5) {
      return bindResult(
        _tapSeq(t5, [findText('Reset'), findText('Light Theme')]),
        (t7) => checkAll([
          outcome(expectWidget(t0, findText('0'), findsOneWidget())),
          outcome(expectWidget(t5, findText('2'), findsOneWidget())),
          outcome(checkBool(t5.session.state.darkMode, true)),
          outcome(expectWidget(t7, findText('0'), findsOneWidget())),
          outcome(checkBool(t7.session.state.darkMode, false)),
          outcome(checkInt(t7.session.frameCount, 8)),
        ]),
      );
    },
  );
  return outcome(res);
}

TestOutcome _todoAppJourney() {
  final app = FlutterApp(
    initialState: initialTodoState(),
    update: updateTodo,
    build: (_, s) => buildTodoApp(s),
    theme: themeLight(),
  );
  final t0 = pumpApp(app, size(393.0, 852.0));
  final res = bindResult(
    _tapSeq(t0, [
      findByTooltip('Add Todo'),
      findText('[ ] Task #4'),
      findText('Active'),
    ]),
    (t3) {
      return bindResult(
        _tapSeq(t3, [findText('Done'), findText('Clear Done'), findText('All')]),
        (t6) => checkAll([
          outcome(expectWidget(t0, findText('1 items left (3 shown)'), findsOneWidget())),
          outcome(expectWidget(t3, findText('1 items left (1 shown)'), findsOneWidget())),
          outcome(expectWidget(t6, findText('1 items left (1 shown)'), findsOneWidget())),
          outcome(expectWidget(t6, findText('[ ] Ship iOS app'), findsOneWidget())),
          outcome(expectWidget(t6, findText('[x] Port Dart flavor'), findsNothing())),
        ]),
      );
    },
  );
  return outcome(res);
}

TestOutcome _calculatorAppJourney() {
  final app = FlutterApp(
    initialState: initialCalcState(),
    update: updateCalc,
    build: (_, s) => buildCalcApp(s),
    theme: themeDark(),
  );
  final t0 = pumpApp(app, size(393.0, 852.0));
  // 12 + 30 = 42, then * 2 = 84, then / 0 => "Div by 0", then C => 0
  final res = bindResult(
    _tapSeq(t0, [
      findText('1'),
      findText('2'),
      findText('+'),
      findText('3'),
      findText('0'),
      findText('='),
    ]),
    (tSum) {
      return bindResult(
        _tapSeq(tSum, [findText('*'), findText('2'), findByTooltip('Equals')]),
        (tMul) {
          return bindResult(
            _tapSeq(tMul, [findText('/'), findText('0'), findText('=')]),
            (tDivZero) {
              return bindResult(tap(tDivZero, findText('C')), (tCleared) {
                return checkAll([
                  outcome(expectWidget(tSum, findText('42'), findsOneWidget())),
                  outcome(expectWidget(tMul, findText('84'), findsOneWidget())),
                  outcome(expectWidget(tDivZero, findText('Div by 0'), findsOneWidget())),
                  outcome(expectWidget(tCleared, findText('0'), findsNWidgets(2))),
                  outcome(checkInt(tCleared.session.state.display, 0)),
                ]);
              });
            },
          );
        },
      );
    },
  );
  return outcome(res);
}

TestOutcome _stopwatchAppJourney() {
  final app = FlutterApp(
    initialState: initialStopwatchState(),
    update: updateStopwatch,
    build: (_, s) => buildStopwatchApp(s),
    theme: themeLight(),
  );
  final t0 = pumpApp(app, size(393.0, 852.0));
  // Stopped tick is ignored; Start -> +1s x 3 -> Lap -> Pause -> +1s ignored -> Reset
  final res = bindResult(
    _tapSeq(t0, [
      findText('+1s'),
      findText('Start'),
      findText('+1s'),
      findText('+1s'),
      findText('+1s'),
      findByTooltip('Record Lap'),
      findText('Pause'),
      findText('+1s'),
    ]),
    (tPaused) {
      return bindResult(tap(tPaused, findText('Reset')), (tReset) {
        return checkAll([
          outcome(expectWidget(t0, findText('00:00'), findsOneWidget())),
          outcome(expectWidget(tPaused, findText('00:03'), findsOneWidget())),
          outcome(expectWidget(tPaused, findText('Laps recorded: 1'), findsOneWidget())),
          outcome(expectWidget(tPaused, findText('Stopped'), findsOneWidget())),
          outcome(expectWidget(tReset, findText('00:00'), findsOneWidget())),
          outcome(expectWidget(tReset, findText('Laps recorded: 0'), findsOneWidget())),
        ]);
      });
    },
  );
  return outcome(res);
}

List<TestOutcome> appsE2eTests() {
  return [
    _counterAppJourney(),
    _todoAppJourney(),
    _calculatorAppJourney(),
    _stopwatchAppJourney(),
  ];
}
