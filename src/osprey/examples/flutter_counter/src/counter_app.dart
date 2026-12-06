// osprey: namespace=counter
// osprey: module=App

import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';

/// Basic Flutter Counter App written in Dart-flavor Osprey ([FLAVOR-DART-FLUTTER]).
/// Compiles via Osprey's canonical AST + LLVM to a native iOS archive rendered
/// by Osprey Native's SwiftUI iOS host.

class CounterState {
  final int count;
  final bool darkMode;
  const CounterState(this.count, this.darkMode);
}

enum CounterAction {
  increment,
  decrement,
  reset,
  toggleTheme,
}

CounterState initialCounterState() => CounterState(count: 0, darkMode: false);

CounterState updateCounter(CounterState state, CounterAction action) {
  return switch (action) {
    CounterAction.increment => CounterState(count: satAdd(state.count, 1), darkMode: state.darkMode),
    CounterAction.decrement => CounterState(
      count: state.count > 0 ? satSub(state.count, 1) : 0,
      darkMode: state.darkMode,
    ),
    CounterAction.reset => CounterState(count: 0, darkMode: state.darkMode),
    CounterAction.toggleTheme => CounterState(count: state.count, darkMode: !state.darkMode),
  };
}

Widget<CounterAction> buildCounterApp(CounterState state) {
  final theme = state.darkMode ? themeDark() : themeLight();
  final scheme = theme.colorScheme;
  final titleStyle = textStyle(24.0, scheme.onPrimary, 700);
  final captionStyle = textStyle(16.0, scheme.onSurface, 400);
  final countStyle = textStyle(64.0, scheme.primary, 700);
  final themeLabel = state.darkMode ? 'Light Theme' : 'Dark Theme';

  return MaterialApp(
    title: 'Flutter Demo',
    theme: theme,
    home: Scaffold(
      appBar: AppBar(
        title: Text(data: 'Flutter Counter (Osprey Dart)', style: titleStyle),
        backgroundColor: scheme.primary,
      ),
      body: Center(
        child: Padding(
          padding: edgeInsetsAll(24.0),
          child: Column(
            mainAxisAlignment: mainAxisCenter(),
            crossAxisAlignment: crossAxisCenter(),
            children: [
              Text(data: 'You have pushed the button this many times:', style: captionStyle),
              Text(data: '${state.count}', style: countStyle),
              Row(
                mainAxisAlignment: mainAxisCenter(),
                crossAxisAlignment: crossAxisCenter(),
                children: [
                  ElevatedButton(label: '- 1', onPressed: CounterAction.decrement),
                  ElevatedButton(label: 'Reset', onPressed: CounterAction.reset),
                  ElevatedButton(label: themeLabel, onPressed: CounterAction.toggleTheme),
                ],
              ),
            ],
          ),
        ),
      ),
      floatingActionButton: FloatingActionButton(
        tooltip: '+ Increment',
        child: Icon(iconName: Icons.add, iconSize: 24.0),
        onPressed: CounterAction.increment,
      ),
    ),
  );
}
