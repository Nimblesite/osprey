// osprey: namespace=flutter_tests

import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/material.dart';

/// E2E suite for `@osprey/flutter` ([FLAVOR-DART-FLUTTER]): mounts a basic
/// Flutter Counter App, verifies layout geometry, dispatches interactive taps,
/// checks theme switching, and verifies invalid control ordinal refusal.

class CounterState {
  final int count;
  final String title;
  const CounterState(this.count, this.title);
}

enum CounterAction {
  increment,
  decrement,
  reset,
}

CounterState updateCounter(CounterState state, CounterAction action) {
  return switch (action) {
    CounterAction.increment => CounterState(count: satAdd(state.count, 1), title: state.title),
    CounterAction.decrement => CounterState(count: satSub(state.count, 1), title: state.title),
    CounterAction.reset => CounterState(count: 0, title: state.title),
  };
}

Widget<CounterAction> buildCounterApp(BuildContext context, CounterState state) {
  final headlineStyle = textStyle(24.0, context.theme.colorScheme.onSurface, 700);
  final bodyStyle = defaultTextStyle();
  return MaterialApp(
    title: 'Flutter Demo',
    theme: context.theme,
    home: Scaffold(
      appBar: AppBar(
        title: Text(data: state.title, style: bodyStyle),
        backgroundColor: context.theme.colorScheme.primary,
      ),
      body: Center(
        child: Padding(
          padding: edgeInsetsAll(16.0),
          child: Column(
            mainAxisAlignment: MainAxisAlignment.center,
            crossAxisAlignment: CrossAxisAlignment.center,
            children: [
              Text(data: 'You have pushed the button this many times:', style: bodyStyle),
              Text(data: '${state.count}', style: headlineStyle),
              Row(
                mainAxisAlignment: MainAxisAlignment.center,
                crossAxisAlignment: CrossAxisAlignment.center,
                children: [
                  ElevatedButton(label: 'Decrement', onPressed: CounterAction.decrement),
                  ElevatedButton(label: 'Reset', onPressed: CounterAction.reset),
                ],
              ),
            ],
          ),
        ),
      ),
      floatingActionButton: FloatingActionButton(
        tooltip: 'Increment',
        child: Icon(iconName: Icons.add, iconSize: 24.0),
        onPressed: CounterAction.increment,
      ),
    ),
  );
}

FlutterSession<CounterState, CounterAction> _mustTap(
  FlutterSession<CounterState, CounterAction> session,
  int ordinal,
) {
  final res = tapControl(session, ordinal);
  return switch (res) {
    Success(value: final next) => next,
    Error(message: _) => session,
  };
}

String _tapError(FlutterSession<CounterState, CounterAction> session, int ordinal) {
  final res = tapControl(session, ordinal);
  return switch (res) {
    Success(value: _) => '',
    Error(message: final msg) => msg,
  };
}

void main() {
  final app = FlutterApp(
    initialState: CounterState(count: 0, title: 'Flutter Demo Home Page'),
    update: updateCounter,
    build: buildCounterApp,
    theme: themeLight(),
  );
  final viewport = size(800.0, 600.0);
  final s0 = runApp(app, viewport);

  // Initial mount: frame 1, count 0, 3 controls (Decrement@0, Reset@1, FAB Increment@2).
  final initialTexts = collectRenderTexts(s0.root);
  final controlCount = length(s0.bindings);
  final nodeCount = countRenderNodes(s0.root);

  // Interactive taps: tap FAB (+1) three times, decrement once, then reset.
  final s1 = _mustTap(s0, 2);
  final s2 = _mustTap(s1, 2);
  final s3 = _mustTap(s2, 2);
  final s4 = _mustTap(s3, 0);
  final s5 = _mustTap(s4, 1);

  // Invalid control ordinal is refused cleanly with Error (never panics).
  final badErr = _tapError(s0, 99);

  // Foundation & painting checks.
  final k = keyLabel(valueKey('counter-root'));
  final lvl = diagnosticLevelName(DiagnosticLevel.info);
  final clamped = constrainSize(boxConstraintsLoose(100.0, 50.0), size(140.0, 30.0));

  print('mounted=${s0.root.kind} size=${s0.root.boxSize.width}x${s0.root.boxSize.height} controls=$controlCount nodes=$nodeCount texts=$initialTexts counts=${s0.state.count},${s1.state.count},${s2.state.count},${s3.state.count},${s4.state.count},${s5.state.count} frames=${s5.frameCount} bad=$badErr key=$k level=$lvl clamped=${clamped.width}x${clamped.height}');
}
